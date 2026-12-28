use std::sync::Arc;

use axum::extract::{Query, State};
use axum::{Extension, Json};
use futures::StreamExt;
use lumen_core::fold::{bare, composed};
use lumen_core::text::words;
use lumen_core::types::Hit;
use lumen_core::{Error, Result};
use lumen_store::{Found, LOCAL_WORKSPACE, ProjectStatus, Searchable};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult, Problem};
use crate::access::Caller;
use crate::engine::Engine;
use crate::retrieve::{MAX_QUERY_CHARS, RetrieveRequest};

const DEFAULT_LIMIT: usize = 8;
const MAX_LIMIT: usize = 50;
const PASSAGES: usize = 40;
const AT_ONCE: usize = 4;
const EXCERPT_CHARS: usize = 160;
const LEAD_CHARS: usize = 40;

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Deserialize)]
pub struct SearchQuery {
    pub q: String,
    pub project_id: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FoundFile {
    pub document_id: String,
    pub collection_id: String,
    pub collection_name: String,
    pub name: String,
    pub text: String,
    pub by_word: bool,
}

#[derive(Serialize, ToSchema)]
pub struct SearchResults {
    pub files: Vec<FoundFile>,
    pub conversations: Vec<Found>,
    pub results: Vec<Found>,
    pub words_only: Vec<String>,
    pub not_searched: Vec<String>,
}

struct Passages {
    hits: Vec<Hit>,
    words_only: bool,
}

pub fn excerpt(text: &str, query: &str) -> String {
    let (text, query) = (composed(text), composed(query));
    let wanted: Vec<Vec<char>> = words(&query)
        .map(|word| word.chars().map(bare).collect())
        .collect();
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = line.chars().collect();
    let letters: Vec<char> = chars.iter().copied().map(bare).collect();
    let at = (0..letters.len())
        .filter(|i| *i == 0 || !letters[i - 1].is_alphanumeric())
        .find(|i| wanted.iter().any(|word| letters[*i..].starts_with(word)))
        .unwrap_or(0);
    let start = match at.saturating_sub(LEAD_CHARS) {
        0 => 0,
        from => (from..at).find(|i| chars[*i] == ' ').map_or(at, |i| i + 1),
    };
    let end = (start + EXCERPT_CHARS).min(chars.len());
    let shown: String = chars[start..end].iter().collect();
    let before = if start > 0 { "…" } else { "" };
    let after = if end < chars.len() { "…" } else { "" };
    format!("{before}{}{after}", shown.trim_end())
}

impl Engine {
    async fn passages(self: &Arc<Self>, collection: &str, query: &str) -> Result<Passages> {
        let request = |dense| RetrieveRequest {
            collection: collection.to_owned(),
            query: query.to_owned(),
            k: Some(PASSAGES),
            rerank: Some(false),
            dense,
            ..RetrieveRequest::default()
        };
        match self.retrieve(&request(None)).await {
            Ok(found) => Ok(Passages {
                hits: found.hits,
                words_only: false,
            }),
            Err(e) => {
                tracing::warn!(collection, "search by meaning failed: {e}");
                let found = self.retrieve(&request(Some(false))).await?;
                Ok(Passages {
                    hits: found.hits,
                    words_only: true,
                })
            }
        }
    }

    async fn search_files(
        self: &Arc<Self>,
        caller: &Caller,
        project: Option<&str>,
        query: &str,
        out: &mut SearchResults,
        limit: usize,
    ) -> Result<()> {
        let readable = self.readable_collections(caller)?;
        let places: Vec<Searchable> = self
            .store
            .searchable_collections(LOCAL_WORKSPACE, project)?
            .into_iter()
            .filter(|place| {
                readable
                    .iter()
                    .any(|c| c.id == place.collection_id && c.document_count > 0)
            })
            .collect();
        let searched: Vec<(Searchable, Result<Passages>)> = futures::stream::iter(places)
            .map(|place| async move {
                let found = self.passages(&place.collection_id, query).await;
                (place, found)
            })
            .buffered(AT_ONCE)
            .collect()
            .await;
        let mut ranked: Vec<(f32, FoundFile)> = Vec::new();
        for (place, found) in searched {
            let found = match found {
                Ok(found) => found,
                Err(e) => {
                    tracing::warn!(collection = place.collection_id, "search failed: {e}");
                    out.not_searched.push(place.name);
                    continue;
                }
            };
            if found.words_only {
                out.words_only.push(place.name.clone());
            }
            for hit in found.hits {
                if ranked
                    .iter()
                    .any(|(_, f)| f.document_id == hit.chunk.document_id)
                {
                    continue;
                }
                let file = FoundFile {
                    document_id: hit.chunk.document_id,
                    collection_id: place.collection_id.clone(),
                    collection_name: place.name.clone(),
                    name: hit.document_uri,
                    text: excerpt(&hit.chunk.text, query),
                    by_word: hit.keyword_rank.is_some(),
                };
                ranked.push((hit.fused_score, file));
            }
        }
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        out.files = ranked.into_iter().map(|(_, f)| f).take(limit).collect();
        Ok(())
    }
}

#[utoipa::path(get, path = "/v1/search",
    params(("q" = String, Query, description = "what to look for, at most 2000 characters. Conversations and results are searched for the first 32 different words"),
        ("project_id" = Option<String>, Query, description = "only in this project; in every active project when left out"),
        ("limit" = Option<usize>, Query, description = "how many of each kind, 8 by default, at most 50")),
    responses((status = 200, description = "files by word and by meaning, conversations and results by word; `text` is plain text, never markup. `words_only` names the collections whose files could be searched only by word, `not_searched` those that could not be searched", body = SearchResults),
        (status = 400, description = "`q` is missing, empty or too long, or `limit` is not a number", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem),
        (status = 409, description = "the project is archived", body = Problem)))]
