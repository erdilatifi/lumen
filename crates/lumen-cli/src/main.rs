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
#[command(
    name = "lumen",
    version,
    about = "A RAG engine in one binary that proves its answers and measures itself"
)]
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
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, short, default_value_t = 7700)]
        port: u16,
    },
    Mcp,
    MockLlm {
        #[arg(long, short, default_value_t = 7701)]
        port: u16,
        #[arg(long)]
        fail_every: Option<u64>,
        #[arg(long, default_value_t = 15)]
        delay_ms: u64,
    },
    Key {
        #[command(subcommand)]
        action: KeyAction,
    },
    Lab {
        #[command(subcommand)]
        action: LabAction,
    },
    Openapi,
}

#[derive(Subcommand)]
enum KeyAction {
    Create { name: String },
    List,
    Revoke { id: String },
}

#[derive(Subcommand)]
enum LabAction {
    Promote {
        trace_id: String,
        #[arg(long, default_value = "promoted")]
        eval_set: String,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,lumen=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let cli = Cli::parse();
    let config = ServerConfig::load(cli.data_dir.as_deref())?;
    match cli.command {
        Command::Ingest {
            source,
            collection,
            pipeline,
            policy,
        } => ingest(config, &source, &collection, pipeline, &policy).await,
        Command::Query {
            query,
            collection,
            k,
            rerank,
            json,
        } => {
            let engine = Engine::new(config)?;
            let req = RetrieveRequest {
                collection,
                query,
                k: Some(k),
                rerank: rerank.then_some(true),
                ..Default::default()
            };
            let r = engine.retrieve(&req).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
                return Ok(());
            }
            println!(
                "{} hits in {:.1} ms (index {})",
                r.hits.len(),
                r.timings.total_ms,
                r.index.id
            );
            for h in r.hits.iter().take(k) {
                let heading = h.chunk.heading_path.join(" > ");
                let score = h.rerank_score.or(h.dense_score).unwrap_or(h.fused_score);
                println!(
                    "\n#{} {:.3}  {}  [{}..{}]  {}",
                    h.rank + 1,
                    score,
                    h.document_uri,
                    h.chunk.start,
                    h.chunk.end,
                    heading
                );
                let preview: String = h.chunk.text.chars().take(240).collect();
                println!("   {}", preview.replace('\n', " "));
            }
            Ok(())
        }
        Command::Ask {
            query,
            collection,
            provider,
            rerank,
            json,
        } => {
            let engine = Engine::new(config)?;
            let req = AnswerRequest {
                retrieve: RetrieveRequest {
                    collection,
                    query,
                    rerank: rerank.then_some(true),
                    ..Default::default()
                },
                provider,
                ..Default::default()
            };
            ask(engine, req, json).await
        }
        Command::Serve { host, port } => {
            let engine = Engine::new(config)?;
            let addr = format!("{host}:{port}")
                .parse()
                .context("invalid host or port")?;
            lumen_server::api::serve(engine, addr).await?;
            Ok(())
        }
        Command::Mcp => {
            let engine = Engine::new(config)?;
            lumen_server::mcp::serve_stdio(engine).await?;
            Ok(())
        }
        Command::MockLlm {
            port,
            fail_every,
            delay_ms,
        } => {
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
            eprintln!("mock LLM (OpenAI-compatible, extractive) on http://127.0.0.1:{port}/v1");
            let options = lumen_server::mock::MockOptions {
                fail_every,
                delay_ms,
            };
            axum::serve(listener, lumen_server::mock::router(options)).await?;
            Ok(())
        }
        Command::Key { action } => {
            let engine = Engine::new(config)?;
            match action {
                KeyAction::Create { name } => {
                    let key = lumen_server::api::guard::generate_key();
                    let record = engine.store.insert_api_key(
                        &name,
                        &key[..12],
                        &lumen_server::api::guard::hash_key(&key),
                    )?;
                    eprintln!(
                        "created key {} ({}); it is shown once:",
                        record.id, record.name
                    );
                    println!("{key}");
                }
                KeyAction::List => {
                    for k in engine.store.api_keys()? {
                        println!(
                            "{}  {}  {}…  {}",
                            k.id,
                            k.name,
                            k.prefix,
                            if k.revoked { "revoked" } else { "active" }
                        );
                    }
                }
                KeyAction::Revoke { id } => {
                    anyhow::ensure!(engine.store.revoke_api_key(&id)?, "no key {id}");
                    println!("revoked {id}");
                }
            }
            Ok(())
        }
        Command::Lab {
            action: LabAction::Promote { trace_id, eval_set },
        } => {
            let engine = Engine::new(config)?;
            let app = lumen_server::api::router(engine);
            let request = axum::http::Request::post(format!("/v1/traces/{trace_id}/promote"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({ "eval_set": eval_set }).to_string(),
                ))?;
            let response = tower::ServiceExt::oneshot(app, request).await?;
            let status = response.status();
            let body = axum::body::to_bytes(response.into_body(), 1 << 20).await?;
            anyhow::ensure!(status.is_success(), "{}", String::from_utf8_lossy(&body));
            println!("{}", String::from_utf8_lossy(&body));
            Ok(())
        }
        Command::Openapi => {
            println!("{}", lumen_server::api::openapi_json());
            Ok(())
        }
    }
}

async fn ingest(
    config: ServerConfig,
    source: &str,
    collection: &str,
    pipeline: Option<String>,
    policy: &str,
) -> Result<()> {
    let engine = Engine::new(config)?;
    let pipeline = engine.pipeline(pipeline.as_deref())?;
    let c = engine
        .store
        .create_collection(collection, LlmPolicy::parse(policy))?;
    let scratch = engine.config.data_dir.join("scratch");
    let docs = lumen_ingest::load(&IngestSource::parse(source), &scratch)
        .await
        .with_context(|| format!("loading {source}"))?;
    eprintln!("loaded {} documents from {source}", docs.len());
    let report = engine
        .ingest(&c, docs, &pipeline, |p, uri| {
            if ((p * 100.0) as usize).is_multiple_of(10) {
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
                    eprintln!(
                        "\n  [claim {}] {mark} ({:.2})",
                        c.sentence_index + 1,
                        c.score
                    );
                }
                QueryEvent::Abstain {
                    reason, message, ..
                } => eprintln!("\nabstain ({reason:?}): {message}"),
                QueryEvent::Done {
                    confidence,
                    coverage,
                    generator,
                    timings,
                    ..
                } => {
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
