use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::Subcommand;
use lumen_core::now_ms;
use lumen_stats::labels::{
    self, BANDS, BandCounts, BandData, ControlTally, Decision, Item, ItemContext, NoiseReference,
    Settings, Unit, Vote, total_inclusion,
};
use lumen_store::{AdapterExport, LabelSettings, Store, status_name};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(clap::Args)]
pub struct LabelsArgs {
    #[arg(long, default_value_t = labels::ACCEPT_THRESHOLD, help = "Acceptance threshold tau")]
    threshold: f64,
    #[arg(
        long,
        default_value_t = 0.9,
        help = "Population sensitivity of the Beta prior"
    )]
    prior_sensitivity: f64,
    #[arg(
        long,
        default_value_t = 0.9,
        help = "Population specificity of the Beta prior"
    )]
    prior_specificity: f64,
    #[arg(long, default_value_t = 10.0, help = "Prior strength kappa")]
    strength: f64,
    #[arg(
        long,
        default_value_t = 0.2,
        help = "Re-review a label whose class has less than this probability"
    )]
    rereview: f64,
    #[arg(
        long,
        default_value_t = 0.05,
        help = "Error level of the reviewer miss bound"
    )]
    miss_delta: f64,
    #[arg(
        long,
        help = "A file with one claim hash per line to keep out of trusted labels"
    )]
    exclude_hashes: Option<PathBuf>,
    #[arg(
        long,
        help = "Send re-review, second-label and adjudication claims to the review queue"
    )]
    enqueue: bool,
    #[arg(long, help = "Include every claim's status in the report")]
    detail: bool,
}

#[derive(Subcommand)]
pub enum ShadowAction {
    #[command(
        about = "Point the shadow at a backend directory under <models>/backends, or onnx:<dir>",
        long_about = "Point the shadow at a candidate adapter backend. lumen serve then scores each new claim of the shipped checker with both on the same evidence, records the candidate's verdict without showing it, and puts claims where they differ first in the review queue. Served verdicts do not change. The backend's weights are pinned by the onnx_sha256 of its backend.json. An adapter trained on a larger tier is taken only if its base is installed, its resident memory fits this profile, a latency probe passes and --gate-report names a passing report made here, outside the backend directory; otherwise it is refused with base_missing, memory, latency or gate. Exit codes: 0 done, 2 input error."
    )]
    Set {
        #[arg(help = "A backend name or onnx:<dir>")]
        backend: String,
        #[arg(
            long,
            help = "This machine's own gate report, needed for an adapter trained on a larger tier"
        )]
        gate_report: Option<PathBuf>,
    },
    #[command(about = "Stop shadow scoring")]
    Clear,
    #[command(
        about = "Claims scored, disagreement rate and labelled outcomes of the flips, as JSON"
    )]
    Report,
}

#[derive(Subcommand)]
pub enum LearnAction {
    #[command(
        about = "Recompute labeller reliabilities and trusted labels from the local judgements",
        long_about = "Recompute labeller reliabilities and trusted labels from the local judgements, and print the report as JSON.

Blind and adjudication labels of non-control claims are the votes; planted controls only anchor each labeller's reliability and are never claim labels. A claim is trusted at a pessimistic posterior of 0.95 or more (or 0.05 or less); a supported label that would loosen a not-supported verdict needs two independent blind labels once two labellers are active. Reliabilities, claim statuses and the run summary are stored in the database. Exit codes: 0 done, 2 input error."
    )]
    Labels(LabelsArgs),
    #[command(
        about = "Fit the label model on a JSON input without a database",
        long_about = "Fit the label model on a JSON input without a database, and print the result as JSON.

INPUT is {\"items\": [{\"group\", \"audit\", \"champion_supported\", \"excluded\"}], \"votes\": [{\"item\", \"labeller\", \"supported\", \"blind\"}], \"controls\": [{\"tp\", \"fn\", \"tn\", \"fp\", \"natural\"}]} with one controls entry per labeller; optional keys are prior {sensitivity, specificity, strength}, threshold, rereview, miss_delta, pessimism, max_iterations and reference {negatives, missed, sentences}. Exit codes: 0 done, 2 input error."
    )]
    Fit {
        #[arg(help = "A JSON file, or - for stdin")]
        input: String,
    },
    #[command(
        about = "Run the L1 calibration recipe on a JSON input without a database",
        long_about = "Run the per-collection calibration, certified cut, drift control and gate recipe on a JSON input without a database, and print the result as JSON.

