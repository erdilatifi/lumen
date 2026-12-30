use std::borrow::Cow;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::Instant;

use lumen_core::traits::{
    EmbedKind, Embedder, ReadSpan, Reader, Reranker, TagSpan, Tuning, Verifier, normalize,
};
use lumen_core::{Error, Result};

use crate::backend::{BackendRecord, Input, MIN_PREMISE_TOKENS, Output};
use crate::cpu::{OrtPool, cpu_budget, ort_pool};
use crate::tagger::{Tagger, Token, Window};
use ort::environment::{Environment, GlobalThreadPoolOptions};
use ort::session::{Session, SessionInputValue};
use ort::value::Tensor;
use tokenizers::{EncodeInput, Encoding, PaddingParams, Tokenizer, TruncationParams};

const MAX_LEN: usize = 512;
const BATCH_TOKENS: usize = 4096;

fn session_threads() -> usize {
    std::env::var("LUMEN_ONNX_THREADS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get() / 2))
        .clamp(1, 16)
}

pub fn execution_providers() -> Vec<String> {
    let api = ort::api();
    let mut names: *mut *mut std::ffi::c_char = std::ptr::null_mut();
    let mut count: std::ffi::c_int = 0;
    let status = unsafe { (api.GetAvailableProviders)(&mut names, &mut count) };
    if !status.0.is_null() {
        unsafe { (api.ReleaseStatus)(status.0) };
        return Vec::new();
    }
    if names.is_null() {
        return Vec::new();
    }
    let len = usize::try_from(count).unwrap_or(0);
    let list = (0..len)
        .filter_map(|i| {
            let ptr = unsafe { *names.add(i) };
            (!ptr.is_null()).then(|| {
                unsafe { std::ffi::CStr::from_ptr(ptr) }
                    .to_string_lossy()
                    .into_owned()
            })
        })
        .collect();
    let released = unsafe { (api.ReleaseAvailableProviders)(names, count) };
    if !released.0.is_null() {
        unsafe { (api.ReleaseStatus)(released.0) };
    }
    list
}

fn err(e: impl std::fmt::Display) -> Error {
    Error::Model(e.to_string())
}

fn environment() -> Result<&'static Environment> {
    static ENV: OnceLock<Environment> = OnceLock::new();
    if let Some(env) = ENV.get() {
        return Ok(env);
    }
    let init = ort::init().with_name("lumen").with_telemetry(false);
    let env = match ort_pool() {
        OrtPool::Session => init.build(),
        OrtPool::Global => init
            .with_global_thread_pool(
                GlobalThreadPoolOptions::default()
                    .with_intra_threads(cpu_budget().ort)
                    .and_then(|o| o.with_inter_threads(1))
                    .and_then(|o| o.with_spin_control(false))
                    .map_err(err)?,
            )
            .build(),
    }
    .map_err(err)?;
    Ok(ENV.get_or_init(|| env))
}

fn verifier_replicas(value: Option<&str>) -> usize {
    value.and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 4)
}

fn acquire<'a, T>(slots: &'a [Mutex<T>], next: &AtomicUsize) -> Result<MutexGuard<'a, T>> {
    for slot in slots {
        match slot.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(TryLockError::WouldBlock) => {}
            Err(e) => return Err(err(e)),
        }
    }
    let turn = next.fetch_add(1, Ordering::Relaxed) % slots.len();
    slots[turn].lock().map_err(err)
}

fn open_session(dir: &Path) -> Result<Session> {
    let builder = Session::builder(environment()?).map_err(err)?;
    let mut builder = match ort_pool() {
        OrtPool::Global => builder,
        OrtPool::Session => builder
            .with_intra_threads(session_threads())
            .map_err(err)?
            .with_inter_threads(1)
            .map_err(err)?,
    };
    builder
        .commit_from_file(dir.join("model.onnx"))
        .map_err(err)
}

struct Encoder {
    sessions: Vec<Mutex<Session>>,
    next: AtomicUsize,
    tokenizer: Tokenizer,
    type_ids: bool,
}

impl Encoder {
    fn load(dir: &Path) -> Result<Self> {
        Self::open(dir, MAX_LEN, false)
    }

