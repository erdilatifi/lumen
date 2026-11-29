use lumen_verify::format::{Options, PassageInput};
use lumen_verify::{Report, Request};
use serde::{Deserialize, Serialize};

use crate::controls::{control_count, edit};
use crate::error::CertifyError;
use crate::run::{NaturalLine, Preset, RUN_FORMAT, Run, Source, Tier};

pub const LOOSEST: f64 = 0.05;
const DEFAULT_RELEASE_SHARE: f64 = 0.5;
const DEFAULT_ASSUMED_MISS: f64 = 0.05;
const NATURAL_SURPLUS: usize = 3;

#[derive(Debug, Clone)]
pub struct Sampling {
    pub preset: Preset,
    pub seed: u64,
    pub answers: Option<usize>,
    pub assurance: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub request: Request,
    pub report: Report,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Planted {
    pub request: String,
    pub tier: Tier,
    pub sentence: usize,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Sampled {
    pub run: Run,
    pub requests: Vec<Request>,
}

pub fn default_answers(preset: &Preset) -> Result<usize, CertifyError> {
    let size = preset
        .plan()?
        .sample_size(DEFAULT_RELEASE_SHARE, 0, DEFAULT_ASSUMED_MISS)?;
    Ok(size as usize)
}

pub fn sample(
    sampling: &Sampling,
    mut candidates: Vec<Candidate>,
    naturals: Vec<NaturalLine>,
    source: Source,
    natural_source: Option<Source>,
) -> Result<Sampled, CertifyError> {
    let need = match sampling.answers {
        Some(n) => n,
        None => default_answers(&sampling.preset)?,
    };
    if candidates.len() < need {
        return Err(CertifyError::TooFewCandidates {
            have: candidates.len(),
            need,
        });
    }
    let mut rng = fastrand::Rng::with_seed(sampling.seed);
    rng.shuffle(&mut candidates);
    let share = 0.10 + 0.10 * rng.f64();
    let total = control_count(need, share);
    let natural_target = if naturals.is_empty() { 0 } else { total / 2 };
    let synthetic_target = total - natural_target;

    let mut drawn = candidates.into_iter();
    let answers: Vec<Candidate> = drawn.by_ref().take(need).collect();
    let donors: Vec<Candidate> = drawn.take(need).collect();

    let mut requests = Vec::new();
    for (i, answer) in answers.iter().enumerate() {
        requests.push(prepare(
            answer.request.clone(),
            format!("answer-{i}"),
            sampling,
        ));
    }
    let mut planted = Vec::new();
    for (i, donor) in donors.iter().enumerate() {
        if planted.len() == synthetic_target {
            break;
        }
        if let Some((request, sentence, text)) = synthetic(donor, sampling, i) {
            planted.push(Planted {
                request: request.id.clone().unwrap_or_default(),
                tier: Tier::Synthetic,
                sentence,
                text,
            });
            requests.push(request);
        }
    }
    let mut naturals = naturals;
    rng.shuffle(&mut naturals);
    let mut natural_added = 0;
    for (i, line) in naturals.iter().enumerate() {
        if natural_added == NATURAL_SURPLUS * natural_target {
            break;
        }
        if line.unsupported.is_empty() {
            continue;
        }
        let index = line.unsupported[rng.usize(..line.unsupported.len())];
        let Some(text) = line.sentences.get(index) else {
            return Err(CertifyError::SentenceOutOfRange {
                item: format!("natural line {}", i + 1),
                index,
                sentences: line.sentences.len(),
            });
        };
        let request = natural(line, sampling, i);
        planted.push(Planted {
            request: request.id.clone().unwrap_or_default(),
            tier: Tier::Natural,
            sentence: index,
            text: text.clone(),
        });
        requests.push(request);
        natural_added += 1;
    }

    let run = Run {
        format: RUN_FORMAT.to_string(),
        preset: sampling.preset.clone(),
        seed: sampling.seed,
        control_share: share,
        source,
        natural: natural_source,
        assurance: sampling.assurance.clone(),
        answers: answers.len(),
        donors: donors.len(),
        naturals: natural_added,
        targets: [synthetic_target, natural_target],
        planted,
        binding: None,
        binding_sha256: None,
        controls: None,
    };
    Ok(Sampled { run, requests })
}

fn prepare(mut request: Request, id: String, sampling: &Sampling) -> Request {
    request.id = Some(id);
    if sampling.assurance.is_some() {
        request.options.assurance = sampling.assurance.clone();
    }
    if request.is_exact() {
        request.answer_sentences = None;
    }
    request
}

fn synthetic(donor: &Candidate, sampling: &Sampling, i: usize) -> Option<(Request, usize, String)> {
    let mut sentences: Vec<String> = donor
        .report
        .sentences
        .iter()
        .map(|s| s.text.clone())
        .collect();
    let (index, changed) = donor
        .report
        .sentences
        .iter()
        .enumerate()
        .find_map(|(index, s)| {
            let released = s.support().is_some_and(|v| v >= LOOSEST);
            released
                .then(|| edit(&s.text))
                .flatten()
                .map(|changed| (index, changed))
        })?;
    sentences[index] = changed.clone();
    let request = compose(
        format!("synthetic-{i}"),
        donor.request.question.clone(),
        donor.request.passages.clone(),
        &sentences,
        sampling,
    );
    Some((request, index, changed))
}

fn natural(line: &NaturalLine, sampling: &Sampling, i: usize) -> Request {
    compose(
        format!("natural-{i}"),
        Some(line.question.clone()),
        line.passages
            .iter()
            .cloned()
            .map(PassageInput::Text)
            .collect(),
        &line.sentences,
        sampling,
    )
}

fn compose(
    id: String,
    question: Option<String>,
    passages: Vec<PassageInput>,
    sentences: &[String],
    sampling: &Sampling,
) -> Request {
    let mut answer = String::new();
    let mut spans = Vec::with_capacity(sentences.len());
    for sentence in sentences {
        if !answer.is_empty() {
            answer.push(' ');
        }
        let start = answer.chars().count();
        answer.push_str(sentence);
        spans.push([start, answer.chars().count()]);
    }
    let exact = sampling.assurance.as_deref() == Some("exact");
    Request {
        format: lumen_verify::FORMAT.to_string(),
        id: Some(id),
        question,
        answer,
        passages,
        answer_sentences: (!exact).then_some(spans),
        citations: Vec::new(),
        options: Options {
            assurance: sampling.assurance.clone(),
            ..Options::default()
        },
    }
}
