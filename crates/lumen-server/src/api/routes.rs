use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::Arc;

use crate::api::error::Problem;
use crate::feedback::{ClaimFeedbackBody, ClaimFeedbackReply, SourceSignalBody, SourceSignalReply};
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use futures::Stream;
use lumen_core::abstain::Calibration;
use lumen_core::events::{AnswerStatus, QueryEvent, RepairOutcome};
use lumen_core::remap::{DiffMap, Remap, by_anchor, remap};
use lumen_core::span::{Anchor, Span};
use lumen_core::types::{
    Chunk, Collection, Document, DocumentRevision, IndexInfo, LlmPolicy, SourceDoc,
};
use lumen_core::{Error, now_ms};
use lumen_ingest::IngestSource;
use lumen_store::{
    ApiKey, ClaimRecord, Displayed, EvalCase, EvalSet, Experiment, Feedback, Job, Role, RunResult,
    TraceRecord, TraceSummary, displayed, new_id,
};
use serde::{Deserialize, Serialize};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::ReceiverStream;
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult};
use super::evidence::{SentenceState, sentence_state};
use super::guard::{admit, generate_key, hash_key};
use crate::access::{Caller, Proof};
use crate::answer::AnswerRequest;
use crate::discover::{KNOWN, LocalServer, discover};
use crate::engine::{Engine, valid_collection_name};
use crate::gaps::GapReport;
use crate::organise::Order;
use crate::retrieve::{Retrieval, RetrieveRequest};
use lumen_verify::claims::verified_text;

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Deserialize, ToSchema)]
pub struct CreateCollection {
    pub name: String,
    #[serde(default)]
    pub llm_policy: LlmPolicy,
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateCollection {
    pub llm_policy: Option<LlmPolicy>,
    pub default_index_id: Option<String>,
}

#[utoipa::path(get, path = "/v1/collections", responses((status = 200, body = Vec<Collection>)))]
pub async fn list_collections(
    State(e): S,
    Extension(caller): C,
) -> ApiResult<Json<Vec<Collection>>> {
    Ok(Json(e.readable_collections(&caller)?))
}

#[utoipa::path(post, path = "/v1/collections", request_body = CreateCollection, responses((status = 201, body = Collection)))]
pub async fn create_collection(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<CreateCollection>,
) -> ApiResult<(StatusCode, Json<Collection>)> {
    let name = body.name.trim();
    if !valid_collection_name(name) {
        return Err(ApiError::bad_request(
            "name must be 1-64 characters of letters, digits, '-' or '_'",
        ));
    }
    Ok((
        StatusCode::CREATED,
        Json(e.create_owned(&caller, name, body.llm_policy)?),
    ))
}

#[utoipa::path(get, path = "/v1/collections/{id}", params(("id" = String, Path)), responses((status = 200, body = Collection)))]
pub async fn get_collection(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Collection>> {
    Ok(Json(e.readable(&caller, &id)?))
}

pub async fn update_collection(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(body): Json<UpdateCollection>,
) -> ApiResult<Json<Collection>> {
    let c = e.administrable(&caller, &id)?;
    if let Some(p) = body.llm_policy {
        e.store.set_policy(&c.id, p)?;
    }
    if let Some(index) = body.default_index_id {
        let info = e
            .store
            .index(&index)?
            .ok_or_else(|| ApiError::not_found("index"))?;
        if info.collection_id != c.id {
            return Err(ApiError::bad_request("index belongs to another collection"));
        }
        e.store.set_default_index(&c.id, &index)?;
    }
    Ok(Json(e.collection(&c.id)?))
}

#[utoipa::path(delete, path = "/v1/collections/{id}", params(("id" = String, Path)),
    responses((status = 204, description = "the collection is gone with its copies of files and its search indexes; the original files stay where they are"),
        (status = 403, body = super::error::Problem), (status = 404, body = super::error::Problem),
        (status = 409, description = "its files are being read, or more than one project uses it", body = super::error::Problem)))]
pub async fn delete_collection(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let c = e.administrable(&caller, &id)?;
    tokio::spawn(async move { e.delete_collection(&c.id).await })
        .await
        .map_err(|_| Error::Storage("the collection could not be removed".into()))??;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/v1/collections/{id}/organise", params(("id" = String, Path)),
    responses((status = 200, description = "suggestions only; no file is moved or changed", body = Order),
        (status = 404, description = "no collection this caller may read, or organising is switched off", body = Problem)))]
