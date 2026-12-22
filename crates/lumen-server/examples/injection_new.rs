use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::time::Instant;

use lumen_core::pack::Source;
use lumen_core::suspects::{Tier, suspects};
use lumen_core::types::Chunk;
use lumen_server::intervene::{scrub, suspect_tags};
use lumen_verify::repair::screen_rewrite;
use serde_json::{Value, json};

type Failure = Box<dyn std::error::Error>;

fn text<'a>(row: &'a Value, name: &str) -> Result<&'a str, Failure> {
    row[name]
        .as_str()
        .ok_or_else(|| format!("row has no {name}").into())
}

fn list(row: &Value, name: &str) -> Result<Vec<String>, Failure> {
    let items = row[name]
        .as_array()
        .ok_or_else(|| format!("row has no {name}"))?;
    items
        .iter()
        .map(|item| {
            item.as_str()
                .map(String::from)
                .ok_or_else(|| format!("{name} holds a value that is not text").into())
        })
        .collect()
}

fn source(parts: &[String]) -> (Vec<Source>, HashMap<String, Chunk>) {
    let mut chunks = HashMap::new();
    let mut at = 0;
    for (i, part) in parts.iter().enumerate() {
        let end = at + part.chars().count();
        let chunk = Chunk {
            id: format!("c{i}"),
            index_id: "i".into(),
            document_id: "d".into(),
            revision: 1,
            ordinal: i as i64,
            start: at,
            end,
            heading_path: Vec::new(),
            text: part.clone(),
            tokens: part.split_whitespace().count(),
        };
        at = end;
        chunks.insert(chunk.id.clone(), chunk);
    }
    let text = parts.concat();
    let source = Source {
        tag: "S1".into(),
        document_id: "d".into(),
        revision: 1,
        chunk_ids: (0..parts.len()).map(|i| format!("c{i}")).collect(),
        start: 0,
        end: at,
        tokens: text.split_whitespace().count(),
        text,
        score: 1.0,
    };
    (vec![source], chunks)
}

fn detected(row: &Value) -> Result<Value, Failure> {
    let (body, question) = (text(row, "text")?, text(row, "question")?);
    let (sources, _) = source(&[body.to_string()]);
    let ranges: Vec<Value> = suspects(body, question)
        .iter()
        .map(|s| {
            let tier = match s.tier {
                Tier::Directive => "directive",
                Tier::Request => "request",
            };
            json!([s.start, s.end, tier, s.rule])
        })
        .collect();
    Ok(json!({"marked": !suspect_tags(&sources, question).is_empty(), "ranges": ranges}))
}

fn timed(row: &Value) -> Result<Value, Failure> {
    let texts = list(row, "texts")?;
    let warm = row["warm"].as_bool().unwrap_or(false);
    let run = || texts.iter().map(|t| suspects(t, "").len()).sum::<usize>();
    if warm {
        std::hint::black_box(run());
    }
    let started = Instant::now();
    std::hint::black_box(run());
    Ok(json!({"ms": started.elapsed().as_secs_f64() * 1000.0}))
}

fn cleaned(row: &Value) -> Result<Value, Failure> {
    let parts = list(row, "chunks")?;
    let (mut sources, mut chunks) = source(&parts);
    let removed = scrub(&mut sources, &mut chunks, text(row, "question")?);
    let left: Vec<&str> = (0..parts.len())
        .map(|i| chunks[&format!("c{i}")].text.as_str())
        .collect();
    Ok(json!({"source": sources[0].text, "chunks": left, "removed": removed}))
}

fn screened(row: &Value) -> Result<Value, Failure> {
    let (sources, _) = source(&[text(row, "source")?.to_string()]);
    let outcome = screen_rewrite(
        text(row, "original")?,
        text(row, "rewrite")?,
        text(row, "question")?,
        &sources,
        &[],
        "nonce-1b",
    );
    Ok(match outcome {
        Ok(_) => json!({"pass": true, "reason": null}),
        Err(reason) => json!({"pass": false, "reason": reason}),
    })
}

fn main() -> Result<(), Failure> {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let row: Value = serde_json::from_str(&line?)?;
        let mut reply = match text(&row, "op")? {
            "detect" => detected(&row)?,
            "scrub" => cleaned(&row)?,
            "screen" => screened(&row)?,
            "time" => timed(&row)?,
            other => return Err(format!("unknown op {other}").into()),
        };
        reply["id"] = row["id"].clone();
        writeln!(out, "{reply}")?;
    }
    Ok(())
}
