use std::collections::HashMap;
use std::collections::hash_map::Entry;

use lumen_core::text::CharMap;
use lumen_core::types::Verdict as Shown;
use lumen_core::{Result, now_ms};
use rusqlite::{Connection, OptionalExtension, params};

use super::{
    CheckedBy, EvidenceRole, Place, SUPPORTED, VerdictReason, VerdictState, add_place, decide,
    mark_dirty,
};
use crate::learning::{ClaimEvidence, ClaimRecord, hash};
use crate::meta::db;
use crate::records::TraceRecord;

struct Known {
    revision: u32,
    removed: bool,
    text: String,
}

struct Links<'a> {
    conn: &'a Connection,
    known: HashMap<(String, u32), Option<Known>>,
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

fn holds(place: &str, evidence: &ClaimEvidence, quote: Option<&str>) -> bool {
    hash(place.as_bytes()) == evidence.text_hash
        || quote.is_some_and(|quote| {
            let mut found = words(place);
            words(quote).next().is_some() && words(quote).all(|w| found.any(|f| f == w))
        })
}

impl Links<'_> {
    fn known(&mut self, collection: &str, document: &str, revision: u32) -> Result<Option<&Known>> {
        let known = match self.known.entry((document.to_string(), revision)) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => new.insert(
                self.conn
                    .query_row(
                        "SELECT d.revision, d.removed_at IS NOT NULL,
                         CASE WHEN d.revision = ?3 THEN d.text ELSE r.text END FROM documents d
                         LEFT JOIN document_revisions r ON r.document_id = d.id AND r.revision = ?3
                         WHERE d.id = ?1 AND d.collection_id = ?2 AND (d.revision = ?3 OR r.text IS NOT NULL)",
                        params![document, collection, revision],
                        |r| {
                            Ok(Known {
                                revision: r.get(0)?,
                                removed: r.get(1)?,
                                text: r.get(2)?,
                            })
                        },
                    )
                    .optional()
                    .map_err(db)?,
            ),
        };
        Ok(known.as_ref())
    }

    fn places(&mut self, trace: &TraceRecord, claim: &ClaimRecord) -> Result<Option<Vec<Place>>> {
        let shown = trace
            .claims
            .iter()
            .find(|c| c.sentence_index == claim.sentence_index);
        let supported =
            claim.verdict == SUPPORTED && shown.is_none_or(|c| c.verdict == Shown::Supported);
        let Some(collection) = claim.collection_id.as_deref().filter(|_| supported) else {
            return Ok(None);
        };
        let mut places = Vec::new();
        for evidence in &claim.evidence {
            let revision = evidence.revision.as_deref().and_then(|r| r.parse().ok());
            let Some(revision) = revision else {
                return Ok(None);
            };
            let quote = shown.and_then(|c| {
                c.evidence.iter().find(|e| {
                    e.document_id == evidence.source_id
                        && (e.revision, e.start, e.end) == (revision, evidence.start, evidence.end)
                        && hash(e.text.as_bytes()) == evidence.text_hash
                })
            });
            let Some(known) = self.known(collection, &evidence.source_id, revision)? else {
                return Ok(None);
            };
            let map = CharMap::new(&known.text);
            let inside = evidence.start < evidence.end && evidence.end <= map.char_len();
            if !inside
                || !holds(
                    &known.text[map.to_byte(evidence.start)..map.to_byte(evidence.end)],
                    evidence,
                    quote.map(|q| q.text.as_str()),
                )
            {
                return Ok(None);
            }
            places.push(Place {
                document_id: evidence.source_id.clone(),
                revision,
                start: evidence.start,
                end: evidence.end,
                role: EvidenceRole::Support,
                score: quote.map_or(claim.score, |q| f64::from(q.score)),
            });
        }
        Ok((!places.is_empty()).then_some(places))
    }

    fn link(&mut self, trace: &TraceRecord, claim: &ClaimRecord) -> Result<bool> {
        let Some(places) = self.places(trace, claim)? else {
            return Ok(false);
        };
        let conn = self.conn;
        let Some(workspace) = conn
            .query_row(
                "SELECT k.workspace_id FROM claims c JOIN collections k ON k.id = c.collection_id
                 WHERE c.id = ?1 AND NOT EXISTS (SELECT 1 FROM verdict_state v WHERE v.claim_id = c.id)",
                [&claim.id],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(db)?
        else {
            return Ok(false);
        };
        let by = CheckedBy {
            checker_id: claim.model_id.clone(),
            calibration_id: None,
        };
        let mut outdated = Vec::new();
        for place in &places {
            let key = (place.document_id.clone(), place.revision);
            let Some(known) = self.known.get(&key).and_then(Option::as_ref) else {
                return Ok(false);
            };
            let span = add_place(
                conn,
                &workspace,
                &claim.id,
                place,
                &known.text,
                &by.checker_id,
            )?;
            if known.removed {
                outdated.push((span, VerdictReason::DocumentRemoved, place, known.revision));
            } else if known.revision != place.revision {
                outdated.push((span, VerdictReason::DocumentChanged, place, known.revision));
            }
        }
        decide(conn, &claim.id, None, VerdictState::Live, &by)?;
        for (span, reason, place, revision) in outdated {
            let now = now_ms();
            mark_dirty(conn, &span, reason, (&place.document_id, revision), now)?;
        }
        Ok(true)
    }
}

pub(crate) fn link_answer(
    conn: &Connection,
    trace: &TraceRecord,
    claims: &[ClaimRecord],
) -> Result<()> {
    let mut links = Links {
        conn,
        known: HashMap::new(),
    };
    for claim in claims {
        links.link(trace, claim)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