    fn replicate(mut self, dir: &Path) -> Result<Self> {
        let wanted = std::env::var("LUMEN_VERIFY_REPLICAS").ok();
        for _ in 1..verifier_replicas(wanted.as_deref()) {
            self.sessions.push(Mutex::new(open_session(dir)?));
        }
        Ok(self)
    }

    fn open(dir: &Path, max_len: usize, own_padding: bool) -> Result<Self> {
        let session = open_session(dir)?;
        let type_ids = session
            .inputs()
            .iter()
            .any(|i| i.name() == "token_type_ids");
        let mut tokenizer = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(err)?;
        let padding = match tokenizer.get_padding() {
            Some(p) if own_padding => p.clone(),
            _ => PaddingParams::default(),
        };
        tokenizer.with_padding(Some(padding));
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length: max_len,
                ..Default::default()
            }))
            .map_err(err)?;
        Ok(Self {
            sessions: vec![Mutex::new(session)],
            next: AtomicUsize::new(0),
            tokenizer,
            type_ids,
        })
    }

    fn run<'s>(&self, inputs: Vec<EncodeInput<'s>>) -> Result<(Vec<usize>, Vec<f32>)> {
        let encodings = self.tokenizer.encode_batch(inputs, true).map_err(err)?;
        let mut outputs = self.forward(&encodings, 1)?;
        Ok(outputs.remove(0))
    }

    fn forward(&self, encodings: &[Encoding], count: usize) -> Result<Vec<(Vec<usize>, Vec<f32>)>> {
        let batch = encodings.len();
        let len = encodings.first().map_or(0, |e| e.get_ids().len());
        let flat = |f: fn(&Encoding) -> &[u32]| -> Vec<i64> {
            encodings
                .iter()
                .flat_map(|e| f(e).iter().map(|&x| x as i64))
                .collect()
        };
        let mut inputs: Vec<(Cow<str>, SessionInputValue)> = vec![
            (
                "input_ids".into(),
                Tensor::from_array(([batch, len], flat(Encoding::get_ids)))
                    .map_err(err)?
                    .into(),
            ),
            (
                "attention_mask".into(),
                Tensor::from_array(([batch, len], flat(Encoding::get_attention_mask)))
                    .map_err(err)?
                    .into(),
            ),
        ];
        if self.type_ids {
            inputs.push((
                "token_type_ids".into(),
                Tensor::from_array(([batch, len], flat(Encoding::get_type_ids)))
                    .map_err(err)?
                    .into(),
            ));
        }
        let waited = Instant::now();
        let mut session = acquire(&self.sessions, &self.next)?;
        crate::add_lock_wait_ms(waited.elapsed().as_secs_f64() * 1000.0);
        let outputs = session.run(inputs).map_err(err)?;
        (0..count)
            .map(|i| {
                let (shape, data) = outputs[i].try_extract_tensor::<f32>().map_err(err)?;
                Ok((shape.iter().map(|&d| d as usize).collect(), data.to_vec()))
            })
            .collect()
    }
}

