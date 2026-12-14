use std::io::{BufRead, Write};

use lumen_core::text::{prose_sentence_ranges, prose_text};
use lumen_verify::claims::{answer_sentences, strip_citations};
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let asked: Value = serde_json::from_str(&line?)?;
        let answer = match (asked["doc"].as_str(), asked["claim"].as_str()) {
            (Some(doc), _) => premises(doc),
            (_, Some(claim)) => claims(claim),
            _ => return Err("expected a doc or a claim".into()),
        };
        writeln!(out, "{answer}")?;
        out.flush()?;
    }
    Ok(())
}
