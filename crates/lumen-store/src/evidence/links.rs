use std::collections::HashMap;
use std::collections::hash_map::Entry;

use lumen_core::events::ClaimCheck;
use lumen_core::span::Anchor;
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

struct Text {
    text: String,
    map: CharMap,
}

struct Found {
    place: Place,
    anchor: Anchor,
}

pub(crate) struct LinkedClaim {
    id: String,
    checker_id: String,
    places: Vec<Found>,
}

struct Texts<'a> {
    conn: &'a Connection,
    read: HashMap<(String, u32), Option<Text>>,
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

fn refuted_from_memory(claim: &ClaimRecord) -> bool {
    let memory = &claim.artefacts["memory"];
    memory["applied"] == true && memory["supported"] == false
}

impl Texts<'_> {
    fn at(&mut self, collection: &str, document: &str, revision: u32) -> Result<Option<&Text>> {
        let text = match self.read.entry((document.to_string(), revision)) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => new.insert(
                self.conn
                    .query_row(
                        "SELECT CASE WHEN d.revision = ?3 THEN d.text ELSE r.text END FROM documents d
                         LEFT JOIN document_revisions r ON r.document_id = d.id AND r.revision = ?3
                         WHERE d.id = ?1 AND d.collection_id = ?2 AND (d.revision = ?3 OR r.text IS NOT NULL)",
                        params![document, collection, revision],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()
                    .map_err(db)?
                    .map(|text| Text {
                        map: CharMap::new(&text),
                        text,
                    }),
            ),
        };
        Ok(text.as_ref())
    }

    fn places(&mut self, shown: &[ClaimCheck], claim: &ClaimRecord) -> Result<Vec<Found>> {
        let shown = shown
            .iter()
            .find(|c| c.sentence_index == claim.sentence_index);
        let supported = claim.verdict == SUPPORTED
            && shown.is_none_or(|c| c.verdict == Shown::Supported)
            && !refuted_from_memory(claim);
        let Some(collection) = claim.collection_id.as_deref().filter(|_| supported) else {
            return Ok(Vec::new());
        };
        let mut places = Vec::new();
        for evidence in &claim.evidence {
            let revision = evidence.revision.as_deref().and_then(|r| r.parse().ok());
            let Some(revision) = revision else {
                return Ok(Vec::new());
            };
            let quote = shown.and_then(|c| {
                c.evidence.iter().find(|e| {
                    e.document_id == evidence.source_id
                        && (e.revision, e.start, e.end) == (revision, evidence.start, evidence.end)
                        && hash(e.text.as_bytes()) == evidence.text_hash
                })
            });
            let Some(Text { text, map }) = self.at(collection, &evidence.source_id, revision)?
            else {
                return Ok(Vec::new());
            };
            let inside = evidence.start < evidence.end && evidence.end <= map.char_len();
            if !inside
                || !holds(
                    &text[map.to_byte(evidence.start)..map.to_byte(evidence.end)],
                    evidence,
                    quote.map(|q| q.text.as_str()),
                )
            {
                return Ok(Vec::new());
            }
            places.push(Found {
                anchor: Anchor::capture_at(text, map, evidence.start, evidence.end),
                place: Place {
                    document_id: evidence.source_id.clone(),
                    revision,
                    start: evidence.start,
                    end: evidence.end,
                    role: EvidenceRole::Support,
                    score: quote.map_or(claim.score, |q| f64::from(q.score)),
                },
            });
        }
        Ok(places)
    }
}

pub(crate) fn find_places(
    conn: &Connection,
    shown: &[ClaimCheck],
    claims: &[ClaimRecord],
) -> Result<Vec<LinkedClaim>> {
    let mut texts = Texts {
        conn,
        read: HashMap::new(),
    };
    let mut found = Vec::new();
    for claim in claims {
        let places = texts.places(shown, claim)?;
        if !places.is_empty() {
            found.push(LinkedClaim {
                id: claim.id.clone(),
                checker_id: claim.model_id.clone(),
                places,
            });
        }
    }
    Ok(found)
}

pub(crate) fn link_claims(conn: &Connection, claims: &[LinkedClaim]) -> Result<()> {
    for claim in claims {
        link(conn, claim)?;
    }
    Ok(())
}

fn documents_now(conn: &Connection, places: &[Found]) -> Result<Option<Vec<(u32, bool)>>> {
    places
        .iter()
        .map(|found| {
            conn.query_row(
                "SELECT revision, removed_at IS NOT NULL FROM documents WHERE id = ?1",
                [&found.place.document_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db)
        })
        .collect()
}

fn link(conn: &Connection, claim: &LinkedClaim) -> Result<()> {
    let workspace: Option<String> = conn
        .query_row(
            "SELECT k.workspace_id FROM claims c JOIN collections k ON k.id = c.collection_id
             WHERE c.id = ?1 AND NOT EXISTS (SELECT 1 FROM verdict_state v WHERE v.claim_id = c.id)",
            [&claim.id],
            |r| r.get(0),
        )
        .optional()
        .map_err(db)?;
    let Some(workspace) = workspace else {
        return Ok(());
    };
    let Some(documents) = documents_now(conn, &claim.places)? else {
        return Ok(());
    };
    let mut outdated = Vec::new();
    for (Found { place, anchor }, (revision, removed)) in claim.places.iter().zip(documents) {
        let span = add_place(
            conn,
            &workspace,
            &claim.id,
            place,
            anchor,
            &claim.checker_id,
        )?;
        if removed {
            outdated.push((span, VerdictReason::DocumentRemoved, place, revision));
        } else if revision != place.revision {
            outdated.push((span, VerdictReason::DocumentChanged, place, revision));
        }
    }
    let by = CheckedBy {
        checker_id: claim.checker_id.clone(),
        calibration_id: None,
    };
    decide(conn, &claim.id, None, VerdictState::Live, &by)?;
    for (span, reason, place, revision) in outdated {
        let document = (place.document_id.as_str(), revision);
        mark_dirty(conn, &span, reason, document, now_ms())?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