fn batches(lengths: &[usize]) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..lengths.len()).collect();
    order.sort_by_key(|&i| lengths[i]);
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    for i in order {
        let longest = lengths[i].clamp(1, MAX_LEN);
        if !current.is_empty() && longest * (current.len() + 1) > BATCH_TOKENS {
            out.push(std::mem::take(&mut current));
        }
        current.push(i);
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

pub struct OnnxEmbedder {
    id: String,
    dim: usize,
    prefix: String,
    encoder: Encoder,
}

impl OnnxEmbedder {
    pub fn load(id: &str, dir: &Path, dim: usize, prefix: &str) -> Result<Self> {
        let encoder = Encoder::load(dir)?;
        let mut me = Self {
            id: id.to_string(),
            dim,
            prefix: prefix.to_string(),
            encoder,
        };
        if dim == 0 {
            me.dim = me.embed(&["probe".into()], EmbedKind::Passage)?[0].len();
        }
        Ok(me)
    }
}

impl Embedder for OnnxEmbedder {
    fn id(&self) -> &str {
        &self.id
    }

    fn dim(&self) -> usize {
        self.dim
    }

    fn embed(&self, texts: &[String], kind: EmbedKind) -> Result<Vec<Vec<f32>>> {
        let prepared: Vec<String> = match kind {
            EmbedKind::Query => texts
                .iter()
                .map(|t| format!("{}{t}", self.prefix))
                .collect(),
            EmbedKind::Passage => texts.to_vec(),
        };
        let lengths: Vec<usize> = prepared.iter().map(|t| t.len() / 3).collect();
        let mut out = vec![Vec::new(); texts.len()];
        for group in batches(&lengths) {
            let inputs = group
                .iter()
                .map(|&i| EncodeInput::from(prepared[i].as_str()))
                .collect();
            let (shape, data) = self.encoder.run(inputs)?;
            let (seq, hidden) = (shape[1], shape[2]);
            for (row, &i) in group.iter().enumerate() {
                let start = row * seq * hidden;
                let mut v = data[start..start + hidden].to_vec();
                normalize(&mut v);
                out[i] = v;
            }
        }
        Ok(out)
    }
}

fn pair_logits(encoder: &Encoder, pairs: &[(&str, &str)]) -> Result<Vec<Vec<f32>>> {
    let lengths: Vec<usize> = pairs.iter().map(|(a, b)| (a.len() + b.len()) / 3).collect();
    let mut out = vec![Vec::new(); pairs.len()];
    for group in batches(&lengths) {
        let inputs = group.iter().map(|&i| EncodeInput::from(pairs[i])).collect();
        let (shape, data) = encoder.run(inputs)?;
        let width = shape.get(1).copied().unwrap_or(1);
        for (row, &i) in group.iter().enumerate() {
            out[i] = data[row * width..(row + 1) * width].to_vec();
        }
    }
    Ok(out)
}

fn softmax_at(logits: &[f32], index: usize) -> f32 {
    let max = logits.iter().copied().fold(f32::MIN, f32::max);
    let sum: f32 = logits.iter().map(|z| (z - max).exp()).sum();
    logits.get(index).map_or(0.0, |z| (z - max).exp() / sum)
}

pub struct OnnxReranker {
    id: String,
    encoder: Encoder,
}

impl OnnxReranker {
    pub fn load(id: &str, dir: &Path) -> Result<Self> {
        Ok(Self {
            id: id.into(),
            encoder: Encoder::load(dir)?,
        })
    }
}

impl Reranker for OnnxReranker {
    fn id(&self) -> &str {
        &self.id
    }

    fn score(&self, query: &str, passages: &[String]) -> Result<Vec<f32>> {
        let pairs: Vec<(&str, &str)> = passages.iter().map(|p| (query, p.as_str())).collect();
        Ok(pair_logits(&self.encoder, &pairs)?
            .into_iter()
            .map(|logits| 1.0 / (1.0 + (-logits[0]).exp()))
            .collect())
    }
}

pub struct OnnxNli {
    id: String,
    encoder: Encoder,
    entailment: usize,
    record: Option<BackendRecord>,
}

impl OnnxNli {
    pub fn load(id: &str, dir: &Path) -> Result<Self> {
        let config = std::fs::read_to_string(dir.join("config.json"))?;
        let entailment = entailment_index(&config)
            .ok_or_else(|| Error::Model(format!("{id}: no entailment label")))?;
        Ok(Self {
            id: id.into(),
            encoder: Encoder::load(dir)?.replicate(dir)?,
            entailment,
            record: None,
        })
    }

    pub fn from_record(dir: &Path, known_onnx_sha256: Option<&str>) -> Result<Self> {
        let record = BackendRecord::load(dir)?;
        record.check_weights(dir, known_onnx_sha256)?;
        let me = Self {
            id: record.name.clone(),
            encoder: Encoder::open(dir, record.max_tokens, true)?.replicate(dir)?,
            entailment: record.supported_index,
            record: Some(record),
        };
        me.score("probe", "probe")?;
        Ok(me)
    }

    fn score(&self, claim: &str, premise: &str) -> Result<f32> {
        let Some(record) = &self.record else {
            let (_, logits) = self.encoder.run(vec![(premise, claim).into()])?;
            return Ok(softmax_at(&logits, self.entailment));
        };
        let prompt = prompt(&self.encoder.tokenizer, record, premise, claim)?;
        let (shape, data) = self.encoder.run(vec![prompt.input()])?;
        let logits = rows(&shape, &data, record.output, self.entailment)
            .and_then(|mut rows| rows.next())
            .ok_or_else(|| shape_error(&self.id, &shape))?;
        Ok(supported(logits, self.entailment))
    }
}

fn supported(logits: &[f32], index: usize) -> f32 {
    let score = softmax_at(logits, index);
    if score.is_nan() { 0.0 } else { score }
}

fn shape_error(id: &str, shape: &[usize]) -> Error {
    Error::Model(format!("backend '{id}': unexpected output shape {shape:?}"))
}

fn rows<'a>(
    shape: &[usize],
    data: &'a [f32],
    output: Output,
    index: usize,
) -> Option<impl Iterator<Item = &'a [f32]>> {
    let (stride, labels) = match (output, shape) {
        (Output::Sequence, &[_, labels]) => (labels, labels),
        (Output::FirstToken, &[_, seq, labels]) => (seq * labels, labels),
        _ => return None,
    };
    (index < labels).then(|| data.chunks(stride).map(move |row| &row[..labels]))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Prompt {
    Pair(String, String),
    Single(String),
}

