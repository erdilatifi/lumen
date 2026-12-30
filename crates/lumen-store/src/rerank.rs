use std::collections::{BTreeMap, HashMap, HashSet};

use lumen_core::{Error, Result, now_ms};
use lumen_stats::influence::Capped;
use lumen_stats::rerank::{
    self, Candidate, DIM, Judged, L2_PENALTY, Pair, Query, Read, Replay, Weights, ZERO,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::Store;
use crate::artefacts::{NewArtefact, StoredArtefact, all_kept, artefact_id, point_in, scope_of};
use crate::forget::LABELS_DELETED;
use crate::influence::Unit as InfluenceUnit;
use crate::learning::{Signal, hash};
use crate::meta::{collect, db, to_json};
use crate::project_ranking::PROJECT_SCOPE;
use crate::sampling::unit;

pub const RERANKER: &str = "reranker";
pub const RERANKER_SHADOW: &str = "reranker_shadow";
pub(crate) const DAY_MS: i64 = 86_400_000;
pub const OPEN_SOURCE: &str = "open_source";
pub const COPY_SPAN: &str = "copy_span";
pub(crate) const REPLAY_SHARE: f64 = 0.3;
const BASE_MODEL: &str = "fused";

#[derive(Debug, Clone, PartialEq)]
pub struct Exposure {
    pub chunk_id: String,
    pub document_id: String,
    pub start: usize,
    pub end: usize,
    pub source_tag: Option<String>,
    pub position: Option<usize>,
    pub base: f64,
    pub x: Weights,
    pub explored: bool,
    pub pair: Option<usize>,
    pub swapped: bool,
    pub tier: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Clicks {
    Anyone,
    Editors,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LabelledQuery {
    pub scope: String,
    pub trace_id: String,
    pub created_at: i64,
    pub claims: Vec<String>,
    pub query: Query,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RerankCandidate {
    pub scope: String,
    pub champion: Weights,
    pub weights: Weights,
    pub train: Vec<Query>,
    pub held: Vec<Query>,
    pub train_pairs: usize,
    pub train_labels_hash: String,
    pub traces: Vec<String>,
    pub train_cap: Capped,
    pub held_cap: Capped,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RerankShadow {
    pub artefact: StoredArtefact,
    pub weights: Weights,
    pub champion: Weights,
    pub answers: usize,
}

impl RerankShadow {
    pub fn ready(&self, now: i64) -> bool {
        self.answers >= crate::SHADOW_CLAIMS as usize
            || now.saturating_sub(self.artefact.status_at) >= crate::SHADOW_DAYS * DAY_MS
    }
}

pub(crate) const USES: &str =
    "SELECT c.trace_id, j.created_at AS at FROM judgements j JOIN claims c ON c.id = j.claim_id
     UNION ALL SELECT trace_id, created_at FROM feedback WHERE verdict = 'wrong_source'
     UNION ALL SELECT trace_id, created_at FROM signals
               WHERE explored = 1 AND kind IN ('open_source', 'copy_span')";

pub(crate) fn first_use(conn: &Connection, trace_id: &str) -> Result<Option<i64>> {
    conn.query_row(
        &format!("SELECT min(at) FROM ({USES}) WHERE trace_id = ?1"),
        [trace_id],
        |r| r.get(0),
    )
    .map_err(db)
}

#[derive(Debug, Clone, Default)]
pub struct ChunkSupport {
    traces: Vec<String>,
    counts: BTreeMap<String, (i64, i64)>,
}

impl RerankCandidate {
    pub fn replay(&self, read: Read) -> Result<Replay> {
        rerank::replay(&self.train, &self.held, &self.champion, &self.weights, read)
            .map_err(|e| Error::Storage(format!("rerank {}: {e}", self.scope)))
    }

    pub fn artefact<'a>(&'a self, gate_report: Value) -> NewArtefact<'a> {
        NewArtefact {
            kind: RERANKER,
            scope: &self.scope,
            base_model: BASE_MODEL,
            train_labels_hash: &self.train_labels_hash,
            payload: json!({ "features": rerank::FEATURES, "weights": self.weights }),
            gate_report: Some(gate_report),
        }
    }
}

pub(crate) fn stageable(conn: &Connection, id: &str) -> Result<bool> {
    conn.query_row(
        "SELECT NOT EXISTS (SELECT 1 FROM artefacts WHERE id = ?1)
         OR EXISTS (SELECT 1 FROM artefacts a
             JOIN learn_events e ON e.kind = ?2 AND e.created_at = a.status_at
             JOIN json_each(e.detail, '$.flagged') f ON f.value = a.id
             WHERE a.id = ?1 AND a.status IN ('rejected', 'revoked'))",
        params![id, LABELS_DELETED],
        |r| r.get(0),
    )
    .map_err(db)
}

pub(crate) fn stage_in(
    conn: &Connection,
    new: &NewArtefact,
    parent: Option<&str>,
    traces: &[String],
    now: i64,
) -> Result<bool> {
    let id = artefact_id(new);
    if !stageable(conn, &id)? || !all_kept(conn, "traces", traces)? {
        return Ok(false);
    }
    conn.execute(
        "UPDATE artefacts SET status = 'retired', status_at = ?3
         WHERE kind = ?1 AND scope = ?2 AND status = 'shadow'",
        params![RERANKER, new.scope, now],
    )
    .map_err(db)?;
    conn.execute(
        "INSERT INTO artefacts (id, kind, scope, parent_id, base_model, train_labels_hash, status,
         gate_report, path, created_at, status_at, payload)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'shadow', ?7, NULL, ?8, ?8, ?9)
         ON CONFLICT (id) DO UPDATE SET parent_id = ?4, status = 'shadow', gate_report = ?7,
         created_at = ?8, status_at = ?8",
        params![
            id,
            RERANKER,
            new.scope,
            parent,
            new.base_model,
            new.train_labels_hash,
            new.gate_report.as_ref().map(to_json),
            now,
            to_json(&new.payload)
        ],
    )
    .map_err(db)?;
    conn.execute(
        "INSERT INTO champions (scope, kind, artefact_id, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (scope, kind) DO UPDATE SET artefact_id = ?3, updated_at = ?4",
        params![new.scope, RERANKER_SHADOW, id, now],
    )
    .map_err(db)?;
    Ok(true)
}

pub(crate) fn weights_of(payload: &Value) -> Option<Weights> {
    let listed = payload.get("features")?.as_array()?;
    if listed.len() != DIM
        || !listed
            .iter()
            .zip(rerank::FEATURES)
            .all(|(a, b)| a.as_str() == Some(b))
    {
        return None;
    }
    let mut out = ZERO;
    let values = payload.get("weights")?.as_array()?;
    if values.len() != DIM {
        return None;
    }
    for (slot, v) in out.iter_mut().zip(values) {
        *slot = v.as_f64().filter(|v| v.is_finite())?;
    }
    Some(out)
}

fn overlaps(e: &Exposure, document: &str, start: usize, end: usize) -> bool {
    e.document_id == document && e.start < end && start < e.end
}

impl Store {
    pub fn insert_exposures(&self, trace_id: &str, rows: &[Exposure]) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        for e in rows {
            tx.execute(
                "INSERT OR IGNORE INTO retrieval_exposures (trace_id, chunk_id, document_id, start_char,
                 end_char, source_tag, position, base, features, explored, pair, swapped, tier)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    trace_id,
                    e.chunk_id,
                    e.document_id,
                    e.start as i64,
                    e.end as i64,
                    e.source_tag,
                    e.position.map(|p| p as i64),
                    e.base,
                    to_json(&e.x),
                    e.explored,
                    e.pair.map(|p| p as i64),
                    e.swapped,
                    e.tier
                ],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)
    }

    pub fn exposures(&self, trace_id: &str) -> Result<Vec<Exposure>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT chunk_id, document_id, start_char, end_char, source_tag, position, base,
                 features, explored, pair, swapped, tier
                 FROM retrieval_exposures WHERE trace_id = ?1 ORDER BY rowid",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([trace_id], |r| {
                let features: String = r.get(7)?;
                Ok(Exposure {
                    chunk_id: r.get(0)?,
                    document_id: r.get(1)?,
                    start: r.get::<_, i64>(2)? as usize,
                    end: r.get::<_, i64>(3)? as usize,
                    source_tag: r.get(4)?,
                    position: r.get::<_, Option<i64>>(5)?.map(|p| p as usize),
                    base: r.get(6)?,
                    x: serde_json::from_str(&features).unwrap_or(ZERO),
                    explored: r.get(8)?,
                    pair: r.get::<_, Option<i64>>(9)?.map(|p| p as usize),
                    swapped: r.get(10)?,
                    tier: r.get(11)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn record_source_signal(
        &self,
        trace_id: &str,
        kind: &str,
        tag: &str,
        by_viewer: bool,
    ) -> Result<Signal> {
        if kind != OPEN_SOURCE && kind != COPY_SPAN {
            return Err(Error::Invalid(
                "signal kind must be open_source or copy_span".into(),
            ));
        }
        let shown = self
            .exposures(trace_id)?
            .into_iter()
            .filter(|e| e.source_tag.as_deref() == Some(tag))
            .max_by(|a, b| a.base.total_cmp(&b.base))
            .ok_or_else(|| Error::NotFound(format!("source '{tag}' of trace '{trace_id}'")))?;
        let signal = Signal {
            id: hash(format!("{kind}\0{trace_id}\0{}", shown.chunk_id).as_bytes()),
            trace_id: trace_id.into(),
            claim_id: None,
            chunk_id: Some(shown.chunk_id),
            kind: kind.into(),
            position: shown.position.map(|p| p as i64),
            explored: shown.explored,
            created_at: now_ms(),
        };
        self.write()
            .execute(
                "INSERT INTO signals (id, trace_id, claim_id, chunk_id, kind, position, explored, created_at, by_viewer)
                 VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (id) DO UPDATE SET by_viewer = coalesce(min(by_viewer, excluded.by_viewer), excluded.by_viewer)",
                params![
                    signal.id,
                    signal.trace_id,
                    signal.chunk_id,
                    signal.kind,
                    signal.position,
                    signal.explored,
                    signal.created_at,
                    by_viewer
                ],
            )
            .map_err(db)?;
        Ok(signal)
    }

    pub fn champion_weights(&self, collection_id: &str) -> Result<Option<Weights>> {
        Ok(self
            .champion_artefact(&scope_of(Some(collection_id)), RERANKER)?
            .and_then(|a| weights_of(&a.payload))
            .filter(|w| !rerank::is_zero(w)))
    }

    pub fn chunk_support(&self, chunk_ids: &[String]) -> Result<HashMap<String, (u64, u64)>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare("SELECT supported, shown FROM chunk_support WHERE chunk_id = ?1")
            .map_err(db)?;
        let mut out = HashMap::new();
        for id in chunk_ids {
            let row = stmt
                .query_row([id], |r| {
                    Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64))
                })
                .optional()
                .map_err(db)?;
            if let Some(row) = row {
                out.insert(id.clone(), row);
            }
        }
        Ok(out)
    }

    pub fn rerank_queries(&self) -> Result<Vec<LabelledQuery>> {
        let traces: Vec<(String, Option<String>, i64)> = {
            let conn = self.read();
            let mut stmt = conn
                .prepare(
                    "SELECT id, collection_id, created_at FROM traces
                     WHERE id IN (SELECT trace_id FROM retrieval_exposures) ORDER BY created_at, id",
                )
                .map_err(db)?;
            collect(
                stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .map_err(db)?,
            )?
        };
        let trusted: HashMap<String, bool> = self.trusted_labels()?.into_iter().collect();
        let mut out = Vec::new();
        for (trace_id, collection, created_at) in traces {
            let Some(query) = self.labelled_query(&trace_id, &trusted, Clicks::Anyone)? else {
                continue;
            };
            out.push(LabelledQuery {
                scope: scope_of(collection.as_deref()),
                created_at,
                claims: self
                    .claims_for_trace(&trace_id)?
                    .into_iter()
                    .map(|c| c.id)
                    .collect(),
                trace_id,
                query,
            });
        }
        Ok(out)
    }

    pub(crate) fn labelled_query(
        &self,
        trace_id: &str,
        trusted: &HashMap<String, bool>,
        clicks_of: Clicks,
    ) -> Result<Option<Query>> {
        let shown = self.exposures(trace_id)?;
        if shown.is_empty() {
            return Ok(None);
        }
        let Some(trace) = self.trace(trace_id)? else {
            return Ok(None);
        };
        let mut good: HashSet<usize> = HashSet::new();
        let mut bad: HashMap<usize, f64> = HashMap::new();
        let holding = |document: &str, start: usize, end: usize| -> Vec<usize> {
            shown
                .iter()
                .enumerate()
                .filter(|(_, e)| e.position.is_some() && overlaps(e, document, start, end))
                .map(|(i, _)| i)
                .collect()
        };
        for claim in self.claims_for_trace(trace_id)? {
            let cited: Vec<usize> = claim
                .evidence
                .iter()
                .flat_map(|e| holding(&e.source_id, e.start, e.end))
                .collect();
            let label = trusted.get(&claim.id).copied();
            if label == Some(true) {
                good.extend(&cited);
            }
            for j in self.judgements_for_claim(&claim.id)? {
                if j.label_type.as_str() != "human" {
                    continue;
                }
                let inline = j.review_mode.as_str() == "inline";
                if let Some(span) = j.span.as_ref()
                    && let (Some(tag), Some(from), Some(to)) = (
                        span["source"].as_str(),
                        span["start"].as_u64(),
                        span["end"].as_u64(),
                    )
                    && let Some(source) = trace.sources.iter().find(|s| s.tag == tag)
                {
                    good.extend(holding(
                        &source.document_id,
                        source.start + from as usize,
                        source.start + to as usize,
                    ));
                }
                let reason = j.reason.as_deref();
                let weight = match (inline, label, reason) {
                    (false, Some(false), Some("wrong_source")) => 0.7,
                    (true, _, Some("wrong_source" | "missing_evidence")) => 0.3,
                    _ => continue,
                };
                for &i in &cited {
                    let w = bad.entry(i).or_insert(0.0);
                    *w = w.max(weight);
                }
            }
        }
        if clicks_of == Clicks::Anyone
            && self
                .feedback(trace_id)?
                .iter()
                .any(|f| f.verdict == "wrong_source")
        {
            for (i, e) in shown.iter().enumerate() {
                if e.position.is_some() {
                    let w = bad.entry(i).or_insert(0.0);
                    *w = w.max(0.3);
                }
            }
        }
        let viewers = match clicks_of {
            Clicks::Anyone => HashSet::new(),
            Clicks::Editors => self.viewer_signals(trace_id)?,
        };
        let mut clicks: Vec<usize> = self
            .signals_for_trace(trace_id)?
            .into_iter()
            .filter(|s| !viewers.contains(&s.id))
            .filter(|s| s.explored && (s.kind == OPEN_SOURCE || s.kind == COPY_SPAN))
            .filter_map(|s| {
                shown
                    .iter()
                    .position(|e| Some(&e.chunk_id) == s.chunk_id.as_ref())
            })
            .collect();
        clicks.sort_unstable();
        clicks.dedup();
        let mut judged: Vec<Judged> =
            good.iter()
                .map(|&candidate| Judged {
                    candidate,
                    relevant: true,
                    weight: 1.0,
                })
                .chain(bad.iter().filter(|(i, _)| !good.contains(i)).map(
                    |(&candidate, &weight)| Judged {
                        candidate,
                        relevant: false,
                        weight,
                    },
                ))
                .collect();
        judged.sort_by_key(|j| j.candidate);
        Ok(Some(Query {
            context: shown.iter().filter(|e| e.position.is_some()).count(),
            candidates: shown
                .iter()
                .map(|e| Candidate {
                    base: e.base,
                    x: e.x,
                    position: e.position,
                    explored: e.explored,
                    pair: e.pair,
                    swapped: e.swapped,
                    tier: e.tier,
                })
                .collect(),
            judged,
            clicks,
        }))
    }

    fn viewer_signals(&self, trace_id: &str) -> Result<HashSet<String>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare("SELECT id FROM signals WHERE trace_id = ?1 AND by_viewer IS NOT 0")
            .map_err(db)?;
        collect(stmt.query_map([trace_id], |r| r.get(0)).map_err(db)?)
            .map(|ids: Vec<String>| ids.into_iter().collect())
    }

    pub(crate) fn held_claims(&self) -> Result<HashSet<String>> {
        Ok(self
            .holdouts()?
            .into_iter()
            .filter(|h| h.retired_at.is_none())
            .flat_map(|h| h.claim_ids)
            .collect())
    }

    pub fn refresh_chunk_support(&self) -> Result<()> {
        while !self.keep_chunk_support(&self.count_chunk_support()?)? {}
        Ok(())
    }

    pub fn count_chunk_support(&self) -> Result<ChunkSupport> {
        let trusted: HashMap<String, bool> = self.trusted_labels()?.into_iter().collect();
        let held = self.held_claims()?;
        let mut support = ChunkSupport::default();
        for labelled in self.rerank_queries()? {
            if !labelled.claims.iter().any(|c| trusted.contains_key(c))
                || labelled.claims.iter().any(|c| held.contains(c))
            {
                continue;
            }
            let shown = self.exposures(&labelled.trace_id)?;
            for (i, e) in shown.iter().enumerate() {
                if e.position.is_none() {
                    continue;
                }
                let holds = labelled
                    .query
                    .judged
                    .iter()
                    .any(|j| j.candidate == i && j.relevant);
                let row = support.counts.entry(e.chunk_id.clone()).or_default();
                row.0 += i64::from(holds);
                row.1 += 1;
            }
            support.traces.push(labelled.trace_id);
        }
        Ok(support)
    }

    pub fn keep_chunk_support(&self, support: &ChunkSupport) -> Result<bool> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        if !all_kept(&tx, "traces", &support.traces)? {
            return Ok(false);
        }
        tx.execute("DELETE FROM chunk_support", []).map_err(db)?;
        for (chunk, (supported, shown)) in &support.counts {
            tx.execute(
                "INSERT INTO chunk_support (chunk_id, supported, shown) VALUES (?1, ?2, ?3)",
                params![chunk, supported, shown],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)?;
        Ok(true)
    }

    pub(crate) fn capped_queries(
        &self,
        queries: Vec<LabelledQuery>,
    ) -> Result<(Vec<LabelledQuery>, Capped)> {
        let units: Vec<InfluenceUnit> = queries
            .iter()
            .map(|q| InfluenceUnit {
                weight: 1.0,
                claim_ids: q.claims.clone(),
            })
            .collect();
        let capped = self.influence_cap(&units)?;
        let kept = queries
            .into_iter()
            .zip(&capped.keep)
            .filter(|(_, k)| **k)
            .map(|(q, _)| q)
            .collect();
        Ok((kept, capped))
    }

    pub(crate) fn first_used_after(&self, now: i64) -> Result<HashSet<String>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT trace_id FROM ({USES}) GROUP BY trace_id HAVING min(at) > ?1"
            ))
            .map_err(db)?;
        collect(stmt.query_map([now], |r| r.get(0)).map_err(db)?)
            .map(|ids: Vec<String>| ids.into_iter().collect())
    }

    pub fn rerank_candidates(&self, now: i64) -> Result<Vec<RerankCandidate>> {
        let held = self.held_claims()?;
        let queries = self.rerank_queries()?;
        let late = self.first_used_after(now)?;
        let mut scopes: BTreeMap<String, Vec<LabelledQuery>> = BTreeMap::new();
        for q in queries.into_iter().filter(|q| !late.contains(&q.trace_id)) {
            scopes.entry(q.scope.clone()).or_default().push(q);
        }
        let mut out = Vec::new();
        for (scope, rows) in scopes {
            let (test, train): (Vec<_>, Vec<_>) = rows.into_iter().partition(|q| {
                q.claims.iter().any(|c| held.contains(c))
                    || unit("rerank_replay", &[&q.trace_id]) < REPLAY_SHARE
            });
            let (train, trained_cap) = self.capped_queries(train)?;
            let (test, held_cap) = self.capped_queries(test)?;
            let traces = train.iter().chain(&test).map(|q| q.trace_id.clone());
            let traces: Vec<String> = traces.collect();
            let train_queries: Vec<Query> = train.iter().map(|q| q.query.clone()).collect();
            let propensity = rerank::propensities(&train_queries);
            let pairs: Vec<Pair> = train_queries
                .iter()
                .flat_map(|q| rerank::pairs(q, &propensity))
                .collect();
            let weights = rerank::train(&pairs, L2_PENALTY);
            if rerank::is_zero(&weights) {
                continue;
            }
            let champion = self
                .champion_artefact(&scope, RERANKER)?
                .and_then(|a| weights_of(&a.payload))
                .unwrap_or(ZERO);
            let held: Vec<Query> = test.into_iter().map(|q| q.query).collect();
            let mut ids: Vec<&str> = train.iter().map(|q| q.trace_id.as_str()).collect();
            ids.sort_unstable();
            out.push(RerankCandidate {
                champion,
                weights,
                train: train_queries,
                held,
                train_pairs: pairs.len(),
                train_labels_hash: hash(ids.join("\0").as_bytes()),
                traces,
                scope,
                train_cap: trained_cap,
                held_cap,
            });
        }
        Ok(out)
    }

    pub fn stage_reranker(
        &self,
        candidate: &RerankCandidate,
        report: Value,
        now: i64,
    ) -> Result<Option<String>> {
        let new = candidate.artefact(report);
        let id = artefact_id(&new);
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let parent = self
            .champion_artefact(&candidate.scope, RERANKER)?
            .map(|a| a.id);
        if !stage_in(&tx, &new, parent.as_deref(), &candidate.traces, now)? {
            return Ok(None);
        }
        tx.commit().map_err(db)?;
        Ok(Some(id))
    }

    pub fn reranker_shadows(&self) -> Result<Vec<RerankShadow>> {
        let staged: Vec<StoredArtefact> = self
            .stored_artefacts()?
            .into_iter()
            .filter(|a| {
                a.kind == RERANKER && a.status == "shadow" && !a.scope.starts_with(PROJECT_SCOPE)
            })
            .collect();
        let mut out = Vec::new();
        for artefact in staged {
            let Some(weights) = weights_of(&artefact.payload) else {
                continue;
            };
            let champion = self
                .champion_artefact(&artefact.scope, RERANKER)?
                .and_then(|a| weights_of(&a.payload))
                .unwrap_or(ZERO);
            let collection = artefact.scope.strip_prefix("collection:");
            let answers: i64 = self
                .read()
                .query_row(
                    "SELECT count(DISTINCT e.trace_id) FROM retrieval_exposures e
                     JOIN traces t ON t.id = e.trace_id
                     WHERE t.created_at >= ?1 AND t.collection_id IS ?2",
                    params![artefact.status_at, collection],
                    |r| r.get(0),
                )
                .map_err(db)?;
            out.push(RerankShadow {
                weights,
                champion,
                answers: answers.max(0) as usize,
                artefact,
            });
        }
        Ok(out)
    }

    pub fn live_rerank_queries(&self, scope: &str, since: i64) -> Result<Vec<Query>> {
        Ok(self
            .rerank_queries()?
            .into_iter()
            .filter(|q| q.scope == scope && q.created_at >= since)
            .map(|q| q.query)
            .collect())
    }

    pub fn finish_reranker_shadow(
        &self,
        shadow: &RerankShadow,
        promote: bool,
        now: i64,
    ) -> Result<bool> {
        let artefact = &shadow.artefact;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        if self.artefact_status(&artefact.id)?.as_deref() != Some("shadow") {
            return Ok(false);
        }
        if promote {
            point_in(&tx, &artefact.scope, RERANKER, &artefact.id, "retired", now)?;
        } else {
            tx.execute(
                "UPDATE artefacts SET status = 'rejected', status_at = ?2 WHERE id = ?1",
                params![artefact.id, now],
            )
            .map_err(db)?;
        }
        tx.execute(
            "DELETE FROM champions WHERE scope = ?1 AND kind = ?2",
            params![artefact.scope, RERANKER_SHADOW],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(true)
    }
}
