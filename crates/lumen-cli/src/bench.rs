use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result};
use lumen_core::pack::Source;
use lumen_core::types::Chunk;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct Premise {
    document_id: String,
    start: usize,
    text: String,
}

#[derive(Deserialize)]
struct Claim {
    id: String,
    claim: String,
    premise: Premise,
}

#[derive(Serialize)]
struct Scored<'a> {
    id: &'a str,
    verifier: &'a str,
    verdict: lumen_core::types::Verdict,
    score: f32,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    unmatched: &'a [String],
    ms: f64,
}

fn read_claims(path: &Path) -> Result<Vec<Claim>> {
    let file = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    std::io::BufReader::new(file)
        .lines()
        .filter(|l| l.as_ref().map_or(true, |l| !l.trim().is_empty()))
        .map(|l| Ok(serde_json::from_str(&l?)?))
        .collect()
}

fn evidence(claim: &Claim) -> (Source, HashMap<String, Chunk>) {
    let p = &claim.premise;
    let end = p.start + p.text.chars().count();
    let chunk = Chunk {
        id: claim.id.clone(),
        index_id: "bench".into(),
        document_id: p.document_id.clone(),
        revision: 1,
        ordinal: 0,
        start: p.start,
        end,
        heading_path: vec![],
        text: p.text.clone(),
        tokens: lumen_core::text::token_count(&p.text),
    };
    let source = Source {
        tag: "S1".into(),
        document_id: p.document_id.clone(),
        revision: 1,
        chunk_ids: vec![claim.id.clone()],
        start: p.start,
        end,
        text: p.text.clone(),
        tokens: chunk.tokens,
        score: 1.0,
    };
    (source, HashMap::from([(claim.id.clone(), chunk)]))
}

pub async fn verify_bench(
    claims: &Path,
    verifiers: &[String],
    models: &Path,
    out: &mut dyn Write,
) -> Result<()> {
    let claims = read_claims(claims)?;
    for id in verifiers {
        let verifier = lumen_models::load_verifier(id, models)
            .await
            .with_context(|| format!("loading verifier {id}"))?;
        let mut total = 0.0;
        for claim in &claims {
            let (source, chunks) = evidence(claim);
            let sentence = format!("{} [S1]", claim.claim);
            let started = Instant::now();
            let unguarded = lumen_server::verify::assess(
                verifier.as_ref(),
                0,
                &sentence,
                (0, sentence.len()),
                std::slice::from_ref(&source),
                &chunks,
            );
            let check = lumen_server::verify::guard(unguarded.clone());
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            total += ms;
            for (name, c) in [
                (id.clone(), &check),
                (format!("{id} unguarded"), &unguarded),
            ] {
                let row = Scored {
                    id: &claim.id,
                    verifier: &name,
                    verdict: c.verdict,
                    score: c.score,
                    unmatched: &c.unmatched,
                    ms,
                };
                writeln!(out, "{}", serde_json::to_string(&row)?)?;
            }
        }
        eprintln!(
            "{id}: {} claims, mean {:.1} ms per claim",
            claims.len(),
            total / claims.len().max(1) as f64
        );
    }
    Ok(())
}

pub async fn embed_file(
    model: &str,
    input: &Path,
    query: bool,
    models: &Path,
    out: &mut dyn Write,
) -> Result<()> {
    let embedder = lumen_models::load_embedder(model, models)
        .await
        .with_context(|| format!("loading embedder {model}"))?;
    let file =
        std::fs::File::open(input).with_context(|| format!("opening {}", input.display()))?;
    let texts: Vec<String> = std::io::BufReader::new(file)
        .lines()
        .map(|l| Ok(serde_json::from_str::<String>(&l?)?))
        .collect::<Result<_>>()?;
    let kind = if query {
        lumen_core::traits::EmbedKind::Query
    } else {
        lumen_core::traits::EmbedKind::Passage
    };
    let mut vectors = Vec::with_capacity(texts.len());
    for batch in texts.chunks(32) {
        vectors.extend(embedder.embed(batch, kind)?);
    }
    let dim = vectors.first().map_or(0, Vec::len);
    out.write_all(&(vectors.len() as u32).to_le_bytes())?;
    out.write_all(&(dim as u32).to_le_bytes())?;
    for x in vectors.iter().flatten() {
        out.write_all(&x.to_le_bytes())?;
    }
    eprintln!("{} texts embedded with {model} ({dim} dims)", vectors.len());
    Ok(())
}