impl Prompt {
    fn input(&self) -> EncodeInput<'_> {
        match self {
            Prompt::Pair(premise, claim) => (premise.as_str(), claim.as_str()).into(),
            Prompt::Single(text) => text.as_str().into(),
        }
    }
}

fn render(template: &str, premise: &str, claim: &str) -> String {
    template
        .split("{premise}")
        .map(|part| part.replace("{claim}", claim))
        .collect::<Vec<_>>()
        .join(premise)
}

fn frame(record: &BackendRecord, premise: &str, claim: &str) -> Prompt {
    match record.input {
        Input::Pair => Prompt::Pair(premise.into(), claim.into()),
        Input::Template => Prompt::Single(render(
            record.template.as_deref().unwrap_or_default(),
            premise,
            claim,
        )),
    }
}

fn cut<'a>(tokenizer: &Tokenizer, text: &'a str, budget: usize) -> Result<&'a str> {
    if budget == 0 {
        return Ok("");
    }
    let encoding = tokenizer.encode(text, false).map_err(err)?;
    Ok(match encoding.get_offsets().get(budget - 1) {
        Some(&(_, end)) if encoding.len() > budget => &text[..end],
        _ => text,
    })
}

fn overflow(tokenizer: &Tokenizer, prompt: &Prompt) -> Result<usize> {
    let encoding = tokenizer.encode(prompt.input(), true).map_err(err)?;
    Ok(encoding.get_overflowing().iter().map(Encoding::len).sum())
}

pub fn prompt(
    tokenizer: &Tokenizer,
    record: &BackendRecord,
    premise: &str,
    claim: &str,
) -> Result<Prompt> {
    let empty = tokenizer
        .encode(frame(record, "", claim).input(), true)
        .map_err(err)?;
    let room = record.max_tokens.saturating_sub(empty.len());
    if !empty.get_overflowing().is_empty() || room < MIN_PREMISE_TOKENS {
        return Ok(frame(record, premise, claim));
    }
    let mut budget = room;
    loop {
        let prompt = frame(record, cut(tokenizer, premise, budget)?, claim);
        let over = overflow(tokenizer, &prompt)?;
        if over == 0 || budget <= over {
            return Ok(prompt);
        }
        budget -= over;
    }
}

fn entailment_index(config: &str) -> Option<usize> {
    let start = config.find("\"id2label\"")?;
    let open = config[start..].find('{')? + start + 1;
    let body = &config[open..config[open..].find('}')? + open];
    body.split(',').find_map(|pair| {
        let (k, v) = pair.split_once(':')?;
        let label = v.trim().trim_matches('"').to_ascii_lowercase();
        let key = k.trim().trim_matches('"');
        (label == "entailment").then(|| key.parse().ok()).flatten()
    })
}

impl Verifier for OnnxNli {
    fn id(&self) -> &str {
        &self.id
    }

    fn entailment(&self, claim: &str, premises: &[String]) -> Result<Vec<f32>> {
        premises
            .iter()
            .map(|premise| self.score(claim, premise))
            .collect()
    }

    fn tuning(&self) -> Option<Tuning> {
        self.record.as_ref().map(BackendRecord::tuning)
    }
}

