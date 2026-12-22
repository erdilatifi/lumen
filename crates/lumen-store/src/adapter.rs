use std::collections::HashSet;

use lumen_core::{Error, Result};
use lumen_stats::memory::{Disagreement, Shown, Target, route};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};

use crate::artefacts::{NewArtefact, all_kept, promote_in};
use crate::influence::Unit as InfluenceUnit;
use crate::learning::{ClaimRecord, hash};
use crate::memory::Trusted;
use crate::meta::{Store, db, to_json};
use crate::records::TraceRecord;

pub const VERIFIER: &str = "verifier";
const DEPLOYMENT: &str = "deployment";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChampionAdapter {
    pub artefact_id: String,
    pub backend: String,
    pub onnx_sha256: String,
    pub base_model: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AdapterExample {
    pub claim_id: String,
    pub collection_id: Option<String>,
    pub claim: String,
    pub premise: String,
    pub supported: bool,
    pub label: f64,
    pub weight: f64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AdapterCounts {
    pub trusted: usize,
    pub held_out: usize,
    pub routed_elsewhere: usize,
    pub no_evidence: usize,
    pub capped: usize,
    pub supported: usize,
    pub not_supported: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AdapterExport {
    #[serde(skip)]
    pub examples: Vec<AdapterExample>,
    pub counts: AdapterCounts,
    pub kappa: Option<f64>,
    pub team: bool,
    pub max_labeller_share: f64,
}

impl Store {
    pub fn champion_adapter(&self) -> Result<Option<ChampionAdapter>> {
        Ok(self
            .champion_artefact(DEPLOYMENT, VERIFIER)?
            .map(|a| ChampionAdapter {
                backend: a.payload["backend"].as_str().unwrap_or_default().into(),
                onnx_sha256: a.payload["onnx_sha256"].as_str().unwrap_or_default().into(),
                base_model: a.base_model,
                artefact_id: a.id,
            }))
    }

    pub fn promote_adapter(
        &self,
        report: Value,
        trained_on: Option<&str>,
        now: i64,
    ) -> Result<String> {
        let target = self.shadow_target()?.ok_or_else(|| {
            lumen_core::Error::Invalid(
                "no adapter is in shadow: run `lumen learn shadow set`".into(),
            )
        })?;
        let (base, data_sha256): (String, String) = self
            .read()
            .query_row(
                "SELECT base_model, train_labels_hash FROM artefacts WHERE id = ?1",
                [&target.artefact_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(db)?;
        if trained_on.unwrap_or_default() != data_sha256 {
            return Err(Error::Invalid(
                "the shadow does not name the data this adapter was trained on: run `lumen learn shadow set` again"
                    .into(),
            ));
        }
        let new = NewArtefact {
            kind: VERIFIER,
            scope: DEPLOYMENT,
            base_model: &base,
            train_labels_hash: &data_sha256,
            payload: json!({ "backend": target.backend, "onnx_sha256": target.onnx_sha256 }),
            gate_report: Some(report),
        };
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        if !data_sha256.is_empty() {
            training_data_kept(&tx, &data_sha256)?;
        }
        let id = promote_in(&tx, &new, now)?;
        tx.execute(
            "UPDATE artefacts SET status = 'retired', status_at = ?3
             WHERE kind = ?1 AND scope = ?2 AND status = 'shadow'",
            params![crate::shadow::SHADOW_KIND, DEPLOYMENT, now],
        )
        .map_err(db)?;
        tx.execute(
            "DELETE FROM champions WHERE scope = ?1 AND kind = ?2",
            params![DEPLOYMENT, crate::shadow::SHADOW_KIND],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(id)
    }

    pub fn record_adapter_export(
        &self,
        data_sha256: &str,
        examples: &[AdapterExample],
        now: i64,
    ) -> Result<()> {
        let claims: Vec<&str> = examples.iter().map(|e| e.claim_id.as_str()).collect();
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        if !all_kept(&tx, "claims", &claims)? {
            return Err(Error::Invalid(
                "a trace was deleted while the data was exported: export again".into(),
            ));
        }
        tx.execute(
            "INSERT OR REPLACE INTO adapter_exports (data_sha256, trace_ids, created_at)
             SELECT ?1, json_group_array(DISTINCT trace_id), ?3 FROM claims
             WHERE id IN (SELECT value FROM json_each(?2))",
            params![data_sha256, to_json(&claims), now],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn adapter_examples(&self) -> Result<AdapterExport> {
        let held: HashSet<String> = self
            .holdouts()?
            .into_iter()
            .flat_map(|h| h.claim_ids)
            .collect();
        let mut out = AdapterExport::default();
        let (kappa, labellers) = self.latest_agreement()?;
        out.kappa = kappa;
        out.team = labellers > 1;
        for t in self.trusted_claims()? {
            out.counts.trusted += 1;
            if held.contains(&t.claim.id) {
                out.counts.held_out += 1;
                continue;
            }
            if !self.trains_the_checker(&t)? {
                out.counts.routed_elsewhere += 1;
                continue;
            }
            let Some(premise) = self.premise_of(&t.claim)? else {
                out.counts.no_evidence += 1;
                continue;
            };
            let posterior: f64 = self
                .read()
                .query_row(
                    "SELECT posterior FROM claim_labels WHERE claim_id = ?1",
                    params![t.claim.id],
                    |r| r.get(0),
                )
                .map_err(db)?;
            let (label, weight) = target(t.supported, posterior);
            out.examples.push(AdapterExample {
                claim_id: t.claim.id,
                collection_id: t.claim.collection_id,
                claim: t.claim.claim_text,
                premise,
                supported: t.supported,
                label,
                weight,
                created_at: t.claim.created_at,
            });
        }
        let units: Vec<InfluenceUnit> = out
            .examples
            .iter()
            .map(|e| InfluenceUnit {
                weight: e.weight,
                claim_ids: vec![e.claim_id.clone()],
            })
            .collect();
        let capped = self.influence_cap(&units)?;
        out.counts.capped = capped.dropped;
        out.max_labeller_share = capped.max_share;
        let mut keep = capped.keep.into_iter();
        out.examples.retain(|_| keep.next().unwrap_or(true));
        for e in &out.examples {
            if e.supported {
                out.counts.supported += 1;
            } else {
                out.counts.not_supported += 1;
            }
        }
        Ok(out)
    }

    fn latest_agreement(&self) -> Result<(Option<f64>, u64)> {
        let summary: Option<String> = self
            .read()
            .query_row(
                "SELECT summary FROM label_runs ORDER BY created_at DESC, id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)?;
        let value: serde_json::Value = summary
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Ok((
            value["agreement"]["kappa"].as_f64(),
            value["agreement"]["labellers"].as_u64().unwrap_or(0),
        ))
    }

    fn trains_the_checker(&self, t: &Trusted) -> Result<bool> {
        let shipped = t.claim.verdict == "supported";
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
        if t.supported && matches!(shown, Some(Shown::No | Shown::Partly)) {
            return Ok(false);
        }
        if shipped == t.supported {
            return Ok(true);
        }
        Ok(route(&Disagreement {
            label_supported: t.supported,
            shipped_supported: shipped,
            shown,
            several_claims: blind
                .iter()
                .any(|j| j.reason.as_deref() == Some("several_claims")),
            near_threshold: t.claim.band() == 2,
        })
        .contains(&Target::Checker))
    }

    fn premise_of(&self, claim: &ClaimRecord) -> Result<Option<String>> {
        let Some(trace) = self.trace(&claim.trace_id)? else {
            return Ok(None);
        };
        Ok(premise_from(claim, &trace))
    }
}

pub(crate) fn training_data_kept(conn: &Connection, data_sha256: &str) -> Result<()> {
    let traces: Option<String> = conn
        .query_row(
            "SELECT trace_ids FROM adapter_exports WHERE data_sha256 = ?1",
            [data_sha256],
            |r| r.get(0),
        )
        .optional()
        .map_err(db)?;
    let Some(traces) = traces else {
        return Err(Error::Invalid(
            "the adapter's training data was not exported by this deployment: export again and retrain"
                .into(),
        ));
    };
    let traces: Vec<String> =
        serde_json::from_str(&traces).map_err(|e| Error::Storage(e.to_string()))?;
    if !all_kept(conn, "traces", &traces)? {
        return Err(Error::Invalid(
            "a trace the adapter was trained on has been deleted: export again and retrain".into(),
        ));
    }
    Ok(())
}

fn target(supported: bool, posterior: f64) -> (f64, f64) {
    let p = posterior.clamp(0.0, 1.0);
    let label = if supported { p.max(0.5) } else { p.min(0.5) };
    (label, (2.0 * label - 1.0).abs())
}

fn premise_from(claim: &ClaimRecord, trace: &TraceRecord) -> Option<String> {
    quotes_from(claim, trace).map(|q| q.join("\n"))
}

pub(crate) fn quotes_from(claim: &ClaimRecord, trace: &TraceRecord) -> Option<Vec<String>> {
    let mut quotes: Vec<String> = Vec::new();
    for evidence in &claim.evidence {
        let quote = trace
            .sources
            .iter()
            .filter(|s| s.document_id == evidence.source_id && s.start <= evidence.start)
            .map(|s| {
                s.text
                    .chars()
                    .skip(evidence.start - s.start)
                    .take(evidence.end.saturating_sub(evidence.start))
                    .collect::<String>()
            })
            .find(|q| hash(q.as_bytes()) == evidence.text_hash)?;
        if !quotes.contains(&quote) {
            quotes.push(quote);
        }
    }
    (!quotes.is_empty()).then_some(quotes)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::learning::ClaimEvidence;

    fn claim(evidence: Vec<ClaimEvidence>) -> ClaimRecord {
        serde_json::from_value(json!({
            "id": "c", "trace_id": "t", "collection_id": null, "sentence_index": 0,
            "claim_text": "Logs are kept.", "claim_hash": "h", "evidence": evidence, "evidence_hash": "e",
            "verdict": "supported", "score": 0.9, "scores": {}, "model_id": "m", "backend": "b",
            "lumen_version": "0", "artefacts": {}, "audit_p": 0.1, "active_p": 0.0, "created_at": 0
        }))
        .unwrap()
    }

    fn trace(text: &str) -> TraceRecord {
        serde_json::from_value(json!({
            "id": "t", "collection_id": null, "index_id": null, "kind": "ask", "origin": "api",
            "query": "q", "answer": null, "abstained": false, "claims": [], "abstain": null, "hits": [],
            "confidence": null, "coverage": null, "top_score": null, "generator": null,
            "timings": lumen_core::events::StageTimings::default(),
            "status": null, "shown_answer": null, "created_at": 0,
            "sources": [{"tag": "S1", "document_id": "d", "chunk_ids": ["k"], "tokens": 8, "score": 1.0, "start": 100, "end": 140, "text": text}]
        }))
        .unwrap()
    }

    #[test]
    fn the_target_is_the_posterior_on_the_trusted_side() {
        let close = |got: (f64, f64), want: (f64, f64)| {
            assert!(
                (got.0 - want.0).abs() < 1e-12 && (got.1 - want.1).abs() < 1e-12,
                "{got:?}"
            );
        };
        close(target(true, 0.97), (0.97, 0.94));
        close(target(false, 0.1), (0.1, 0.8));
        close(target(true, 0.3), (0.5, 0.0));
        close(target(false, 0.8), (0.5, 0.0));
        close(target(true, 1.2), (1.0, 1.0));
    }

    #[test]
    fn the_premise_is_the_evidence_the_checker_saw_or_nothing() {
        let text = "Über logs. Logs are kept a week.";
        let span = ClaimEvidence::new("d", None, 111, 132, "Logs are kept a week.");
        assert_eq!(
            premise_from(&claim(vec![span.clone()]), &trace(text)).as_deref(),
            Some("Logs are kept a week.")
        );
        assert_eq!(
            premise_from(&claim(vec![span]), &trace("another text")),
            None
        );
        assert_eq!(premise_from(&claim(Vec::new()), &trace(text)), None);
    }
}
