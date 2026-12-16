use std::collections::HashMap;
use std::io::{BufRead, Write};

use lumen_core::events::{ClaimCheck, EvidenceSpan};
use lumen_core::pack::Source;
use lumen_core::text::{prose_sentence_ranges, prose_text, token_count};
use lumen_core::types::{Chunk, Verdict};
use lumen_verify::claims::{
    answer_sentences, contradiction_cited, guard, strip_citations, unmatched,
};
use lumen_verify::typed::{self, Glossary};
use serde_json::{Value, json};

const SHORTEST_PREMISE: usize = 12;

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn premises(doc: &str) -> Value {
    let prose = prose_text(doc);
    let found: Vec<String> = prose_sentence_ranges(doc)
        .into_iter()
        .map(|(start, end)| collapse(&prose[start..end]))
        .filter(|s| s.chars().count() >= SHORTEST_PREMISE)
        .collect();
    json!({"premises": found, "prose": collapse(&prose)})
}

fn claims(claim: &str) -> Value {
    let found: Vec<String> = answer_sentences(claim)
        .into_iter()
        .map(|(start, end)| strip_citations(&claim[start..end]))
        .collect();
    json!({"sentences": found})
}

fn corpus(passages: &[&str]) -> (Vec<Source>, HashMap<String, Chunk>) {
    let mut sources = Vec::with_capacity(passages.len());
    let mut chunks = HashMap::with_capacity(passages.len());
    for (ordinal, text) in passages.iter().enumerate() {
        let id = format!("p{}", ordinal + 1);
        let end = text.chars().count();
        let tokens = token_count(text);
        sources.push(Source {
            tag: id.clone(),
            document_id: id.clone(),
            revision: 1,
            chunk_ids: vec![id.clone()],
            start: 0,
            end,
            text: (*text).to_string(),
            tokens,
            score: 1.0,
        });
        chunks.insert(
            id.clone(),
            Chunk {
                id: id.clone(),
                index_id: "verify".into(),
                document_id: id,
                revision: 1,
                ordinal: ordinal as i64,
                start: 0,
                end,
                heading_path: vec![],
                text: (*text).to_string(),
                tokens,
            },
        );
    }
    (sources, chunks)
}

fn blocked(check: &ClaimCheck) -> Value {
    let verdict = match (check.verdict, check.contradictions.is_empty()) {
        (Verdict::Supported, _) => return json!({"blocked": null, "reasons": []}),
        (_, false) => "contradicted",
        _ => "partial",
    };
    let mut reasons: Vec<String> = check
        .contradictions
        .iter()
        .map(|c| format!("{c:?}_mismatch").to_lowercase())
        .collect();
    if reasons.is_empty() {
        reasons.push("unmatched".into());
    }
    json!({"blocked": verdict, "reasons": reasons})
}

fn guards(asked: &Value, claim: &str) -> Value {
    let texts = |key: &str| -> Vec<&str> {
        let found = asked[key].as_array().into_iter().flatten();
        found.filter_map(Value::as_str).collect()
    };
    let passages = texts("passages");
    let (sources, chunks) = corpus(&passages);
    let offsets = (0, claim.len());
    if let Some(check) = contradiction_cited(0, claim, offsets, &sources, &chunks, Vec::new()) {
        return blocked(&check);
    }
    if asked["quoted"].as_bool() == Some(true) {
        return json!({"blocked": null, "reasons": []});
    }
    let evidence = texts("evidence");
    let holder = |text: &str| {
        let found = passages
            .iter()
            .position(|p| collapse(&prose_text(p)).contains(text));
        found.unwrap_or(0)
    };
    let scope = evidence
        .first()
        .map_or_else(String::new, |text| passages[holder(text)].to_lowercase());
    let question = asked["question"].as_str().unwrap_or("");
    let check = ClaimCheck {
        sentence_index: 0,
        sentence: claim.to_string(),
        start: offsets.0,
        end: offsets.1,
        cited: Vec::new(),
        verdict: Verdict::Supported,
        score: 1.0,
        evidence: evidence
            .iter()
            .take(2)
            .map(|text| {
                let tag = format!("p{}", holder(text) + 1);
                EvidenceSpan {
                    source_tag: tag.clone(),
                    document_id: tag,
                    revision: 1,
                    start: 0,
                    end: text.chars().count(),
                    text: (*text).to_string(),
                    score: 1.0,
                }
            })
            .collect(),
        unmatched: unmatched(claim, &evidence.join("\n"), &scope, question),
        status: None,
        answer_span: None,
        clause_decided: false,
        contradictions: Vec::new(),
        memory: None,
    };
    blocked(&typed::apply(
        guard(check),
        &Glossary::default(),
        &typed::SHIPPED,
    ))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let asked: Value = serde_json::from_str(&line?)?;
        let answer = match (
            asked["doc"].as_str(),
            asked["claim"].as_str(),
            asked["check"].as_str(),
        ) {
            (Some(doc), ..) => premises(doc),
            (_, Some(claim), _) => claims(claim),
            (.., Some(claim)) => guards(&asked, claim),
            _ => return Err("expected a doc, a claim or a check".into()),
        };
        writeln!(out, "{answer}")?;
        out.flush()?;
    }
    Ok(())
}
