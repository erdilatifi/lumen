use std::collections::HashMap;
use std::path::Path;

use lumen_core::traits::TagSpan;
use lumen_core::{Error, Result};

const MAX_TOKENS: usize = 512;
const WINDOW_WORDS: usize = 120;
const WINDOW_OVERLAP: usize = 30;
const OUTSIDE: &str = "O";
pub(crate) const FILES: [&str; 3] = ["model.onnx", "tokenizer.json", "config.json"];
const SUMS: &str = "SHA256SUMS";

pub trait Tagger: Send + Sync {
    fn id(&self) -> &str;
    fn sha256(&self) -> &str;
    fn tag(&self, text: &str) -> Result<Vec<TagSpan>>;
}

pub(crate) struct Token {
    pub start: usize,
    pub end: usize,
    pub special: bool,
}

pub(crate) trait Window {
    fn fits(&self, text: &str) -> Result<bool>;
    fn score(&self, text: &str) -> Result<(Vec<Token>, Vec<f32>)>;
}

fn bad(message: impl std::fmt::Display) -> Error {
    Error::Model(format!("tagger: {message}"))
}

fn space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

fn words(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    for (at, c) in text.char_indices() {
        match (space(c), start) {
            (false, None) => start = Some(at),
            (true, Some(from)) => {
                out.push((from, at));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        out.push((from, text.len()));
    }
    out
}

fn windows(text: &str) -> Vec<(usize, &str)> {
    let words = words(text);
    let mut out = Vec::new();
    for first in (0..words.len()).step_by(WINDOW_WORDS - WINDOW_OVERLAP) {
        let last = (first + WINDOW_WORDS).min(words.len()) - 1;
        out.push((words[first].0, &text[words[first].0..words[last].1]));
        if first + WINDOW_WORDS >= words.len() {
            break;
        }
    }
    out
}

fn pieces<'a>(
    text: &'a str,
    offset: usize,
    fits: &dyn Fn(&str) -> Result<bool>,
    out: &mut Vec<(usize, &'a str)>,
) -> Result<()> {
    if text.is_empty() || fits(text)? {
        out.push((offset, text));
        return Ok(());
    }
    let words = words(text);
    let (left, right) = if words.len() > 1 {
        let middle = words.len() / 2;
        (words[middle - 1].1, words[middle].0)
    } else {
        let half = text.chars().count() / 2;
        match text.char_indices().nth(half) {
            Some((at, _)) if half > 0 => (at, at),
            _ => return Err(bad("one character is longer than the token limit")),
        }
    };
    pieces(&text[..left], offset, fits, out)?;
    pieces(&text[right..], offset + right, fits, out)
}

pub(crate) fn labels(config: &str) -> Result<Vec<String>> {
    let value: serde_json::Value = serde_json::from_str(config).map_err(bad)?;
    let raw = value["id2label"]
        .as_object()
        .ok_or_else(|| bad("config.json has no id2label"))?;
    let mut out = vec![None; raw.len()];
    for (key, label) in raw {
        let slot = key
            .parse::<usize>()
            .ok()
            .and_then(|i| out.get_mut(i))
            .ok_or_else(|| bad("id2label does not number the labels from 0 without gaps"))?;
        *slot = label.as_str().map(str::to_string);
    }
    let out: Vec<String> = out
        .into_iter()
        .collect::<Option<_>>()
        .ok_or_else(|| bad("id2label does not number the labels from 0 without gaps"))?;
    if out.iter().filter(|l| *l == OUTSIDE).count() != 1 {
        return Err(bad("id2label needs the label O exactly once"));
    }
    for (i, label) in out.iter().enumerate() {
        let entity = label
            .strip_prefix("B-")
            .or_else(|| label.strip_prefix("I-"));
        if label != OUTSIDE && entity.is_none_or(str::is_empty) {
            return Err(bad(format!(
                "id2label holds '{label}', which is neither O nor a B- or I- label"
            )));
        }
        if out[..i].contains(label) {
            return Err(bad("id2label repeats a label"));
        }
    }
    Ok(out)
}

fn softmax_best(row: &[f32]) -> Result<(usize, f64)> {
    if row.iter().any(|v| !v.is_finite()) {
        return Err(bad("the model returned a score that is not a number"));
    }
    let mut best = 0;
    for (i, v) in row.iter().enumerate() {
        if *v > row[best] {
            best = i;
        }
    }
    let max = f64::from(row[best]);
    let sum: f64 = row.iter().map(|&v| (f64::from(v) - max).exp()).sum();
    Ok((best, 1.0 / sum))
}

type Span = (usize, usize, f64, String);

fn grouped(tokens: &[Token], logits: &[f32], labels: &[String]) -> Result<Vec<Span>> {
    if logits.len() != tokens.len() * labels.len() {
        return Err(bad(format!(
            "the model returned {} scores for {} tokens and {} labels",
            logits.len(),
            tokens.len(),
            labels.len()
        )));
    }
    let mut out = Vec::new();
    let mut run: Vec<(usize, usize, f64)> = Vec::new();
    let mut entity = OUTSIDE;
    let close = |run: &mut Vec<(usize, usize, f64)>, entity: &str, out: &mut Vec<Span>| {
        if let (Some(first), Some(last)) = (run.first(), run.last())
            && entity != OUTSIDE
        {
            let mean = run.iter().map(|r| r.2).sum::<f64>() / run.len() as f64;
            out.push((first.0, last.1, mean, entity.to_string()));
        }
        run.clear();
    };
    for (token, row) in tokens.iter().zip(logits.chunks(labels.len())) {
        if token.special {
            continue;
        }
        let (best, score) = softmax_best(row)?;
        let label = labels[best].as_str();
        let name = if label == OUTSIDE { label } else { &label[2..] };
        if name != entity || label.starts_with("B-") {
            close(&mut run, entity, &mut out);
            entity = name;
        }
        run.push((token.start, token.end, score));
    }
    close(&mut run, entity, &mut out);
    Ok(out)
}

fn floor(text: &str, at: usize) -> usize {
    (0..=at.min(text.len()))
        .rev()
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(0)
}

fn ceil(text: &str, at: usize) -> usize {
    (at.min(text.len())..=text.len())
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(text.len())
}

pub(crate) fn decode(text: &str, model: &dyn Window, labels: &[String]) -> Result<Vec<TagSpan>> {
    let mut best: HashMap<(usize, usize, String), f64> = HashMap::new();
    for (offset, window) in windows(text) {
        let mut parts = Vec::new();
        pieces(window, offset, &|t| model.fits(t), &mut parts)?;
        for (start, piece) in parts {
            let (tokens, logits) = model.score(piece)?;
            for (a, b, score, label) in grouped(&tokens, &logits, labels)? {
                let key = (floor(text, a + start), ceil(text, b + start), label);
                let slot = best.entry(key).or_insert(0.0);
                *slot = slot.max(score);
            }
        }
    }
    let mut out: Vec<TagSpan> = best
        .into_iter()
        .map(|((start, end, label), score)| TagSpan {
            start,
            end,
            label,
            score: score as f32,
        })
        .collect();
    out.sort_by(|a, b| {
        (a.start, a.end)
            .cmp(&(b.start, b.end))
            .then(a.score.total_cmp(&b.score))
            .then_with(|| a.label.cmp(&b.label))
    });
    Ok(out)
}

pub(crate) fn fits_limit(tokens: usize) -> bool {
    tokens <= MAX_TOKENS
}

pub(crate) fn verify(dir: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let sums = std::fs::read_to_string(dir.join(SUMS))
        .map_err(|e| bad(format!("cannot read {}: {e}", dir.join(SUMS).display())))?;
    let mut all = Sha256::new();
    for name in FILES {
        let expected = sums
            .lines()
            .filter_map(|line| line.split_once("  "))
            .find(|(_, file)| *file == name)
            .map(|(sum, _)| sum)
            .ok_or_else(|| bad(format!("{SUMS} does not list {name}")))?;
        let actual = crate::registry::sha256_file(&dir.join(name))
            .map_err(|e| bad(format!("cannot read {}: {e}", dir.join(name).display())))?;
        if actual != expected {
            return Err(bad(format!("{name} does not match {SUMS}")));
        }
        all.update(actual.as_bytes());
    }
    Ok(hex::encode(all.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_overlap_and_cover_every_word() {
        let text: String = (0..250).map(|i| format!("é{i} ")).collect();
        let found = windows(&text);
        assert_eq!(found.len(), 3);
        assert!(found[0].1.starts_with("é0 ") && found[0].1.ends_with("é119"));
        assert!(found[1].1.starts_with("é90 ") && found[1].1.ends_with("é209"));
        assert!(found[2].1.starts_with("é180 ") && found[2].1.ends_with("é249"));
        assert!(found.iter().all(|(at, w)| text[*at..].starts_with(w)));
        assert!(windows("  \u{1c} \n").is_empty());
    }

    #[test]
    fn long_text_is_halved_and_never_cut_short() {
        let text = "óne two  three\nfour five éééééééé";
        let mut parts = Vec::new();
        pieces(text, 7, &|t| Ok(t.chars().count() <= 8), &mut parts).unwrap();
        assert!(parts.iter().all(|(_, p)| p.chars().count() <= 8));
        for (at, c) in text.char_indices().filter(|(_, c)| !space(*c)) {
            assert!(
                parts
                    .iter()
                    .any(|(from, p)| (from - 7..from - 7 + p.len()).contains(&at)),
                "{c} at {at}"
            );
        }
        assert!(pieces("é", 0, &|_| Ok(false), &mut Vec::new()).is_err());
    }

    #[test]
    fn labels_that_cannot_be_decoded_are_refused() {
        for (raw, message) in [
            (r#"{"0":"O","2":"B-name"}"#, "gaps"),
            (r#"{"0":"B-name","1":"I-name"}"#, "exactly once"),
            (r#"{"0":"O","1":"LABEL_1"}"#, "neither"),
            (r#"{"0":"O","1":"B-name","2":"B-name"}"#, "repeats"),
        ] {
            let error = labels(&format!(r#"{{"id2label":{raw}}}"#))
                .unwrap_err()
                .to_string();
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn a_score_that_is_not_a_number_is_an_error() {
        let tokens = [Token {
            start: 0,
            end: 1,
            special: false,
        }];
        let labels = ["O".to_string(), "B-name".to_string()];
        assert!(grouped(&tokens, &[f32::NAN, 0.0], &labels).is_err());
        assert!(grouped(&tokens, &[0.0], &labels).is_err());
    }
}
