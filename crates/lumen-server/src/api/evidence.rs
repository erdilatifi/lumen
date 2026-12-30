use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_core::events::AppEvent;
use lumen_core::remap::Follower;
use lumen_core::text::CharMap;
use lumen_core::{Error, Result};
use lumen_store::{
    EvidenceRole, LOCAL_WORKSPACE, LinkedDocument, Place, Store, Support, VerdictReason,
    VerdictState,
};
use serde::{Deserialize, Serialize};
use tokio::task::JoinHandle;
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult, Problem};
use crate::access::Caller;
use crate::engine::Engine;

const LOOK_EVERY: Duration = Duration::from_secs(1);
const ANSWERS_AT_ONCE: usize = 100;
const CHANGES_SHOWN: usize = 50;
const MOST_CHANGES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SentenceState {
    Live,
    Dirty,
    Withdrawn,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StateReason {
    Checked,
    DocumentChanged,
    PlaceChanged,
    PlaceVanished,
    DocumentRemoved,
    DocumentNotValid,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CurrentPlace {
    pub revision: u32,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LinkedPlace {
    pub document_id: String,
    pub uri: String,
    pub title: String,
    pub role: EvidenceRole,
    pub revision: u32,
    pub start: usize,
    pub end: usize,
    pub text: Option<String>,
    pub current: Option<CurrentPlace>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SentenceLineage {
    pub sentence_index: usize,
    pub sentence: String,
    pub state: SentenceState,
    pub reason: Option<StateReason>,
    pub since: Option<i64>,
    pub places: Vec<LinkedPlace>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AnswerLineage {
    pub answer_id: String,
    pub in_chat: bool,
    pub sentences: Vec<SentenceLineage>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AnswerChanges {
    pub answer_id: String,
    pub collection_id: Option<String>,
    pub question: String,
    pub answered_at: i64,
    pub changed_at: i64,
    pub sentences: Vec<SentenceState>,
}

#[derive(Deserialize)]
pub struct ChangesQuery {
    limit: Option<usize>,
}

#[utoipa::path(get, path = "/v1/answers/changed",
    params(("limit" = Option<usize>, Query, description = "at most 200; 50 without it")),
    responses((status = 200, description = "the answers with sentences whose state has changed since they were written, the newest change first, with the present state of each such sentence", body = Vec<AnswerChanges>)))]
pub async fn changed(
    State(engine): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
    Query(query): Query<ChangesQuery>,
) -> ApiResult<Json<Vec<AnswerChanges>>> {
    let limit = query.limit.unwrap_or(CHANGES_SHOWN).min(MOST_CHANGES);
    let read = tokio::task::spawn_blocking(move || read_changes(&engine, &caller, limit))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(read?))
}

fn read_changes(engine: &Engine, caller: &Caller, limit: usize) -> Result<Vec<AnswerChanges>> {
    let store = &engine.store;
    let readable = match caller.sees_everything() {
        true => None,
        false => Some(
            engine
                .readable_collections(caller)?
                .into_iter()
                .map(|c| c.id)
                .collect::<Vec<_>>(),
        ),
    };
    let changes = store.answer_changes(LOCAL_WORKSPACE, readable.as_deref(), limit)?;
    let claims: Vec<String> = changes.iter().flat_map(|c| c.claims.clone()).collect();
    let supports = store.supports(LOCAL_WORKSPACE, &claims)?;
    let state = |claim: &String| {
        supports
            .get(claim)
            .map_or(SentenceState::Unknown, |s| state_of(*s))
    };
    Ok(changes
        .into_iter()
        .map(|change| AnswerChanges {
            answer_id: change.answer_id,
            collection_id: change.collection_id,
            question: change.question,
            answered_at: change.answered_at,
            changed_at: change.changed_at,
            sentences: change.claims.iter().map(state).collect(),
        })
        .collect())
}

#[utoipa::path(get, path = "/v1/answers/{id}/lineage", params(("id" = String, Path)),
    responses((status = 200, description = "for each sentence of a stored answer whether its evidence still holds, why, and the text of its places then and now; only live means supported", body = AnswerLineage),
        (status = 404, description = "no such answer for this caller", body = Problem, content_type = "application/problem+json")))]
pub async fn lineage(
    State(engine): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
) -> ApiResult<Json<AnswerLineage>> {
    let read = tokio::task::spawn_blocking(move || read_lineage(&engine, &caller, &id))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(read?))
}

struct Standing {
    state: SentenceState,
    reason: StateReason,
    since: i64,
}

fn state_of(support: Support) -> SentenceState {
    match support {
        Support::Supported => SentenceState::Live,
        Support::NeedsCheck => SentenceState::Dirty,
        Support::Withdrawn => SentenceState::Withdrawn,
        Support::Unknown => SentenceState::Unknown,
    }
}

fn standing(store: &Store, claim: &str) -> Result<Option<Standing>> {
    let Some(verdict) = store.verdict(LOCAL_WORKSPACE, claim)? else {
        return Ok(None);
    };
    let support = store.support(LOCAL_WORKSPACE, claim)?;
    Ok(Some(Standing {
        state: state_of(support),
        reason: match verdict.reason {
            _ if verdict.state == VerdictState::Live && support == Support::NeedsCheck => {
                StateReason::DocumentNotValid
            }
            VerdictReason::Checked => StateReason::Checked,
            VerdictReason::DocumentChanged => StateReason::DocumentChanged,
            VerdictReason::PlaceChanged => StateReason::PlaceChanged,
            VerdictReason::PlaceVanished => StateReason::PlaceVanished,
            VerdictReason::DocumentRemoved => StateReason::DocumentRemoved,
        },
        since: verdict.decided_at,
    }))
}

