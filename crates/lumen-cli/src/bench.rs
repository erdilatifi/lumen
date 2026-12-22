use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result};
use lumen_core::pack::Source;
use lumen_core::traits::under;
use lumen_core::types::{Chunk, LlmPolicy};
use lumen_verify::typed::Glossary;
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

#[derive(Deserialize)]
struct Answer {
    id: String,
    answer: String,
    sources: Vec<Source>,
    chunks: Vec<Chunk>,
    #[serde(default)]
    question: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Row {
    Answer(Answer),
    Claim(Claim),
}

struct Case {
    id: String,
    question: String,
    sentence: String,
    offsets: (usize, usize),
    sources: Vec<Source>,
    chunks: HashMap<String, Chunk>,
}

impl Row {
    fn cases(self) -> Vec<Case> {
        match self {
            Row::Claim(claim) => {
                let (source, chunks) = evidence(&claim);
                let sentence = format!("{} [S1]", claim.claim);
                vec![Case {
                    id: claim.id,
                    question: String::new(),
                    offsets: (0, sentence.len()),
                    sentence,
                    sources: vec![source],
                    chunks,
                }]
            }
            Row::Answer(a) => {
                let chunks: HashMap<String, Chunk> =
                    a.chunks.into_iter().map(|c| (c.id.clone(), c)).collect();
                lumen_server::verify::answer_sentences(&a.answer)
                    .into_iter()
                    .enumerate()
                    .map(|(i, (s, e))| Case {
                        id: format!("{}#{i}", a.id),
                        question: a.question.clone(),
                        sentence: a.answer[s..e].to_string(),
                        offsets: (s, e),
                        sources: a.sources.clone(),
                        chunks: chunks.clone(),
                    })
                    .collect()
            }
        }
    }
}

#[derive(Serialize)]
struct Scored<'a> {
    id: &'a str,
    verifier: &'a str,
    verdict: lumen_core::types::Verdict,
    status: Option<lumen_core::events::ClaimStatus>,
    contradicted: bool,
    score: f32,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    unmatched: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    evidence: Option<&'a str>,
    ms: f64,
}