INPUT is {\"calls\": [{\"settings\": {\"global_cut\"}, \"champion\", \"start\", \"queries_used\", \"train\", \"holdout\", \"stream\", \"global\", \"unlabelled\", \"probes\"}]}. Claim rows are [score, shipped_supported, label] with 0 or 1 for the last two. Exit codes: 0 done, 2 input error."
    )]
    Calibrate {
        #[arg(help = "A JSON file, or - for stdin")]
        input: String,
    },
    #[command(
        about = "Fit, replay-gate and apply the retrieval re-ranker on JSON without a database",
        long_about = "Fit the pairwise logistic re-ranker on logged retrieval features, replay the holdout queries, and rank further queries, all from JSON.\n\nINPUT is {\"calls\": [{\"train\": [Q], \"holdout\": [Q], \"rank\": [Q], \"champion\": [7 weights], \"query\": n}]}, where n is the holdout query index that seeds the Thresholdout read of the replay (default 0), and Q is {\"candidates\": [{\"base\", \"x\": [dense, bm25, rank, cross, support, age, affinity], \"position\", \"explored\", \"pair\", \"swapped\"}], \"judged\": [{\"candidate\", \"relevant\", \"weight\"}], \"clicks\": [candidate], \"context\": k}. Each result has weights, propensities, train_pairs, replay (pair-order gain read through Thresholdout, plus the recall of confirmed evidence) and one ranking per rank query. Exit codes: 0 done, 2 input error."
    )]
    Rerank {
        #[arg(help = "A JSON file, or - for stdin")]
        input: String,
    },
    #[command(
        about = "Cap every labeller's share of the label weight in a training or gate set, on JSON",
        long_about = "Keep no labeller above 25% of the weight of a training or gate set, and print what stays as JSON. With fewer than four labellers the limit is an equal share, 1/k.\n\nINPUT is {\"items\": [{\"weight\", \"labellers\", \"order\", \"fixed\"}]}: the weight of each item, the labellers who carry it (its weight splits equally among them), the order in which the surplus goes (highest first) and whether it can never be dropped. The result has keep, limit, labellers, dropped and max_share. Exit codes: 0 done, 2 input error."
    )]
    Cap {
        #[arg(help = "A JSON file, or - for stdin")]
        input: String,
    },
    #[command(
        about = "Run the memory and error-routing rules on JSON",
        long_about = "Run the episodic-memory rules and the error-routing table on JSON and print the result.\n\nINPUT is {\"entries\": [{\"entry\": {\"supported\", \"supporting_blind\", \"pessimistic\"}, \"shipped_supported\", \"active_labellers\"}], \"routes\": [{\"label_supported\", \"shipped_supported\", \"shown\", \"several_claims\", \"near_threshold\"}], \"gates\": [[true, false]]}. Each gate is the serving gate over audited memory flips in label order, true where the remembered verdict was right. Exit codes: 0 done, 2 input error."
    )]
    Memory {
        #[arg(help = "A JSON file, or - for stdin")]
        input: String,
    },
    #[command(
        about = "Run one consolidation now: labels, calibration, near memory, routing, contradictions, probes, gates"
    )]
    Consolidate,
    #[command(
        about = "Recompute labels, then update each collection's calibration, cut and re-ranker",
        long_about = "Recompute trusted labels, then run the calibration, certified cut and drift recipe for every collection, fit and gate a retrieval re-ranker per collection, and move the champion pointers. The report is printed as JSON: {\"calibration\": [...], \"reranker\": [{\"scope\", \"report\"}]}. Exit codes: 0 done, 2 input error."
    )]
    Update,
    #[command(
        about = "Write the trusted labels an adapter may train on, as JSONL",
        long_about = "Write the trusted labels an adapter may train on as JSONL, one {claim_id, collection_id, claim, premise, supported, label, weight, created_at} object per line, where label is the label-model posterior of supported on the trusted side and weight is |2 label - 1|, and print the counts as JSON. The premise is the evidence the checker saw. Claims in a holdout, errors routed away from the checker and claims without stored evidence are left out. The deployment must have opted in with LUMEN_LEARNING_ADAPTER, and training needs 500 labels, 100 per class, and kappa 0.60 when more than one person labels. The file holds local text and must not leave the machine. Exit codes: 0 done, 2 input error or conditions not met."
    )]
    Export {
        #[arg(help = "The JSONL file to write")]
        out: PathBuf,
        #[arg(
            long,
            help = "Write the file even when the training conditions do not hold"
        )]
        allow_ineligible: bool,
    },
    #[command(
        about = "Run a candidate verifier adapter beside the shipped checker (design 7, gate G5)"
    )]
    Shadow {
        #[command(subcommand)]
        action: ShadowAction,
    },
    #[command(
        about = "Stage a learning recipe as the challenger, or list the stored recipes",
        long_about = "Stage a lumen-recipe/1 file as the challenger to the recipe the learning loop runs with, or list the stored recipes.\n\nThe challenger changes nothing until it has shadowed for 200 new claims or 14 days and passed every gate at the next consolidation or `lumen learn update`. Exit codes: 0 done, 2 input error or a refused file."
    )]
    Recipe {
        #[arg(help = "A recipe file to stage; without it, the stored recipes are listed")]
        file: Option<PathBuf>,
        #[arg(long, help = "Stage the recipe's best entry for one domain family")]
        domain: Option<String>,
    },
    #[command(
        about = "Promote the shadowed adapter to the served checker if every gate passes",
        long_about = "Run G1 to G5 on the adapter that `lumen learn shadow set` points at and, when all pass, move the verifier champion pointer to it. G1 and G2 are read from GATE_REPORT, the JSON `lumen-lab learn gate` wrote for this candidate on the serving machine; G5 needs 500 shadowed claims or 14 days and no loss on labelled flips; G3 and G4 score the holdout claims with both checkers and spend one Thresholdout query per holdout. A rejected adapter stays in shadow. Exit codes: 0 done (the report says whether it was promoted), 2 input error."
    )]
    PromoteAdapter {
        #[arg(help = "The gate report JSON of `lumen-lab learn gate`")]
        gate_report: PathBuf,
    },
    #[command(
        about = "Delete one trace with its claims, judgements and signals",
        long_about = "Delete one trace and everything that hangs on it: its claims, judgements, review items, labels, signals, retrieval features and probes. Artefacts created after the earliest label on those claims are flagged: a champion among them is revoked at once, so the loop falls back to the shipped values and the next consolidation retrains without the deleted labels. A learn event names what was flagged. Exit codes: 0 done, 2 unknown trace."
    )]
    Forget {
        #[arg(help = "The trace id")]
        trace: String,
    },
    #[command(
        about = "Remove a labeller's principal without losing the reliabilities",
        long_about = "Set the principal of one labeller (by id or by principal) to null and clear it from the claims it asked, so the labels keep their weight and nobody can be linked to them. Exit codes: 0 done, 2 unknown labeller."
    )]
    Anonymise {
        #[arg(help = "The labeller id or principal")]
        labeller: String,
    },
    #[command(about = "Each collection's shipped and champion cut, risk interval and alarms")]
    Status,
    #[command(about = "Stored artefacts with their gate reports, and recent learning events")]
    Artefacts,
    #[command(
        about = "Count what went wrong on this deployment, without any text",
        long_about = "Count disagreements by routing target, rejected claims by trusted label and abstentions by reason, and print them as JSON. The database is opened read-only and the output holds integers only. routed counts a disagreement once per target, so it can sum to more than disagreements. The counts come from several reads, so a report taken while lumen serve writes can mix two moments. Exit codes: 0 done, 2 input error."
    )]
    Failures {
        #[arg(long, help = "Count one collection only, by id")]
        collection: Option<String>,
    },
    #[command(
        about = "Horvitz-Thompson and active-inference estimates from JSONL units",
        long_about = "Horvitz-Thompson and active-inference estimates from JSONL units, printed as JSON.