pub async fn search(
    State(e): S,
    Extension(caller): C,
    Query(asked): Query<SearchQuery>,
) -> ApiResult<Json<SearchResults>> {
    let query = asked.q.trim().to_owned();
    if query.is_empty() || query.chars().count() > MAX_QUERY_CHARS {
        return Err(ApiError::bad_request(format!(
            "q must be 1 to {MAX_QUERY_CHARS} characters"
        )));
    }
    let project = match &asked.project_id {
        Some(id) => Some(e.readable_project(&caller, id)?),
        None => None,
    };
    if let Some(p) = project
        .as_ref()
        .filter(|p| p.status == ProjectStatus::Archived)
    {
        return Err(Error::Conflict(format!("the project '{}' is archived", p.name)).into());
    }
    let project = project.map(|p| p.id);
    let limit = asked.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let mut out = SearchResults {
        files: Vec::new(),
        conversations: Vec::new(),
        results: Vec::new(),
        words_only: Vec::new(),
        not_searched: Vec::new(),
    };
    e.search_files(&caller, project.as_deref(), &query, &mut out, limit)
        .await?;
    let created_by = (!caller.sees_everything()).then(|| caller.principal());
    let engine = e.clone();
    let turn = e.text_search.clone().acquire_owned().await;
    let turn = turn.map_err(|e| Error::Storage(e.to_string()))?;
    let (conversations, results) = tokio::task::spawn_blocking(move || {
        let _turn = turn;
        let (project, by) = (project.as_deref(), created_by.as_deref());
        let short = |found: Vec<Found>| -> Vec<Found> {
            found
                .into_iter()
                .map(|f| Found {
                    text: excerpt(&f.text, &query),
                    ..f
                })
                .collect()
        };
        let store = &engine.store;
        let talks = store.search_conversations(LOCAL_WORKSPACE, project, by, &query, limit)?;
        let results = store.search_outputs(LOCAL_WORKSPACE, project, by, &query, limit)?;
        Ok::<_, Error>((short(talks), short(results)))
    })
    .await
    .map_err(|e| Error::Storage(e.to_string()))??;
    out.conversations = conversations;
    out.results = results;
    Ok(Json(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_excerpt_is_one_line_around_the_first_word_found() {
        assert_eq!(excerpt("Warm\n\n  soil", "soil"), "Warm soil");
        let long = format!(
            "{}Beans need sun. {}",
            "filler ".repeat(40),
            "tail ".repeat(60)
        );
        let shown = excerpt(&long, "BEANS");
        assert!(shown.starts_with("…filler") && shown.contains("Beans need sun."));
        assert!(shown.ends_with('…') && shown.chars().count() <= EXCERPT_CHARS + 2);
        assert!(excerpt(&long, "nothing").starts_with("filler"));
        assert!(!excerpt("unfound found", "found").starts_with('…'));
        assert_eq!(excerpt("Über ÄPFEL 🍎", "äpfel"), "Über ÄPFEL 🍎");
        assert_eq!(excerpt("", "x"), "");
    }

    #[test]
    fn an_excerpt_finds_a_word_written_with_or_without_accents() {
        let filler = "filler ".repeat(40);
        for (written, asked) in [
            ("Über", "uber"),
            ("cafe", "Café"),
            ("kërkim", "kerkim"),
            ("résumé", "re\u{301}sume\u{301}"),
        ] {
            let shown = excerpt(&format!("{filler}{written} here"), asked);
            assert!(shown.ends_with(&format!("{written} here")), "{shown}");
        }
        let shown = excerpt(&format!("{filler}re\u{301}sume\u{301} here"), "résumé");
        assert!(shown.ends_with("résumé here"), "{shown}");
    }
}
