use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_core::text::{CharMap, code_block_ranges};
use lumen_core::{Error, Result};
use lumen_store::{LOCAL_WORKSPACE, MadeBy, Output, OutputKind, OutputVersion};
use lumen_verify::claims::{answer_sentences, strip_citations};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult, Problem};
use super::evidence::{LinkedPlace, SentenceState, read_lineage};
use crate::access::Caller;
use crate::engine::Engine;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ResultSentenceState {
    Live,
    Dirty,
    Withdrawn,
    Unknown,
    NotChecked,
    Edited,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ResultSentence {
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub state: ResultSentenceState,
    pub answer_id: Option<String>,
    pub places: Vec<LinkedPlace>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ResultLineage {
    pub version_id: String,
    pub sentences: Vec<ResultSentence>,
}

#[derive(Deserialize)]
pub struct LineageQuery {
    pub version: Option<String>,
}

#[derive(Clone)]
struct Checked {
    state: ResultSentenceState,
    answer_id: String,
    places: Vec<LinkedPlace>,
}

#[utoipa::path(get, path = "/v1/outputs/{id}/lineage",
    params(("id" = String, Path), ("version" = Option<String>, Query, description = "the newest version when left out")),
    responses((status = 200, description = "for each sentence of the text whether the evidence of the answer it was taken from still holds; a sentence a person wrote or changed is edited, and only live means supported", body = ResultLineage),
        (status = 404, description = "no result or version this caller may use", body = Problem)))]
pub async fn output_lineage(
    State(engine): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Query(query): Query<LineageQuery>,
) -> ApiResult<Json<ResultLineage>> {
    let read =
        tokio::task::spawn_blocking(move || read(&engine, &caller, &id, query.version.as_deref()))
            .await
            .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(read?))
}

fn read(
    engine: &Engine,
    caller: &Caller,
    id: &str,
    version: Option<&str>,
) -> Result<ResultLineage> {
    let output = engine.readable_output(caller, id)?;
    let version = version.unwrap_or(&output.current_version_id);
    let text = engine
        .store
        .output_text(LOCAL_WORKSPACE, &output.id, version)?
        .ok_or_else(|| Error::NotFound(format!("version '{version}'")))?;
    if output.kind == OutputKind::Code {
        return Ok(ResultLineage {
            version_id: version.into(),
            sentences: Vec::new(),
        });
    }
    let sources = sources(engine, caller, &output)?;
    let map = CharMap::new(&text);
    let code = code_block_ranges(&text);
    let sentences = answer_sentences(&text)
        .into_iter()
        .filter(|(start, _)| !code.iter().any(|(a, b)| (*a..*b).contains(start)))
        .filter_map(|(start, end)| {
            let said = &text[start..end];
            let key = key(said);
            let found = sources.checked.get(&key).cloned();
            let state = match &found {
                Some(checked) => checked.state,
                None if sources.written.contains(&key) => ResultSentenceState::NotChecked,
                None => ResultSentenceState::Edited,
            };
            (!key.is_empty()).then(|| ResultSentence {
                start: map.to_char(start),
                end: map.to_char(end),
                text: said.into(),
                state,
                answer_id: found.as_ref().map(|c| c.answer_id.clone()),
                places: found.map(|c| c.places).unwrap_or_default(),
            })
        })
        .collect();
    Ok(ResultLineage {
        version_id: version.into(),
        sentences,
    })
}

fn key(sentence: &str) -> String {
    let text = strip_citations(sentence);
    let mut said = text.as_str();
    for marks in [["- ", "* ", "+ "], ["[ ] ", "[x] ", "[X] "]] {
        said = marks
            .iter()
            .find_map(|mark| said.strip_prefix(mark))
            .unwrap_or(said);
    }
    said.to_owned()
}

struct Sources {
    checked: HashMap<String, Checked>,
    written: HashSet<String>,
}

fn sources(engine: &Engine, caller: &Caller, output: &Output) -> Result<Sources> {
    let mut outputs = engine
        .store
        .outputs(LOCAL_WORKSPACE, &output.project_id, None)?;
    outputs.retain(|o| caller.owns(&o.created_by));
    let mut sources = Sources {
        checked: HashMap::new(),
        written: HashSet::new(),
    };
    let mut messages = HashSet::new();
    for output in outputs {
        for version in engine.store.output_versions(LOCAL_WORKSPACE, &output.id)? {
            if version.made_by == MadeBy::Model {
                sources.add_written(engine, &version)?;
            }
            if let Some(message) = version.message_id
                && messages.insert(message.clone())
            {
                sources.add_checked(engine, caller, &message)?;
            }
        }
    }
    Ok(sources)
}

impl Sources {
    fn add_written(&mut self, engine: &Engine, version: &OutputVersion) -> Result<()> {
        if let Some(text) =
            engine
                .store
                .output_text(LOCAL_WORKSPACE, &version.output_id, &version.id)?
        {
            let said = answer_sentences(&text)
                .into_iter()
                .map(|(start, end)| key(&text[start..end]));
            self.written.extend(said);
        }
        Ok(())
    }

    fn add_checked(&mut self, engine: &Engine, caller: &Caller, message: &str) -> Result<()> {
        let traces = match engine.store.message_traces(LOCAL_WORKSPACE, message) {
            Ok(traces) => traces,
            Err(Error::NotFound(_)) => return Ok(()),
            Err(error) => return Err(error),
        };
        for trace in traces {
            let lineage = match read_lineage(engine, caller, &trace) {
                Ok(lineage) => lineage,
                Err(Error::NotFound(_)) => continue,
                Err(error) => return Err(error),
            };
            for sentence in lineage.sentences {
                let checked = Checked {
                    state: sentence.state.into(),
                    answer_id: lineage.answer_id.clone(),
                    places: sentence.places,
                };
                let key = key(&sentence.sentence);
                match self.checked.get(&key) {
                    Some(known) if doubt(known.state) >= doubt(checked.state) => {}
                    _ => {
                        self.checked.insert(key, checked);
                    }
                }
            }
        }
        Ok(())
    }
}

fn doubt(state: ResultSentenceState) -> u8 {
    match state {
        ResultSentenceState::Withdrawn => 3,
        ResultSentenceState::Dirty => 2,
        ResultSentenceState::Unknown => 1,
        _ => 0,
    }
}

impl From<SentenceState> for ResultSentenceState {
    fn from(state: SentenceState) -> Self {
        match state {
            SentenceState::Live => Self::Live,
            SentenceState::Dirty => Self::Dirty,
            SentenceState::Withdrawn => Self::Withdrawn,
            SentenceState::Unknown => Self::Unknown,
        }
    }
}
