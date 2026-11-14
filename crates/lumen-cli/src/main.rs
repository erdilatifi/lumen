use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use lumen_core::events::QueryEvent;
use lumen_core::types::{LlmPolicy, Verdict};
use lumen_ingest::IngestSource;
use lumen_server::answer::AnswerRequest;
use lumen_server::retrieve::RetrieveRequest;
use lumen_server::{Engine, ServerConfig};

#[derive(Parser)]
#[command(name = "lumen", version, about = "A RAG engine in one binary that proves its answers and measures itself")]
struct Cli {
    #[arg(long, global = true, env = "LUMEN_DATA_DIR")]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Ingest {
        source: String,
        #[arg(long, short, default_value = "docs")]
        collection: String,
        #[arg(long)]
        pipeline: Option<String>,
        #[arg(long, value_parser = ["local_only", "remote_allowed"], default_value = "local_only")]
        policy: String,
    },
    Query {
        query: String,
        #[arg(long, short, default_value = "docs")]
        collection: String,
        #[arg(long, short, default_value_t = 5)]
        k: usize,
        #[arg(long)]
        rerank: bool,
        #[arg(long)]
        json: bool,
    },
    Ask {
        query: String,
        #[arg(long, short, default_value = "docs")]
        collection: String,
        #[arg(long)]
        provider: Option<String>,
        #[arg(long)]
        rerank: bool,
        #[arg(long)]
        json: bool,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn,lumen=info".into()))
        .with_writer(std::io::stderr)
        .init();
    let cli = Cli::parse();
    let config = ServerConfig::load(cli.data_dir.as_deref())?;
    match cli.command {
        Command::Ingest { source, collection, pipeline, policy } => ingest(config, &source, &collection, pipeline, &policy).await,
        Command::Query { query, collection, k, rerank, json } => {
            let engine = Engine::new(config)?;
            let req = RetrieveRequest { collection, query, k: Some(k), rerank: rerank.then_some(true), ..Default::default() };
            let r = engine.retrieve(&req).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
                return Ok(());
            }
            println!("{} hits in {:.1} ms (index {})", r.hits.len(), r.timings.total_ms, r.index.id);
            for h in r.hits.iter().take(k) {
                let heading = h.chunk.heading_path.join(" > ");
                let score = h.rerank_score.or(h.dense_score).unwrap_or(h.fused_score);
                println!("\n#{} {:.3}  {}  [{}..{}]  {}", h.rank + 1, score, h.document_uri, h.chunk.start, h.chunk.end, heading);
                let preview: String = h.chunk.text.chars().take(240).collect();
                println!("   {}", preview.replace('\n', " "));
            }
            Ok(())
        }
        Command::Ask { query, collection, provider, rerank, json } => {
            let engine = Engine::new(config)?;
            let req = AnswerRequest {
                retrieve: RetrieveRequest { collection, query, rerank: rerank.then_some(true), ..Default::default() },
                provider,
                ..Default::default()
            };
            ask(engine, req, json).await
        }
    }
}

async fn ingest(config: ServerConfig, source: &str, collection: &str, pipeline: Option<String>, policy: &str) -> Result<()> {
    let engine = Engine::new(config)?;
    let pipeline = engine.pipeline(pipeline.as_deref())?;
    let c = engine.store.create_collection(collection, LlmPolicy::parse(policy))?;
    let scratch = engine.config.data_dir.join("scratch");
    let docs = lumen_ingest::load(&IngestSource::parse(source), &scratch).await.with_context(|| format!("loading {source}"))?;
    eprintln!("loaded {} documents from {source}", docs.len());
    let report = engine
        .ingest(&c, docs, &pipeline, |p, uri| {
            if (p * 100.0) as usize % 10 == 0 {
                eprintln!("  {:>3.0}%  {uri}", p * 100.0);
            }
        })
        .await?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

async fn ask(engine: Arc<Engine>, req: AnswerRequest, json: bool) -> Result<()> {
    let mut rx = engine.answer(req, "cli");
    let mut events = Vec::new();
    while let Some(event) = rx.recv().await {
        if !json {
            match &event {
                QueryEvent::Retrieval { sources, .. } => {
                    eprintln!("retrieved {} sources", sources.len());
                }
                QueryEvent::Token { text } => print!("{text}"),
                QueryEvent::ClaimCheck(c) => {
                    let mark = match c.verdict {
                        Verdict::Supported => "supported",
                        Verdict::Partial => "partial",
                        Verdict::Unsupported => "UNSUPPORTED",
                    };
                    eprintln!("\n  [claim {}] {mark} ({:.2})", c.sentence_index + 1, c.score);
                }
                QueryEvent::Abstain { reason, message, .. } => eprintln!("\nabstain ({reason:?}): {message}"),
                QueryEvent::Done { confidence, coverage, generator, timings, .. } => {
                    println!();
                    eprintln!(
                        "confidence {:.2}  coverage {}  generator {generator}  total {:.0} ms",
                        confidence,
                        coverage.map(|c| format!("{c:.2}")).unwrap_or("-".into()),
                        timings.total_ms
                    );
                }
                QueryEvent::Error { message } => eprintln!("\nerror: {message}"),
                QueryEvent::Citation { .. } => {}
            }
        }
        events.push(event);
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&events)?);
    }
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    Ok(())
}
