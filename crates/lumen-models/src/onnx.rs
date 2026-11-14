use std::borrow::Cow;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use lumen_core::traits::{EmbedKind, Embedder, Reranker, Verifier, normalize};
use lumen_core::{Error, Result};
use ort::environment::Environment;
use ort::session::{Session, SessionInputValue};
use ort::value::Tensor;
use tokenizers::{EncodeInput, Encoding, PaddingParams, Tokenizer, TruncationParams};

const MAX_LEN: usize = 512;
const BATCH_TOKENS: usize = 4096;

fn threads() -> usize {
    std::env::var("LUMEN_ONNX_THREADS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get() / 2))
        .clamp(1, 16)
}

fn err(e: impl std::fmt::Display) -> Error {
    Error::Model(e.to_string())
}

fn environment() -> Result<&'static Environment> {
    static ENV: OnceLock<Environment> = OnceLock::new();
    if let Some(env) = ENV.get() {
        return Ok(env);
    }
    let env = ort::init().with_name("lumen").build().map_err(err)?;
    Ok(ENV.get_or_init(|| env))
}

struct Encoder {
    session: Mutex<Session>,
    tokenizer: Tokenizer,
    type_ids: bool,
}

impl Encoder {
    fn load(dir: &Path) -> Result<Self> {
        let mut builder = Session::builder(environment()?)
            .map_err(err)?
            .with_intra_threads(threads())
            .map_err(err)?
            .with_inter_threads(1)
            .map_err(err)?;
        let session = builder
            .commit_from_file(dir.join("model.onnx"))
            .map_err(err)?;
        let type_ids = session
            .inputs()
            .iter()
            .any(|i| i.name() == "token_type_ids");
        let mut tokenizer = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(err)?;
        tokenizer.with_padding(Some(PaddingParams::default()));
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length: MAX_LEN,
                ..Default::default()
            }))
            .map_err(err)?;
        Ok(Self {
            session: Mutex::new(session),
            tokenizer,
            type_ids,
        })
    }

    fn run<'s>(&self, inputs: Vec<EncodeInput<'s>>) -> Result<(Vec<usize>, Vec<f32>)> {
        let encodings = self.tokenizer.encode_batch(inputs, true).map_err(err)?;
        self.forward(&encodings)
    }

    fn forward(&self, encodings: &[Encoding]) -> Result<(Vec<usize>, Vec<f32>)> {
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
        let mut session = self.session.lock().map_err(err)?;
        let outputs = session.run(inputs).map_err(err)?;
        let (shape, data) = outputs[0].try_extract_tensor::<f32>().map_err(err)?;
        Ok((shape.iter().map(|&d| d as usize).collect(), data.to_vec()))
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
}

impl OnnxNli {
    pub fn load(id: &str, dir: &Path) -> Result<Self> {
        let config = std::fs::read_to_string(dir.join("config.json"))?;
        let entailment = entailment_index(&config)
            .ok_or_else(|| Error::Model(format!("{id}: no entailment label")))?;
        Ok(Self {
            id: id.into(),
            encoder: Encoder::load(dir)?,
            entailment,
        })
    }
}

fn entailment_index(config: &str) -> Option<usize> {
    let start = config.find("\"id2label\"")?;
    let body = &config[start..config[start..].find('}')? + start];
    body.split(',').find_map(|pair| {
        let (k, v) = pair.split_once(':')?;
        let label = v.trim().trim_matches('"').to_ascii_lowercase();
        let key = k.rsplit('{').next()?.trim().trim_matches('"');
        (label == "entailment").then(|| key.parse().ok()).flatten()
    })
}

impl Verifier for OnnxNli {
    fn id(&self) -> &str {
        &self.id
    }

    fn entailment(&self, claim: &str, premises: &[String]) -> Result<Vec<f32>> {
        let pairs: Vec<(&str, &str)> = premises.iter().map(|p| (p.as_str(), claim)).collect();
        Ok(pair_logits(&self.encoder, &pairs)?
            .iter()
            .map(|logits| softmax_at(logits, self.entailment))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_entailment_label() {
        let config =
            r#"{"id2label": {"0": "contradiction", "1": "entailment", "2": "neutral"}, "x": 1}"#;
        assert_eq!(entailment_index(config), Some(1));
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
}