const MAX_ANSWER_TOKENS: usize = 30;

pub struct OnnxReader {
    id: String,
    encoder: Encoder,
}

impl OnnxReader {
    pub fn load(id: &str, dir: &Path) -> Result<Self> {
        Ok(Self {
            id: id.into(),
            encoder: Encoder::load(dir)?,
        })
    }
}

fn best_span(start: &[f32], end: &[f32], context: &[bool]) -> Option<(usize, usize, f32)> {
    let null = start.first()? + end.first()?;
    let mut best: Option<(usize, usize, f32)> = None;
    for i in (0..start.len()).filter(|&i| context[i]) {
        for j in (i..(i + MAX_ANSWER_TOKENS).min(end.len())).take_while(|&j| context[j]) {
            let score = start[i] + end[j];
            if best.is_none_or(|(_, _, b)| score > b) {
                best = Some((i, j, score));
            }
        }
    }
    best.map(|(i, j, score)| (i, j, score - null))
}

impl Reader for OnnxReader {
    fn id(&self) -> &str {
        &self.id
    }

    fn read(&self, question: &str, passages: &[String]) -> Result<Vec<Option<ReadSpan>>> {
        if passages.is_empty() {
            return Ok(Vec::new());
        }
        let inputs: Vec<EncodeInput> = passages
            .iter()
            .map(|p| EncodeInput::from((question, p.as_str())))
            .collect();
        let encodings = self
            .encoder
            .tokenizer
            .encode_batch(inputs, true)
            .map_err(err)?;
        let outputs = self.encoder.forward(&encodings, 2)?;
        let (shape, starts) = &outputs[0];
        let (_, ends) = &outputs[1];
        let len = shape.get(1).copied().unwrap_or(0);
        Ok(encodings
            .iter()
            .enumerate()
            .map(|(row, encoding)| {
                let context: Vec<bool> = encoding
                    .get_sequence_ids()
                    .iter()
                    .map(|s| *s == Some(1))
                    .collect();
                let rows = row * len..(row + 1) * len;
                let (i, j, margin) = best_span(&starts[rows.clone()], &ends[rows], &context)?;
                let offsets = encoding.get_offsets();
                Some(ReadSpan {
                    start: offsets[i].0,
                    end: offsets[j].1,
                    margin,
                })
            })
            .collect())
    }
}

pub struct OnnxTagger {
    id: String,
    sha256: String,
    labels: Vec<String>,
    tokenizer: Tokenizer,
    session: Mutex<Session>,
}

impl OnnxTagger {
    pub fn load(id: &str, dir: &Path) -> Result<Self> {
        let sha256 = crate::tagger::verify(dir)?;
        let config = std::fs::read_to_string(dir.join("config.json")).map_err(err)?;
        let mut tokenizer = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(err)?;
        tokenizer.with_padding(None);
        tokenizer.with_truncation(None).map_err(err)?;
        let tagger = Self {
            id: id.to_string(),
            sha256,
            labels: crate::tagger::labels(&config)?,
            tokenizer,
            session: Mutex::new(open_session(dir)?),
        };
        tagger.tag("Warm up with Jane Doe at jane@example.com.")?;
        Ok(tagger)
    }

    fn encode(&self, text: &str) -> Result<Encoding> {
        self.tokenizer.encode(text, true).map_err(err)
    }
}

impl Window for OnnxTagger {
    fn fits(&self, text: &str) -> Result<bool> {
        Ok(crate::tagger::fits_limit(
            self.encode(text)?.get_ids().len(),
        ))
    }

