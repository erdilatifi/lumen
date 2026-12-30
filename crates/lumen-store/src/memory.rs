use std::collections::{BTreeMap, BTreeSet};

use lumen_core::Result;
use lumen_core::abstain::AbstainReason;
use lumen_stats::memory::{
    Disagreement, Effect, Entry, Gate, NearFeatures, Shown, Target, apply, cosine, gate,
    near_features, route,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;

use crate::artefacts::{THRESHOLD, scope_of};
use crate::learning::{CLAIM_SQL, ClaimRecord, claim_row};
use crate::meta::{Store, collect, db};
use crate::sampling::{Draw, drawn};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct MemoryHit {
    pub claim_id: String,
    pub supported: bool,
    #[schema(value_type = String)]
    pub effect: Effect,
    pub verified_at: i64,
    pub applies: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct MemoryGate {
    pub scope: String,
    pub applies: bool,
    pub wins: usize,
    pub losses: usize,
    pub e_value: f64,
    pub switches: usize,
    pub updated_at: i64,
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

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct RoutedTargets {
    pub calibration: usize,
    pub retrieval: usize,
    pub alignment: usize,
    pub decomposition: usize,
    pub checker: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct RejectedClaims {
    pub total: usize,
    pub label_agrees: usize,
    pub label_disagrees: usize,
    pub unlabelled: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Abstentions {
    pub total: usize,
    #[serde(flatten)]
    pub reasons: BTreeMap<&'static str, usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct FailureCounts {
    pub disagreements: usize,
    pub routed: RoutedTargets,
    pub rejected_claims: RejectedClaims,
    pub abstentions: Abstentions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ContradictionPair {
    pub supported_claim: String,
    pub unsupported_claim: String,
    pub source_conflict: bool,
}

pub(crate) struct Trusted {
    pub(crate) claim: ClaimRecord,
    pub(crate) supported: bool,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Overlap {
    Same,
    Revised,
    Apart,
}

fn overlaps(a: &ClaimRecord, b: &ClaimRecord) -> Overlap {
    let mut revised = false;
    for x in &a.evidence {
        for y in &b.evidence {
            let spans = x.source_id == y.source_id && x.start < y.end && y.start < x.end;
            if x.text_hash == y.text_hash || (spans && x.revision == y.revision) {
                return Overlap::Same;
            }
            revised |= x.source_id == y.source_id;
        }
    }
    if revised {
        Overlap::Revised
    } else {
        Overlap::Apart
    }
}

pub fn remember(claim: &mut ClaimRecord, hit: &MemoryHit, applied: bool) {
    let base = claim.audit_p;
    if !claim.artefacts.is_object() {
        claim.artefacts = json!({});
    }
    claim.artefacts["memory"] = json!({
        "claim_id": hit.claim_id,
        "supported": hit.supported,
        "effect": hit.effect,
        "verified_at": hit.verified_at,
        "applied": applied,
        "audit_p": base,
    });
    claim.audit_p = (2.0 * base).min(1.0);
}

pub(crate) fn base_audit_p(artefacts: &serde_json::Value, audit_p: f64) -> f64 {
    artefacts
        .get("memory")
        .and_then(|m| m.get("audit_p"))
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(audit_p)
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
        if evidence_hash == crate::learning::evidence_hash(&[]) {
            return Ok(None);
        }
        let (rows, blind): (Vec<(String, bool, f64, i64)>, i64) = {
            let conn = self.read();
            let mut stmt = conn
                .prepare(
                    "SELECT c.id, l.supported, l.pessimistic,
                        coalesce((SELECT max(j.created_at) FROM judgements j WHERE j.claim_id = c.id
                            AND j.label_type = 'human' AND j.review_mode IN ('blind', 'adjudication')),
                            c.created_at)
                     FROM claims c JOIN claim_labels l ON l.claim_id = c.id AND l.status = 'trusted'
                     WHERE c.claim_hash = ?1 AND c.evidence_hash = ?2 AND c.collection_id IS ?3
                     ORDER BY 4 DESC, c.id",
                )
                .map_err(db)?;
            let rows = collect(
                stmt.query_map(params![claim_hash, evidence_hash, collection], |r| {
                    Ok((r.get(0)?, r.get::<_, i64>(1)? != 0, r.get(2)?, r.get(3)?))
                })
                .map_err(db)?,
            )?;
            let blind = conn
                .query_row(
                    "SELECT count(DISTINCT j.labeller_id) FROM judgements j
                     JOIN claims c ON c.id = j.claim_id
                     JOIN claim_labels l ON l.claim_id = c.id AND l.status = 'trusted'
                     WHERE c.claim_hash = ?1 AND c.evidence_hash = ?2 AND c.collection_id IS ?3
                     AND j.label_type = 'human' AND j.review_mode IN ('blind', 'adjudication')
                     AND j.label = 'supported'",
                    params![claim_hash, evidence_hash, collection],
                    |r| r.get(0),
                )
                .map_err(db)?;
            (rows, blind)
        };
        let Some((claim_id, supported, pessimistic, verified_at)) = rows.first().cloned() else {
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
        let scope = scope_of(collection);
        if effect == Effect::Loosens && self.alarmed_since(&scope, verified_at)? {
            return Ok(None);
        }
        let applies =
            effect != Effect::Confirms && self.memory_gate(&scope)?.is_some_and(|g| g.applies);
        Ok(Some(MemoryHit {
            claim_id,
            supported,
            effect,
            verified_at,
            applies,
        }))
    }

    pub fn mark_memory(&self, claims: &mut [ClaimRecord]) -> Result<usize> {
        let mut marked = 0;
        for claim in claims {
            if claim.artefacts.get("memory").is_some() {
                continue;
            }
            let Some(hit) = self.memory_lookup(
                &claim.claim_hash,
                &claim.evidence_hash,
                claim.collection_id.as_deref(),
                claim.verdict == "supported",
            )?
            else {
                continue;
            };
            remember(claim, &hit, false);
            marked += 1;
        }
        Ok(marked)
    }

    pub fn memory_gate(&self, scope: &str) -> Result<Option<MemoryGate>> {
        self.read()
            .query_row(
                "SELECT scope, applies, wins, losses, e_value, switches, updated_at FROM memory_gates
                 WHERE scope = ?1",
                [scope],
                |r| {
                    Ok(MemoryGate {
                        scope: r.get(0)?,
                        applies: r.get::<_, i64>(1)? != 0,
                        wins: r.get::<_, i64>(2)?.max(0) as usize,
                        losses: r.get::<_, i64>(3)?.max(0) as usize,
                        e_value: r.get(4)?,
                        switches: r.get::<_, i64>(5)?.max(0) as usize,
                        updated_at: r.get(6)?,
                    })
                },
            )
            .optional()
            .map_err(db)
    }

    fn memory_outcomes(conn: &Connection) -> Result<BTreeMap<String, Vec<bool>>> {
        let mut stmt = conn
            .prepare(
                "SELECT c.id, c.collection_id, c.audit_p, c.artefacts, l.supported,
                    coalesce((SELECT max(j.created_at) FROM judgements j WHERE j.claim_id = c.id
                        AND j.label_type = 'human' AND j.review_mode IN ('blind', 'adjudication')),
                        c.created_at) AS labelled_at
                 FROM claims c JOIN claim_labels l ON l.claim_id = c.id AND l.status = 'trusted'
                 WHERE json_extract(c.artefacts, '$.memory.effect') IN ('tightens', 'loosens')
                 ORDER BY labelled_at, c.created_at, c.id",
            )
            .map_err(db)?;
        let rows: Vec<(String, Option<String>, f64, String, bool)> = collect(
            stmt.query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get::<_, i64>(4)? != 0,
                ))
            })
            .map_err(db)?,
        )?;
        let mut out: BTreeMap<String, Vec<bool>> = BTreeMap::new();
        for (id, collection, audit_p, artefacts, label) in rows {
            if !drawn(&id, Draw::Audit, audit_p) {
                continue;
            }
            let remembered = serde_json::from_str::<serde_json::Value>(&artefacts)
                .ok()
                .and_then(|a| a.get("memory")?.get("supported")?.as_bool());
            if let Some(remembered) = remembered {
                out.entry(scope_of(collection.as_deref()))
                    .or_default()
                    .push(remembered == label);
            }
        }
        Ok(out)
    }

    pub fn refresh_memory_gates(&self, now: i64) -> Result<Vec<MemoryGate>> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let gates = Self::refresh_memory_gates_in(&tx, now)?;
        tx.commit().map_err(db)?;
        Ok(gates)
    }

    pub(crate) fn refresh_memory_gates_in(tx: &Connection, now: i64) -> Result<Vec<MemoryGate>> {
        let gates: Vec<MemoryGate> = Self::memory_outcomes(tx)?
            .into_iter()
            .map(|(scope, outcomes)| {
                let Gate {
                    applies,
                    wins,
                    losses,
                    e_value,
                    switches,
                } = gate(&outcomes);
                MemoryGate {
                    scope,
                    applies,
                    wins,
                    losses,
                    e_value,
                    switches,
                    updated_at: now,
                }
            })
            .collect();
        tx.execute("DELETE FROM memory_gates", []).map_err(db)?;
        for g in &gates {
            tx.execute(
                "INSERT INTO memory_gates (scope, applies, wins, losses, e_value, switches, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    g.scope,
                    i64::from(g.applies),
                    g.wins as i64,
                    g.losses as i64,
                    g.e_value,
                    g.switches as i64,
                    g.updated_at
                ],
            )
            .map_err(db)?;
        }
        Ok(gates)
    }

    pub fn try_lease(&self, name: &str, owner: &str, now: i64, ttl_ms: i64) -> Result<bool> {
        let latest = now.saturating_add(ttl_ms);
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let holder: Option<String> = tx
            .query_row("SELECT owner FROM leases WHERE name = ?1", [name], |r| {
                r.get(0)
            })
            .optional()
            .map_err(db)?;
        if holder.is_some_and(|holder| holder != owner && self.held(&holder)) {
            return Ok(false);
        }
        tx.execute(
            "UPDATE leases SET expires_at = ?2 WHERE name = ?1 AND expires_at > ?2",
            params![name, latest],
        )
        .map_err(db)?;
        let changed = tx
            .execute(
                "INSERT INTO leases (name, owner, expires_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (name) DO UPDATE SET owner = ?2, expires_at = ?3
                 WHERE leases.expires_at <= ?4 OR leases.owner = ?2",
                params![name, owner, latest, now],
            )
            .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(changed == 1)
    }

    pub fn release_lease(&self, name: &str, owner: &str) -> Result<()> {
        self.write()
            .execute(
                "DELETE FROM leases WHERE name = ?1 AND owner = ?2",
                params![name, owner],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn task_running(&self, now: i64) -> Result<bool> {
        self.read()
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM agent_tasks WHERE state = 'running')
                     OR EXISTS (SELECT 1 FROM scheduled_tasks WHERE running_until > ?1)",
                [now],
                |r| r.get(0),
            )
            .map_err(db)
    }

    pub fn heavy_work_running(&self) -> Result<bool> {
        self.read()
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM jobs WHERE status IN ('queued', 'running'))
                     OR EXISTS (SELECT 1 FROM indexes WHERE status = 'building')",
                [],
                |r| r.get(0),
            )
            .map_err(db)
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

    pub(crate) fn trusted_claims(&self) -> Result<Vec<Trusted>> {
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
        self.routed_counts_in(None)
    }

    pub fn failure_counts(&self, collection: Option<&str>) -> Result<FailureCounts> {
        let routed = self.routed_counts_in(collection)?;
        Ok(FailureCounts {
            disagreements: routed.disagreements,
            routed: RoutedTargets {
                calibration: routed.calibration,
                retrieval: routed.retrieval,
                alignment: routed.alignment,
                decomposition: routed.decomposition,
                checker: routed.checker,
            },
            rejected_claims: self.rejected_claims(collection)?,
            abstentions: self.abstentions(collection)?,
        })
    }

    fn rejected_claims(&self, collection: Option<&str>) -> Result<RejectedClaims> {
        self.read()
            .query_row(
                "SELECT COUNT(*), COALESCE(SUM(l.supported = 0), 0), COALESCE(SUM(l.supported = 1), 0)
                 FROM claims c LEFT JOIN claim_labels l ON l.claim_id = c.id AND l.status = 'trusted'
                 WHERE c.verdict != 'supported' AND (?1 IS NULL OR c.collection_id = ?1)",
                params![collection],
                |r| {
                    let total = r.get::<_, i64>(0)? as usize;
                    let label_agrees = r.get::<_, i64>(1)? as usize;
                    let label_disagrees = r.get::<_, i64>(2)? as usize;
                    Ok(RejectedClaims {
                        total,
                        label_agrees,
                        label_disagrees,
                        unlabelled: total - label_agrees - label_disagrees,
                    })
                },
            )
            .map_err(db)
    }

    fn abstentions(&self, collection: Option<&str>) -> Result<Abstentions> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT abstain FROM traces WHERE abstained AND (?1 IS NULL OR collection_id = ?1)",
            )
            .map_err(db)?;
        let records: Vec<Option<String>> = collect(
            stmt.query_map(params![collection], |r| r.get(0))
                .map_err(db)?,
        )?;
        let mut counts = Abstentions {
            total: records.len(),
            reasons: AbstainReason::all().map(|r| (r.name(), 0)).collect(),
        };
        for record in records.iter().flatten() {
            let value: serde_json::Value = serde_json::from_str(record).unwrap_or_default();
            if let Some(count) = value["reason"]
                .as_str()
                .and_then(|reason| counts.reasons.get_mut(reason))
            {
                *count += 1;
            }
        }
        Ok(counts)
    }

    fn routed_counts_in(&self, collection: Option<&str>) -> Result<RoutedCounts> {
        let mut counts = RoutedCounts::default();
        for t in self.trusted_claims()? {
            if collection.is_some_and(|c| t.claim.collection_id.as_deref() != Some(c)) {
                continue;
            }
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
                    let overlap = overlaps(&yes.claim, &no.claim);
                    if overlap == Overlap::Revised {
                        continue;
                    }
                    if seen.insert((yes.claim.id.clone(), no.claim.id.clone())) {
                        pairs.push(ContradictionPair {
                            supported_claim: yes.claim.id.clone(),
                            unsupported_claim: no.claim.id.clone(),
                            source_conflict: overlap == Overlap::Apart,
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
                 AND NOT EXISTS (SELECT 1 FROM probe_attempts a WHERE a.claim_id = c.id)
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

    pub fn probe_attempted(&self, claim_id: &str, made: usize, now: i64) -> Result<()> {
        self.write()
            .execute(
                "INSERT OR REPLACE INTO probe_attempts (claim_id, made, attempted_at) VALUES (?1, ?2, ?3)",
                params![claim_id, made as i64, now],
            )
            .map_err(db)?;
        Ok(())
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
