use std::sync::Arc;
use std::time::Duration;

use lumen_core::Result;
use lumen_core::events::{AnswerBasis, AnswerSection, AnswerStatus, QueryEvent};
use lumen_core::provenance::Provenance;
use lumen_store::{
    AnswerKind, LOCAL_WORKSPACE, Message, MessageRole, MessageStatus, NewMessage, Part,
    PartContent, Store,
};
use tokio::sync::mpsc;
use tokio::time::Instant;

use super::history::Place;
use super::sections::unchecked;

const SAVE_EVERY: Duration = Duration::from_millis(250);

pub(super) struct Kept {
    store: Arc<Store>,
    message: Option<String>,
    text: String,
    searched: bool,
    summary: Option<String>,
    unsearched: Vec<String>,
    memory: Vec<String>,
    provenance: Provenance,
    abstained: Option<String>,
    shown: Option<(AnswerBasis, Vec<AnswerSection>)>,
    failed: bool,
    saved_at: Option<Instant>,
    dirty: bool,
}

pub(super) struct Exchange {
    pub(super) question: Message,
    pub(super) answer: Message,
}

pub(super) fn open_exchange(
    store: &Store,
    conversation: &str,
    place: &Place,
    question: &str,
    asker: &str,
) -> Result<Exchange> {
    let question = match place.asked_before {
        Some(asked) => asked.clone(),
        None => store.add_message(
            LOCAL_WORKSPACE,
            conversation,
            &NewMessage {
                parent_id: place.earlier.last().map(|m| m.id.clone()),
                role: MessageRole::User,
                parts: vec![Part::text(question)],
                ..NewMessage::default()
            },
            asker,
        )?,
    };
    let answer = store.add_message(
        LOCAL_WORKSPACE,
        conversation,
        &NewMessage {
            parent_id: Some(question.id.clone()),
            role: MessageRole::Assistant,
            status: MessageStatus::Streaming,
            ..NewMessage::default()
        },
        asker,
    )?;
    Ok(Exchange { question, answer })
}

fn section_part(section: &AnswerSection) -> Part {
    Part::Known(PartContent::Section {
        label: section.label,
        text: section.text.clone(),
    })
}

impl Kept {
    pub(super) fn new(store: Arc<Store>, message: Option<String>) -> Self {
        Self {
            store,
            message,
            text: String::new(),
            searched: false,
            summary: None,
            unsearched: Vec::new(),
            memory: Vec::new(),
            provenance: Provenance::default(),
            abstained: None,
            shown: None,
            failed: false,
            saved_at: None,
            dirty: false,
        }
    }

    fn draft(&self) -> Vec<Part> {
        let draft = unchecked(&self.text);
        if draft.text.is_empty() {
            Vec::new()
        } else if self.searched {
            vec![section_part(&draft)]
        } else {
            vec![Part::text(draft.text)]
        }
    }

    fn finished(&self, status: AnswerStatus) -> (Vec<Part>, MessageStatus, Option<AnswerKind>) {
        match (status, &self.shown) {
            (AnswerStatus::Failed, _) => (self.draft(), MessageStatus::Failed, None),
            (AnswerStatus::Abstained, _) => (
                vec![Part::text(self.abstained.clone().unwrap_or_default())],
                MessageStatus::Done,
                self.unsearched.is_empty().then_some(AnswerKind::NotFound),
            ),
            (_, Some((AnswerBasis::Checked, sections))) => (
                sections.iter().map(|s| Part::text(&s.text)).collect(),
                MessageStatus::Done,
                Some(AnswerKind::Checked),
            ),
            (_, Some((_, sections))) if self.searched => (
                sections.iter().map(section_part).collect(),
                MessageStatus::Done,
                Some(AnswerKind::Model),
            ),
            (_, Some((_, sections))) => (
                sections.iter().map(|s| Part::text(&s.text)).collect(),
                MessageStatus::Done,
                Some(AnswerKind::Model),
            ),
            (_, None) => (self.draft(), MessageStatus::Done, Some(AnswerKind::Model)),
        }
    }

    fn close(&mut self, mut parts: Vec<Part>, status: MessageStatus, kind: Option<AnswerKind>) {
        let Some(message) = self.message.take() else {
            return;
        };
        parts.extend(
            self.summary
                .take()
                .map(|text| Part::Known(PartContent::Summary { text })),
        );
        if !self.memory.is_empty() {
            parts.push(Part::Known(PartContent::Memory {
                facts: std::mem::take(&mut self.memory),
            }));
        }
        if !self.provenance.is_empty() {
            parts.push(Part::Known(PartContent::Provenance {
                provenance: std::mem::take(&mut self.provenance),
            }));
        }
        if !self.unsearched.is_empty() {
            parts.push(Part::Known(PartContent::Unsearched {
                collections: std::mem::take(&mut self.unsearched),
            }));
        }
        if let Err(e) = self
            .store
            .finish_message(LOCAL_WORKSPACE, &message, &parts, status, kind)
        {
            tracing::warn!(error = %e, "failed to finish a message");
        }
    }

    fn save(&mut self) {
        self.dirty = false;
        self.saved_at = Some(Instant::now());
        let Some(message) = &self.message else {
            return;
        };
        if let Err(e) = self
            .store
            .save_message_parts(LOCAL_WORKSPACE, message, &self.draft())
        {
            tracing::warn!(error = %e, "failed to save a message");
        }
    }

    fn see(&mut self, event: &QueryEvent) {
        match event {
            QueryEvent::Retrieval { .. } => self.searched = true,
            QueryEvent::Context { summary, .. } => self.summary.clone_from(summary),
            QueryEvent::Memory { facts } => self.memory.clone_from(facts),
            QueryEvent::Token { text } => {
                self.text.push_str(text);
                self.dirty = true;
            }
            QueryEvent::Abstain { message, .. } => self.abstained = Some(message.clone()),
            QueryEvent::Sections {
                basis,
                sections,
                unsearched,
                provenance,
            } => {
                self.provenance.clone_from(provenance);
                self.unsearched.clone_from(unsearched);
                self.shown = Some((*basis, sections.clone()));
            }
            QueryEvent::Error { .. } => self.failed = true,
            QueryEvent::Done { status, .. } => {
                let (parts, status, kind) = self.finished(*status);
                self.close(parts, status, kind);
            }
            _ => {}
        }
    }

    fn end(&mut self, status: MessageStatus) {
        let status = if self.failed {
            MessageStatus::Failed
        } else {
            status
        };
        let parts = self.draft();
        self.close(parts, status, None);
    }

    pub(super) async fn pass_on(
        mut self,
        mut events: mpsc::Receiver<QueryEvent>,
        tx: &mpsc::Sender<QueryEvent>,
    ) {
        loop {
            let due = self
                .saved_at
                .map_or_else(Instant::now, |at| at + SAVE_EVERY);
            let event = tokio::select! {
                biased;
                () = tx.closed() => break,
                event = events.recv() => event,
                () = tokio::time::sleep_until(due), if self.dirty && self.message.is_some() => {
                    self.save();
                    continue;
                }
            };
            let Some(event) = event else {
                self.end(MessageStatus::Failed);
                return;
            };
            self.see(&event);
            if tx.send(event).await.is_err() {
                break;
            }
        }
        self.end(MessageStatus::Stopped);
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        self.end(MessageStatus::Stopped);
    }
}