fn read_cases(path: &Path) -> Result<Vec<Case>> {
    let file = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    std::io::BufReader::new(file)
        .lines()
        .filter(|l| l.as_ref().map_or(true, |l| !l.trim().is_empty()))
        .map(|l| Ok(serde_json::from_str::<Row>(&l?)?.cases()))
        .collect::<Result<Vec<_>>>()
        .map(|cases| cases.into_iter().flatten().collect())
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
    policy: LlmPolicy,
    out: &mut dyn Write,
) -> Result<()> {
    let cases = read_cases(claims)?;
    for id in verifiers {
        let verifier = lumen_models::load_verifier(id, models)
            .await
            .with_context(|| format!("loading verifier {id}"))?;
        let verifier = under(verifier, policy).with_context(|| format!("using verifier {id}"))?;
        let mut total = 0.0;
        for case in &cases {
            let started = Instant::now();
            let unguarded = lumen_server::verify::assess(
                verifier.as_ref(),
                0,
                &case.sentence,
                case.offsets,
                lumen_server::verify::Evidence {
                    question: &case.question,
                    sources: &case.sources,
                    chunks: &case.chunks,
                },
            )?;
            let legacy = lumen_server::verify::guard(unguarded.clone());
            let check = lumen_verify::typed::apply(
                legacy.clone(),
                &Glossary::default(),
                &lumen_verify::typed::SHIPPED,
            );
            let contradicted = lumen_server::verify::contradiction(
                0,
                &case.sentence,
                case.offsets,
                &case.sources,
                &case.chunks,
            )
            .is_some();
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            total += ms;
            for (name, c) in [
                (id.clone(), &check),
                (format!("{id} legacy"), &legacy),
                (format!("{id} unguarded"), &unguarded),
            ] {
                let row = Scored {
                    id: &case.id,
                    verifier: &name,
                    verdict: c.verdict,
                    status: c.status,
                    contradicted,
                    score: c.score,
                    unmatched: &c.unmatched,
                    evidence: c.evidence.first().map(|e| e.text.as_str()),
                    ms,
                };
                writeln!(out, "{}", serde_json::to_string(&row)?)?;
            }
        }
        eprintln!(
            "{id}: {} claims, mean {:.1} ms per claim",
            cases.len(),
            total / cases.len().max(1) as f64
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

#[derive(Deserialize)]
struct RerankPair {
    query: String,
    passage: String,
}

#[derive(Serialize)]
struct RerankScore {
    score: f32,
    ms: f64,
}

pub async fn rerank_file(
    model: &str,
    input: &Path,
    models: &Path,
    out: &mut dyn Write,
) -> Result<()> {
    let reranker = lumen_models::load_reranker(model, models)
        .await
        .with_context(|| format!("loading reranker {model}"))?;
    let file =
        std::fs::File::open(input).with_context(|| format!("opening {}", input.display()))?;
    let mut count = 0usize;
    for line in std::io::BufReader::new(file).lines() {
        let pair: RerankPair = serde_json::from_str(&line?)?;
        let started = Instant::now();
        let score = reranker.score(&pair.query, &[pair.passage])?[0];
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        serde_json::to_writer(&mut *out, &RerankScore { score, ms })?;
        out.write_all(b"\n")?;
        count += 1;
    }
    eprintln!("{count} pairs scored with {model}");
    Ok(())
}

#[derive(Deserialize)]
struct RevisionPair {
    id: String,
    old: String,
    new: String,
    spans: Vec<(usize, usize)>,
}

fn landing(found: lumen_core::span::Reanchor) -> serde_json::Value {
    use lumen_core::span::Reanchor;
    match found {
        Reanchor::Exact { start, end } => {
            serde_json::json!({ "kind": "exact", "start": start, "end": end })
        }
        Reanchor::Fuzzy { start, end } => {
            serde_json::json!({ "kind": "fuzzy", "start": start, "end": end })
        }
        Reanchor::Stale => serde_json::json!({ "kind": "stale" }),
    }
}

pub fn remap_file(input: &Path, out: &mut dyn Write) -> Result<()> {
    use lumen_core::remap::{DiffMap, Remap, remap};
    use lumen_core::span::{Anchor, reanchor};
    let file =
        std::fs::File::open(input).with_context(|| format!("opening {}", input.display()))?;
    for (n, line) in std::io::BufReader::new(file).lines().enumerate() {
        let pair: RevisionPair =
            serde_json::from_str(&line?).with_context(|| format!("line {}", n + 1))?;
        let old_len = pair.old.chars().count();
        let diff = DiffMap::new(&pair.old, &pair.new);
        for (start, end) in pair.spans {
            anyhow::ensure!(
                start <= end && end <= old_len,
                "{}: span [{start}, {end}) is outside the old text of {old_len} code points",
                pair.id
            );
            let anchor = Anchor::capture(&pair.old, start, end);
            let row = serde_json::json!({
                "id": pair.id,
                "start": start,
                "end": end,
                "diff_available": diff.is_some(),
                "anchor": landing(reanchor(&pair.new, &anchor)),
                "diff": diff.as_ref().map_or(Remap::Stale, |d| d.span(start, end)),
                "both": remap(diff.as_ref(), &pair.new, &anchor, start, end),
            });
            writeln!(out, "{row}")?;
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct GuardItem {
    id: String,
    claim: String,
    evidence: String,
}

pub fn guards_file(input: &Path, glossary: &Glossary, out: &mut dyn Write) -> Result<()> {
    let file =
        std::fs::File::open(input).with_context(|| format!("opening {}", input.display()))?;
    for (n, line) in std::io::BufReader::new(file).lines().enumerate() {
        let item: GuardItem =
            serde_json::from_str(&line?).with_context(|| format!("line {}", n + 1))?;
        let span = lumen_core::events::EvidenceSpan {
            source_tag: "S1".into(),
            document_id: item.id.clone(),
            revision: 1,
            start: 0,
            end: item.evidence.len(),
            text: item.evidence,
            score: 1.0,
        };
        let fired =
            lumen_verify::typed::check(&item.claim, &[span], glossary, &lumen_verify::typed::ALL)
                .map(|kind| format!("{kind:?}").to_lowercase());
        writeln!(
            out,
            "{}",
            serde_json::json!({ "id": item.id, "fired": fired })
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claim_rows_cite_their_premise_and_answer_rows_split_into_sentences() {
        let claim = r#"{"id":"c1","claim":"Rust has owners.","premise":{"document_id":"d","start":0,"text":"Rust has owners."}}"#;
        let cases = serde_json::from_str::<Row>(claim).unwrap().cases();
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].sentence, "Rust has owners. [S1]");

        let answer = r#"{"id":"a1","answer":"Rust has owners [S1]. Values drop at scope end [S1].",
            "sources":[{"tag":"S1","document_id":"d","chunk_ids":["k"],"start":0,"end":5,"text":"t","tokens":1,"score":1.0}],
            "chunks":[{"id":"k","index_id":"i","document_id":"d","ordinal":0,"start":0,"end":5,"heading_path":[],"text":"t","tokens":1}]}"#;
        let cases = serde_json::from_str::<Row>(answer).unwrap().cases();
        let ids: Vec<&str> = cases.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["a1#0", "a1#1"]);
        assert_eq!(cases[1].sentence, "Values drop at scope end [S1].");
        assert!(cases[1].chunks.contains_key("k"));
    }

    #[tokio::test]
    async fn verify_rows_carry_the_best_evidence_span() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("claims.jsonl");
        std::fs::write(
            &input,
            r#"{"id":"c1","claim":"Rust has owners.","premise":{"document_id":"d","start":0,"text":"Rust has owners."}}"#,
        )
        .unwrap();
        let mut out = Vec::new();
        verify_bench(
            &input,
            &["lexical".into()],
            dir.path(),
            LlmPolicy::NoLlm,
            &mut out,
        )
        .await
        .unwrap();
        let rows: Vec<serde_json::Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(rows.len(), 3);
        assert!(
            rows.iter()
                .all(|r| r["evidence"].as_str().unwrap().contains("Rust has owners"))
        );
    }

    #[test]
    fn remap_rows_carry_every_method_per_span() {
        let pair = serde_json::json!({
            "id": "p",
            "old": "# T

Alpha beta gamma.
Delta epsilon.
",
            "new": "# T

New line.
Alpha beta gamma.
Delta epsilon.
",
            "spans": [[5, 22], [23, 37]],
        });
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("pairs.jsonl");
        std::fs::write(
            &input,
            format!(
                "{pair}
"
            ),
        )
        .unwrap();
        let mut out = Vec::new();
        remap_file(&input, &mut out).unwrap();
        let rows: Vec<serde_json::Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0]["anchor"],
            serde_json::json!({"kind": "exact", "start": 15, "end": 32})
        );
        assert_eq!(rows[0]["diff"]["kind"], "moved");
        assert_eq!(rows[0]["both"], rows[0]["diff"]);
        assert_eq!(rows[1]["diff_available"], true);
    }

    #[test]
    fn remap_rejects_spans_outside_the_old_text() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("pairs.jsonl");
        std::fs::write(
            &input,
            r#"{"id":"p","old":"ab","new":"ab","spans":[[0,3]]}"#,
        )
        .unwrap();
        let error = remap_file(&input, &mut Vec::new()).unwrap_err();
        assert!(error.to_string().contains("outside the old text"));
    }

    #[test]
    fn guard_rows_name_the_kind_that_fired() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("items.jsonl");
        let rows = [
            serde_json::json!({"id": "f", "claim": "The job takes 15 hours.", "evidence": "The job takes 15 minutes."}),
            serde_json::json!({"id": "h", "claim": "The job takes 15 minutes.", "evidence": "The job takes 15 minutes."}),
        ];
        std::fs::write(
            &input,
            rows.map(|r| r.to_string()).join(
                "
",
            ),
        )
        .unwrap();
        let mut out = Vec::new();
        guards_file(&input, &Glossary::default(), &mut out).unwrap();
        let fired: Vec<serde_json::Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap()["fired"].clone())
            .collect();
        assert_eq!(fired, [serde_json::json!("unit"), serde_json::Value::Null]);
    }
}