Each line is {\"audit_p\", \"active_p\", \"audit_drawn\", \"active_drawn\", \"label\", \"prediction\"}; label is the trusted 0 or 1 label when the claim was drawn and judged, prediction is the model's support probability. audit_only uses the audit draw alone; active_inference uses both draws with the total inclusion probability. Exit codes: 0 done, 2 input error."
    )]
    Estimate {
        #[arg(help = "A JSONL file, or - for stdin")]
        units: String,
        #[arg(long, default_value_t = 0.95, help = "Confidence level")]
        level: f64,
    },
}

#[derive(Deserialize)]
struct ItemIn {
    #[serde(default)]
    group: usize,
    #[serde(default)]
    audit: bool,
    champion_supported: Option<bool>,
    #[serde(default)]
    excluded: bool,
    #[serde(default)]
    band: Option<usize>,
}

#[derive(Deserialize)]
struct VoteIn {
    item: usize,
    labeller: usize,
    supported: bool,
    #[serde(default = "yes")]
    blind: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
struct ControlIn {
    #[serde(default)]
    tp: u64,
    #[serde(default, rename = "fn")]
    fn_: u64,
    #[serde(default)]
    tn: u64,
    #[serde(default)]
    fp: u64,
    #[serde(default)]
    natural: u64,
    #[serde(default)]
    bands: Vec<BandIn>,
}

#[derive(Deserialize)]
struct BandIn {
    #[serde(default)]
    tp: u64,
    #[serde(default, rename = "fn")]
    fn_: u64,
    #[serde(default)]
    tn: u64,
    #[serde(default)]
    fp: u64,
}

#[derive(Deserialize)]
struct PriorIn {
    sensitivity: Option<f64>,
    specificity: Option<f64>,
    strength: Option<f64>,
    band_strength: Option<f64>,
}

#[derive(Deserialize)]
struct ReferenceIn {
    negatives: u64,
    missed: u64,
    sentences: u64,
}

#[derive(Deserialize)]
struct FitInput {
    items: Vec<ItemIn>,
    #[serde(default)]
    votes: Vec<VoteIn>,
    controls: Vec<ControlIn>,
    prior: Option<PriorIn>,
    threshold: Option<f64>,
    rereview: Option<f64>,
    miss_delta: Option<f64>,
    pessimism: Option<f64>,
    max_iterations: Option<usize>,
    reference: Option<ReferenceIn>,
}

#[derive(Deserialize)]
struct UnitIn {
    audit_p: f64,
    #[serde(default)]
    active_p: f64,
    #[serde(default)]
    audit_drawn: bool,
    #[serde(default)]
    active_drawn: bool,
    label: Option<f64>,
    prediction: f64,
}

fn read(path: &str) -> Result<String> {
    if path == "-" {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut text)?;
        Ok(text)
    } else {
        std::fs::read_to_string(path).with_context(|| path.to_string())
    }
}

