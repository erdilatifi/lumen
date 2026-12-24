use std::error::Error;
use std::path::Path;

use lumen_stats::corpus::{CorpusVerdict, Model, Reading, pilot_grid, standardize};
use lumen_stats::{
    Answer, ControlBatch, ControlTier, Plan, Sentence, Verdict, certify, cp_upper, miss_bound,
};
use serde::Deserialize;
use serde_json::{Value, json};

const BUDGET: usize = 50;
const CONTROLS: u64 = 100;
const RISK_LIMIT: f64 = 0.07;
const MIN_CERTIFIED_SHARE: f64 = 0.30;

#[derive(Deserialize)]
struct Row {
    split: String,
    contradicted: bool,
    passage: usize,
    order: Vec<usize>,
    flag_at: Option<usize>,
}

impl Row {
    fn flags(&self) -> impl Fn(usize) -> bool {
        let flagged = self.flag_at.map(|at| self.order[at]);
        move |passage| flagged == Some(passage)
    }
}

struct Claim {
    row: Row,
    own_score: f64,
    scores: Vec<f64>,
}

fn load(dir: &Path) -> Result<Vec<Claim>, Box<dyn Error>> {
    let rows: Vec<Row> = std::fs::read_to_string(dir.join("claims.scored.jsonl"))?
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    let matrix = std::fs::read(dir.join("scores.f32"))?;
    if rows.is_empty() || !matrix.len().is_multiple_of(4 * rows.len()) {
        return Err("the score matrix does not match the claims".into());
    }
    let width = matrix.len() / rows.len();
    rows.into_iter()
        .zip(matrix.chunks_exact(width))
        .map(|(row, bytes)| {
            let raw: Vec<f64> = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&b| f64::from(f32::from_le_bytes(b)))
                .collect();
            let scores = standardize(&raw)?;
            let own_score = *scores.get(row.passage).ok_or("no such passage")?;
            Ok(Claim {
                row,
                own_score,
                scores,
            })
        })
        .collect()
}

fn reading(model: Model, claim: &Claim) -> Result<Reading, Box<dyn Error>> {
    let found = model.reading(&claim.scores, BUDGET)?;
    if found.order() != claim.row.order {
        return Err("the reading order differs from the order that was checked".into());
    }
    Ok(found)
}

fn sentences(model: Model, claims: &[&Claim]) -> Result<Vec<Sentence>, Box<dyn Error>> {
    claims
        .iter()
        .map(|claim| {
            Ok(reading(model, claim)?
                .calibration_sentence(claim.row.flags(), claim.row.contradicted))
        })
        .collect()
}

fn share(part: usize, whole: usize) -> Option<f64> {
    (whole > 0).then_some(part as f64 / whole as f64)
}

fn contradicted<'a>(claims: impl Iterator<Item = &'a &'a Claim>) -> (usize, usize) {
    claims.fold((0, 0), |(wrong, all), c| {
        (wrong + usize::from(c.row.contradicted), all + 1)
    })
}

fn measure(claims: &[Claim]) -> Result<Value, Box<dyn Error>> {
    let split = |name: &str| claims.iter().filter(|c| c.row.split == name).collect();
    let pilot: Vec<&Claim> = split("pilot");
    let calibration: Vec<&Claim> = split("calibration");
    let test: Vec<&Claim> = split("test");
    let found: Vec<f64> = pilot
        .iter()
        .filter(|c| c.row.contradicted)
        .map(|c| c.own_score)
        .collect();
    let model = Model::fit(&found, pilot.len())?;
    let plan = Plan::certified();
    let tiers = ["synthetic", "natural"].map(|name| ControlTier {
        name: name.into(),
        batches: vec![ControlBatch {
            controls: CONTROLS,
            missed: 0,
            sentences: calibration.len().max(1000) as u64,
        }],
    });
    let miss = miss_bound(&tiers, plan.delta / 4.0)?.upper;
    let support: Vec<f64> = sentences(model, &pilot)?
        .iter()
        .map(|s| s.support)
        .collect();
    let grid = pilot_grid(plan, &support, calibration.len(), miss)?;

    let (all_wrong, all) = contradicted(test.iter());
    let unflagged = contradicted(test.iter().filter(|c| c.row.flag_at.is_none()));
    let to_budget = test
        .iter()
        .map(|c| c.row.flag_at.map_or(c.row.order.len(), |at| at + 1))
        .sum();
    let mut report = json!({
        "model": {"mu": model.mu(), "prior": model.prior()},
        "pilot": pilot.len(),
        "pilot_contradicted": found.len(),
        "calibration": calibration.len(),
        "test": all,
        "test_contradicted_share": share(all_wrong, all),
        "test_contradicted_share_with_no_flag": share(unflagged.0, unflagged.1),
        "test_reads_per_claim_to_the_budget": share(to_budget, test.len()),
        "grid": grid.as_ref().map(|g| g.points().to_vec()),
        "threshold": null,
        "rules": {"certified_threshold": false, "risk": false, "certified_share": false},
        "pass": false,
    });
    let Some(grid) = grid else {
        return Ok(report);
    };
    let answers: Vec<Answer> = sentences(model, &calibration)?
        .into_iter()
        .map(|sentence| Answer {
            sentences: vec![sentence],
        })
        .collect();
    let certificate = certify(plan, &grid, &answers, &tiers)?;
    report["calibration_steps"] = certificate
        .sequence
        .steps
        .iter()
        .map(|s| {
            json!({
                "threshold": s.threshold,
                "released": s.released,
                "errors": s.errors,
                "upper": s.upper,
                "passed": s.passed,
            })
        })
        .collect();
    let Verdict::Certified { step, .. } = certificate.verdict else {
        return Ok(report);
    };

    let (mut certified, mut wrong, mut reads, mut clean, mut clean_certified) = (0, 0, 0, 0, 0);
    for claim in &test {
        let verdict = reading(model, claim)?.check(step.threshold, claim.row.flags());
        let passed = matches!(verdict, CorpusVerdict::Certified { .. });
        reads += match verdict {
            CorpusVerdict::Certified { reads } | CorpusVerdict::Contradicted { reads, .. } => reads,
            CorpusVerdict::Undetermined => 0,
        };
        certified += usize::from(passed);
        wrong += usize::from(passed && claim.row.contradicted);
        clean += usize::from(!claim.row.contradicted);
        clean_certified += usize::from(passed && !claim.row.contradicted);
    }
    let upper = (certified > 0)
        .then(|| cp_upper(wrong as u64, certified as u64, plan.delta))
        .transpose()?;
    let risk = upper.is_some_and(|u| u <= RISK_LIMIT);
    let useful = share(clean_certified, clean).is_some_and(|s| s >= MIN_CERTIFIED_SHARE);
    report["threshold"] = json!(step.threshold);
    report["test_certified"] = json!(certified);
    report["test_certified_contradicted"] = json!(wrong);
    report["test_certified_contradicted_upper"] = json!(upper);
    report["test_not_contradicted_certified_share"] = json!(share(clean_certified, clean));
    report["test_reads_per_claim"] = json!(share(reads, test.len()));
    report["rules"] = json!({"certified_threshold": true, "risk": risk, "certified_share": useful});
    report["pass"] = json!(risk && useful);
    Ok(report)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, out] = args.as_slice() else {
        return Err("usage: corpus_certificate <scored-dir> <result.json>".into());
    };
    let report = measure(&load(Path::new(dir))?)?;
    std::fs::write(out, serde_json::to_string_pretty(&report)? + "\n")?;
    Ok(())
}
