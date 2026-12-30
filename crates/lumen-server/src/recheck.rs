use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use lumen_core::pack::Source;
use lumen_core::remap::Follower;
use lumen_core::text::CharMap;
use lumen_core::traits::Verifier;
use lumen_core::types::{Chunk, LlmPolicy, Verdict};
use lumen_core::{Error, Result, now_ms};
use lumen_store::{
    CheckResult, CheckedBy, EvidenceRole, LOCAL_WORKSPACE, LinkedDocument, Place, Store,
    VerdictState, WaitingClaim,
};
use lumen_verify::claims::contradiction_cited;
use tokio::task::JoinHandle;

use crate::background::{Outcome, Turn, Work};
use crate::engine::Engine;
use crate::repair::SentenceChecker;

pub const RECHECK: &str = "recheck";
const LOOK_EVERY: Duration = Duration::from_secs(1);
const CLAIMS_PER_CHANGE: usize = 200;
const CHECKER_MB: u64 = 300;

pub struct Recheck;

impl Work for Recheck {
    fn kind(&self) -> &'static str {
        RECHECK
    }

    fn needs_mb(&self) -> u64 {
        CHECKER_MB
    }

    fn run<'a>(&'a self, subject: &'a str, turn: &'a Turn) -> BoxFuture<'a, Result<Outcome>> {
        Box::pin(check_document(subject, turn))
    }
}

pub fn start(engine: &Arc<Engine>, works: &mut Vec<Arc<dyn Work>>) -> bool {
    let wanted = engine.config.consolidation.check_again;
    if wanted {
        works.push(Arc::new(Recheck));
        watch(engine.clone());
    }
    wanted
}

pub fn watch(engine: Arc<Engine>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut seen = 0;
        loop {
            let looking = engine.clone();
            let queued = tokio::task::spawn_blocking(move || queue_changes(&looking, seen)).await;
            match queued {
                Ok(Ok(last)) => seen = last,
                Ok(Err(error)) => tracing::warn!(%error, "changed sentences could not be queued"),
                Err(_) => return,
            }
            tokio::time::sleep(LOOK_EVERY).await;
        }
    })
}

fn queue_changes(engine: &Engine, seen: i64) -> Result<i64> {
    let last = engine.store.last_verdict_event()?;
    if last <= seen {
        return Ok(seen);
    }
    for document in engine
        .store
        .waiting_documents(LOCAL_WORKSPACE, seen, last)?
    {
        let change = format!("{}@{}", document.id, document.last_event);
        engine.queue_background(RECHECK, &change, Some(&document.collection_id))?;
    }
    Ok(last)
}

async fn check_document(subject: &str, turn: &Turn) -> Result<Outcome> {
    let engine = turn.engine();
    let document = subject.rsplit_once('@').map_or(subject, |(id, _)| id);
    let claims = claims_to_check(engine, document)?;
    let Some(first) = claims.first() else {
        return Ok(Outcome::Done);
    };
    let checker = Arc::new(Checker::load(engine, &first.collection_id).await?);
    let total = claims.len();
    let mut failed = None;
    for (done, claim) in claims.into_iter().enumerate() {
        if !turn.may_go_on().await {
            return Ok(Outcome::Stopped);
        }
        turn.report(done as f64 / total as f64, "checking changed sentences");
        let permit = engine
            .verify_permits
            .clone()
            .acquire_owned()
            .await
            .map_err(|e| Error::Io(std::io::Error::other(e)))?;
        let checker = checker.clone();
        let checked = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            checker.check_again(&claim)
        })
        .await
        .map_err(|e| Error::Io(std::io::Error::other(e)))?;
        if let Err(error) = checked {
            failed.get_or_insert(error);
        }
    }
    failed.map_or(Ok(Outcome::Done), Err)
}

fn claims_to_check(engine: &Engine, document: &str) -> Result<Vec<WaitingClaim>> {
    let now = now_ms();
    let mut chosen = Vec::new();
    for claim in engine.store.waiting_claims(LOCAL_WORKSPACE, document)? {
        if chosen.len() == CLAIMS_PER_CHANGE {
            break;
        }
        let asked_about = engine.question_time(&claim.collection_id, &claim.question)?;
        if asked_about.is_none_or(|at| at >= now) {
            chosen.push(claim);
        }
    }
    Ok(chosen)
}

