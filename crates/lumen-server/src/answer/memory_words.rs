use lumen_core::events::{AnswerStatus, QueryEvent, StageTimings};
use lumen_core::{Error, Result};
use lumen_store::{
    Fact, FactFilter, FactSource, FactStatus, LOCAL_WORKSPACE, Message, MessageRole, MessageStatus,
    NewFact, Part, SHORTEST_WORDING_WIPED_EVERYWHERE,
};
use tokio::sync::mpsc;

use super::history::{message_text, place};
use super::keep::open_exchange;
use super::scope::AnswerScope;
use crate::engine::Engine;
use crate::redaction::lines_with_a_secret;

const SHORTEST_PART_OF_A_FACT: usize = 8;
const FORGET_WITHOUT_THE_WORDS: &str = "Forget that.";
const NOTHING_MATCHED: &str = "Nothing in memory matched, so nothing was forgotten. \
     The Memory screen lists what is remembered.";
const NOTHING_FROM_THIS_CHAT: &str = "Nothing in memory came from this chat, so nothing was forgotten. \
     The Memory screen lists what is remembered.";
const UNCHANGED: &str = "Documents, saved results, answers asked outside a chat and backups made before now \
     are not changed.";

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Command<'a> {
    Remember(Option<&'a str>),
    Forget(Option<&'a str>),
}

fn strip_start<'a>(text: &'a str, start: &str) -> Option<&'a str> {
    text.get(..start.len())
        .filter(|head| head.eq_ignore_ascii_case(start))
        .map(|_| &text[start.len()..])
}

fn object(rest: &str) -> Option<Option<&str>> {
    let bare = rest.trim_start();
    if bare.eq_ignore_ascii_case("this") || bare.eq_ignore_ascii_case("that") {
        return Some(None);
    }
    [" that ", " this:", " that:", ":"]
        .iter()
        .find_map(|lead| strip_start(rest, lead))
        .map(str::trim)
        .filter(|words| !words.is_empty())
        .map(Some)
}

pub(super) fn command(message: &str) -> Option<Command<'_>> {
    let text = message.trim();
    if text.contains('?') {
        return None;
    }
    let text = strip_start(text, "please ").unwrap_or(text);
    let text = text.trim_end_matches(['.', '!']).trim();
    if let Some(rest) = strip_start(text, "remember") {
        return object(rest).map(Command::Remember);
    }
    strip_start(text, "forget")
        .and_then(object)
        .map(Command::Forget)
}