fn decision_json(d: Decision) -> Value {
    match d {
        Decision::Trusted { supported } => {
            json!({"status": status_name(d), "supported": supported})
        }
        _ => json!({"status": status_name(d), "supported": null}),
    }
}

const MIN_LABELS: usize = 500;
const MIN_PER_CLASS: usize = 100;
const MIN_KAPPA: f64 = 0.60;

fn shortfall(export: &AdapterExport) -> Option<String> {
    let c = &export.counts;
    let labels = export.examples.len();
    if labels < MIN_LABELS || c.supported < MIN_PER_CLASS || c.not_supported < MIN_PER_CLASS {
        return Some(format!(
            "{labels} usable labels ({} supported, {} not); training needs {MIN_LABELS}, {MIN_PER_CLASS} per class",
            c.supported, c.not_supported
        ));
    }
    if export.team && export.kappa.is_none_or(|k| k < MIN_KAPPA) {
        return Some(format!("labeller agreement is below kappa {MIN_KAPPA}"));
    }
    None
}

pub async fn shadow(store: &Store, models: &Path, action: ShadowAction) -> anyhow::Result<Value> {
    match action {
        ShadowAction::Set {
            backend,
            gate_report,
        } => {
            let report = match gate_report {
                Some(path) => Some(serde_json::from_str::<Value>(
                    &std::fs::read_to_string(&path).with_context(|| path.display().to_string())?,
                )?),
                None => None,
            };
            let system = lumen_models::system();
            let probe = async {
                let verifier = lumen_models::load_verifier(&backend, models)
                    .await
                    .map_err(|e| eprintln!("{e}"))
                    .ok()?;
                lumen_server::serving::probe(verifier.as_ref())
            };
            let id = lumen_server::serving::admit_shadow(
                store,
                &lumen_server::serving::Admission {
                    backend: &backend,
                    models_dir: models,
                    profile: system.profile,
                    latency_budget_ms: system.settings.latency_budget_ms,
                    floor_report: report.as_ref(),
                },
                probe,
                now_ms(),
            )
            .await?;
            Ok(serde_json::json!({ "artefact": id, "backend": backend }))
        }
        ShadowAction::Clear => Ok(serde_json::json!({ "cleared": store.clear_shadow(now_ms())? })),
        ShadowAction::Report => Ok(serde_json::to_value(store.shadow_report(now_ms())?)?),
    }
}