fn checking_policy(engine: &Engine, collection: &str) -> Result<LlmPolicy> {
    Ok(engine
        .collection_policy(Some(collection))?
        .strictest(LlmPolicy::LocalOnly))
}

pub(crate) struct Passage {
    pub(crate) document_id: String,
    pub(crate) revision: u32,
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) text: String,
}

pub(crate) async fn supports(
    engine: &Arc<Engine>,
    collection: String,
    statement: String,
    passage: Passage,
) -> Result<bool> {
    if contradicted(&statement, &passage) {
        return Ok(false);
    }
    let mut checker = Checker::load(engine, &collection).await?;
    checker.remembers = false;
    let permit = engine
        .verify_permits
        .clone()
        .acquire_owned()
        .await
        .map_err(|e| Error::Io(std::io::Error::other(e)))?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let places = checker.supported_by("", &statement, &collection, &[passage])?;
        Ok(!places.is_empty())
    })
    .await
    .map_err(|e| Error::Io(std::io::Error::other(e)))?
}

fn contradicted(statement: &str, passage: &Passage) -> bool {
    let (sources, chunks) = as_evidence(std::slice::from_ref(passage));
    let cited = sources.iter().map(|s| s.tag.clone()).collect();
    contradiction_cited(0, statement, (0, 0), &sources, &chunks, cited).is_some()
}

struct Checker {
    engine: Arc<Engine>,
    verifier: Arc<dyn Verifier>,
    by: CheckedBy,
    staged: bool,
    remembers: bool,
}

impl Checker {
    async fn load(engine: &Arc<Engine>, collection: &str) -> Result<Self> {
        let pipeline = engine.pipeline(None)?;
        let policy = checking_policy(engine, collection)?;
        let model = engine.served_verifier(&pipeline.verify.model).await;
        let verifier = engine.verifier(&model, policy).await?;
        let checker_id = engine
            .model_id(&[("verifier", verifier.id().to_string())])
            .await;
        Ok(Self {
            engine: engine.clone(),
            verifier,
            by: CheckedBy {
                checker_id,
                calibration_id: None,
            },
            staged: pipeline.verify.staged,
            remembers: engine.config.consolidation.serve_memory,
        })
    }

    fn check_again(&self, claim: &WaitingClaim) -> Result<()> {
        let store = &self.engine.store;
        let Some(event) = waiting_since(store, &claim.id)? else {
            return Ok(());
        };
        let places = store.claim_places(LOCAL_WORKSPACE, &claim.id)?;
        let documents = present_documents(store, &places)?;
        if documents.is_empty() {
            return Ok(());
        }
        let supported_by = |passages: Vec<Passage>| {
            self.supported_by(
                &claim.question,
                &claim.sentence,
                &claim.collection_id,
                &passages,
            )
        };
        let mut found = supported_by(at_the_old_places(&places, &documents))?;
        if found.is_empty() {
            found = supported_by(whole_texts(&documents))?;
        }
        let result = if found.is_empty() {
            CheckResult::NotSupported
        } else {
            CheckResult::Supported(found)
        };
        match store.finish_check(LOCAL_WORKSPACE, &claim.id, event, &result, &self.by) {
            Err(_) if waiting_since(store, &claim.id)? != Some(event) => Ok(()),
            finished => finished,
        }
    }