pub(crate) fn sentence_state(store: &Store, claim: &str) -> Result<SentenceState> {
    Ok(state_of(store.support(LOCAL_WORKSPACE, claim)?))
}

pub(crate) fn read_lineage(engine: &Engine, caller: &Caller, id: &str) -> Result<AnswerLineage> {
    let store = &engine.store;
    let trace = engine.readable_trace(caller, id)?;
    if !store.answer_is_in(LOCAL_WORKSPACE, id)? {
        return Err(Error::NotFound("trace".into()));
    }
    let mut sentences: BTreeMap<usize, SentenceLineage> = trace
        .claims
        .into_iter()
        .map(|c| (c.sentence_index, unknown(c.sentence_index, c.sentence)))
        .collect();
    let mut documents = Documents {
        engine,
        caller,
        read: HashMap::new(),
    };
    for claim in store.claims_for_trace(id)? {
        let sentence = sentences
            .entry(claim.sentence_index)
            .or_insert_with(|| unknown(claim.sentence_index, claim.claim_text));
        let places = store.claim_places(LOCAL_WORKSPACE, &claim.id)?;
        sentence.places = documents.follow(&places)?;
        if let Some(standing) = standing(store, &claim.id)? {
            sentence.state = standing.state;
            sentence.reason = Some(standing.reason);
            sentence.since = Some(standing.since);
        }
    }
    Ok(AnswerLineage {
        in_chat: store.answer_is_in_chat(LOCAL_WORKSPACE, id)?,
        answer_id: trace.id,
        sentences: sentences.into_values().collect(),
    })
}

fn unknown(sentence_index: usize, sentence: String) -> SentenceLineage {
    SentenceLineage {
        sentence_index,
        sentence,
        state: SentenceState::Unknown,
        reason: None,
        since: None,
        places: Vec::new(),
    }
}

struct Documents<'a> {
    engine: &'a Engine,
    caller: &'a Caller,
    read: HashMap<(String, u32), Option<LinkedDocument>>,
}

impl Documents<'_> {
    fn follow(&mut self, places: &[Place]) -> Result<Vec<LinkedPlace>> {
        let mut out = Vec::new();
        for place in places {
            let key = (place.document_id.clone(), place.revision);
            if !self.read.contains_key(&key) {
                let found = self
                    .engine
                    .store
                    .linked_document(LOCAL_WORKSPACE, &key.0, key.1)?
                    .filter(|d| self.engine.sees(self.caller, Some(&d.collection_id)));
                self.read.insert(key.clone(), found);
            }
            if let Some(document) = self.read.get(&key).and_then(Option::as_ref) {
                out.push(then_and_now(place, document));
            }
        }
        Ok(out)
    }
}

fn then_and_now(place: &Place, document: &LinkedDocument) -> LinkedPlace {
    let slice = |text: &str, start: usize, end: usize| {
        let map = CharMap::new(text);
        let end = end.min(map.char_len());
        text[map.to_byte(start.min(end))..map.to_byte(end)].to_string()
    };
    let range = match &document.linked_text {
        _ if document.removed => None,
        _ if document.revision == place.revision => Some((place.start, place.end)),
        Some(then) => Follower::new(then, &document.text)
            .follow(place.start, place.end)
            .range(),
        None => None,
    };
    LinkedPlace {
        document_id: place.document_id.clone(),
        uri: document.uri.clone(),
        title: document.title.clone(),
        role: place.role,
        revision: place.revision,
        start: place.start,
        end: place.end,
        text: document
            .linked_text
            .as_deref()
            .map(|then| slice(then, place.start, place.end)),
        current: range.map(|(start, end)| CurrentPlace {
            revision: document.revision,
            start,
            end,
            text: slice(&document.text, start, end),
        }),
    }
}

pub fn watch(engine: Arc<Engine>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut seen = None;
        loop {
            let looking = engine.clone();
            let looked = tokio::task::spawn_blocking(move || tell_changes(&looking, seen)).await;
            match looked {
                Ok(Ok(last)) => seen = Some(last),
                Ok(Err(error)) => tracing::warn!(%error, "changed answers could not be read"),
                Err(_) => return,
            }
            tokio::time::sleep(LOOK_EVERY).await;
        }
    })
}

fn tell_changes(engine: &Engine, seen: Option<i64>) -> Result<i64> {
    let last = engine.store.last_verdict_event()?;
    let Some(seen) = seen.filter(|s| *s < last) else {
        return Ok(seen.unwrap_or(last));
    };
    if engine.events.listeners() == 0 {
        return Ok(last);
    }
    let answers = engine.store.changed_answers(seen, last)?;
    if answers.len() > ANSWERS_AT_ONCE {
        engine.events.publish(AppEvent::Resync);
        return Ok(last);
    }
    for answer in answers {
        engine.events.publish(AppEvent::Answer {
            answer_id: answer.answer_id,
            collection_id: answer.collection_id,
            sentences: answer.sentences,
        });
    }
    Ok(last)
}