pub fn export(
    store: &Store,
    out: &std::path::Path,
    opted_in: bool,
    allow_ineligible: bool,
) -> Result<Value> {
    anyhow::ensure!(
        opted_in,
        "local model training is off; set LUMEN_LEARNING_ADAPTER=1 to opt in"
    );
    let export = store.adapter_examples()?;
    let short = shortfall(&export);
    if let Some(why) = &short {
        anyhow::ensure!(allow_ineligible, "{why}");
    }
    let mut text = String::new();
    for example in &export.examples {
        text.push_str(&serde_json::to_string(example)?);
        text.push('\n');
    }
    store.record_adapter_export(
        &lumen_certify::sha256_hex(text.as_bytes()),
        &export.examples,
        lumen_core::now_ms(),
    )?;
    std::fs::write(out, text).with_context(|| out.display().to_string())?;
    let mut report = serde_json::to_value(&export)?;
    report["examples"] = json!(export.examples.len());
    report["eligible"] = json!(short.is_none());
    Ok(report)
}

pub fn recipe(store: &Store, file: Option<&Path>, domain: Option<&str>) -> Result<Value> {
    if let Some(path) = file {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        let document: Value = serde_json::from_str(&text).context("the recipe is not JSON")?;
        let id = store.stage_recipe(&document, domain, lumen_core::now_ms())?;
        return Ok(json!({ "staged": id }));
    }
    Ok(json!({ "champion": store.champion_recipe()?, "recipes": store.recipes()? }))
}

pub fn calibrate(path: &str) -> Result<Value> {
    crate::learn_engine::calibrate(&read(path)?)
}

pub fn rerank(path: &str) -> Result<Value> {
    crate::learn_engine::rerank(&read(path)?)
}

pub fn cap(path: &str) -> Result<Value> {
    crate::learn_engine::cap(&read(path)?)
}

pub fn memory(path: &str) -> Result<Value> {
    crate::learn_engine::memory(&read(path)?)
}

