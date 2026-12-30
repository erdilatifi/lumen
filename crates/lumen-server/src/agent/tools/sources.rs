use std::sync::Arc;

use futures::FutureExt;
use futures::future::BoxFuture;
use lumen_actions::{Action, Class, Tool};
use lumen_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    AgentTool, Backs, Outcome, Proposal, Scope, Start, blocking, content, details, input, item,
    item_id, outcome,
};
use crate::retrieve::{MAX_QUERY_CHARS, RetrieveRequest};

const PASSAGES: usize = 8;

pub struct SearchSources(pub Scope);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    query: String,
}

impl SearchSources {
    async fn search(&self, action: &Action) -> Result<String> {
        let Search { query } = details(action)?;
        let collections = self.0.collections()?;
        if collections.is_empty() {
            return Ok("The project has no sources that the model of this task may read.".into());
        }
        let mut found = Vec::new();
        let mut skipped = 0;
        for collection in &collections {
            let request = RetrieveRequest {
                collection: collection.id.clone(),
                query: query.clone(),
                k: Some(PASSAGES),
                ..RetrieveRequest::default()
            };
            match self.0.engine.retrieve(&request).await {
                Ok(retrieval) => {
                    let hits = retrieval.hits.into_iter().take(PASSAGES).enumerate();
                    found.extend(hits.map(|(rank, hit)| {
                        let passage = json!({
                            "source": hit.chunk.document_id,
                            "title": hit.document_title,
                            "passage": hit.chunk.text,
                        });
                        (rank, passage)
                    }));
                }
                Err(error) => {
                    tracing::warn!(collection = %collection.id, %error, "a search in the sources failed");
                    skipped += 1;
                }
            }
        }
        if skipped == collections.len() {
            return Err(Error::Storage("the sources cannot be searched".into()));
        }
        found.sort_by_key(|(rank, _)| *rank);
        let passages: Vec<Value> = found
            .into_iter()
            .take(PASSAGES)
            .map(|(_, passage)| passage)
            .collect();
        let mut answer = json!({"passages": passages});
        if skipped > 0 {
            answer["collections_not_searched"] = json!(skipped);
        }
        Ok(answer.to_string())
    }
}

impl AgentTool for SearchSources {
    fn backs(&self) -> Backs {
        Backs::Several
    }

    fn tool(&self) -> Tool {
        Tool::classified("search_sources", Class::ReadInside)
    }

    fn description(&self) -> &str {
        "Search the sources of the project. Returns passages with the id of their source."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {"query": {"type": "string", "maxLength": MAX_QUERY_CHARS}},
            "required": ["query"],
            "additionalProperties": false,
        })
    }

    fn propose(&self, value: Value) -> std::result::Result<Proposal, String> {
        let search: Search = input(value)?;
        let length = search.query.trim().chars().count();
        if length == 0 || length > MAX_QUERY_CHARS {
            return Err(format!(
                "the query must have 1 to {MAX_QUERY_CHARS} characters"
            ));
        }
        Ok(Proposal {
            target: item("sources", &self.0.project),
            content: content(&search),
            preview: None,
        })
    }

    fn run(self: Arc<Self>, _: String, action: Action) -> BoxFuture<'static, Outcome> {
        async move { outcome(self.search(&action).await) }.boxed()
    }
}

pub struct ReadSource(pub Scope);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceInput {
    source: String,
    #[serde(default = "super::first_line")]
    from_line: usize,
}

impl ReadSource {
    fn read(&self, action: &Action) -> Result<String> {
        let id = item_id(action)?;
        let start: Start = details(action)?;
        let missing = || Error::NotFound("this source in the project".into());
        let collections = self.0.collections()?;
        let store = &self.0.engine.store;
        store
            .document(id)?
            .filter(|document| collections.iter().any(|c| c.id == document.collection_id))
            .ok_or_else(missing)?;
        let text = store.current_document_text(id)?.ok_or_else(|| {
            Error::NotFound(
                "this source: it was removed from the project and is not current".into(),
            )
        })?;
        Ok(start.page(&text))
    }
}

impl AgentTool for ReadSource {
    fn backs(&self) -> Backs {
        Backs::Several
    }

    fn tool(&self) -> Tool {
        Tool::classified("read_source", Class::ReadInside)
    }

    fn description(&self) -> &str {
        "Read the text of one source of the project by its id. Long sources come in parts."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "source": {"type": "string", "description": "an id from search_sources"},
                "from_line": {"type": "integer", "minimum": 1},
            },
            "required": ["source"],
            "additionalProperties": false,
        })
    }

    fn propose(&self, value: Value) -> std::result::Result<Proposal, String> {
        let SourceInput { source, from_line } = input(value)?;
        Ok(Proposal {
            target: item("source", &source),
            content: content(&Start { from_line }),
            preview: None,
        })
    }

    fn run(self: Arc<Self>, _: String, action: Action) -> BoxFuture<'static, Outcome> {
        blocking(move || self.read(&action)).boxed()
    }
}