    fn score(&self, text: &str) -> Result<(Vec<Token>, Vec<f32>)> {
        let encoded = self.encode(text)?;
        let len = encoded.get_ids().len();
        let wide = |v: &[u32]| -> Vec<i64> { v.iter().map(|&x| x as i64).collect() };
        let inputs: Vec<(Cow<str>, SessionInputValue)> = vec![
            (
                "input_ids".into(),
                Tensor::from_array(([1, len], wide(encoded.get_ids())))
                    .map_err(err)?
                    .into(),
            ),
            (
                "attention_mask".into(),
                Tensor::from_array(([1, len], wide(encoded.get_attention_mask())))
                    .map_err(err)?
                    .into(),
            ),
        ];
        let logits = {
            let mut session = self.session.lock().map_err(err)?;
            let outputs = session.run(inputs).map_err(err)?;
            let (shape, data) = outputs[0].try_extract_tensor::<f32>().map_err(err)?;
            let wanted = [1, len as i64, self.labels.len() as i64];
            if shape.iter().copied().collect::<Vec<i64>>() != wanted {
                return Err(err(format!(
                    "tagger: the model returned the shape {shape:?}, not {wanted:?}"
                )));
            }
            data.to_vec()
        };
        let tokens = encoded
            .get_offsets()
            .iter()
            .zip(encoded.get_special_tokens_mask())
            .map(|(&(start, end), &special)| Token {
                start,
                end,
                special: special != 0,
            })
            .collect();
        Ok((tokens, logits))
    }
}

impl Tagger for OnnxTagger {
    fn id(&self) -> &str {
        &self.id
    }

    fn sha256(&self) -> &str {
        &self.sha256
    }