    fn supported_by(
        &self,
        question: &str,
        claim: &str,
        collection: &str,
        passages: &[Passage],
    ) -> Result<Vec<Place>> {
        if passages.is_empty() {
            return Ok(Vec::new());
        }
        let (sources, chunks) = as_evidence(passages);
        let tags: Vec<String> = sources.iter().map(|s| format!("[{}]", s.tag)).collect();
        let sentence = format!("{claim} {}", tags.join(" "));
        let config = &self.engine.config;
        let checker = SentenceChecker {
            verifier: self.verifier.clone(),
            judge: None,
            sources: Arc::new(sources),
            chunks: Arc::new(chunks),
            stale: Arc::default(),
            question: Arc::new(question.to_string()),
            glossary: config.glossary.clone(),
            store: self.engine.store.clone(),
            collection: collection.to_string(),
            staged: self.staged,
            symbols: false,
            remembers: self.remembers,
        };
        let offsets = (0, sentence.chars().count());
        let (checked, _) = checker.check(0, &sentence, offsets, false, None)?;
        if checked.claim.verdict != Verdict::Supported {
            return Ok(Vec::new());
        }
        let places = checked.claim.evidence.into_iter().map(|e| Place {
            document_id: e.document_id,
            revision: e.revision,
            start: e.start,
            end: e.end,
            role: EvidenceRole::Support,
            score: f64::from(e.score),
        });
        Ok(places.collect())
    }
}

fn waiting_since(store: &Store, claim: &str) -> Result<Option<i64>> {
    Ok(store
        .verdict(LOCAL_WORKSPACE, claim)?
        .filter(|v| v.state == VerdictState::Dirty)
        .map(|v| v.last_event))
}

type Documents = BTreeMap<(String, u32), LinkedDocument>;

fn present_documents(store: &Store, places: &[Place]) -> Result<Documents> {
    let mut documents = Documents::new();
    for place in places {
        let key = (place.document_id.clone(), place.revision);
        if documents.contains_key(&key) {
            continue;
        }
        let found = store.linked_document(LOCAL_WORKSPACE, &key.0, key.1)?;
        if let Some(document) = found.filter(|d| !d.removed) {
            documents.insert(key, document);
        }
    }
    Ok(documents)
}

fn at_the_old_places(places: &[Place], documents: &Documents) -> Vec<Passage> {
    let mut passages = Vec::new();
    for ((id, revision), document) in documents {
        let Some(then) = &document.linked_text else {
            continue;
        };
        let follower = Follower::new(then, &document.text);
        let map = CharMap::new(&document.text);
        let mut ranges: Vec<(usize, usize)> = places
            .iter()
            .filter(|p| p.document_id == *id && p.revision == *revision)
            .filter_map(|p| follower.follow(p.start, p.end).range())
            .filter(|(start, end)| start < end)
            .collect();
        ranges.sort_unstable();
        ranges.dedup();
        passages.extend(ranges.into_iter().map(|(start, end)| Passage {
            document_id: id.clone(),
            revision: document.revision,
            start,
            end,
            text: document.text[map.to_byte(start)..map.to_byte(end)].to_string(),
        }));
    }
    passages
}

fn whole_texts(documents: &Documents) -> Vec<Passage> {
    let newest: BTreeMap<&str, &LinkedDocument> = documents
        .iter()
        .map(|((id, _), document)| (id.as_str(), document))
        .collect();
    newest
        .into_iter()
        .map(|(id, document)| Passage {
            document_id: id.to_string(),
            revision: document.revision,
            start: 0,
            end: document.text.chars().count(),
            text: document.text.clone(),
        })
        .collect()
}

fn as_evidence(passages: &[Passage]) -> (Vec<Source>, HashMap<String, Chunk>) {
    let mut sources = Vec::new();
    let mut chunks = HashMap::new();
    for (i, passage) in passages.iter().enumerate() {
        let tag = format!("S{}", i + 1);
        chunks.insert(
            tag.clone(),
            Chunk {
                id: tag.clone(),
                index_id: String::new(),
                document_id: passage.document_id.clone(),
                revision: passage.revision,
                ordinal: i as i64,
                start: passage.start,
                end: passage.end,
                heading_path: Vec::new(),
                text: passage.text.clone(),
                tokens: 0,
            },
        );
        sources.push(Source {
            chunk_ids: vec![tag.clone()],
            tag,
            document_id: passage.document_id.clone(),
            revision: passage.revision,
            start: passage.start,
            end: passage.end,
            text: passage.text.clone(),
            tokens: 0,
            score: 1.0,
        });
    }
    (sources, chunks)
}

#[cfg(test)]
mod tests;
