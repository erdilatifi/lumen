use std::collections::{BTreeMap, BTreeSet};

use lumen_core::Result;
use lumen_stats::memory::{
    Disagreement, Effect, Entry, NearFeatures, Shown, Target, apply, cosine, near_features, route,
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;

use crate::artefacts::{THRESHOLD, scope_of};
use crate::learning::{CLAIM_SQL, ClaimRecord, claim_row};
use crate::meta::{Store, collect, db};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct MemoryHit {
    pub claim_id: String,
    pub supported: bool,
    #[schema(value_type = String)]
    pub effect: Effect,
    pub verified_at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NearPending {
    pub claim: ClaimRecord,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProbeSource {
    pub claim: ClaimRecord,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Probe {
    pub id: String,
    pub scope: String,
    pub claim_id: String,
    pub kind: String,
    pub text: String,
    pub model_id: Option<String>,
    pub score: Option<f64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct RoutedCounts {
    pub disagreements: usize,
    pub calibration: usize,
    pub retrieval: usize,
    pub alignment: usize,
    pub decomposition: usize,
    pub checker: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ContradictionPair {
    pub supported_claim: String,
    pub unsupported_claim: String,
    pub source_conflict: bool,
}

struct Trusted {
    claim: ClaimRecord,
    supported: bool,
}

fn vector_bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn bytes_vector(b: &[u8]) -> Vec<f32> {
    b.as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}

fn prefixed_claim_columns() -> String {
    CLAIM_SQL
        .trim_start_matches("SELECT ")
        .trim_end_matches(" FROM claims")
        .split(',')
        .map(|c| format!("c.{}", c.trim()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn overlaps(a: &ClaimRecord, b: &ClaimRecord) -> (bool, bool) {
    let mut same_source = false;
    let mut shared_text = false;
    for x in &a.evidence {
        for y in &b.evidence {
            if x.source_id == y.source_id && x.start < y.end && y.start < x.end {
                same_source = true;
            }
            if x.text_hash == y.text_hash {
                shared_text = true;
            }
        }
    }
    (same_source, shared_text)
}

impl Store {
    pub fn active_labellers(&self) -> Result<usize> {
        self.read()
            .query_row(
                "SELECT count(*) FROM labeller_reliability WHERE votes > 0",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n.max(0) as usize)
            .map_err(db)
    }

    pub fn memory_lookup(
        &self,
        claim_hash: &str,
        evidence_hash: &str,
        collection: Option<&str>,
        shipped_supported: bool,
    ) -> Result<Option<MemoryHit>> {
        let rows: Vec<(String, bool, f64, i64, i64)> = {
            let conn = self.read();
            let mut stmt = conn
                .prepare(
                    "SELECT c.id, l.supported, l.pessimistic,
                        (SELECT count(DISTINCT j.labeller_id) FROM judgements j WHERE j.claim_id = c.id
                            AND j.label_type = 'human' AND j.review_mode IN ('blind', 'adjudication')
                            AND j.label = 'supported'),
                        coalesce((SELECT max(j.created_at) FROM judgements j WHERE j.claim_id = c.id
                            AND j.label_type = 'human' AND j.review_mode IN ('blind', 'adjudication')),
                            c.created_at)
                     FROM claims c JOIN claim_labels l ON l.claim_id = c.id AND l.status = 'trusted'
                     WHERE c.claim_hash = ?1 AND c.evidence_hash = ?2 AND c.collection_id IS ?3
                     ORDER BY 5 DESC, c.id",
                )
                .map_err(db)?;
            collect(
                stmt.query_map(params![claim_hash, evidence_hash, collection], |r| {
                    Ok((
                        r.get(0)?,
                        r.get::<_, i64>(1)? != 0,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                    ))
                })
                .map_err(db)?,
            )?
        };
        let Some((claim_id, supported, pessimistic, blind, verified_at)) = rows.first().cloned()
        else {
            return Ok(None);
        };
        if rows.iter().any(|r| r.1 != supported) {
            return Ok(None);
        }
        let entry = Entry {
            supported,
            supporting_blind: blind.max(0) as usize,
            pessimistic,
        };
        let Some(effect) = apply(&entry, shipped_supported, self.active_labellers()?) else {
            return Ok(None);
        };
        if effect == Effect::Loosens && self.alarmed_since(&scope_of(collection), verified_at)? {
            return Ok(None);
        }
        Ok(Some(MemoryHit {
            claim_id,
            supported,
            effect,
            verified_at,
        }))
    }

    pub fn mark_memory(&self, claims: &mut [ClaimRecord]) -> Result<usize> {
        let mut marked = 0;
        for claim in claims {
            let Some(hit) = self.memory_lookup(
                &claim.claim_hash,
                &claim.evidence_hash,
                claim.collection_id.as_deref(),
                claim.verdict == "supported",
            )?
            else {
                continue;
            };
            claim.artefacts = json!({ "memory": {
                "claim_id": hit.claim_id,
                "supported": hit.supported,
                "effect": hit.effect,
                "verified_at": hit.verified_at,
                "applied": false,
            } });
            claim.audit_p = (2.0 * claim.audit_p).min(1.0);
            marked += 1;
        }
        Ok(marked)
    }

    fn alarmed_since(&self, scope: &str, at: i64) -> Result<bool> {
        let reverted: Option<i64> = self
            .read()
            .query_row(
                "SELECT reverted_at FROM champions WHERE scope = ?1 AND kind = ?2",
                params![scope, THRESHOLD],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)?
            .flatten();
        Ok(reverted.is_some_and(|t| t >= at))
    }

    fn trusted_claims(&self) -> Result<Vec<Trusted>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {}, l.supported FROM claims c JOIN claim_labels l
                 ON l.claim_id = c.id AND l.status = 'trusted' ORDER BY c.created_at, c.id",
                prefixed_claim_columns()
            ))
            .map_err(db)?;
        collect(
            stmt.query_map([], |r| {
                Ok(Trusted {
                    claim: claim_row(r)?,
                    supported: r.get::<_, i64>(19)? != 0,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn routed_counts(&self) -> Result<RoutedCounts> {
        let mut counts = RoutedCounts::default();
        for t in self.trusted_claims()? {
            let shipped = t.claim.verdict == "supported";
            if shipped == t.supported {
                continue;
            }
            let votes = self.judgements_for_claim(&t.claim.id)?;
            let blind: Vec<_> = votes
                .iter()
                .filter(|j| {
                    j.label_type == crate::LabelType::Human
                        && j.review_mode != crate::ReviewMode::Inline
                })
                .collect();
            let said =
                |want: crate::EvidenceShown| blind.iter().any(|j| j.evidence_shown == Some(want));
            let shown = if said(crate::EvidenceShown::No) {
                Some(Shown::No)
            } else if said(crate::EvidenceShown::Partly) {
                Some(Shown::Partly)
            } else if said(crate::EvidenceShown::Yes) {
                Some(Shown::Yes)
            } else {
                None
            };
            counts.disagreements += 1;
            for target in route(&Disagreement {
                label_supported: t.supported,
                shipped_supported: shipped,
                shown,
                several_claims: blind
                    .iter()
                    .any(|j| j.reason.as_deref() == Some("several_claims")),
                near_threshold: t.claim.band() == 2,
            }) {
                match target {
                    Target::Calibration => counts.calibration += 1,
                    Target::Retrieval => counts.retrieval += 1,
                    Target::Alignment => counts.alignment += 1,
                    Target::Decomposition => counts.decomposition += 1,
                    Target::Checker => counts.checker += 1,
                }
            }
        }
        Ok(counts)
    }

    pub fn contradictions(&self) -> Result<Vec<ContradictionPair>> {
        let mut by_claim: BTreeMap<String, Vec<Trusted>> = BTreeMap::new();
        for t in self.trusted_claims()? {
            by_claim
                .entry(t.claim.claim_hash.clone())
                .or_default()
                .push(t);
        }
        let mut seen = BTreeSet::new();
        let mut pairs = Vec::new();
        for group in by_claim.values() {
            for yes in group.iter().filter(|t| t.supported) {
                for no in group.iter().filter(|t| !t.supported) {
                    let (same_source, shared_text) = overlaps(&yes.claim, &no.claim);
                    let conflict = !same_source && !shared_text;
                    if seen.insert((yes.claim.id.clone(), no.claim.id.clone())) {
                        pairs.push(ContradictionPair {
                            supported_claim: yes.claim.id.clone(),
                            unsupported_claim: no.claim.id.clone(),
                            source_conflict: conflict,
                        });
                    }
                }
            }
        }
        Ok(pairs)
    }

    pub fn near_pending(&self, model_id: &str, limit: usize) -> Result<Vec<NearPending>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {} FROM claims c JOIN claim_labels l ON l.claim_id = c.id AND l.status = 'trusted'
                 WHERE NOT EXISTS (SELECT 1 FROM near_vectors v WHERE v.claim_id = c.id AND v.model_id = ?1)
                 ORDER BY c.created_at, c.id LIMIT ?2",
                prefixed_claim_columns()
            ))
            .map_err(db)?;
        collect(
            stmt.query_map(
                params![model_id, limit.min(i64::MAX as usize) as i64],
                |r| {
                    Ok(NearPending {
                        claim: claim_row(r)?,
                    })
                },
            )
            .map_err(db)?,
        )
    }

    pub fn put_near_vector(&self, claim_id: &str, model_id: &str, vector: &[f32]) -> Result<()> {
        self.write()
            .execute(
                "INSERT INTO near_vectors (claim_id, model_id, vector) VALUES (?1, ?2, ?3)
                 ON CONFLICT (claim_id) DO UPDATE SET model_id = ?2, vector = ?3",
                params![claim_id, model_id, vector_bytes(vector)],
            )
            .map_err(db)?;
        Ok(())
    }

    fn labelled_vectors(&self, model_id: &str) -> Result<Vec<(String, Vec<f32>, bool)>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT v.claim_id, v.vector, l.supported FROM near_vectors v
                 JOIN claim_labels l ON l.claim_id = v.claim_id AND l.status = 'trusted'
                 WHERE v.model_id = ?1",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([model_id], |r| {
                Ok((
                    r.get(0)?,
                    bytes_vector(&r.get::<_, Vec<u8>>(1)?),
                    r.get::<_, i64>(2)? != 0,
                ))
            })
            .map_err(db)?,
        )
    }

    pub fn near_of(
        &self,
        model_id: &str,
        vector: &[f32],
        exclude: Option<&str>,
    ) -> Result<Option<NearFeatures>> {
        let scored = self
            .labelled_vectors(model_id)?
            .into_iter()
            .filter(|(id, _, _)| Some(id.as_str()) != exclude)
            .filter_map(|(_, v, y)| cosine(vector, &v).map(|s| (s, y)))
            .collect();
        Ok(near_features(scored))
    }

    pub fn refresh_near_features(&self, model_id: &str) -> Result<usize> {
        let rows = self.labelled_vectors(model_id)?;
        let mut updates = Vec::with_capacity(rows.len());
        for (id, vector, _) in &rows {
            let scored = rows
                .iter()
                .filter(|(other, _, _)| other != id)
                .filter_map(|(_, v, y)| cosine(vector, v).map(|s| (s, *y)))
                .collect();
            updates.push((id.clone(), near_features(scored)));
        }
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        for (id, f) in &updates {
            tx.execute(
                "UPDATE near_vectors SET support = ?2, distance = ?3, neighbours = ?4 WHERE claim_id = ?1",
                params![
                    id,
                    f.map(|f| f.support),
                    f.map(|f| f.distance),
                    f.map_or(0, |f| f.neighbours as i64)
                ],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)?;
        Ok(updates.len())
    }

    pub fn probe_sources(&self, limit: usize) -> Result<Vec<ProbeSource>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {} FROM claims c JOIN claim_labels l ON l.claim_id = c.id AND l.status = 'trusted'
                 WHERE l.supported = 1 AND c.evidence <> '[]'
                 AND NOT EXISTS (SELECT 1 FROM probes p WHERE p.claim_id = c.id)
                 ORDER BY c.created_at DESC, c.id LIMIT ?1",
                prefixed_claim_columns()
            ))
            .map_err(db)?;
        collect(
            stmt.query_map([limit.min(i64::MAX as usize) as i64], |r| {
                Ok(ProbeSource {
                    claim: claim_row(r)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn insert_probe(&self, probe: &Probe) -> Result<bool> {
        let changed = self
            .write()
            .execute(
                "INSERT OR IGNORE INTO probes (id, scope, claim_id, kind, text, model_id, score, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    probe.id,
                    probe.scope,
                    probe.claim_id,
                    probe.kind,
                    probe.text,
                    probe.model_id,
                    probe.score,
                    probe.created_at
                ],
            )
            .map_err(db)?;
        Ok(changed == 1)
    }

    pub fn score_probe(&self, id: &str, model_id: &str, score: f64) -> Result<()> {
        self.write()
            .execute(
                "UPDATE probes SET model_id = ?2, score = ?3 WHERE id = ?1",
                params![id, model_id, score],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn probes(&self, scope: Option<&str>) -> Result<Vec<Probe>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT id, scope, claim_id, kind, text, model_id, score, created_at FROM probes
                 WHERE (?1 IS NULL OR scope = ?1) ORDER BY created_at, id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([scope], |r| {
                Ok(Probe {
                    id: r.get(0)?,
                    scope: r.get(1)?,
                    claim_id: r.get(2)?,
                    kind: r.get(3)?,
                    text: r.get(4)?,
                    model_id: r.get(5)?,
                    score: r.get(6)?,
                    created_at: r.get(7)?,
                })
            })
            .map_err(db)?,
        )
    }
}

#[cfg(test)]
mod tests;