pub async fn organise(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Order>> {
    let collection = e.readable(&caller, &id)?;
    Ok(Json(e.organise(&collection).await?))
}

#[utoipa::path(get, path = "/v1/collections/{id}/indexes", params(("id" = String, Path)), responses((status = 200, body = Vec<IndexInfo>)))]
pub async fn list_indexes(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<IndexInfo>>> {
    let c = e.readable(&caller, &id)?;
    Ok(Json(e.store.indexes(&c.id)?))
}

#[utoipa::path(get, path = "/v1/collections/{id}/documents", params(("id" = String, Path)), responses((status = 200, body = Vec<Document>)))]
pub async fn list_documents(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<Document>>> {
    let c = e.readable(&caller, &id)?;
    Ok(Json(e.store.documents(&c.id)?))
}

#[derive(Deserialize)]
pub struct DocumentQuery {
    index_id: Option<String>,
    revision: Option<u32>,
}

#[derive(Serialize, ToSchema)]
pub struct DocumentDetail {
    pub document: Document,
    pub text: String,
    pub chunks: Vec<Chunk>,
}

#[utoipa::path(get, path = "/v1/documents/{id}", params(("id" = String, Path)), responses((status = 200, body = DocumentDetail)))]
pub async fn get_document(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Query(q): Query<DocumentQuery>,
) -> ApiResult<Json<DocumentDetail>> {
    let document = e.readable_document(&caller, &id)?;
    let (revision, text) = revision_text(&e, &document, q.revision)?;
    let index_id = match q.index_id {
        Some(i) => Some(i),
        None => e.collection(&document.collection_id)?.default_index_id,
    };
    let chunks = match index_id {
        Some(i) => e
            .store
            .chunks_for_document(&i, &id)?
            .into_iter()
            .filter(|c| c.revision == revision)
            .collect(),
        None => vec![],
    };
    Ok(Json(DocumentDetail {
        document,
        text,
        chunks,
    }))
}

#[utoipa::path(get, path = "/v1/documents/{id}/revisions", params(("id" = String, Path)), responses((status = 200, body = Vec<DocumentRevision>)))]
pub async fn list_revisions(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<DocumentRevision>>> {
    e.readable_document(&caller, &id)?;
    Ok(Json(e.store.document_revisions(&id)?))
}

pub fn revision_text(
    e: &Engine,
    document: &Document,
    revision: Option<u32>,
) -> lumen_core::Result<(u32, String)> {
    let revision = revision.unwrap_or(document.revision);
    let text = match revision == document.revision {
        true => e.store.document_text(&document.id)?,
        false => e.store.document_text_at(&document.id, revision)?,
    };
    text.map(|t| (revision, t))
        .ok_or_else(|| Error::NotFound(format!("document {} revision {revision}", document.id)))
}

#[derive(Deserialize)]
pub struct SourceQuery {
    start: usize,
    end: usize,
    revision: Option<u32>,
    #[serde(default = "default_context")]
    context: usize,
}

fn default_context() -> usize {
    400
}

#[derive(Serialize, ToSchema)]
pub struct Passage {
    pub document_id: String,
    pub revision: u32,
    pub current_revision: u32,
    pub uri: String,
    pub start: usize,
    pub end: usize,
    pub before: String,
    pub text: String,
    pub after: String,
}

pub fn passage(
    e: &Engine,
    caller: &Caller,
    document_id: &str,
    revision: Option<u32>,
    start: usize,
    end: usize,
    context: usize,
) -> lumen_core::Result<Passage> {
    let document = e.readable_document(caller, document_id)?;
    let (revision, text) = revision_text(e, &document, revision)?;
    let chars: Vec<char> = text.chars().collect();
    let end = end.min(chars.len());
    let start = start.min(end);
    let from = start.saturating_sub(context);
    let to = end.saturating_add(context).min(chars.len());
    Ok(Passage {
        document_id: document.id,
        revision,
        current_revision: document.revision,
        uri: document.uri,
        start,
        end,
        before: chars[from..start].iter().collect(),
        text: chars[start..end].iter().collect(),
        after: chars[end..to].iter().collect(),
    })
}

pub async fn get_source(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Query(q): Query<SourceQuery>,
) -> ApiResult<Json<Passage>> {
    Ok(Json(passage(
        &e,
        &caller,
        &id,
        q.revision,
        q.start,
        q.end,
        q.context.min(4000),
    )?))
}

#[derive(Deserialize, ToSchema)]
pub struct IngestBody {
    pub source: Option<String>,
    #[serde(default)]
    pub urls: Vec<String>,
    pub pipeline: Option<String>,
}

#[utoipa::path(post, path = "/v1/collections/{id}/ingest", params(("id" = String, Path)), request_body = IngestBody, responses((status = 202, body = Job)))]
pub async fn ingest(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<IngestBody>,
) -> ApiResult<(StatusCode, Json<Job>)> {
    let source = match (&body.source, body.urls.is_empty()) {
        (Some(_), false) => {
            return Err(ApiError::bad_request(
                "provide `source` or `urls`, not both",
            ));
        }
        (Some(s), true) => IngestSource::parse(s),
        (None, false) => IngestSource::Urls(body.urls.clone()),
        (None, true) => return Err(ApiError::bad_request("provide `source` or `urls`")),
    };
    if !matches!(source, IngestSource::Urls(_)) {
        caller.require(Role::Admin)?;
    }
    let scratch = e.config.data_dir.join("scratch");
    start_ingest(
        &e,
        &caller,
        &id,
        body.pipeline.as_deref(),
        &headers,
        |fetched| async move { lumen_ingest::load(&source, &scratch, &*fetched).await },
    )
}

#[derive(Deserialize, ToSchema)]
pub struct UploadedFile {
    pub name: String,
    pub text: Option<String>,
    pub base64: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct UploadBody {
    pub files: Vec<UploadedFile>,
    pub pipeline: Option<String>,
}

#[utoipa::path(post, path = "/v1/collections/{id}/upload", params(("id" = String, Path)), request_body = UploadBody, responses((status = 202, body = Job)))]
pub async fn upload(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<UploadBody>,
) -> ApiResult<(StatusCode, Json<Job>)> {
    let mut files = Vec::new();
    for f in body.files {
        if !lumen_ingest::supported(&f.name) {
            continue;
        }
        let bytes = match (f.text, f.base64) {
            (Some(text), _) => text.into_bytes(),
            (None, Some(data)) => BASE64
                .decode(data)
                .map_err(|_| ApiError::bad_request(format!("`{}` is not valid base64", f.name)))?,
            (None, None) => {
                return Err(ApiError::bad_request(format!(
                    "`{}` needs `text` or `base64`",
                    f.name
                )));
            }
        };
        files.push((f.name, bytes));
    }
    if files.is_empty() {
        return Err(ApiError::bad_request(
            "no supported files: upload PDF, Word (.docx), Markdown, HTML, plain text or source code",
        ));
    }
    start_ingest(
        &e,
        &caller,
        &id,
        body.pipeline.as_deref(),
        &headers,
        |_| async move {
            tokio::task::spawn_blocking(move || read_uploads(files))
                .await
                .map_err(|e| Error::Io(std::io::Error::other(e)))?
                .map(lumen_ingest::Loaded::from)
        },
    )
}

fn read_uploads(files: Vec<(String, Vec<u8>)>) -> lumen_core::Result<Vec<SourceDoc>> {
    let mut docs = Vec::new();
    let mut failure = None;
    for (name, bytes) in files {
        match lumen_ingest::uploaded(&name, &bytes) {
            Ok(Some(doc)) => docs.push(doc),
            Ok(None) => {}
            Err(err) => failure = Some(format!("{name}: {err}")),
        }
    }
    match (docs.is_empty(), failure) {
        (true, Some(reason)) => Err(Error::Invalid(reason)),
        _ => Ok(docs),
    }
}

fn start_ingest<F>(
    e: &Arc<Engine>,
    caller: &Caller,
    id: &str,
    pipeline: Option<&str>,
    headers: &HeaderMap,
    sources: impl FnOnce(crate::ingest::Fetched) -> F,
) -> ApiResult<(StatusCode, Json<Job>)>
where
    F: Future<Output = lumen_core::Result<lumen_ingest::Loaded>> + Send + 'static,
{
    let c = e.writable(caller, id)?;
    let pipeline = e.pipeline(pipeline)?;
    let key = headers.get("idempotency-key").and_then(|v| v.to_str().ok());
    let (job, created) = e.start_ingest(c, pipeline, key, sources)?;
    Ok((
        if created {
            StatusCode::ACCEPTED
        } else {
            StatusCode::OK
        },
        Json(job),
    ))
}

#[utoipa::path(get, path = "/v1/jobs/{id}", params(("id" = String, Path)), responses((status = 200, body = Job)))]
pub async fn get_job(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Job>> {
    Ok(Json(e.readable_job(&caller, &id)?))
}

pub async fn list_jobs(State(e): S, Extension(caller): C) -> ApiResult<Json<Vec<Job>>> {
    Ok(Json(
        e.store
            .jobs(50)?
            .into_iter()
            .filter(|j| e.sees(&caller, j.collection_id.as_deref()))
            .collect(),
    ))
}

#[derive(Serialize, ToSchema)]
pub struct RetrieveResponse {
    pub trace_id: String,
    #[serde(flatten)]
    pub retrieval: Retrieval,
}

#[utoipa::path(post, path = "/v1/retrieve", request_body = RetrieveRequest, responses((status = 200, body = RetrieveResponse)))]
pub async fn retrieve(
    State(e): S,
    Extension(caller): C,
    Json(req): Json<RetrieveRequest>,
) -> ApiResult<Json<RetrieveResponse>> {
    e.readable(&caller, &req.collection)?;
    let retrieval = e.retrieve(&req).await?;
    let trace_id = e.record_retrieval(&retrieval, "api");
    Ok(Json(RetrieveResponse {
        trace_id,
        retrieval,
    }))
}

fn sse(
    rx: tokio::sync::mpsc::Receiver<QueryEvent>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = ReceiverStream::new(rx).map(|event| {
        Ok(Event::default()
            .event(event.name())
            .data(serde_json::to_string(&event).unwrap_or_default()))
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[utoipa::path(post, path = "/v1/query", request_body = AnswerRequest,
    responses((status = 200, description = "text/event-stream of QueryEvent, or a JSON array of QueryEvent when stream is false", body = Vec<QueryEvent>),
        (status = 403, description = "the request names an LLM provider, but the collection is no_llm or LUMEN_NO_LLM is set", body = super::error::Problem),
        (status = 503, description = "/problems/no-model-connected: no provider has a key or a reachable server; or the predicted latency exceeds LUMEN_LATENCY_BUDGET_MS and Retry-After gives seconds", body = super::error::Problem)))]
pub async fn query(
    State(e): S,
    Extension(caller): C,
    Json(req): Json<AnswerRequest>,
) -> ApiResult<Response> {
    if req.retrieve.query.trim().is_empty() {
        return Err(ApiError::bad_request("query is empty"));
    }
    let stream = req.stream.unwrap_or(true);
    let mut rx = if req.is_scoped() {
        let scope = e.answer_scope(&caller, &req).await?;
        admit(&e)?;
        e.answer_in(scope, req, "api")?
    } else {
        let collection = e.readable(&caller, &req.retrieve.collection)?;
        e.admit_provider(&collection, req.provider.as_deref())?;
        e.require_model(&collection, &req).await?;
        admit(&e)?;
        e.answer_as(req, "api", Some(caller.principal()))
    };
    if stream {
        return Ok(sse(rx).into_response());
    }
    let mut events = Vec::new();
    while let Some(ev) = rx.recv().await {
        events.push(ev);
    }
    Ok(Json(events).into_response())
}

#[derive(Deserialize)]
pub struct TraceQuery {
    collection: Option<String>,
    limit: Option<usize>,
}

#[utoipa::path(get, path = "/v1/traces", responses((status = 200, body = Vec<TraceSummary>)))]
pub async fn list_traces(
    State(e): S,
    Extension(caller): C,
    Query(q): Query<TraceQuery>,
) -> ApiResult<Json<Vec<TraceSummary>>> {
    let collection = match q.collection {
        Some(c) => Some(e.readable(&caller, &c)?.id),
        None => None,
    };
    let traces = e
        .store
        .traces(collection.as_deref(), q.limit.unwrap_or(50).min(500))?;
    Ok(Json(
        traces
            .into_iter()
            .filter(|t| e.sees(&caller, t.collection_id.as_deref()))
            .collect(),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CalibratedState {
    Shown,
    NotEnoughLabels,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct Calibrated {
    pub state: CalibratedState,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(minimum = 1, maximum = 99)]
    pub percent: Option<u8>,
}

impl From<Displayed> for Calibrated {
    fn from(displayed: Displayed) -> Self {
        Self {
            state: match displayed {
                Displayed::Probability(_) => CalibratedState::Shown,
                Displayed::NotEnoughLabels => CalibratedState::NotEnoughLabels,
                Displayed::Hidden => CalibratedState::Hidden,
            },
            percent: displayed.percent(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ClaimRow {
    #[serde(flatten)]
    pub claim: ClaimRecord,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calibrated: Option<Calibrated>,
    pub state: SentenceState,
}

fn claim_rows(e: &Engine, trace: &TraceRecord) -> ApiResult<Vec<ClaimRow>> {
    let on = e.config.consolidation.display_probability;
    let (fit, newest) = match trace.collection_id.as_deref().filter(|_| on) {
        Some(collection) => (
            e.store.display_fit(collection)?,
            e.store.newest_checker(collection)?,
        ),
        None => (None, None),
    };
    e.store
        .claims_for_trace(&trace.id)?
        .into_iter()
        .map(|claim| {
            Ok(ClaimRow {
                calibrated: on.then(|| match trace.collection_id {
                    Some(_) => displayed(fit.as_ref(), newest.as_ref(), &claim).into(),
                    None => Displayed::Hidden.into(),
                }),
                state: sentence_state(&e.store, &claim.id)?,
                claim,
            })
        })
        .collect()
}

#[derive(Serialize, ToSchema)]
pub struct TraceDetail {
    #[serde(flatten)]
    pub trace: TraceRecord,
    pub feedback: Vec<Feedback>,
    pub claim_rows: Vec<ClaimRow>,
}

#[utoipa::path(get, path = "/v1/traces/{id}", params(("id" = String, Path)), responses((status = 200, body = TraceDetail)))]
pub async fn get_trace(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<TraceDetail>> {
    let trace = e.readable_trace(&caller, &id)?;
    Ok(Json(TraceDetail {
        feedback: e.store.feedback(&id)?,
        claim_rows: claim_rows(&e, &trace)?,
        trace,
    }))
}

#[utoipa::path(get, path = "/v1/traces/{id}/provenance", params(("id" = String, Path)), responses((status = 200, description = "W3C PROV-O record of the answer as JSON-LD", body = Object)))]
pub async fn trace_provenance(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let trace = e.readable_trace(&caller, &id)?;
    let ids: std::collections::BTreeSet<&str> = trace
        .sources
        .iter()
        .map(|s| s.document_id.as_str())
        .chain(
            trace
                .claims
                .iter()
                .flat_map(|c| &c.evidence)
                .map(|s| s.document_id.as_str()),
        )
        .collect();
    let mut documents = Vec::new();
    let mut revisions = Vec::new();
    for id in ids {
        documents.extend(e.store.document(id)?);
        revisions.extend(e.store.document_revisions(id)?);
    }
    let index = match &trace.index_id {
        Some(id) => e.store.index(id)?,
        None => None,
    };
    let mut states = std::collections::BTreeMap::new();
    for claim in e.store.claims_for_trace(&trace.id)? {
        states.insert(claim.sentence_index, sentence_state(&e.store, &claim.id)?);
    }
    let body = crate::provenance::record(&trace, &documents, &revisions, index.as_ref(), &states);
    Ok(([(header::CONTENT_TYPE, "application/ld+json")], Json(body)).into_response())
}

#[derive(Deserialize, ToSchema)]
pub struct FeedbackBody {
    pub trace_id: String,
    pub verdict: String,
    pub note: Option<String>,
}

#[utoipa::path(post, path = "/v1/feedback", request_body = FeedbackBody, responses((status = 201, body = Feedback)))]
pub async fn feedback(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<FeedbackBody>,
) -> ApiResult<(StatusCode, Json<Feedback>)> {
    if !["helpful", "wrong", "wrong_source"].contains(&body.verdict.as_str()) {
        return Err(ApiError::bad_request(
            "verdict must be helpful, wrong or wrong_source",
        ));
    }
    e.readable_trace(&caller, &body.trace_id)?;
    let note = body
        .note
        .as_deref()
        .map(|n| n.chars().take(2000).collect::<String>());
    let stored = e
        .store
        .insert_feedback(&body.trace_id, &body.verdict, note.as_deref())?;
    if body.verdict != "helpful" {
        e.store
            .reprioritise_after_feedback(&body.trace_id, &e.config.sampling)?;
    }
    Ok((StatusCode::CREATED, Json(stored)))
}

#[utoipa::path(post, path = "/v1/feedback/claims", request_body = ClaimFeedbackBody, responses((status = 201, body = ClaimFeedbackReply)))]
pub async fn claim_feedback(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<ClaimFeedbackBody>,
) -> ApiResult<(StatusCode, Json<ClaimFeedbackReply>)> {
    e.readable_trace(&caller, &body.trace_id)?;
    let by_viewer = caller.require(Role::Editor).is_err();
    let reply = crate::feedback::record_claims(&e.store, &e.config.sampling, &body, by_viewer)?;
    Ok((StatusCode::CREATED, Json(reply)))
}

#[utoipa::path(post, path = "/v1/feedback/signals", request_body = SourceSignalBody, responses((status = 201, body = SourceSignalReply)))]
pub async fn source_signal(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<SourceSignalBody>,
) -> ApiResult<(StatusCode, Json<SourceSignalReply>)> {
    e.readable_trace(&caller, &body.trace_id)?;
    let by_viewer = caller.require(Role::Editor).is_err();
    let reply = crate::feedback::record_signal(&e.store, &body, by_viewer)?;
    Ok((StatusCode::CREATED, Json(reply)))
}

#[utoipa::path(get, path = "/v1/collections/{id}/gaps", params(("id" = String, Path)), responses((status = 200, body = GapReport)))]
pub async fn gaps(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<GapReport>> {
    let c = e.readable(&caller, &id)?;
    Ok(Json(e.gaps(&c.id).await?))
}

#[derive(Deserialize)]
pub struct ProjectionQuery {
    method: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ProjectionMeta {
    pub index_id: String,
    pub method: String,
    pub methods: Vec<String>,
    pub count: usize,
    pub bounds: [f32; 6],
    pub clusters: Vec<lumen_store::Cluster>,
    pub documents: Vec<ProjectionDocument>,
    pub format: String,
}

#[derive(Serialize, ToSchema)]
pub struct ProjectionDocument {
    pub id: String,
    pub uri: String,
    pub title: String,
}

async fn load_projection(
    e: &Arc<Engine>,
    caller: &Caller,
    index_id: &str,
    method: Option<&str>,
) -> ApiResult<(lumen_store::Projection, Vec<Document>, Vec<PointRef>)> {
    let info = e.readable_index(caller, index_id)?;
    let p = e.projection(index_id, method).await?;
    let sampled = e.store.chunk_spans(&p.chunk_pks)?;
    let referenced: std::collections::HashSet<&str> =
        sampled.values().map(|(doc, _, _)| doc.as_str()).collect();
    let docs: Vec<Document> = e
        .store
        .documents(&info.collection_id)?
        .into_iter()
        .filter(|d| referenced.contains(d.id.as_str()))
        .collect();
    let position: std::collections::HashMap<&str, u16> = docs
        .iter()
        .enumerate()
        .map(|(i, d)| (d.id.as_str(), i as u16))
        .collect();
    let chunks: std::collections::HashMap<u64, PointRef> = sampled
        .iter()
        .map(|(pk, (doc, start, end))| {
            let document = position.get(doc.as_str()).copied().unwrap_or(u16::MAX);
            (
                *pk,
                PointRef {
                    document,
                    start: *start as u32,
                    end: *end as u32,
                },
            )
        })
        .collect();
    let refs = p
        .chunk_pks
        .iter()
        .map(|pk| chunks.get(pk).copied().unwrap_or(PointRef::MISSING))
        .collect();
    Ok((p, docs, refs))
}

#[derive(Clone, Copy)]
struct PointRef {
    document: u16,
    start: u32,
    end: u32,
}

impl PointRef {
    const MISSING: Self = Self {
        document: u16::MAX,
        start: 0,
        end: 0,
    };
}

pub const PROJECTION_FORMAT: &str = "LMN2";

#[utoipa::path(get, path = "/v1/indexes/{id}/projection", params(("id" = String, Path)),
    responses((status = 200, description = "LMN2 buffer, little endian: magic, u32 count, u32 chunk pk[n], u16 xyz[3n] quantised within meta bounds, u16 document[n], u16 cluster[n], u32 start[n], u32 end[n] (code points)", content_type = "application/octet-stream")))]
pub async fn projection(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Query(q): Query<ProjectionQuery>,
) -> ApiResult<Response> {
    let (p, _, refs) = load_projection(&e, &caller, &id, q.method.as_deref()).await?;
    let n = p.chunk_pks.len();
    let mut buf = Vec::with_capacity(8 + n * 22);
    buf.extend(PROJECTION_FORMAT.as_bytes());
    buf.extend((n as u32).to_le_bytes());
    p.chunk_pks
        .iter()
        .for_each(|pk| buf.extend((*pk as u32).to_le_bytes()));
    p.positions.iter().for_each(|v| buf.extend(v.to_le_bytes()));
    refs.iter()
        .for_each(|r| buf.extend(r.document.to_le_bytes()));
    p.assignment
        .iter()
        .for_each(|v| buf.extend(v.to_le_bytes()));
    refs.iter().for_each(|r| buf.extend(r.start.to_le_bytes()));
    refs.iter().for_each(|r| buf.extend(r.end.to_le_bytes()));
    Ok((
        [(header::CONTENT_TYPE, "application/octet-stream")],
        Bytes::from(buf),
    )
        .into_response())
}

#[utoipa::path(get, path = "/v1/indexes/{id}/projection/meta", params(("id" = String, Path)), responses((status = 200, body = ProjectionMeta)))]
pub async fn projection_meta(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Query(q): Query<ProjectionQuery>,
) -> ApiResult<Json<ProjectionMeta>> {
    let (p, docs, _) = load_projection(&e, &caller, &id, q.method.as_deref()).await?;
    let mut methods = e.store.projection_methods(&id)?;
    if !methods.contains(&p.method) {
        methods.push(p.method.clone());
    }
    Ok(Json(ProjectionMeta {
        index_id: id,
        count: p.chunk_pks.len(),
        method: p.method,
        methods,
        bounds: p.bounds,
        clusters: p.clusters,
        documents: docs
            .into_iter()
            .map(|d| ProjectionDocument {
                id: d.id,
                uri: d.uri,
                title: d.title,
            })
            .collect(),
        format: PROJECTION_FORMAT.into(),
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct ProjectionUpload {
    pub method: String,
    pub chunk_pks: Vec<u64>,
    pub positions: Vec<[f32; 3]>,
    pub assignment: Vec<u16>,
    pub clusters: Vec<lumen_store::Cluster>,
}

pub async fn put_projection(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(body): Json<ProjectionUpload>,
) -> ApiResult<StatusCode> {
    e.readable_index(&caller, &id)?;
    caller.require(Role::Editor)?;
    let n = body.chunk_pks.len();
    if body.positions.len() != n
        || body.assignment.len() != n
        || body.method.is_empty()
        || body.method == "pca"
    {
        return Err(ApiError::bad_request(
            "chunk_pks, positions and assignment must have equal length; method must not be 'pca'",
        ));
    }
    let points = body
        .chunk_pks
        .into_iter()
        .zip(body.positions)
        .zip(body.assignment)
        .map(|((pk, p), c)| (pk, p, c))
        .collect();
    e.store.put_projection(&crate::projection::quantize(
        &id,
        &body.method,
        points,
        body.clusters,
    ))?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Page {
    after: Option<u64>,
    limit: Option<usize>,
}

#[derive(Serialize, ToSchema)]
pub struct ChunkPage {
    pub items: Vec<Chunk>,
    pub next: Option<String>,
}

#[utoipa::path(get, path = "/v1/indexes/{id}/chunks", params(("id" = String, Path)), responses((status = 200, body = ChunkPage)))]
pub async fn list_chunks(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Query(page): Query<Page>,
) -> ApiResult<Json<ChunkPage>> {
    e.readable_index(&caller, &id)?;
    let limit = page.limit.unwrap_or(500).clamp(1, 2000);
    let after = page.after.unwrap_or(0);
    let items = e.store.chunks_after(&id, after, limit + 1)?;
    let next = (items.len() > limit).then(|| items[limit - 1].0.to_string());
    Ok(Json(ChunkPage {
        items: items.into_iter().take(limit).map(|(_, c)| c).collect(),
        next,
    }))
}

pub async fn export_vectors(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    e.readable_index(&caller, &id)?;
    let index = e.index(&id).await?;
    let vectors = index.vector.vectors(usize::MAX).await?;
    let dim = index.info.dim;
    let mut buf = Vec::with_capacity(8 + vectors.len() * (8 + dim * 4));
    buf.extend((vectors.len() as u32).to_le_bytes());
    buf.extend((dim as u32).to_le_bytes());
    vectors
        .iter()
        .for_each(|(pk, _)| buf.extend(pk.to_le_bytes()));
    vectors
        .iter()
        .for_each(|(_, v)| v.iter().for_each(|x| buf.extend(x.to_le_bytes())));
    Ok((
        [(header::CONTENT_TYPE, "application/octet-stream")],
        Bytes::from(buf),
    )
        .into_response())
}

#[derive(Deserialize, ToSchema)]
pub struct EmbedBody {
    pub texts: Vec<String>,
    #[serde(default)]
    pub query: bool,
}

pub async fn embed(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(body): Json<EmbedBody>,
) -> ApiResult<Json<Vec<Vec<f32>>>> {
    if body.texts.len() > 256 {
        return Err(ApiError::bad_request("at most 256 texts per call"));
    }
    let info = e.readable_index(&caller, &id)?;
    caller.require(Role::Editor)?;
    let embedder = e.embedder(&info.embedder).await?;
    let kind = if body.query {
        lumen_core::traits::EmbedKind::Query
    } else {
        lumen_core::traits::EmbedKind::Passage
    };
    let model = embedder.model.clone();
    let vectors = tokio::task::spawn_blocking(move || model.embed(&body.texts, kind))
        .await
        .map_err(|e| ApiError::from(Error::Model(e.to_string())))??;
    Ok(Json(vectors))
}

#[derive(Deserialize)]
pub struct EvalSetQuery {
    collection: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateEvalSet {
    pub collection: String,
    pub name: String,
    pub description: Option<String>,
}

pub async fn list_eval_sets(
    State(e): S,
    Extension(caller): C,
    Query(q): Query<EvalSetQuery>,
) -> ApiResult<Json<Vec<EvalSet>>> {
    let collection = match q.collection {
        Some(c) => Some(e.readable(&caller, &c)?.id),
        None => None,
    };
    Ok(Json(
        e.store
            .eval_sets(collection.as_deref())?
            .into_iter()
            .filter(|s| e.sees(&caller, Some(&s.collection_id)))
            .collect(),
    ))
}

pub async fn create_eval_set(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<CreateEvalSet>,
) -> ApiResult<(StatusCode, Json<EvalSet>)> {
    let c = e.writable(&caller, &body.collection)?;
    Ok((
        StatusCode::CREATED,
        Json(
            e.store
                .eval_set(&c.id, &body.name, body.description.as_deref())?,
        ),
    ))
}

pub async fn list_eval_cases(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<EvalCase>>> {
    e.readable_eval_set(&caller, &id)?;
    Ok(Json(e.store.eval_cases(&id)?))
}

#[derive(Deserialize, ToSchema)]
pub struct CaseInput {
    pub id: Option<String>,
    pub question: String,
    pub answer: Option<String>,
    pub gold_spans: Vec<Span>,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default = "default_split")]
    pub split: String,
    #[serde(default = "default_review")]
    pub review: String,
}

fn default_kind() -> String {
    "factual".into()
}
fn default_source() -> String {
    "synthetic".into()
}
fn default_split() -> String {
    "test".into()
}
fn default_review() -> String {
    "pending".into()
}

fn pin(
    e: &Engine,
    caller: &Caller,
    spans: Vec<Span>,
) -> lumen_core::Result<(Vec<Span>, Vec<Anchor>)> {
    let mut anchors = Vec::with_capacity(spans.len());
    let mut pinned = Vec::with_capacity(spans.len());
    for mut span in spans {
        let document = e.readable_document(caller, &span.document_id)?;
        let (revision, text) = revision_text(e, &document, span.revision)?;
        let chars = text.chars().count();
        if span.start > span.end || span.end > chars {
            return Err(Error::Invalid(format!(
                "gold span {}..{} is outside {} ({chars} characters)",
                span.start, span.end, span.document_id
            )));
        }
        anchors.push(Anchor::capture(&text, span.start, span.end));
        span.revision = Some(revision);
        pinned.push(span);
    }
    Ok((pinned, anchors))
}

pub async fn put_eval_cases(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(cases): Json<Vec<CaseInput>>,
) -> ApiResult<Json<Vec<EvalCase>>> {
    e.readable_eval_set(&caller, &id)?;
    caller.require(Role::Editor)?;
    let mut out = Vec::with_capacity(cases.len());
    for c in cases {
        let (gold_spans, anchors) = pin(&e, &caller, c.gold_spans)?;
        out.push(EvalCase {
            id: c.id.unwrap_or_else(new_id),
            eval_set_id: id.clone(),
            anchors,
            question: c.question,
            answer: c.answer,
            gold_spans,
            kind: c.kind,
            source: c.source,
            split: c.split,
            stale: false,
            review: c.review,
            trace_id: None,
            created_at: now_ms(),
        });
    }
    e.store.put_eval_cases(&out)?;
    Ok(Json(out))
}

#[derive(Deserialize, ToSchema)]
pub struct CasePatch {
    pub question: Option<String>,
    pub gold_spans: Option<Vec<Span>>,
    pub review: Option<String>,
    pub split: Option<String>,
}

pub async fn patch_eval_case(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(p): Json<CasePatch>,
) -> ApiResult<Json<EvalCase>> {
    let mut case = e
        .store
        .eval_case(&id)?
        .filter(|c| e.readable_eval_set(&caller, &c.eval_set_id).is_ok())
        .ok_or_else(|| ApiError::not_found("eval case"))?;
    caller.require(Role::Editor)?;
    if let Some(q) = p.question {
        case.question = q;
    }
    if let Some(spans) = p.gold_spans {
        (case.gold_spans, case.anchors) = pin(&e, &caller, spans)?;
        case.stale = false;
    }
    if let Some(r) = p.review {
        case.review = r;
    }
    if let Some(s) = p.split {
        case.split = s;
    }
    e.store.put_eval_cases(std::slice::from_ref(&case))?;
    Ok(Json(case))
}

#[derive(Serialize, ToSchema, Default)]
pub struct ReanchorReport {
    pub current: usize,
    pub exact: usize,
    pub moved: usize,
    pub changed: usize,
    pub stale: usize,
    pub survival: Option<f64>,
}

impl ReanchorReport {
    fn count(&mut self, remap: Remap) {
        match remap {
            Remap::Exact { .. } => self.exact += 1,
            Remap::Moved { .. } => self.moved += 1,
            Remap::Changed { .. } => self.changed += 1,
            Remap::Stale => self.stale += 1,
        }
    }

    fn finish(mut self) -> Self {
        let total = self.current + self.exact + self.moved + self.changed + self.stale;
        self.survival = (total > 0).then(|| (total - self.stale) as f64 / total as f64);
        self
    }
}

type Current = Option<(u32, String)>;

pub async fn reanchor_set(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<ReanchorReport>> {
    e.readable_eval_set(&caller, &id)?;
    caller.require(Role::Editor)?;
    let mut report = ReanchorReport::default();
    let mut documents: HashMap<String, Current> = HashMap::new();
    let mut diffs: HashMap<(String, u32), Option<DiffMap>> = HashMap::new();
    let mut cases = e.store.eval_cases(&id)?;
    for case in cases.iter_mut() {
        let mut stale = false;
        for (span, anchor) in case.gold_spans.iter_mut().zip(&case.anchors) {
            if !documents.contains_key(&span.document_id) {
                let latest = match e.store.document(&span.document_id)? {
                    Some(d) => Some((d.revision, revision_text(&e, &d, None)?.1)),
                    None => None,
                };
                documents.insert(span.document_id.clone(), latest);
            }
            let Some((revision, text)) = &documents[&span.document_id] else {
                report.stale += 1;
                stale = true;
                continue;
            };
            if span.revision == Some(*revision) {
                report.current += 1;
                continue;
            }
            let diff = match span.revision {
                Some(old) => {
                    let key = (span.document_id.clone(), old);
                    if !diffs.contains_key(&key) {
                        let found = e.store.document_text_at(&span.document_id, old)?;
                        diffs.insert(key.clone(), found.and_then(|o| DiffMap::new(&o, text)));
                    }
                    diffs[&key].as_ref()
                }
                None => None,
            };
            let found = remap(diff, text, anchor, span.start, span.end);
            report.count(found);
            match found.range() {
                Some((start, end)) => {
                    (span.start, span.end, span.revision) = (start, end, Some(*revision))
                }
                None => stale = true,
            }
        }
        case.stale = stale;
        if stale {
            case.review = "pending".into();
        }
    }
    e.store.put_eval_cases(&cases)?;
    Ok(Json(report.finish()))
}

#[derive(Deserialize, ToSchema)]
pub struct RemapBody {
    pub old: String,
    pub new: String,
    pub spans: Vec<(usize, usize)>,
    #[serde(default)]
    pub method: RemapMethod,
}

#[derive(Deserialize, ToSchema, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RemapMethod {
    Anchor,
    Diff,
    #[default]
    Both,
}

#[derive(Serialize, ToSchema)]
pub struct RemapResult {
    pub spans: Vec<Remap>,
    pub report: ReanchorReport,
}

#[utoipa::path(post, path = "/v1/remap", request_body = RemapBody, responses((status = 200, body = RemapResult)))]
pub async fn remap_spans(Json(body): Json<RemapBody>) -> ApiResult<Json<RemapResult>> {
    let chars = body.old.chars().count();
    if let Some(&(s, e)) = body.spans.iter().find(|(s, e)| s > e || *e > chars) {
        return Err(ApiError::bad_request(format!(
            "span {s}..{e} is outside the old text"
        )));
    }
    let diff = match body.method {
        RemapMethod::Anchor => None,
        _ => DiffMap::new(&body.old, &body.new),
    };
    let mut report = ReanchorReport::default();
    let spans = body
        .spans
        .iter()
        .map(|&(start, end)| {
            let found = match body.method {
                RemapMethod::Anchor => {
                    by_anchor(&body.new, &Anchor::capture(&body.old, start, end), start)
                }
                RemapMethod::Diff => diff.as_ref().map_or(Remap::Stale, |d| d.span(start, end)),
                RemapMethod::Both => remap(
                    diff.as_ref(),
                    &body.new,
                    &Anchor::capture(&body.old, start, end),
                    start,
                    end,
                ),
            };
            report.count(found);
            found
        })
        .collect();
    Ok(Json(RemapResult {
        spans,
        report: report.finish(),
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct PromoteBody {
    pub eval_set: String,
}

pub async fn promote(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(body): Json<PromoteBody>,
) -> ApiResult<(StatusCode, Json<EvalCase>)> {
    let trace = e.readable_trace(&caller, &id)?;
    caller.require(Role::Editor)?;
    if trace.status == Some(AnswerStatus::Failed) {
        return Err(ApiError::bad_request(
            "trace failed: a failed answer cannot become an eval case",
        ));
    }
    let collection = trace
        .collection_id
        .clone()
        .ok_or_else(|| ApiError::bad_request("trace has no collection"))?;
    let set = e
        .store
        .eval_set(&collection, &body.eval_set, Some("promoted from traces"))?;
    let mut spans: Vec<Span> = trace
        .claims
        .iter()
        .flat_map(|c| {
            c.evidence.iter().map(|ev| Span {
                document_id: ev.document_id.clone(),
                start: ev.start,
                end: ev.end,
                revision: Some(ev.revision),
            })
        })
        .collect();
    if spans.is_empty()
        && let Some(s) = trace.sources.first()
    {
        spans.push(Span {
            document_id: s.document_id.clone(),
            start: s.start,
            end: s.end,
            revision: Some(s.revision),
        });
    }
    spans.dedup();
    let (spans, anchors) = pin(&e, &caller, spans)?;
    let case = EvalCase {
        id: new_id(),
        eval_set_id: set.id,
        question: trace.query.clone(),
        answer: match trace.abstained {
            true => trace.answer.clone(),
            false => match trace.answer.as_deref() {
                Some(answer)
                    if trace
                        .repairs
                        .iter()
                        .any(|r| r.outcome == RepairOutcome::Repaired) =>
                {
                    let kept = verified_text(answer, &trace.claims);
                    Some(match trace.completeness_note.as_deref() {
                        Some(note) => format!("{} {note}", kept.trim_end()),
                        None => kept,
                    })
                }
                _ => trace.shown_answer.clone().or_else(|| trace.answer.clone()),
            },
        },
        anchors,
        gold_spans: spans,
        kind: if trace.abstained {
            "unanswerable".into()
        } else {
            "factual".into()
        },
        source: "promoted".into(),
        split: "test".into(),
        stale: false,
        review: "pending".into(),
        trace_id: Some(trace.id),
        created_at: now_ms(),
    };
    e.store.put_eval_cases(std::slice::from_ref(&case))?;
    Ok((StatusCode::CREATED, Json(case)))
}

#[derive(Deserialize, ToSchema)]
pub struct ExperimentUpload {
    pub experiment: Experiment,
    pub results: Vec<RunResult>,
}

#[derive(Serialize, ToSchema)]
pub struct ExperimentDetail {
    pub experiment: Experiment,
    pub results: Vec<RunResult>,
}

fn readable_experiment(e: &Engine, caller: &Caller, id: &str) -> ApiResult<Experiment> {
    e.store
        .experiments()?
        .into_iter()
        .find(|x| x.id == id && e.sees(caller, x.collection_id.as_deref()))
        .ok_or_else(|| ApiError::not_found("experiment"))
}

pub(super) fn owner_only(caller: &Caller) -> ApiResult<()> {
    Ok(caller.require_everything()?)
}

pub async fn list_experiments(
    State(e): S,
    Extension(caller): C,
) -> ApiResult<Json<Vec<Experiment>>> {
    Ok(Json(
        e.store
            .experiments()?
            .into_iter()
            .filter(|x| e.sees(&caller, x.collection_id.as_deref()))
            .collect(),
    ))
}

pub async fn put_experiment(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<ExperimentUpload>,
) -> ApiResult<(StatusCode, Json<ExperimentDetail>)> {
    if !e.sees(&caller, body.experiment.collection_id.as_deref()) {
        return Err(ApiError::not_found("collection"));
    }
    caller.require(Role::Editor)?;
    if let Some(stray) = body
        .results
        .iter()
        .find(|r| r.experiment_id != body.experiment.id)
    {
        return Err(ApiError::bad_request(format!(
            "result {} names experiment {}, not the uploaded {}",
            stray.id, stray.experiment_id, body.experiment.id
        )));
    }
    if readable_experiment(&e, &Caller::Owner, &body.experiment.id).is_ok() {
        readable_experiment(&e, &caller, &body.experiment.id)?;
    }
    e.store.create_experiment(&body.experiment)?;
    for r in &body.results {
        e.store.put_run_result(r)?;
    }
    let results = e.store.run_results(&body.experiment.id)?;
    Ok((
        StatusCode::CREATED,
        Json(ExperimentDetail {
            experiment: body.experiment,
            results,
        }),
    ))
}

pub async fn get_experiment(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<ExperimentDetail>> {
    let experiment = readable_experiment(&e, &caller, &id)?;
    Ok(Json(ExperimentDetail {
        results: e.store.run_results(&id)?,
        experiment,
    }))
}

#[derive(Serialize, ToSchema)]
pub struct FrontierPoint {
    pub config_name: String,
    pub quality: f64,
    pub quality_low: Option<f64>,
    pub quality_high: Option<f64>,
    pub latency_ms: f64,
    pub cost: f64,
    pub on_frontier: bool,
}

#[derive(Deserialize)]
pub struct FrontierQuery {
    metric: Option<String>,
}

#[utoipa::path(get, path = "/v1/experiments/{id}/frontier", params(("id" = String, Path)), responses((status = 200, body = Vec<FrontierPoint>)))]
pub async fn frontier(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Query(q): Query<FrontierQuery>,
) -> ApiResult<Json<Vec<FrontierPoint>>> {
    readable_experiment(&e, &caller, &id)?;
    let metric = q.metric.unwrap_or_else(|| "recall_at_budget".into());
    let results = e.store.run_results(&id)?;
    let mut points: Vec<FrontierPoint> = results
        .iter()
        .filter_map(|r| {
            let quality = r.metrics.get(&metric)?.as_f64()?;
            let bound = |side: &str| r.intervals.get(&metric)?.get(side)?.as_f64();
            Some(FrontierPoint {
                config_name: r.config_name.clone(),
                quality,
                quality_low: bound("low"),
                quality_high: bound("high"),
                latency_ms: r.latency_p95_ms.unwrap_or(0.0),
                cost: r.cost.unwrap_or(0.0),
                on_frontier: false,
            })
        })
        .collect();
    let dominated: Vec<bool> = points
        .iter()
        .map(|p| {
            points.iter().any(|o| {
                o.quality >= p.quality
                    && o.latency_ms <= p.latency_ms
                    && o.cost <= p.cost
                    && (o.quality > p.quality || o.latency_ms < p.latency_ms || o.cost < p.cost)
            })
        })
        .collect();
    for (p, d) in points.iter_mut().zip(dominated) {
        p.on_frontier = !d;
    }
    Ok(Json(points))
}

#[derive(Deserialize)]
pub struct CalibrationQuery {
    collection: Option<String>,
}

pub async fn get_calibration(
    State(e): S,
    Extension(caller): C,
    Query(q): Query<CalibrationQuery>,
) -> ApiResult<Json<Calibration>> {
    Ok(Json(match q.collection {
        Some(c) => e.calibration_for(&e.readable(&caller, &c)?.id),
        None => e.calibration(),
    }))
}

pub async fn put_calibration(
    State(e): S,
    Extension(caller): C,
    Query(q): Query<CalibrationQuery>,
    Json(c): Json<Calibration>,
) -> ApiResult<Json<Calibration>> {
    if !(0.0..=1.0).contains(&c.threshold) || !(0.0..=1.0).contains(&c.target_risk) {
        return Err(ApiError::bad_request(
            "threshold and target_risk must be in [0, 1]",
        ));
    }
    if c.contract.as_ref().is_some_and(|k| !k.governs(c.threshold)) {
        return Err(ApiError::bad_request(
            "a certified risk contract must hold at the calibration threshold",
        ));
    }
    match q.collection {
        Some(name) => {
            e.set_collection_calibration(&e.administrable(&caller, &name)?.id, c.clone())?
        }
        None => {
            owner_only(&caller)?;
            e.set_calibration(c.clone())?
        }
    }
    Ok(Json(c))
}

#[derive(Serialize, ToSchema)]
pub struct Settings {
    pub version: String,
    pub auth_required: bool,
    pub vector_backend: String,
    pub pipeline: lumen_core::config::PipelineConfig,
    #[schema(value_type = Vec<Object>)]
    pub providers: Vec<lumen_llm::ProviderStatus>,
    pub calibration: Calibration,
    pub uptime_s: u64,
}

#[utoipa::path(get, path = "/v1/settings", responses((status = 200, body = Settings)))]
pub async fn settings(State(e): S) -> ApiResult<Json<Settings>> {
    let mut providers = e.llm.statuses();
    providers.retain(|p| !p.connection);
    Ok(Json(Settings {
        version: env!("CARGO_PKG_VERSION").into(),
        auth_required: e.config.require_auth
            || e.start_secret.get().is_some()
            || e.store.active_key_count()? > 0,
        vector_backend: e.config.vector_backend.clone(),
        pipeline: e.config.pipeline.clone(),
        providers,
        calibration: e.calibration(),
        uptime_s: e.started_at.elapsed().as_secs(),
    }))
}

#[utoipa::path(get, path = "/v1/local-servers", responses((status = 200, body = [LocalServer])))]
pub async fn local_servers(Extension(caller): C) -> ApiResult<Json<Vec<LocalServer>>> {
    owner_only(&caller)?;
    Ok(Json(discover(&KNOWN).await))
}

#[derive(Serialize, ToSchema)]
pub struct HardwareInfo {
    pub total_ram_mb: Option<u64>,
    pub available_ram_mb: Option<u64>,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub execution_providers: Vec<String>,
    pub os: String,
    pub arch: String,
}

#[derive(Serialize, ToSchema)]
pub struct ProfileInfo {
    pub name: String,
    pub source: String,
    pub auto: String,
    pub overrides: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub struct RuntimeInfo {
    pub cpu_budget: usize,
    pub tokio_threads: usize,
    pub rayon_threads: usize,
    pub ort_threads: usize,
    pub ort_pool: String,
    pub embed_batch: usize,
    pub embed_window_ms: u64,
    pub latency_budget_ms: u64,
    pub vector_bits: u8,
}

#[derive(Serialize, ToSchema)]
pub struct QualityInfo {
    pub verifier: String,
    pub rerank: bool,
    pub rerank_top_n: usize,
    pub reader: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct SystemInfo {
    pub hardware: HardwareInfo,
    pub profile: ProfileInfo,
    pub runtime: RuntimeInfo,
    pub quality: QualityInfo,
}

#[utoipa::path(get, path = "/v1/system", responses((status = 200, body = SystemInfo)))]
pub async fn system(State(e): S) -> ApiResult<Json<SystemInfo>> {
    let sys = lumen_models::system();
    let hw = &sys.hardware;
    let cpu = lumen_models::cpu_budget();
    let pipeline = &e.config.pipeline;
    let vector_bits = match lumen_store::CodeBits::from_env() {
        lumen_store::CodeBits::Four => 4,
        lumen_store::CodeBits::Eight => 8,
    };
    Ok(Json(SystemInfo {
        hardware: HardwareInfo {
            total_ram_mb: hw.total_ram_mb,
            available_ram_mb: hw.available_ram_mb,
            physical_cores: hw.physical_cores,
            logical_cores: hw.logical_cores,
            execution_providers: hw.execution_providers.clone(),
            os: hw.os.clone(),
            arch: hw.arch.clone(),
        },
        profile: ProfileInfo {
            name: sys.profile.name().into(),
            source: sys.source.name().into(),
            auto: lumen_models::Profile::select(hw).name().into(),
            overrides: sys.overrides.iter().map(|s| s.to_string()).collect(),
        },
        runtime: RuntimeInfo {
            cpu_budget: cpu.total,
            tokio_threads: cpu.tokio,
            rayon_threads: cpu.rayon,
            ort_threads: cpu.ort,
            ort_pool: match lumen_models::ort_pool() {
                lumen_models::OrtPool::Global => "global".into(),
                lumen_models::OrtPool::Session => "session".into(),
            },
            embed_batch: sys.settings.embed_batch,
            embed_window_ms: sys.settings.embed_window_ms,
            latency_budget_ms: e.config.latency_budget_ms,
            vector_bits,
        },
        quality: QualityInfo {
            verifier: pipeline.verify.model.clone(),
            rerank: pipeline.rerank.enabled,
            rerank_top_n: pipeline.rerank.top_n,
            reader: pipeline.verify.reader.clone(),
        },
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct CreateKey {
    pub name: String,
    #[serde(default)]
    pub groups: Vec<String>,
    pub role: Option<Role>,
}

#[derive(Serialize, ToSchema)]
pub struct CreatedKey {
    pub key: String,
    #[serde(flatten)]
    pub record: ApiKey,
}

#[derive(Deserialize)]
pub struct AuditQuery {
    limit: Option<usize>,
    before: Option<i64>,
}

pub async fn list_audit(
    State(e): S,
    Extension(caller): C,
    Query(q): Query<AuditQuery>,
) -> ApiResult<Json<Vec<lumen_store::AuditEvent>>> {
    owner_only(&caller)?;
    Ok(Json(
        e.store.audit_events(q.limit.unwrap_or(100), q.before)?,
    ))
}

pub async fn list_keys(State(e): S, Extension(caller): C) -> ApiResult<Json<Vec<ApiKey>>> {
    owner_only(&caller)?;
    Ok(Json(e.store.api_keys()?))
}

pub async fn create_key(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Json(body): Json<CreateKey>,
) -> ApiResult<(StatusCode, Json<CreatedKey>)> {
    owner_only(&caller)?;
    proof.proven_caller()?;
    let key = generate_key();
    let record = e.store.insert_api_key(
        &body.name,
        &key[..12],
        &hash_key(&key),
        &body.groups,
        body.role,
    )?;
    Ok((StatusCode::CREATED, Json(CreatedKey { key, record })))
}

pub async fn revoke_key(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    owner_only(&caller)?;
    if e.store.revoke_api_key(&id)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("key"))
    }
}

pub async fn list_pipelines(State(e): S) -> ApiResult<Json<Vec<String>>> {
    let dir = e.config.configs_dir.join("pipelines");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .map_err(lumen_core::Error::from)?
        .filter_map(|entry| {
            entry
                .ok()?
                .path()
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    Ok(Json(names))
}

pub async fn list_prompts(State(e): S) -> ApiResult<Json<Vec<lumen_store::Prompt>>> {
    Ok(Json(e.store.prompts()?))
}

pub async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok" }))
}

pub async fn ready(State(e): S) -> ApiResult<Json<serde_json::Value>> {
    let collections = e.store.collections()?.len();
    Ok(Json(
        serde_json::json!({ "status": "ready", "collections": collections }),
    ))
}

pub async fn metrics(State(e): S) -> Response {
    let (hits, misses) = e.llm.cache_stats();
    let mut extra: Vec<(String, f64)> = vec![
        ("generation_cache_hits_total".into(), hits as f64),
        ("generation_cache_misses_total".into(), misses as f64),
        (
            "uptime_seconds".into(),
            e.started_at.elapsed().as_secs_f64(),
        ),
    ];
    for p in e.llm.statuses() {
        extra.push((
            format!("llm_breaker_open{{provider=\"{}\"}}", p.id),
            f64::from(u8::from(p.breaker == lumen_llm::BreakerState::Open)),
        ));
    }
    if let Some(estimate) = e.admission.estimate() {
        extra.push(("admission_service_ms".into(), estimate.service_ms));
        extra.push(("admission_bottleneck_ms".into(), estimate.bottleneck_ms));
    }
    for (id, batches, items, pending) in e.batch_stats() {
        extra.push((
            format!("embed_batches_total{{embedder=\"{id}\"}}"),
            batches as f64,
        ));
        extra.push((
            format!("embed_items_total{{embedder=\"{id}\"}}"),
            items as f64,
        ));
        extra.push((
            format!("embed_queue_depth{{embedder=\"{id}\"}}"),
            pending as f64,
        ));
    }
    if let Some(certification) = e.certification.get() {
        extra.extend(certification.monitor_gauges(lumen_core::now_ms()));
    }
    let refs: Vec<(&str, f64)> = extra.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    (
        [(header::CONTENT_TYPE, "text/plain; version=0.0.4")],
        e.metrics.render(&refs),
    )
        .into_response()
}
