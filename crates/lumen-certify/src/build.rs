use std::collections::HashMap;

use lumen_verify::format::PassageInput;
use lumen_verify::{Report, Request};

use crate::binding::{Binding, sha256_hex};
use crate::error::CertifyError;
use crate::run::{
    Item, KEY_FORMAT, Key, KeyEntry, Run, RunDir, Tier, read_jsonl, write_json, write_jsonl,
};
use crate::sample::{LOOSEST, Planted};

const ORDER_SALT: u64 = 0x6c75_6d65_6e2d_6365;

#[derive(Debug, Clone)]
pub struct Built {
    pub run: Run,
    pub items: Vec<Item>,
    pub key: Key,
}

pub fn build(dir: &RunDir) -> Result<Built, CertifyError> {
    let mut run = dir.run()?;
    let requests = dir.requests()?;
    let reports: Vec<Report> = read_jsonl(&dir.path("reports.jsonl"))?;
    let binding = bind(&reports)?;
    let by_id: HashMap<&str, &Report> = reports
        .iter()
        .filter_map(|r| r.id.as_deref().map(|id| (id, r)))
        .collect();
    let planted: HashMap<&str, &Planted> = run
        .planted
        .iter()
        .map(|p| (p.request.as_str(), p))
        .collect();

    let mut kept = [0usize; 2];
    let mut drafts = Vec::new();
    for request in &requests {
        let request_id = request.id.clone().unwrap_or_default();
        let report = by_id
            .get(request_id.as_str())
            .ok_or_else(|| CertifyError::MissingReport(request_id.clone()))?;
        let entry = match planted.get(request_id.as_str()) {
            None => Some(Draft::Answer(
                report.sentences.iter().map(|s| s.support()).collect(),
            )),
            Some(planted) => control(planted, report, &run, &kept)?,
        };
        if let Some(entry) = entry {
            if let Draft::Control(tier, _) = entry {
                kept[tier.index()] += 1;
            }
            drafts.push((request, report, request_id, entry));
        }
    }

    let mut rng = fastrand::Rng::with_seed(run.seed ^ ORDER_SALT);
    rng.shuffle(&mut drafts);
    let mut items = Vec::with_capacity(drafts.len());
    let mut entries = Vec::with_capacity(drafts.len());
    for (position, (request, report, request_id, draft)) in drafts.into_iter().enumerate() {
        let id = item_id(run.seed, position);
        items.push(item(&id, request, report));
        entries.push(match draft {
            Draft::Answer(supports) => KeyEntry::Answer {
                id,
                request: request_id,
                supports,
            },
            Draft::Control(tier, planted) => KeyEntry::Control {
                id,
                request: request_id,
                tier,
                planted,
            },
        });
    }

    run.binding_sha256 = Some(binding.sha256());
    run.binding = Some(binding);
    run.controls = Some(kept);
    let key = Key {
        format: KEY_FORMAT.to_string(),
        entries,
    };
    write_jsonl(&dir.path("items.jsonl"), &items)?;
    write_json(&dir.path("key.json"), &key)?;
    write_json(&dir.path("run.json"), &run)?;
    Ok(Built { run, items, key })
}

enum Draft {
    Answer(Vec<Option<f64>>),
    Control(Tier, usize),
}

fn bind(reports: &[Report]) -> Result<Binding, CertifyError> {
    let mut reports = reports.iter();
    let first = reports.next().ok_or(CertifyError::NoReports)?;
    let mut binding = Binding::of(&first.verifier);
    for report in reports {
        binding
            .absorb(&Binding::of(&report.verifier))
            .map_err(|fields| CertifyError::BindingMismatch {
                id: report.id.clone().unwrap_or_default(),
                fields: fields.join(", "),
            })?;
    }
    Ok(binding)
}

fn control(
    planted: &Planted,
    report: &Report,
    run: &Run,
    kept: &[usize; 2],
) -> Result<Option<Draft>, CertifyError> {
    let sentence =
        report
            .sentences
            .get(planted.sentence)
            .ok_or_else(|| CertifyError::SentenceOutOfRange {
                item: planted.request.clone(),
                index: planted.sentence,
                sentences: report.sentences.len(),
            })?;
    if sentence.text != planted.text {
        return Err(CertifyError::PlantedMoved(planted.request.clone()));
    }
    let tier = planted.tier;
    let keep = match tier {
        Tier::Synthetic => true,
        Tier::Natural => {
            kept[tier.index()] < run.targets[tier.index()]
                && sentence.support().is_some_and(|v| v >= LOOSEST)
        }
    };
    Ok(keep.then_some(Draft::Control(tier, planted.sentence)))
}

fn item(id: &str, request: &Request, report: &Report) -> Item {
    Item {
        id: id.to_string(),
        question: request.question.clone().unwrap_or_default(),
        passages: request
            .passages
            .iter()
            .map(|p| match p {
                PassageInput::Text(text) => text.clone(),
                PassageInput::Passage(passage) => passage.text.clone(),
            })
            .collect(),
        sentences: report.sentences.iter().map(|s| s.text.clone()).collect(),
    }
}

fn item_id(seed: u64, position: usize) -> String {
    sha256_hex(format!("lumen-certify-item:{seed}:{position}").as_bytes())[..16].to_string()
}