pub fn fit(path: &str) -> Result<Value> {
    let input: FitInput =
        serde_json::from_str(&read(path)?).context("input is not valid JSON for `learn fit`")?;
    let mut settings = Settings::default();
    if let Some(p) = input.prior {
        settings.fit.prior.sensitivity = p.sensitivity.unwrap_or(settings.fit.prior.sensitivity);
        settings.fit.prior.specificity = p.specificity.unwrap_or(settings.fit.prior.specificity);
        settings.fit.prior.strength = p.strength.unwrap_or(settings.fit.prior.strength);
        settings.fit.band_strength = p.band_strength.unwrap_or(settings.fit.band_strength);
    }
    settings.threshold = input.threshold.unwrap_or(settings.threshold);
    settings.rereview = input.rereview.unwrap_or(settings.rereview);
    settings.miss_delta = input.miss_delta.unwrap_or(settings.miss_delta);
    settings.fit.pessimism = input.pessimism.unwrap_or(settings.fit.pessimism);
    settings.fit.max_iterations = input.max_iterations.unwrap_or(settings.fit.max_iterations);
    settings.reference = input.reference.map(|r| NoiseReference {
        negatives: r.negatives,
        missed: r.missed,
        sentences: r.sentences,
    });
    let items: Vec<Item> = input
        .items
        .iter()
        .map(|i| Item {
            group: i.group,
            audit: i.audit,
        })
        .collect();
    let context: Vec<ItemContext> = input
        .items
        .iter()
        .map(|i| ItemContext {
            champion_supported: i.champion_supported,
            excluded: i.excluded,
        })
        .collect();
    let votes: Vec<Vote> = input
        .votes
        .iter()
        .map(|v| Vote {
            item: v.item,
            labeller: v.labeller,
            supported: v.supported,
            blind: v.blind,
        })
        .collect();
    let band_counts: Vec<[BandCounts; BANDS]> = input
        .controls
        .iter()
        .map(|c| {
            if c.bands.len() > BANDS {
                anyhow::bail!("controls[].bands has at most {BANDS} entries");
            }
            let mut row = [BandCounts::default(); BANDS];
            for (slot, b) in row.iter_mut().zip(&c.bands) {
                *slot = BandCounts {
                    true_positive: b.tp,
                    false_negative: b.fn_,
                    true_negative: b.tn,
                    false_positive: b.fp,
                };
            }
            Ok(row)
        })
        .collect::<Result<_>>()?;
    let controls: Vec<ControlTally> = input
        .controls
        .iter()
        .zip(&band_counts)
        .map(|(c, bands)| {
            let totals_given = c.tp + c.fn_ + c.tn + c.fp > 0;
            let sum = |pick: fn(&BandCounts) -> u64| bands.iter().map(pick).sum::<u64>();
            ControlTally {
                true_positive: if totals_given {
                    c.tp
                } else {
                    sum(|b| b.true_positive)
                },
                false_negative: if totals_given {
                    c.fn_
                } else {
                    sum(|b| b.false_negative)
                },
                true_negative: if totals_given {
                    c.tn
                } else {
                    sum(|b| b.true_negative)
                },
                false_positive: if totals_given {
                    c.fp
                } else {
                    sum(|b| b.false_positive)
                },
                natural: c.natural,
            }
        })
        .collect();
    let band_data = input
        .items
        .iter()
        .any(|i| i.band.is_some())
        .then(|| BandData {
            item_bands: input.items.iter().map(|i| i.band).collect(),
            controls: band_counts,
        });
    let a = labels::analyse_with_bands(
        &items,
        &context,
        &votes,
        &controls,
        band_data.as_ref(),
        &settings,
    )?;
    let reliability: Vec<Value> = a
        .model
        .reliability
        .iter()
        .map(|r| {
            let mut row = json!({
                "sensitivity": r.sensitivity, "specificity": r.specificity,
                "sensitivity_lo": r.sensitivity_lo, "specificity_lo": r.specificity_lo,
                "weight_sensitivity": r.weight_sensitivity, "weight_specificity": r.weight_specificity,
                "controls": r.controls, "votes": r.votes, "weighted": r.weighted,
            });
            if let Some(bands) = &r.bands {
                row["bands"] = bands
                    .iter()
                    .map(|b| {
                        json!({
                            "sensitivity": b.sensitivity, "specificity": b.specificity,
                            "sensitivity_lo": b.sensitivity_lo, "specificity_lo": b.specificity_lo,
                            "weight_sensitivity": b.weight_sensitivity,
                            "weight_specificity": b.weight_specificity,
                            "controls": b.controls, "weighted": b.weighted,
                        })
                    })
                    .collect();
            }
            row
        })
        .collect();
    let miss = match &a.miss_bound {
        Ok(m) => json!({"upper": m.upper, "binding_tier": m.binding_tier, "error": null}),
        Err(e) => json!({"upper": null, "binding_tier": null, "error": e.to_string()}),
    };
    let mut out = json!({
        "reliability": reliability,
        "prevalence": a.model.prevalence,
        "posterior": a.model.posterior,
        "pessimistic": a.model.pessimistic,
        "decisions": a.decisions.iter().map(|d| decision_json(*d)).collect::<Vec<_>>(),
        "agreement": {
            "doubly_labelled": a.agreement.doubly_labelled,
            "labellers": a.agreement.labellers,
            "kappa": a.agreement.kappa,
            "alpha": a.agreement.alpha,
            "adapter_training_permitted": a.agreement.permits_adapter_training(),
        },
        "miss_bound": miss,
        "rereview": a.rereview,
        "iterations": a.model.iterations,
        "converged": a.model.converged,
        "single_labeller": a.model.single_labeller,
        "active_labellers": a.model.active_labellers,
    });
    if a.model.banded {
        out["banded"] = json!(true);
    }
    Ok(out)
}

