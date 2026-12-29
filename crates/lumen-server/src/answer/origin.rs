use std::collections::HashMap;

use lumen_core::Result;
use lumen_core::events::ClaimCheck;
use lumen_core::pack::Source;
use lumen_core::provenance::{DateKind, FileDate, FileOrigin, FileOwner, Provenance};
use lumen_core::types::Document;
use lumen_store::{DocumentSource, LOCAL_WORKSPACE, Trust};
use lumen_verify::disagree::Passage;
use lumen_verify::provenance::{Statement, provenance};

use super::sections::{linked, without_labels};
use crate::engine::Engine;

fn origin(document: Document, added: i64, source: Option<&DocumentSource>) -> FileOrigin {
    let dated = source
        .and_then(|s| s.source_date)
        .or(document.validity.valid_from)
        .map(|at| FileDate::new(DateKind::Dated, at));
    let changed = source
        .and_then(|s| s.modified_at)
        .map(|at| FileDate::new(DateKind::Changed, at));
    FileOrigin {
        document_id: document.id,
        name: document.uri,
        date: dated
            .or(changed)
            .unwrap_or(FileDate::new(DateKind::Added, added)),
        owner: source.map(|s| match s.trust {
            Trust::Mine => FileOwner::Mine,
            Trust::Others => FileOwner::Others,
        }),
    }
}

impl Engine {
    pub(super) fn origins(&self, sources: &[Source]) -> Result<Vec<FileOrigin>> {
        let mut ids: Vec<String> = Vec::new();
        for source in sources {
            if !ids.contains(&source.document_id) {
                ids.push(source.document_id.clone());
            }
        }
        let known: HashMap<String, DocumentSource> = self
            .store
            .document_sources(LOCAL_WORKSPACE, &ids)?
            .into_iter()
            .map(|s| (s.document_id.clone(), s))
            .collect();
        let mut origins = Vec::new();
        for id in &ids {
            if let Some(document) = self.store.document(id)? {
                let added = self.store.first_added(id)?.unwrap_or(document.updated_at);
                origins.push(origin(document, added, known.get(id)));
            }
        }
        Ok(origins)
    }
}

pub(super) fn answer_provenance(
    origins: &[FileOrigin],
    claims: &[ClaimCheck],
    sources: &[Source],
) -> Provenance {
    let statements: Vec<Statement> = claims
        .iter()
        .filter(|c| linked(c))
        .map(|c| Statement {
            text: without_labels(&c.sentence),
            documents: c.evidence.iter().map(|e| e.document_id.as_str()).collect(),
        })
        .collect();
    let passages: Vec<Passage> = sources
        .iter()
        .map(|s| Passage {
            document: &s.document_id,
            text: &s.text,
        })
        .collect();
    provenance(origins, &statements, &passages)
}
