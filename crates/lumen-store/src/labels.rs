use std::collections::{BTreeMap, HashMap, HashSet};

use lumen_core::{Result, now_ms};
use lumen_stats::labels::{
    self, Analysis, BANDS, BandCounts, BandData, ControlTally, Decision, Item, ItemContext,
    Settings, Unit, Vote,
};
use rusqlite::params;
use serde::Serialize;

use crate::learning::{NOMINATED, claim_band, hash};
use crate::meta::{Store, collect, db, to_json};
use crate::new_id;
use crate::sampling::{Draw, drawn};

#[derive(Debug, Clone, Default)]
pub struct LabelSettings {
    pub stats: Settings,
    pub exclude_hashes: HashSet<String>,
    pub enqueue: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LabellerReport {
    pub labeller_id: String,
    pub principal: Option<String>,
    pub sensitivity: f64,
    pub specificity: f64,
    pub sensitivity_lo: f64,
    pub specificity_lo: f64,
    pub weight_sensitivity: f64,
    pub weight_specificity: f64,
    pub controls: u64,
    pub votes: usize,
    pub weighted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bands: Option<Vec<BandReport>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BandReport {
    pub band: usize,
    pub sensitivity: f64,
    pub specificity: f64,
    pub sensitivity_lo: f64,
    pub specificity_lo: f64,
    pub weight_sensitivity: f64,
    pub weight_specificity: f64,
    pub controls: u64,
    pub weighted: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClaimLabel {
    pub claim_id: String,
    pub status: String,
    pub supported: Option<bool>,
    pub posterior: f64,
    pub pessimistic: f64,
    pub votes: usize,
    pub blind_votes: usize,
    pub champion_supported: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgreementReport {
    pub doubly_labelled: usize,
    pub labellers: usize,
    pub kappa: Option<f64>,
    pub alpha: Option<f64>,
    pub adapter_training_permitted: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MissReport {
    pub upper: Option<f64>,
    pub binding_tier: Option<usize>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EstimateReport {
    pub scope: String,
    pub claims: usize,
    pub drawn: usize,
    pub labelled: usize,
    pub audit_only: Option<f64>,
    pub audit_only_se: Option<f64>,
    pub active_inference: Option<f64>,
    pub active_inference_se: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LabelReport {
    pub run_id: String,
    pub claims: usize,
    pub votes: usize,
    pub iterations: usize,
    pub converged: bool,
    pub single_labeller: bool,
    pub active_labellers: usize,
    pub prevalence: BTreeMap<String, f64>,
    pub labellers: Vec<LabellerReport>,
    pub trusted: usize,
    pub needs_second_label: usize,
    pub adjudicate: usize,
    pub pending: usize,
    pub excluded: usize,
    pub agreement: AgreementReport,
    pub miss_bound: MissReport,
    pub rereview: Vec<String>,
    pub enqueued: usize,
    pub estimates: Vec<EstimateReport>,
    pub labels: Vec<ClaimLabel>,
}

pub fn status_name(decision: Decision) -> &'static str {
    match decision {
        Decision::Trusted { .. } => "trusted",
        Decision::NeedsSecondLabel => "needs_second_label",
        Decision::Adjudicate => "adjudicate",
        Decision::Pending => "pending",
        Decision::Excluded => "excluded",
    }
}

struct Loaded {
    labellers: Vec<(String, Option<String>)>,
    claims: Vec<LoadedClaim>,
    votes: Vec<Vote>,
    controls: Vec<ControlTally>,
    band_controls: Vec<[BandCounts; BANDS]>,
    groups: Vec<String>,
}

struct LoadedClaim {
    id: String,
    claim_hash: String,
    champion_supported: Option<bool>,
    band: Option<usize>,
    item: Item,
}

fn label_value(label: &str) -> Option<bool> {
    match label {
        "supported" => Some(true),
        "unsupported" | "contradicted" => Some(false),
        _ => None,
    }
}

fn champion(verdict: &str) -> Option<bool> {
    (!verdict.is_empty()).then_some(verdict == "supported")
}

impl Store {
    fn load_labels(&self) -> Result<Loaded> {
        let conn = self.read();
        let labellers: Vec<(String, Option<String>)> = {
            let mut stmt = conn
                .prepare("SELECT id, principal FROM labellers ORDER BY created_at, id")
                .map_err(db)?;
            collect(
                stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map_err(db)?,
            )?
        };
        let index: HashMap<&str, usize> = labellers
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (id.as_str(), i))
            .collect();
        let mut claims: Vec<LoadedClaim> = Vec::new();
        let mut claim_index: HashMap<String, usize> = HashMap::new();
        let mut groups: Vec<String> = Vec::new();
        let mut group_index: HashMap<String, usize> = HashMap::new();
        let mut votes = Vec::new();
        {
            let mut stmt = conn
                .prepare(
                    "SELECT j.claim_id, j.labeller_id, j.label, j.review_mode, c.collection_id,
                            c.audit_p, c.claim_hash, c.verdict, c.score, c.scores, c.backend
                     FROM judgements j JOIN claims c ON c.id = j.claim_id
                     WHERE j.label_type = 'human' AND j.review_mode IN ('blind', 'adjudication')
                     ORDER BY j.created_at, j.id",
                )
                .map_err(db)?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, f64>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, f64>(8)?,
                        r.get::<_, String>(9)?,
                        r.get::<_, String>(10)?,
                    ))
                })
                .map_err(db)?;
            for row in rows {
                let (
                    claim_id,
                    labeller,
                    label,
                    mode,
                    collection,
                    audit_p,
                    claim_hash,
                    verdict,
                    score,
                    scores,
                    backend,
                ) = row.map_err(db)?;
                let scores: serde_json::Value =
                    serde_json::from_str(&scores).unwrap_or(serde_json::Value::Null);
                let (Some(supported), Some(&labeller)) =
                    (label_value(&label), index.get(labeller.as_str()))
                else {
                    continue;
                };
                let item = match claim_index.get(&claim_id) {
                    Some(&i) => i,
                    None => {
                        let key = collection.unwrap_or_default();
                        let group = *group_index.entry(key.clone()).or_insert_with(|| {
                            groups.push(key);
                            groups.len() - 1
                        });
                        claims.push(LoadedClaim {
                            id: claim_id.clone(),
                            claim_hash,
                            champion_supported: champion(&verdict),
                            band: Some(claim_band(&scores, &backend, score)),
                            item: Item {
                                group,
                                audit: drawn(&claim_id, Draw::Audit, audit_p),
                            },
                        });
                        claim_index.insert(claim_id, claims.len() - 1);
                        claims.len() - 1
                    }
                };
                votes.push(Vote {
                    item,
                    labeller,
                    supported,
                    blind: mode == "blind",
                });
            }
        }
        let mut controls = vec![ControlTally::default(); labellers.len()];
        let mut band_controls = vec![[BandCounts::default(); BANDS]; labellers.len()];
        {
            let mut stmt = conn
                .prepare(
                    "SELECT j.labeller_id, r.control_truth, r.outcome, r.difficulty_band
                     FROM judgements j JOIN review_items r ON r.id = j.item_id
                     WHERE j.label_type = 'control' AND r.outcome IS NOT NULL",
                )
                .map_err(db)?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<i64>>(3)?,
                    ))
                })
                .map_err(db)?;
            for row in rows {
                let (labeller, truth, outcome, band) = row.map_err(db)?;
                let Some(&j) = index.get(labeller.as_str()) else {
                    continue;
                };
                let mut one = BandCounts::default();
                match (truth.as_deref(), outcome.as_str()) {
                    (Some("supported"), "correct") => one.true_positive = 1,
                    (Some("supported"), "incorrect") => one.false_negative = 1,
                    (Some("unsupported"), "correct") => one.true_negative = 1,
                    (Some("unsupported"), "incorrect") => one.false_positive = 1,
                    _ => continue,
                }
                let t = &mut controls[j];
                t.true_positive += one.true_positive;
                t.false_negative += one.false_negative;
                t.true_negative += one.true_negative;
                t.false_positive += one.false_positive;
                if let Some(k) = band
                    .and_then(|k| usize::try_from(k).ok())
                    .filter(|k| *k < BANDS)
                {
                    band_controls[j][k].add(&one);
                }
            }
        }
        Ok(Loaded {
            labellers,
            claims,
            votes,
            controls,
            band_controls,
            groups,
        })
    }

    pub fn estimator_units(&self, collection: Option<&str>) -> Result<Vec<Unit>> {
        let conn = self.read();
        let sql = "SELECT c.id, c.audit_p, c.active_p, c.score, l.supported
                   FROM claims c LEFT JOIN claim_labels l
                     ON l.claim_id = c.id AND l.status = 'trusted'
                   WHERE (?1 IS NULL OR c.collection_id = ?1)
                   ORDER BY c.created_at, c.id";
        let mut stmt = conn.prepare(sql).map_err(db)?;
        let rows = stmt
            .query_map([collection], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, f64>(1)?,
                    r.get::<_, f64>(2)?,
                    r.get::<_, f64>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                ))
            })
            .map_err(db)?;
        let mut units = Vec::new();
        for row in rows {
            let (id, audit_p, active_p, score, supported) = row.map_err(db)?;
            let inclusion = labels::total_inclusion(audit_p, active_p);
            if inclusion <= 0.0 {
                continue;
            }
            units.push(Unit {
                inclusion,
                drawn: drawn(&id, Draw::Audit, audit_p) || drawn(&id, Draw::Active, active_p),
                label: supported.map(|s| s as f64),
                prediction: if score.is_nan() {
                    0.5
                } else {
                    score.clamp(0.0, 1.0)
                },
            });
        }
        Ok(units)
    }

    pub fn audit_units(&self, collection: Option<&str>) -> Result<Vec<Unit>> {
        let conn = self.read();
        let sql = "SELECT c.id, c.audit_p, c.score, l.supported
                   FROM claims c LEFT JOIN claim_labels l
                     ON l.claim_id = c.id AND l.status = 'trusted'
                   WHERE c.audit_p > 0 AND (?1 IS NULL OR c.collection_id = ?1)
                   ORDER BY c.created_at, c.id";
        let mut stmt = conn.prepare(sql).map_err(db)?;
        let rows = stmt
            .query_map([collection], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, f64>(1)?,
                    r.get::<_, f64>(2)?,
                    r.get::<_, Option<i64>>(3)?,
                ))
            })
            .map_err(db)?;
        let mut units = Vec::new();
        for row in rows {
            let (id, audit_p, score, supported) = row.map_err(db)?;
            units.push(Unit {
                inclusion: audit_p.min(1.0),
                drawn: drawn(&id, Draw::Audit, audit_p),
                label: supported.map(|s| s as f64),
                prediction: if score.is_nan() {
                    0.5
                } else {
                    score.clamp(0.0, 1.0)
                },
            });
        }
        Ok(units)
    }

    fn estimate_report(&self, scope: Option<&str>) -> Result<Option<EstimateReport>> {
        let units = self.estimator_units(scope)?;
        if units.is_empty() {
            return Ok(None);
        }
        let audit = self.audit_units(scope)?;
        let ht = (!audit.is_empty())
            .then(|| labels::horvitz_thompson(&audit, 0.95).ok())
            .flatten();
        let ai = labels::active_inference(&units, 0.95).ok();
        Ok(Some(EstimateReport {
            scope: scope.unwrap_or("all").to_string(),
            claims: units.len(),
            drawn: ai.map_or(0, |e| e.drawn),
            labelled: ai.map_or(0, |e| e.labelled),
            audit_only: ht.map(|e| e.estimate),
            audit_only_se: ht.map(|e| e.std_error),
            active_inference: ai.map(|e| e.estimate),
            active_inference_se: ai.map(|e| e.std_error),
        }))
    }

    pub fn nominate_claims(&self, claim_ids: &[String]) -> Result<usize> {
        let conn = self.write();
        let mut added = 0;
        for claim in claim_ids {
            let trace: Option<String> = conn
                .query_row("SELECT trace_id FROM claims WHERE id = ?1", [claim], |r| {
                    r.get(0)
                })
                .ok();
            let Some(trace) = trace else { continue };
            let id = hash(format!("{NOMINATED}\0{claim}").as_bytes());
            added += conn
                .execute(
                    "INSERT OR IGNORE INTO signals (id, trace_id, claim_id, kind, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![id, trace, claim, NOMINATED, now_ms()],
                )
                .map_err(db)?;
        }
        Ok(added)
    }

    pub(crate) fn dry_labels(&self, settings: &LabelSettings) -> Result<HashMap<String, bool>> {
        let loaded = self.load_labels()?;
        let analysis = analyse(&loaded, settings)?;
        Ok(loaded
            .claims
            .iter()
            .zip(&analysis.decisions)
            .filter_map(|(c, d)| match d {
                Decision::Trusted { supported } => Some((c.id.clone(), *supported)),
                _ => None,
            })
            .collect())
    }

    pub fn recompute_labels(&self, settings: &LabelSettings) -> Result<LabelReport> {
        let settings = &self.with_champion_recipe(settings)?;
        let loaded = self.load_labels()?;
        let analysis = analyse(&loaded, settings)?;
        let run_id = new_id();
        let rereview: Vec<String> = analysis
            .rereview
            .iter()
            .map(|&i| loaded.claims[i].id.clone())
            .collect();
        let mut report = self.report(&loaded, &analysis, &run_id);
        report.rereview = rereview.clone();
        self.persist_labels(&loaded, &analysis, &run_id, &report)?;
        if settings.enqueue {
            let mut ids = rereview;
            ids.extend(
                report
                    .labels
                    .iter()
                    .filter(|l| l.status == "needs_second_label" || l.status == "adjudicate")
                    .map(|l| l.claim_id.clone()),
            );
            report.enqueued = self.nominate_claims(&ids)?;
        }
        let mut scopes: Vec<Option<String>> = vec![None];
        scopes.extend(
            loaded
                .groups
                .iter()
                .filter(|g| !g.is_empty())
                .map(|g| Some(g.clone())),
        );
        for scope in scopes {
            if let Some(estimate) = self.estimate_report(scope.as_deref())? {
                report.estimates.push(estimate);
            }
        }
        Ok(report)
    }

    fn report(&self, loaded: &Loaded, analysis: &Analysis, run_id: &str) -> LabelReport {
        let model = &analysis.model;
        let labels: Vec<ClaimLabel> = loaded
            .claims
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let votes = model.votes_for(i);
                ClaimLabel {
                    claim_id: c.id.clone(),
                    status: status_name(analysis.decisions[i]).to_string(),
                    supported: match analysis.decisions[i] {
                        Decision::Trusted { supported } => Some(supported),
                        _ => None,
                    },
                    posterior: model.posterior[i],
                    pessimistic: model.pessimistic[i],
                    votes: votes.len(),
                    blind_votes: votes.iter().filter(|v| v.blind).count(),
                    champion_supported: c.champion_supported,
                }
            })
            .collect();
        let count = |name: &str| labels.iter().filter(|l| l.status == name).count();
        LabelReport {
            run_id: run_id.to_string(),
            claims: loaded.claims.len(),
            votes: loaded.votes.len(),
            iterations: model.iterations,
            converged: model.converged,
            single_labeller: model.single_labeller,
            active_labellers: model.active_labellers,
            prevalence: loaded
                .groups
                .iter()
                .zip(&model.prevalence)
                .map(|(g, p)| (g.clone(), *p))
                .collect(),
            labellers: loaded
                .labellers
                .iter()
                .zip(&model.reliability)
                .map(|((id, principal), r)| LabellerReport {
                    labeller_id: id.clone(),
                    principal: principal.clone(),
                    sensitivity: r.sensitivity,
                    specificity: r.specificity,
                    sensitivity_lo: r.sensitivity_lo,
                    specificity_lo: r.specificity_lo,
                    weight_sensitivity: r.weight_sensitivity,
                    weight_specificity: r.weight_specificity,
                    controls: r.controls,
                    votes: r.votes,
                    weighted: r.weighted,
                    bands: r.bands.map(|bands| {
                        bands
                            .iter()
                            .enumerate()
                            .map(|(band, b)| BandReport {
                                band,
                                sensitivity: b.sensitivity,
                                specificity: b.specificity,
                                sensitivity_lo: b.sensitivity_lo,
                                specificity_lo: b.specificity_lo,
                                weight_sensitivity: b.weight_sensitivity,
                                weight_specificity: b.weight_specificity,
                                controls: b.controls,
                                weighted: b.weighted,
                            })
                            .collect()
                    }),
                })
                .collect(),
            trusted: count("trusted"),
            needs_second_label: count("needs_second_label"),
            adjudicate: count("adjudicate"),
            pending: count("pending"),
            excluded: count("excluded"),
            agreement: AgreementReport {
                doubly_labelled: analysis.agreement.doubly_labelled,
                labellers: analysis.agreement.labellers,
                kappa: analysis.agreement.kappa,
                alpha: analysis.agreement.alpha,
                adapter_training_permitted: analysis.agreement.permits_adapter_training(),
            },
            miss_bound: match &analysis.miss_bound {
                Ok(m) => MissReport {
                    upper: Some(m.upper),
                    binding_tier: Some(m.binding_tier),
                    error: None,
                },
                Err(e) => MissReport {
                    upper: None,
                    binding_tier: None,
                    error: Some(e.to_string()),
                },
            },
            rereview: Vec::new(),
            enqueued: 0,
            estimates: Vec::new(),
            labels,
        }
    }

    fn persist_labels(
        &self,
        loaded: &Loaded,
        analysis: &Analysis,
        run_id: &str,
        report: &LabelReport,
    ) -> Result<()> {
        let conn = self.write();
        let tx = conn.unchecked_transaction().map_err(db)?;
        let now = now_ms();
        tx.execute("DELETE FROM labeller_reliability", [])
            .map_err(db)?;
        tx.execute("DELETE FROM claim_labels", []).map_err(db)?;
        for ((id, _), r) in loaded.labellers.iter().zip(&analysis.model.reliability) {
            tx.execute(
                "INSERT INTO labeller_reliability (labeller_id, sensitivity, specificity, sensitivity_lo,
                 specificity_lo, weight_sensitivity, weight_specificity, controls, votes, weighted, run_id, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    id,
                    r.sensitivity,
                    r.specificity,
                    r.sensitivity_lo,
                    r.specificity_lo,
                    r.weight_sensitivity,
                    r.weight_specificity,
                    r.controls as i64,
                    r.votes as i64,
                    r.weighted,
                    run_id,
                    now
                ],
            )
            .map_err(db)?;
        }
        for l in &report.labels {
            tx.execute(
                "INSERT INTO claim_labels (claim_id, status, supported, posterior, pessimistic, votes,
                 blind_votes, champion_supported, run_id, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    l.claim_id,
                    l.status,
                    l.supported,
                    l.posterior,
                    l.pessimistic,
                    l.votes as i64,
                    l.blind_votes as i64,
                    l.champion_supported,
                    run_id,
                    now
                ],
            )
            .map_err(db)?;
        }
        let mut summary = report.clone();
        summary.labels.clear();
        tx.execute(
            "INSERT INTO label_runs (id, summary, created_at) VALUES (?1, ?2, ?3)",
            params![run_id, to_json(&summary), now],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn trusted_labels(&self) -> Result<Vec<(String, bool)>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT claim_id, supported FROM claim_labels WHERE status = 'trusted' ORDER BY claim_id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0)))
                .map_err(db)?,
        )
    }
}