    fn tag(&self, text: &str) -> Result<Vec<TagSpan>> {
        crate::tagger::decode(text, self, &self.labels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replicas_default_to_one_and_stay_in_range() {
        assert_eq!(verifier_replicas(None), 1);
        assert_eq!(verifier_replicas(Some("two")), 1);
        assert_eq!(verifier_replicas(Some("0")), 1);
        assert_eq!(verifier_replicas(Some("2")), 2);
        assert_eq!(verifier_replicas(Some("64")), 4);
    }

    #[test]
    fn a_busy_replica_is_passed_over() {
        let slots = [Mutex::new(1), Mutex::new(2)];
        let next = AtomicUsize::new(0);
        let first = acquire(&slots, &next).unwrap();
        let second = acquire(&slots, &next).unwrap();
        assert_eq!((*first, *second), (1, 2));
    }

    #[test]
    fn finds_entailment_label() {
        let config =
            r#"{"id2label": {"0": "contradiction", "1": "entailment", "2": "neutral"}, "x": 1}"#;
        assert_eq!(entailment_index(config), Some(1));
    }

    #[test]
    fn finds_entailment_label_listed_first() {
        let config = "{
  \"id2label\": {
    \"0\": \"entailment\",
    \"1\": \"neutral\",
    \"2\": \"contradiction\"
  },
  \"x\": 1
}";
        assert_eq!(entailment_index(config), Some(0));
        assert_eq!(entailment_index(r#"{"id2label": {"0": "neutral"}}"#), None);
    }

    #[test]
    fn best_span_stays_in_context_and_reports_margin_over_null() {
        let start = [1.0, 9.0, 0.5, 3.0, 0.1];
        let end = [1.0, 9.0, 0.2, 0.3, 4.0];
        let context = [false, false, true, true, true];
        let (i, j, margin) = best_span(&start, &end, &context).unwrap();
        assert_eq!((i, j), (3, 4));
        assert!((margin - 5.0).abs() < 1e-6);
        assert!(best_span(&start, &end, &[false; 5]).is_none());
    }

    #[test]
    fn batches_cover_every_item_once() {
        let lengths = vec![
            10, 600, 5, 300, 300, 300, 300, 300, 300, 300, 300, 300, 300, 300, 300,
        ];
        let mut all: Vec<usize> = batches(&lengths).into_iter().flatten().collect();
        all.sort();
        assert_eq!(all, (0..lengths.len()).collect::<Vec<_>>());
    }

    fn fixture(input: &str, template: Option<&str>) -> (Tokenizer, BackendRecord) {
        let special = |id: &str| serde_json::json!({"SpecialToken": {"id": id, "type_id": 0}});
        let sequence = |id: &str, type_id: u32| serde_json::json!({"Sequence": {"id": id, "type_id": type_id}});
        let tokens = |id: &str, n: u32| serde_json::json!({"id": id, "ids": [n], "tokens": [id]});
        let json = serde_json::json!({
            "version": "1.0",
            "truncation": null,
            "padding": null,
            "added_tokens": [],
            "normalizer": null,
            "pre_tokenizer": {"type": "Whitespace"},
            "post_processor": {
                "type": "TemplateProcessing",
                "single": [special("[CLS]"), sequence("A", 0), special("[SEP]")],
                "pair": [special("[CLS]"), sequence("A", 0), special("[SEP]"), sequence("B", 1), special("[SEP]")],
                "special_tokens": {"[CLS]": tokens("[CLS]", 1), "[SEP]": tokens("[SEP]", 2)}
            },
            "decoder": null,
            "model": {
                "type": "WordLevel",
                "vocab": {"[PAD]": 0, "[CLS]": 1, "[SEP]": 2, "[UNK]": 3, "p": 4, "c": 5},
                "unk_token": "[UNK]"
            }
        });
        let mut tokenizer: Tokenizer = json.to_string().parse().unwrap();
        let record = BackendRecord::parse(
            &serde_json::json!({
                "name": "fixture",
                "input": input,
                "template": template,
                "output": "sequence",
                "supported_index": 1,
                "max_tokens": 64,
                "thresholds": {"supported": 0.5, "partial": 0.2},
                "margin": 0.45,
                "licence": "MIT",
                "source": "https://huggingface.co/example/fixture",
                "revision": "0",
                "onnx_sha256": "0"
            })
            .to_string(),
        )
        .unwrap();
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length: record.max_tokens,
                ..Default::default()
            }))
            .unwrap();
        (tokenizer, record)
    }

    fn words(word: &str, n: usize) -> String {
        vec![word; n].join(" ")
    }

    fn claim_tokens(tokenizer: &Tokenizer, prompt: &Prompt) -> (usize, usize) {
        let encoding = tokenizer.encode(prompt.input(), true).unwrap();
        let claims = encoding.get_ids().iter().filter(|&&id| id == 5).count();
        (claims, encoding.len())
    }

    #[test]
    fn a_long_premise_is_cut_and_every_claim_token_stays() {
        let premise = words("p", 600);
        for (input, template) in [
            ("pair", None),
            ("template", Some("premise {premise} claim {claim} end")),
        ] {
            let (tokenizer, record) = fixture(input, template);
            let prompt = prompt(&tokenizer, &record, &premise, &words("c", 9)).unwrap();
            let (claims, len) = claim_tokens(&tokenizer, &prompt);
            assert_eq!(claims, 9, "{input}");
            assert_eq!(len, record.max_tokens, "{input}");
        }
    }

    #[test]
    fn a_short_premise_is_left_whole() {
        let (tokenizer, record) = fixture("pair", None);
        let prompt = prompt(&tokenizer, &record, "p p p", "c c").unwrap();
        assert_eq!(prompt, Prompt::Pair("p p p".into(), "c c".into()));
    }

    #[test]
    fn a_claim_too_long_for_the_window_falls_back_to_longest_first() {
        let (tokenizer, record) = fixture("pair", None);
        let prompt = prompt(&tokenizer, &record, &words("p", 600), &words("c", 600)).unwrap();
        let (claims, len) = claim_tokens(&tokenizer, &prompt);
        assert_eq!(len, record.max_tokens);
        assert!(claims > 0);
    }

    #[test]
    fn templates_fill_both_slots_once() {
        assert_eq!(
            render("P: {premise} H: {claim}", "a {claim}", "b"),
            "P: a {claim} H: b"
        );
    }

    #[test]
    fn first_token_outputs_read_position_zero() {
        let data: Vec<f32> = (0..12).map(|x| x as f32).collect();
        let first: Vec<&[f32]> = rows(&[2, 3, 2], &data, Output::FirstToken, 1)
            .unwrap()
            .collect();
        assert_eq!(first, [&[0.0, 1.0][..], &[6.0, 7.0][..]]);
        let sequence: Vec<&[f32]> = rows(&[4, 3], &data, Output::Sequence, 2).unwrap().collect();
        assert_eq!(sequence.len(), 4);
        assert_eq!(sequence[1], [3.0, 4.0, 5.0]);
        assert!(rows(&[2, 3, 2], &data, Output::Sequence, 1).is_none());
        assert!(rows(&[4, 3], &data, Output::Sequence, 3).is_none());
    }

    #[test]
    fn a_nan_score_counts_as_zero() {
        assert_eq!(supported(&[f32::NAN, 1.0], 1), 0.0);
        assert!((supported(&[0.0, 0.0], 1) - 0.5).abs() < 1e-6);
    }
}