pub fn estimate(path: &str, level: f64) -> Result<Value> {
    let text = read(path)?;
    let rows: Vec<UnitIn> = text
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(i, line)| serde_json::from_str(line).with_context(|| format!("line {}", i + 1)))
        .collect::<Result<_>>()?;
    let audit: Vec<Unit> = rows
        .iter()
        .map(|r| Unit {
            inclusion: r.audit_p,
            drawn: r.audit_drawn,
            label: r.label,
            prediction: r.prediction,
        })
        .collect();
    let active: Vec<Unit> = rows
        .iter()
        .map(|r| Unit {
            inclusion: total_inclusion(r.audit_p, r.active_p),
            drawn: r.audit_drawn || r.active_drawn,
            label: r.label,
            prediction: r.prediction,
        })
        .collect();
    let render = |e: labels::Estimate| {
        json!({
            "estimate": e.estimate, "std_error": e.std_error, "lower": e.lower, "upper": e.upper,
            "population": e.population, "drawn": e.drawn, "labelled": e.labelled,
        })
    };
    Ok(json!({
        "audit_only": render(labels::horvitz_thompson(&audit, level)?),
        "active_inference": render(labels::active_inference(&active, level)?),
    }))
}

pub fn labels_report(store: &Store, args: &LabelsArgs) -> Result<Value> {
    let mut settings = LabelSettings::default();
    settings.stats.threshold = args.threshold;
    settings.stats.fit.prior.sensitivity = args.prior_sensitivity;
    settings.stats.fit.prior.specificity = args.prior_specificity;
    settings.stats.fit.prior.strength = args.strength;
    settings.stats.rereview = args.rereview;
    settings.stats.miss_delta = args.miss_delta;
    settings.enqueue = args.enqueue;
    if let Some(path) = &args.exclude_hashes {
        settings.exclude_hashes = std::fs::read_to_string(path)
            .with_context(|| path.display().to_string())?
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect::<HashSet<_>>();
    }
    let mut report = store.recompute_labels(&settings)?;
    if !args.detail {
        report.labels.clear();
    }
    Ok(serde_json::to_value(report)?)
}

pub fn failures(db: &Path, collection: Option<&str>) -> Result<Value> {
    anyhow::ensure!(db.is_file(), "no database at {}", db.display());
    let store = Store::open_read_only(db)?;
    Ok(serde_json::to_value(store.failure_counts(collection)?)?)
}

pub fn print(result: Result<Value>) -> Result<()> {
    match result {
        Ok(body) => {
            println!("{body}");
            Ok(())
        }
        Err(e) => {
            eprintln!("error: {e:#}");
            std::process::exit(i32::from(crate::verify::INPUT_ERROR));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_needs_the_opt_in_and_the_conditions() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let out = dir.path().join("labels.jsonl");
        assert!(export(&store, &out, false, true).is_err());
        assert!(export(&store, &out, true, false).is_err());
        assert!(!out.exists());
        let report = export(&store, &out, true, true).unwrap();
        assert_eq!(report["eligible"], false);
        let data = lumen_models::sha256_file(&out).unwrap();
        store
            .set_shadow("cand", "abc", "base", Some(&data), 1)
            .unwrap();
        assert_eq!(std::fs::read_to_string(out).unwrap(), "");
    }
}