fn analyse(loaded: &Loaded, settings: &LabelSettings) -> Result<Analysis> {
    let items: Vec<Item> = loaded.claims.iter().map(|c| c.item).collect();
    let context: Vec<ItemContext> = loaded
        .claims
        .iter()
        .map(|c| ItemContext {
            champion_supported: c.champion_supported,
            excluded: settings.exclude_hashes.contains(&c.claim_hash),
        })
        .collect();
    let band_data = BandData {
        item_bands: loaded.claims.iter().map(|c| c.band).collect(),
        controls: loaded.band_controls.clone(),
    };
    labels::analyse_with_bands(
        &items,
        &context,
        &loaded.votes,
        &loaded.controls,
        Some(&band_data),
        &settings.stats,
    )
    .map_err(|e| lumen_core::Error::Invalid(e.to_string()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::learning::{
        ClaimDraft, ClaimEvidence, ClaimRecord, Judgement, Label, LabelStream, LabelType,
        ReviewMode,
    };
    use crate::records::TraceRecord;
    use crate::review::ReviewItemRow;
    use crate::sampling::Sampling;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("lumen.db")).unwrap();
        (dir, s)
    }

    fn seed(s: &Store, id: &str, origin: &str, verdict: &str, text: &str) -> ClaimRecord {
        let trace: TraceRecord = serde_json::from_value(json!({
            "id": id, "collection_id": null, "index_id": null, "kind": "verify",
            "origin": origin, "query": "", "answer": null, "abstained": false,
            "confidence": null, "coverage": null, "top_score": null, "generator": null,
            "timings": lumen_core::events::StageTimings::default(), "hits": [],
            "sources": [], "claims": [], "abstain": null, "status": null,
            "shown_answer": null, "created_at": 1
        }))
        .unwrap();
        let claim = ClaimRecord::new(
            ClaimDraft {
                trace_id: id.into(),
                collection_id: None,
                sentence_index: 0,
                claim_text: text.into(),
                evidence: vec![ClaimEvidence::new("d", None, 0, 5, "value")],
                verdict: verdict.into(),
                score: 0.5,
                scores: json!({}),
                model_id: "m".into(),
                backend: "b".into(),
                probability: 0.5,
                disagreement: false,
                created_at: 1,
            },
            &Sampling::default(),
        );
        s.insert_trace_with_claims(&trace, std::slice::from_ref(&claim))
            .unwrap();
        claim
    }

    fn blind(s: &Store, claim: &str, labeller: &str, label: Label) {
        let mut j = Judgement::new(
            claim,
            labeller,
            label,
            ReviewMode::Blind,
            LabelStream::Audit,
            json!({}),
        );
        j.created_at = now_ms();
        s.insert_judgement(&j).unwrap();
    }

    fn control(s: &Store, labeller: &str, base: &str, truth: &str, outcome: &str) {
        control_in_band(s, labeller, base, truth, outcome, None);
    }

    fn control_in_band(
        s: &Store,
        labeller: &str,
        base: &str,
        truth: &str,
        outcome: &str,
        band: Option<u8>,
    ) {
        let mut row = ReviewItemRow::new(labeller, base, LabelStream::Control, json!({}));
        row.difficulty_band = band;
        row.control_kind = Some("number".into());
        row.control_truth = Some(truth.into());
        assert!(s.insert_review_item(&row).unwrap());
        let mut j = Judgement::new(
            base,
            labeller,
            Label::Supported,
            ReviewMode::Blind,
            LabelStream::Control,
            json!({}),
        );
        j.label_type = LabelType::Control;
        j.item_id = Some(row.id.clone());
        assert!(s.answer_review_item(&row.id, &j, Some(outcome)).unwrap());
    }

    fn train(s: &Store, labeller: &str, base: &str, pairs: usize) {
        for _ in 0..pairs {
            control(s, labeller, base, "supported", "correct");
            control(s, labeller, base, "unsupported", "correct");
        }
    }

    fn settings() -> LabelSettings {
        let mut s = LabelSettings::default();
        s.stats.fit.prior.sensitivity = 0.99;
        s.stats.fit.prior.specificity = 0.99;
        s
    }

    fn trust(s: &Store, claim: &str, supported: bool) {
        s.write()
            .execute(
                "INSERT INTO claim_labels (claim_id, status, supported, posterior, pessimistic, votes,
                 blind_votes, champion_supported, run_id, updated_at)
                 VALUES (?1, 'trusted', ?2, 0.99, 0.95, 1, 1, NULL, 'r', 1)",
                params![claim, supported],
            )
            .unwrap();
    }

    #[test]
    fn one_labeller_cannot_carry_more_than_a_quarter_of_a_set() {
        let (_dir, s) = store();
        let people: Vec<String> = ["a", "b", "c", "d"]
            .iter()
            .map(|p| s.labeller_for_principal(p).unwrap().id)
            .collect();
        let mut units = Vec::new();
        for n in 0..35 {
            let claim = seed(
                &s,
                &format!("t{n}"),
                "api",
                "supported",
                &format!("Claim {n}."),
            );
            let who = if n < 20 { 0 } else { 1 + (n - 20) / 5 };
            blind(&s, &claim.id, &people[who], Label::Supported);
            trust(&s, &claim.id, true);
            units.push(crate::InfluenceUnit::one(&claim.id));
        }
        let capped = s.influence_cap(&units).unwrap();
        assert_eq!(capped.labellers, 4);
        assert_eq!(capped.dropped, 15);
        assert!(capped.max_share <= 0.25 + 1e-9);
        let kept_a = capped.keep[..20].iter().filter(|k| **k).count();
        assert_eq!(kept_a, 5);
        assert!(capped.keep[20..].iter().all(|k| *k));
        assert_eq!(s.influence_cap(&units[20..]).unwrap().dropped, 0);
    }

    #[test]
    fn a_single_labeller_is_never_cut() {
        let (_dir, s) = store();
        let a = s.labeller_for_principal("owner").unwrap();
        let mut units = Vec::new();
        for n in 0..12 {
            let claim = seed(
                &s,
                &format!("t{n}"),
                "api",
                "supported",
                &format!("Claim {n}."),
            );
            blind(&s, &claim.id, &a.id, Label::Supported);
            trust(&s, &claim.id, true);
            units.push(crate::InfluenceUnit::one(&claim.id));
        }
        let capped = s.influence_cap(&units).unwrap();
        assert_eq!((capped.dropped, capped.labellers), (0, 1));
    }

    #[test]
    fn controls_are_never_read_as_claim_labels() {
        let (_dir, s) = store();
        let base = seed(&s, "t-base", "api", "supported", "The cap is five.");
        let a = s.labeller_for_principal("owner").unwrap();
        control(&s, &a.id, &base.id, "unsupported", "incorrect");
        control(&s, &a.id, &base.id, "supported", "correct");
        let report = s.recompute_labels(&settings()).unwrap();
        assert_eq!(report.claims, 0);
        assert_eq!(report.votes, 0);
        assert!(s.trusted_labels().unwrap().is_empty());
        let loaded = s.load_labels().unwrap();
        assert_eq!(loaded.controls[0].true_positive, 1);
        assert_eq!(loaded.controls[0].false_positive, 1);
        assert_eq!(loaded.controls[0].answered(), 2);
    }

    #[test]
    fn inline_unsure_and_unanswered_items_do_not_vote() {
        let (_dir, s) = store();
        let c = seed(&s, "t1", "api", "supported", "One.");
        let a = s.labeller_for_principal("owner").unwrap();
        let mut inline = Judgement::new(
            &c.id,
            &a.id,
            Label::Supported,
            ReviewMode::Inline,
            LabelStream::Nominated,
            json!({}),
        );
        inline.created_at = now_ms();
        s.insert_judgement(&inline).unwrap();
        blind(&s, &c.id, &a.id, Label::Unsure);
        let report = s.recompute_labels(&settings()).unwrap();
        assert_eq!(report.votes, 0);
        assert_eq!(report.claims, 0);
    }

    #[test]
    fn a_proxied_claim_flows_through_like_an_ask_claim() {
        let (_dir, s) = store();
        let base = seed(&s, "t-base", "api", "supported", "Base claim.");
        let ask = seed(&s, "t-ask", "api", "supported", "Ask claim.");
        let proxied = seed(&s, "t-proxy", "proxy", "supported", "Proxy claim.");
        let a = s.labeller_for_principal("owner").unwrap();
        train(&s, &a.id, &base.id, 120);
        blind(&s, &ask.id, &a.id, Label::Unsupported);
        blind(&s, &proxied.id, &a.id, Label::Unsupported);
        let report = s.recompute_labels(&settings()).unwrap();
        let find = |id: &str| report.labels.iter().find(|l| l.claim_id == id).unwrap();
        let (x, y) = (find(&ask.id), find(&proxied.id));
        assert_eq!(x.status, y.status);
        assert_eq!(x.supported, y.supported);
        assert!((x.posterior - y.posterior).abs() < 1e-12);
        assert!(report.single_labeller);
        assert_eq!(x.status, "trusted");
        assert_eq!(x.supported, Some(false));
    }

    #[test]
    fn the_asymmetric_rule_needs_two_blind_labels_to_loosen_with_two_active_labellers() {
        let (_dir, s) = store();
        let base = seed(&s, "t-base", "api", "supported", "Base claim.");
        let target = seed(&s, "t-target", "api", "unsupported", "Target claim.");
        let other = seed(&s, "t-other", "api", "unsupported", "Other claim.");
        let a = s.labeller_for_principal("key:a").unwrap();
        let b = s.labeller_for_principal("key:b").unwrap();
        train(&s, &a.id, &base.id, 120);
        train(&s, &b.id, &base.id, 120);
        blind(&s, &target.id, &a.id, Label::Supported);
        blind(&s, &other.id, &b.id, Label::Supported);
        blind(&s, &other.id, &a.id, Label::Supported);
        let mut cfg = settings();
        cfg.enqueue = true;
        let first = s.recompute_labels(&cfg).unwrap();
        let find = |r: &LabelReport, id: &str| {
            r.labels.iter().find(|l| l.claim_id == id).cloned().unwrap()
        };
        assert_eq!(find(&first, &target.id).status, "needs_second_label");
        assert_eq!(find(&first, &other.id).status, "trusted");
        assert_eq!(first.enqueued, 1);
        let again = s.recompute_labels(&cfg).unwrap();
        assert_eq!(again.enqueued, 0);
        blind(&s, &target.id, &b.id, Label::Supported);
        let second = s.recompute_labels(&settings()).unwrap();
        assert_eq!(find(&second, &target.id).status, "trusted");
        assert_eq!(s.trusted_labels().unwrap().len(), 2);
    }

    #[test]
    fn a_single_active_labeller_can_loosen_with_one_blind_label() {
        let (_dir, s) = store();
        let base = seed(&s, "t-base", "api", "supported", "Base claim.");
        let target = seed(&s, "t-target", "api", "unsupported", "Target claim.");
        let a = s.labeller_for_principal("owner").unwrap();
        train(&s, &a.id, &base.id, 120);
        blind(&s, &target.id, &a.id, Label::Supported);
        let report = s.recompute_labels(&settings()).unwrap();
        assert_eq!(report.labels[0].status, "trusted");
        assert_eq!(report.labels[0].supported, Some(true));
        let capped = s.recompute_labels(&LabelSettings::default()).unwrap();
        assert_eq!(capped.labels[0].status, "pending");
    }

    #[test]
    fn frozen_claims_are_excluded_and_reliabilities_are_persisted() {
        let (_dir, s) = store();
        let base = seed(&s, "t-base", "api", "supported", "Base claim.");
        let frozen = seed(&s, "t-frozen", "api", "supported", "Frozen claim.");
        let a = s.labeller_for_principal("owner").unwrap();
        train(&s, &a.id, &base.id, 120);
        blind(&s, &frozen.id, &a.id, Label::Unsupported);
        let mut cfg = settings();
        cfg.exclude_hashes.insert(frozen.claim_hash.clone());
        let report = s.recompute_labels(&cfg).unwrap();
        assert_eq!(report.excluded, 1);
        assert!(s.trusted_labels().unwrap().is_empty());
        let weighted: i64 = s
            .read()
            .query_row(
                "SELECT weighted FROM labeller_reliability WHERE labeller_id = ?1",
                [&a.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(weighted, 1);
        let runs: i64 = s
            .read()
            .query_row("SELECT count(*) FROM label_runs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(runs, 1);
    }

    #[test]
    fn estimators_read_trusted_labels_and_inclusion_probabilities() {
        let (_dir, s) = store();
        let base = seed(&s, "t-base", "api", "supported", "Base claim.");
        let c = seed(&s, "t-c", "api", "supported", "Another claim.");
        let a = s.labeller_for_principal("owner").unwrap();
        train(&s, &a.id, &base.id, 120);
        blind(&s, &c.id, &a.id, Label::Unsupported);
        let report = s.recompute_labels(&settings()).unwrap();
        assert!(!report.estimates.is_empty());
        let units = s.estimator_units(None).unwrap();
        assert_eq!(units.len(), 2);
        let labelled = units.iter().filter(|u| u.label.is_some()).count();
        assert_eq!(labelled, 1);
        assert!(
            units
                .iter()
                .all(|u| u.inclusion > 0.0 && u.inclusion <= 1.0)
        );
    }

    fn hard_labeller(s: &Store, banded: bool) -> (String, ClaimRecord) {
        let base = seed(s, "t-base", "api", "supported", "Base claim.");
        let target = seed(s, "t-hard", "api", "supported", "Hard claim.");
        let a = s.labeller_for_principal("owner").unwrap();
        let band = |k: u8| banded.then_some(k);
        for _ in 0..400 {
            control_in_band(s, &a.id, &base.id, "supported", "correct", band(0));
            control_in_band(s, &a.id, &base.id, "unsupported", "correct", band(0));
        }
        for i in 0..20 {
            let outcome = if i < 14 { "correct" } else { "incorrect" };
            control_in_band(s, &a.id, &base.id, "supported", outcome, band(2));
            control_in_band(s, &a.id, &base.id, "unsupported", outcome, band(2));
        }
        blind(s, &target.id, &a.id, Label::Unsupported);
        (a.id, target)
    }

    #[test]
    fn a_labeller_who_is_weak_on_hard_controls_does_not_vouch_for_a_hard_claim() {
        let (_flat_dir, flat) = store();
        let (_, target) = hard_labeller(&flat, false);
        let report = flat.recompute_labels(&settings()).unwrap();
        let status = |r: &LabelReport, id: &str| {
            r.labels
                .iter()
                .find(|l| l.claim_id == id)
                .map(|l| l.status.clone())
                .unwrap()
        };
        assert_eq!(status(&report, &target.id), "trusted");
        assert!(report.labellers[0].bands.is_none());

        let (_banded_dir, banded) = store();
        let (_, target) = hard_labeller(&banded, true);
        let report = banded.recompute_labels(&settings()).unwrap();
        assert_eq!(status(&report, &target.id), "pending");
        let bands = report.labellers[0].bands.as_ref().unwrap();
        assert_eq!(bands.len(), 3);
        assert!(bands[0].weighted && !bands[2].weighted);
        assert!(bands[2].sensitivity_lo < bands[0].sensitivity_lo);
    }

    #[test]
    fn the_band_of_a_served_item_is_stored_and_counted() {
        let (_dir, s) = store();
        let base = seed(&s, "t-base", "api", "supported", "Base claim.");
        let a = s.labeller_for_principal("owner").unwrap();
        control_in_band(&s, &a.id, &base.id, "supported", "correct", Some(2));
        control_in_band(&s, &a.id, &base.id, "supported", "correct", Some(2));
        control_in_band(&s, &a.id, &base.id, "supported", "correct", None);
        let mut real = ReviewItemRow::new(&a.id, &base.id, LabelStream::Audit, json!({}));
        real.difficulty_band = Some(1);
        s.insert_review_item(&real).unwrap();
        let served = s.served_bands(&a.id).unwrap();
        assert_eq!(served.controls, [0, 0, 2]);
        assert_eq!(served.real, [0, 1, 0]);
        let stored = s.review_item(&real.id).unwrap().unwrap();
        assert_eq!(stored.difficulty_band, Some(1));
    }
}