fn words(text: &str) -> String {
    text.trim_end_matches(['.', '!'])
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn answered(started: QueryEvent, text: String) -> mpsc::Receiver<QueryEvent> {
    let events = [
        started,
        QueryEvent::Token { text: text.clone() },
        QueryEvent::Done {
            trace_id: String::new(),
            answer: text,
            verified_answer: None,
            abstained: false,
            confidence: 0.0,
            coverage: None,
            relevance: None,
            generator: "lumen".into(),
            timings: StageTimings::default(),
            status: AnswerStatus::Provisional,
            error: None,
            support: None,
            completeness: None,
            reader: None,
            dropped: Vec::new(),
            repairs: Vec::new(),
        },
    ];
    let (tx, rx) = mpsc::channel(events.len());
    for event in events {
        let _ = tx.try_send(event);
    }
    rx
}

impl Engine {
    pub(super) fn memory_command(
        &self,
        scope: &AnswerScope,
        parent: Option<&str>,
        query: &str,
    ) -> Result<Option<mpsc::Receiver<QueryEvent>>> {
        let (Some(conversation), Some(command)) = (&scope.conversation, command(query)) else {
            return Ok(None);
        };
        let messages = self.store.messages(LOCAL_WORKSPACE, &conversation.id)?;
        let place = place(&messages, parent, query)?;
        if place.asked_before.is_some_and(|question| question.imported) {
            return Ok(None);
        }
        let open = |question: &str| {
            open_exchange(
                &self.store,
                &conversation.id,
                &place,
                question,
                &scope.asker,
            )
        };
        let (exchange, text) = match command {
            Command::Remember(named) => {
                let earlier = match named {
                    Some(_) => None,
                    None => said_last(place.earlier),
                };
                let exchange = open(query)?;
                let text = match (named, earlier) {
                    (Some(statement), _) => {
                        self.remember(scope, statement, &exchange.question.id)?
                    }
                    (None, Some((id, statement))) => self.remember(scope, &statement, &id)?,
                    (None, None) => "There is no earlier message of yours to remember.".into(),
                };
                (exchange, text)
            }
            Command::Forget(named) => {
                let (question, text) = self.forget(scope, query, named)?;
                (open(question)?, text)
            }
        };
        self.store.finish_message(
            LOCAL_WORKSPACE,
            &exchange.answer.id,
            &[Part::text(&text)],
            MessageStatus::Done,
            None,
        )?;
        let started = QueryEvent::Started {
            mode: scope.mode,
            project_id: scope.project.as_ref().map(|p| p.id.clone()),
            conversation_id: Some(conversation.id.clone()),
            question_id: Some(exchange.question.id),
            message_id: Some(exchange.answer.id),
        };
        Ok(Some(answered(started, text)))
    }

    fn remember(&self, scope: &AnswerScope, statement: &str, message: &str) -> Result<String> {
        if lines_with_a_secret(statement).is_none_or(|lines| !lines.is_empty()) {
            return Ok("Not remembered: it looks like it holds a password or a key.".into());
        }
        let new = NewFact {
            project_id: scope.project.as_ref().map(|p| p.id.clone()),
            statement: statement.into(),
            source: Some(FactSource::Message(message.into())),
            ..NewFact::default()
        };
        match self
            .store
            .remember_fact(LOCAL_WORKSPACE, &new, &scope.asker)
        {
            Ok((_, true)) => {
                Ok("Remembered. You can change or remove it on the Memory screen.".into())
            }
            Ok((_, false)) => Ok("That is already in memory.".into()),
            Err(Error::Invalid(why)) => Ok(format!("Not remembered: {why}.")),
            Err(e) => Err(e),
        }
    }

    pub(super) fn own_facts(&self, scope: &AnswerScope) -> Result<Vec<Fact>> {
        let filter = FactFilter {
            status: Some(FactStatus::Active),
            ..FactFilter::default()
        };
        let project = scope.project.as_ref().map(|p| p.id.as_str());
        let mut facts = self.store.facts(LOCAL_WORKSPACE, &filter)?;
        facts.retain(|fact| {
            scope.caller.owns(&fact.created_by)
                && fact
                    .project_id
                    .as_deref()
                    .is_none_or(|id| Some(id) == project)
        });
        Ok(facts)
    }

    fn forget<'a>(
        &self,
        scope: &AnswerScope,
        query: &'a str,
        named: Option<&str>,
    ) -> Result<(&'a str, String)> {
        let facts = self.own_facts(scope)?;
        let found: Vec<&Fact> = match named {
            Some(named) => {
                let named = words(named);
                let exact: Vec<&Fact> = facts
                    .iter()
                    .filter(|fact| words(&fact.statement) == named)
                    .collect();
                if exact.is_empty() {
                    return Ok((query, longer_facts(&facts, &named)));
                }
                exact
            }
            None => self
                .last_from_this_chat(scope, &facts)?
                .into_iter()
                .collect(),
        };
        match found.as_slice() {
            [] => Ok((query, NOTHING_FROM_THIS_CHAT.into())),
            [fact] => {
                let gone = self.store.forget_fact(LOCAL_WORKSPACE, &fact.id)?;
                Ok((FORGET_WITHOUT_THE_WORDS, forgotten(fact, gone.answers)))
            }
            many => Ok((query, several(many.len()))),
        }
    }

    fn last_from_this_chat<'a>(
        &self,
        scope: &AnswerScope,
        facts: &'a [Fact],
    ) -> Result<Option<&'a Fact>> {
        let Some(conversation) = &scope.conversation else {
            return Ok(None);
        };
        let messages = self.store.messages(LOCAL_WORKSPACE, &conversation.id)?;
        let mut newest: Option<&Fact> = None;
        for fact in facts {
            let from_here = self
                .store
                .fact_links(LOCAL_WORKSPACE, &fact.id)?
                .iter()
                .any(|link| match &link.source {
                    FactSource::Message(id) => messages.iter().any(|m| &m.id == id),
                    FactSource::Place(_) => false,
                });
            if from_here && newest.is_none_or(|known| known.created_at < fact.created_at) {
                newest = Some(fact);
            }
        }
        Ok(newest)
    }
}

fn longer_facts(facts: &[Fact], named: &str) -> String {
    if named.chars().count() < SHORTEST_PART_OF_A_FACT {
        return NOTHING_MATCHED.into();
    }
    let longer: Vec<&Fact> = facts
        .iter()
        .filter(|fact| words(&fact.statement).contains(named))
        .collect();
    match longer.as_slice() {
        [] => NOTHING_MATCHED.into(),
        [fact] => format!(
            "Nothing was forgotten. Memory holds \"{}\", which says more than that. \
             To forget all of it, say it in full or remove it on the Memory screen.",
            fact.statement
        ),
        many => several(many.len()),
    }
}

fn several(count: usize) -> String {
    format!(
        "{count} facts in memory match, so nothing was forgotten. Choose one on the Memory screen."
    )
}

fn still_said(answers: usize) -> String {
    match answers {
        0 => String::new(),
        1 => " 1 answer used it and may still say it in other words.".into(),
        many => format!(" {many} answers used it and may still say it in other words."),
    }
}

fn forgotten(fact: &Fact, answers: usize) -> String {
    let reached = if fact.statement.chars().count() < SHORTEST_WORDING_WIPED_EVERYWHERE {
        "and from the message it came from. It is so short that its words stay elsewhere in your chats"
    } else if fact.project_id.is_some() {
        "and its words are taken out of the chats you started in this project"
    } else {
        "and its words are taken out of the chats you started"
    };
    format!(
        "Forgotten: it is removed from memory {reached}. {UNCHANGED}{}",
        still_said(answers)
    )
}

fn said_last(earlier: &[Message]) -> Option<(String, String)> {
    earlier
        .iter()
        .rev()
        .find(|m| m.role == MessageRole::User && !m.imported)
        .map(|m| (m.id.clone(), message_text(&m.parts)))
}

#[cfg(test)]
mod tests;
