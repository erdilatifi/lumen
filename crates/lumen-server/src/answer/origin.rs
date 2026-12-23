use lumen_core::events::{SourceDateKind, SourceOrigin};
use lumen_core::pack::Source;
use lumen_core::temporal::{front_matter, iso_time};
use lumen_core::{Error, Result};

use crate::engine::Engine;

impl Engine {
    pub(super) fn origins(&self, sources: &[Source]) -> Result<Vec<SourceOrigin>> {
        sources.iter().map(|s| self.origin(s)).collect()
    }

    fn origin(&self, source: &Source) -> Result<SourceOrigin> {
        let id = &source.document_id;
        let document = self
            .store
            .document(id)?
            .ok_or_else(|| Error::NotFound(format!("document '{id}'")))?;
        let (stated, imported) = if source.revision == document.revision {
            (document.validity.valid_from, document.updated_at)
        } else {
            let text = self.store.document_text_at(id, source.revision)?;
            let revisions = self.store.document_revisions(id)?;
            let revision = revisions.iter().find(|r| r.revision == source.revision);
            (
                text.and_then(|t| front_matter(&t).valid_from),
                revision.map_or(document.updated_at, |r| r.created_at),
            )
        };
        let mut date = iso_time(stated.unwrap_or(imported));
        date.truncate("2026-01-01".len());
        Ok(SourceOrigin {
            tag: Some(source.tag.clone()),
            document_id: id.clone(),
            name: document.uri,
            date,
            date_kind: match stated {
                Some(_) => SourceDateKind::Stated,
                None => SourceDateKind::Imported,
            },
        })
    }
}
