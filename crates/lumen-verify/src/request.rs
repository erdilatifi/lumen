use std::collections::HashSet;

use lumen_core::text::CharMap;

use crate::FORMAT;
use crate::claims::answer_sentences;
use crate::exact;
use crate::format::{Passage, PassageInput, Request};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_passages: usize,
    pub max_sentences: usize,
    pub max_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_passages: 64,
            max_sentences: 200,
            max_bytes: 1 << 20,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VerifyError {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    TooLarge(String),
    #[error("{0}")]
    DoesNotFit(String),
    #[error("{0}")]
    Unavailable(String),
    #[error("{0}")]
    Failed(String),
}

impl VerifyError {
    pub fn kind(&self) -> &'static str {
        match self {
            VerifyError::Invalid(_) => "verify/invalid-request",
            VerifyError::TooLarge(_) => "verify/too-large",
            VerifyError::DoesNotFit(_) => "verify/does-not-fit",
            VerifyError::Unavailable(_) => "verify/backend-unavailable",
            VerifyError::Failed(_) => "verify/backend-failed",
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            VerifyError::Invalid(_) => "Invalid verify request",
            VerifyError::TooLarge(_) => "Verify request too large",
            VerifyError::DoesNotFit(_) => "Verify backend does not fit in memory",
            VerifyError::Unavailable(_) => "Verify backend unavailable",
            VerifyError::Failed(_) => "Verify backend failed",
        }
    }

    pub fn status(&self) -> u16 {
        match self {
            VerifyError::Invalid(_) => 400,
            VerifyError::TooLarge(_) => 413,
            VerifyError::DoesNotFit(_) | VerifyError::Unavailable(_) | VerifyError::Failed(_) => {
                503
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Prepared {
    pub passages: Vec<Passage>,
    pub sentences: Vec<(usize, usize)>,
    pub cited: Vec<Option<Vec<String>>>,
}

fn invalid(detail: impl Into<String>) -> VerifyError {
    VerifyError::Invalid(detail.into())
}

pub fn parse(body: &[u8], limits: &Limits) -> Result<Request, VerifyError> {
    if body.len() > limits.max_bytes {
        return Err(VerifyError::TooLarge(format!(
            "request is {} bytes; the limit is {}",
            body.len(),
            limits.max_bytes
        )));
    }
    serde_json::from_slice(body).map_err(|e| invalid(e.to_string()))
}

pub fn prepare(request: &Request, limits: &Limits) -> Result<Prepared, VerifyError> {
    if request.format != FORMAT {
        return Err(invalid(format!(
            "format must be \"{FORMAT}\", got \"{}\"",
            request.format
        )));
    }
    match request.options.mode.as_deref() {
        None | Some("default") => {}
        Some("strict") => {
            return Err(invalid(
                "options.mode \"strict\" is not part of lumen-verify/0.1; use options.assurance \"exact\" for verbatim checking",
            ));
        }
        Some(other) => {
            return Err(invalid(format!(
                "options.mode must be \"default\", got \"{other}\""
            )));
        }
    }
    match request.options.assurance.as_deref() {
        None | Some("standard") => {}
        Some("exact") if request.answer_sentences.is_some() => {
            return Err(invalid(
                "options.assurance \"exact\" splits the answer itself; answer_sentences is not allowed",
            ));
        }
        Some("exact" | "high") => {}
        Some(other) => {
            return Err(invalid(format!(
                "options.assurance must be \"standard\", \"exact\" or \"high\", got \"{other}\""
            )));
        }
    }
    if request.answer.trim().is_empty() {
        return Err(invalid("answer is empty"));
    }
    let passages = passages(request, limits)?;
    let sentences = sentences(request)?;
    if sentences.len() > limits.max_sentences {
        return Err(VerifyError::TooLarge(format!(
            "answer has {} sentences; the limit is {}",
            sentences.len(),
            limits.max_sentences
        )));
    }
    let mut cited: Vec<Option<Vec<String>>> = vec![None; sentences.len()];
    for (i, citation) in request.citations.iter().enumerate() {
        let slot = cited.get_mut(citation.sentence).ok_or_else(|| {
            invalid(format!(
                "citations[{i}].sentence {} does not exist",
                citation.sentence
            ))
        })?;
        for id in &citation.passages {
            if !passages.iter().any(|p| &p.id == id) {
                return Err(invalid(format!(
                    "citations[{i}] names passage \"{id}\", which does not exist"
                )));
            }
            let ids = slot.get_or_insert_with(Vec::new);
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
    }
    Ok(Prepared {
        passages,
        sentences,
        cited,
    })
}

pub fn resolved(request: &Request) -> Vec<Passage> {
    request
        .passages
        .iter()
        .enumerate()
        .map(|(i, input)| match input {
            PassageInput::Text(text) => Passage {
                id: format!("p{}", i + 1),
                text: text.clone(),
                source: None,
                revision: None,
                offset: None,
            },
            PassageInput::Passage(passage) => passage.clone(),
        })
        .collect()
}

fn passages(request: &Request, limits: &Limits) -> Result<Vec<Passage>, VerifyError> {
    if request.passages.is_empty() {
        return Err(invalid("passages is empty"));
    }
    if request.passages.len() > limits.max_passages {
        return Err(VerifyError::TooLarge(format!(
            "request has {} passages; the limit is {}",
            request.passages.len(),
            limits.max_passages
        )));
    }
    let out = resolved(request);
    let mut seen = HashSet::new();
    for (i, passage) in out.iter().enumerate() {
        if passage.id.is_empty() {
            return Err(invalid(format!("passages[{i}].id is empty")));
        }
        if !seen.insert(passage.id.as_str()) {
            return Err(invalid(format!(
                "passages[{i}].id \"{}\" is not unique",
                passage.id
            )));
        }
    }
    Ok(out)
}

fn sentences(request: &Request) -> Result<Vec<(usize, usize)>, VerifyError> {
    let answer = &request.answer;
    let Some(given) = &request.answer_sentences else {
        return Ok(if request.is_exact() {
            exact::answer_sentences(answer)
        } else {
            answer_sentences(answer)
        });
    };
    let map = CharMap::new(answer);
    let mut out = Vec::with_capacity(given.len());
    let mut last = 0;
    for (i, [start, end]) in given.iter().copied().enumerate() {
        if start >= end || end > map.char_len() {
            return Err(invalid(format!(
                "answer_sentences[{i}] [{start}, {end}] is not a range inside the answer"
            )));
        }
        if start < last {
            return Err(invalid(format!(
                "answer_sentences[{i}] overlaps or precedes the previous sentence"
            )));
        }
        let bytes = (map.to_byte(start), map.to_byte(end));
        if !answer[bytes.0..bytes.1].chars().any(char::is_alphanumeric) {
            return Err(invalid(format!(
                "answer_sentences[{i}] has no letter or digit"
            )));
        }
        out.push(bytes);
        last = end;
    }
    Ok(out)
}
