mod bench;

use std::cell::Cell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use lumen_core::events::QueryEvent;
use lumen_core::temporal::{Validity, parse_time};
use lumen_core::types::{LlmPolicy, Verdict};
use lumen_ingest::{IngestSource, Loaded};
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
    #[arg(long, global = true, value_parser = parse_profile)]
    profile: Option<lumen_models::Profile>,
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
        #[arg(long, value_parser = date)]
        valid_from: Option<i64>,
        #[arg(long, value_parser = date)]
        valid_until: Option<i64>,
    },
    Query {
        query: String,
        #[arg(long, short, default_value = "docs")]
        collection: String,
        #[arg(long, short, default_value_t = 5)]
        k: usize,
        #[arg(long)]
        rerank: bool,
        #[arg(long, value_name = "DATE")]
        as_of: Option<String>,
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
        #[arg(long, value_name = "DATE")]
        as_of: Option<String>,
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
    Index {
        #[command(subcommand)]
        action: IndexAction,
    },
    Collection {
        #[command(subcommand)]
        action: CollectionAction,
    },
    Lab {
        #[command(subcommand)]
        action: LabAction,
    },
    Openapi,
    Pull {
        #[arg(default_value = lumen_models::DEFAULT_READER)]
        model: String,
    },
    Gc {
        #[arg(long, default_value_t = 30)]
        days: i64,
    },
}

#[derive(Subcommand)]
enum KeyAction {
    Create {
        name: String,
        #[arg(long, value_delimiter = ',')]
        groups: Vec<String>,
    },
    List,
    Revoke {
        id: String,
    },
    Groups {
        id: String,
        #[arg(value_delimiter = ',')]
        groups: Vec<String>,
    },
}

#[derive(Subcommand)]
enum CollectionAction {
    List,
    Groups {
        collection: String,
        #[arg(value_delimiter = ',')]
        groups: Vec<String>,
    },
}

#[derive(Subcommand)]
enum IndexAction {
    List,
    Rm { id: String },
}

#[derive(Subcommand)]
enum LabAction {
    Promote {
        trace_id: String,
        #[arg(long, default_value = "promoted")]
        eval_set: String,
    },
    VerifyBench {
        claims: PathBuf,
        #[arg(
            long,
            value_delimiter = ',',
            default_value = "lexical,nli-deberta-v3-xsmall,nli-deberta-v3-small"
        )]
        verifiers: Vec<String>,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    Embed {
        input: PathBuf,
        #[arg(long, default_value = "bge-small-en-v1.5")]
        model: String,
        #[arg(long)]
        query: bool,
        #[arg(long)]
        out: PathBuf,
    },
}

fn date(text: &str) -> std::result::Result<i64, String> {
    parse_time(text).ok_or_else(|| format!("`{text}` is not a date such as 2024-06-30"))
}

fn open_or(groups: &[String]) -> String {
    if groups.is_empty() {
        "open".into()
    } else {
        groups.join(",")
    }
}

fn dotenv_pairs(text: &str) -> Vec<(&str, &str)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim(), unquote(v)))
        .filter(|(k, v)| !k.is_empty() && !v.is_empty())
        .collect()
}

fn unquote(value: &str) -> &str {
    value
        .trim()
        .trim_end_matches(';')
        .trim_end()
        .trim_matches(['"', '\''])
}

fn load_dotenv() {
    let root = lumen_server::config::find_configs_dir()
        .parent()
        .map(PathBuf::from)
        .unwrap_or_default();
    let Ok(text) = std::fs::read_to_string(root.join(".env")) else {
        return;
    };
    for (key, value) in dotenv_pairs(&text) {
        if std::env::var_os(key).is_none() {
            unsafe { std::env::set_var(key, value) };
        }
    }
}

fn parse_profile(text: &str) -> std::result::Result<lumen_models::Profile, String> {
    lumen_models::Profile::parse(text)
        .ok_or_else(|| "expected lite, standard, workstation or server".to_string())
}

fn profile_var() -> Option<lumen_models::Profile> {
    let text = std::env::var("LUMEN_PROFILE").ok()?;
    let profile = lumen_models::Profile::parse(&text);
    if profile.is_none() {
        eprintln!("ignoring LUMEN_PROFILE={text}: expected lite, standard, workstation or server");
    }
    profile
}

fn main() -> Result<()> {
    let from_process = std::env::var_os("LUMEN_PROFILE").is_some();
    let env_profile = profile_var();
    load_dotenv();
    let config_profile = if from_process { None } else { profile_var() };
    let cli = Cli::parse();
    lumen_models::init_system(cli.profile, env_profile, config_profile);
    let budget = lumen_models::cpu_budget();
    if std::env::var_os("RAYON_NUM_THREADS").is_none() {
        unsafe { std::env::set_var("RAYON_NUM_THREADS", budget.rayon.to_string()) };
    }
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(budget.tokio)
        .enable_all()
        .build()?
        .block_on(run(cli))
}

async fn run(cli: Cli) -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,lumen=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let config = ServerConfig::load(cli.data_dir.as_deref())?;
    match cli.command {
        Command::Ingest {
            source,
            collection,
            pipeline,
            policy,
            valid_from,
            valid_until,
        } => {
            let validity = Validity {
                valid_from,
                valid_until,
                supersedes: None,
            };
            ingest(config, &source, &collection, pipeline, &policy, validity).await
        }
        Command::Query {
            query,
            collection,
            k,
            rerank,
            as_of,
            json,
        } => {
            let engine = Engine::new(config)?;
            let req = RetrieveRequest {
                collection,
                query,
                k: Some(k),
                rerank: rerank.then_some(true),
                as_of,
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
            as_of,
            json,
        } => {
            let engine = Engine::new(config)?;
            let req = AnswerRequest {
                retrieve: RetrieveRequest {
                    collection,
                    query,
                    rerank: rerank.then_some(true),
                    as_of,
                    ..Default::default()
                },
                provider,
                ..Default::default()
            };
            ask(engine, req, json).await
        }
        Command::Serve { host, port } => {
            let addr = format!("{host}:{port}")
                .parse()
                .context("invalid host or port")?;
            eprintln!("{}", serve_banner(&config, &host, port));
            let engine = Engine::new(config)?;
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
                KeyAction::Create { name, groups } => {
                    let key = lumen_server::api::guard::generate_key();
                    let record = engine.store.insert_api_key(
                        &name,
                        &key[..12],
                        &lumen_server::api::guard::hash_key(&key),
                        &groups,
                    )?;
                    eprintln!(
                        "created key {} ({}) in groups [{}]; it is shown once:",
                        record.id,
                        record.name,
                        record.groups.join(",")
                    );
                    println!("{key}");
                }
                KeyAction::List => {
                    for k in engine.store.api_keys()? {
                        println!(
                            "{}  {}  {}…  {}  [{}]",
                            k.id,
                            k.name,
                            k.prefix,
                            if k.revoked { "revoked" } else { "active" },
                            k.groups.join(",")
                        );
                    }
                }
                KeyAction::Revoke { id } => {
                    anyhow::ensure!(engine.store.revoke_api_key(&id)?, "no key {id}");
                    println!("revoked {id}");
                }
                KeyAction::Groups { id, groups } => {
                    let key = engine.store.set_key_groups(&id, &groups)?;
                    println!("{}  [{}]", key.id, key.groups.join(","));
                }
            }
            Ok(())
        }
        Command::Collection { action } => {
            let engine = Engine::new(config)?;
            match action {
                CollectionAction::List => {
                    for c in engine.store.collections()? {
                        println!(
                            "{}  {}  {} documents  [{}]",
                            c.id,
                            c.name,
                            c.document_count,
                            open_or(&c.read_groups)
                        );
                    }
                }
                CollectionAction::Groups { collection, groups } => {
                    let c = engine.collection(&collection)?;
                    engine.store.set_read_groups(&c.id, &groups)?;
                    let c = engine.collection(&c.id)?;
                    println!("{}  [{}]", c.name, open_or(&c.read_groups));
                }
            }
            Ok(())
        }
        Command::Index { action } => {
            let engine = Engine::new(config)?;
            match action {
                IndexAction::List => {
                    for row in index_rows(&engine.store)? {
                        println!("{row}");
                    }
                }
                IndexAction::Rm { id } => {
                    let info = engine.remove_index(&id).await?;
                    println!("removed index {} ({} chunks)", info.id, info.chunk_count);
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
        Command::Lab {
            action:
                LabAction::VerifyBench {
                    claims,
                    verifiers,
                    out,
                },
        } => {
            let mut sink: Box<dyn std::io::Write> = match out {
                Some(path) => Box::new(std::io::BufWriter::new(std::fs::File::create(path)?)),
                None => Box::new(std::io::stdout().lock()),
            };
            bench::verify_bench(&claims, &verifiers, &config.models_dir, &mut sink).await?;
            sink.flush()?;
            Ok(())
        }
        Command::Lab {
            action:
                LabAction::Embed {
                    input,
                    model,
                    query,
                    out,
                },
        } => {
            let mut sink = std::io::BufWriter::new(std::fs::File::create(out)?);
            bench::embed_file(&model, &input, query, &config.models_dir, &mut sink).await?;
            sink.flush()?;
            Ok(())
        }
        Command::Openapi => {
            println!("{}", lumen_server::api::openapi_json());
            Ok(())
        }
        Command::Pull { model } => {
            let dir = lumen_models::pull(&model, &config.models_dir).await?;
            println!("{model} is in {}", dir.display());
            Ok(())
        }
        Command::Gc { days } => {
            let store = lumen_store::Store::open(&config.db_path())?;
            let cutoff = lumen_core::now_ms() - days * 86_400_000;
            let pruned = store.prune_revisions(cutoff)?;
            println!(
                "pruned {pruned} document revisions superseded more than {days} days ago and not cited by a test set or trace"
            );
            Ok(())
        }
    }
}

fn index_rows(store: &lumen_store::Store) -> Result<Vec<String>> {
    let mut rows = Vec::new();
    for collection in store.collections()? {
        for index in store.indexes(&collection.id)? {
            let default = collection.default_index_id.as_deref() == Some(index.id.as_str());
            rows.push(format!(
                "{}  {}  {}  {}  {} chunks{}",
                index.id,
                collection.name,
                index.pipeline,
                index.embedder,
                index.chunk_count,
                if default { "  default" } else { "" }
            ));
        }
    }
    Ok(rows)
}

fn profile_line() -> String {
    let sys = lumen_models::system();
    let hw = &sys.hardware;
    let gb = |mb: Option<u64>| mb.map_or("?".into(), |m| format!("{:.1}", m as f64 / 1024.0));
    let cpu = lumen_models::cpu_budget();
    format!(
        "profile   {} ({})  {} GB RAM ({} free), {}/{} cores, cpu budget {} (onnx {})",
        sys.profile.name(),
        sys.source.name(),
        gb(hw.total_ram_mb),
        gb(hw.available_ram_mb),
        hw.physical_cores,
        hw.logical_cores,
        cpu.total,
        cpu.ort
    )
}

fn serve_banner(config: &ServerConfig, host: &str, port: u16) -> String {
    let web = match &config.web_dir {
        Some(dir) if web_build_is_stale(dir) => format!(
            "web app   http://{host}:{port}  ({})\n          STALE: web/src changed after this build; run `pnpm --dir web build`",
            dir.display()
        ),
        Some(dir) => format!("web app   http://{host}:{port}  ({})", dir.display()),
        None => "web app   not found: API only (download a release archive, or run `pnpm --dir web build`)".into(),
    };
    let cached = std::fs::read_dir(&config.models_dir).is_ok_and(|mut d| d.next().is_some());
    let models = if cached {
        "cached"
    } else {
        "about 130 MB is downloaded on first ingest or query"
    };
    [
        format!("lumen {}", env!("CARGO_PKG_VERSION")),
        web,
        format!("api       http://{host}:{port}/v1  (docs at /openapi.json)"),
        format!("data      {}", config.data_dir.display()),
        format!("configs   {}", config.configs_dir.display()),
        format!("models    {}  ({models})", config.models_dir.display()),
        profile_line(),
    ]
    .join("\n")
}

fn web_build_is_stale(dist: &Path) -> bool {
    let Some(built) = newest_change(&dist.join("index.html")) else {
        return false;
    };
    dist.parent()
        .and_then(|web| newest_change(&web.join("src")))
        .is_some_and(|changed| changed > built)
}

fn newest_change(path: &Path) -> Option<SystemTime> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.is_file() {
        return meta.modified().ok();
    }
    std::fs::read_dir(path)
        .ok()?
        .flatten()
        .filter_map(|entry| newest_change(&entry.path()))
        .max()
}

async fn ingest(
    config: ServerConfig,
    source: &str,
    collection: &str,
    pipeline: Option<String>,
    policy: &str,
    validity: Validity,
) -> Result<()> {
    let engine = Engine::new(config)?;
    let pipeline = engine.pipeline(pipeline.as_deref())?;
    let c = engine
        .store
        .create_collection(collection, LlmPolicy::parse(policy))?;
    let scratch = engine.config.data_dir.join("scratch");
    let loaded = lumen_ingest::load(&IngestSource::parse(source), &scratch, &|done, total| {
        if done == total || done.is_multiple_of(25) {
            eprintln!("  fetched {done} of {total} pages");
        }
    })
    .await
    .with_context(|| format!("loading {source}"))?;
    let loaded = Loaded { validity, ..loaded };
    let total = loaded.total;
    eprintln!("found {total} documents in {source}");
    let printed = Cell::new(Instant::now());
    let report = engine
        .ingest(&c, loaded, &pipeline, |p, what| {
            if p >= 1.0 || printed.get().elapsed() >= Duration::from_secs(2) {
                printed.set(Instant::now());
                eprintln!("  {:>3.0}%  {what}", p * 100.0);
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
    tokio::time::sleep(Duration::from_millis(50)).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Cli, Command, IndexAction, dotenv_pairs, index_rows, web_build_is_stale};
    use clap::Parser;
    use lumen_core::temporal::parse_time;
    use std::time::{Duration, SystemTime};

    #[test]
    fn index_list_marks_the_default_and_rm_takes_an_id() {
        let dir = tempfile::tempdir().unwrap();
        let store = lumen_store::Store::open(&dir.path().join("lumen.db")).unwrap();
        let collection = store
            .create_collection("docs", lumen_core::types::LlmPolicy::LocalOnly)
            .unwrap();
        let index = |chunker: &str| {
            store
                .find_or_create_index(
                    &collection.id,
                    chunker,
                    "hash-256",
                    "flat",
                    256,
                    &serde_json::json!({"name": "default"}),
                )
                .unwrap()
                .0
        };
        let (kept, stray) = (index("fixed-64-0"), index("fixed-128-0"));
        store.set_default_index(&collection.id, &kept.id).unwrap();
        let rows = index_rows(&store).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows[0].starts_with(&kept.id) && rows[0].ends_with("  default"));
        assert!(rows[1].starts_with(&stray.id) && rows[1].ends_with("0 chunks"));
        let cli = Cli::try_parse_from(["lumen", "index", "rm", &stray.id]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Index { action: IndexAction::Rm { id } } if id == stray.id
        ));
    }

    #[test]
    fn ingest_reads_validity_flags_and_rejects_bad_dates() {
        let cli = Cli::try_parse_from([
            "lumen",
            "ingest",
            "docs/",
            "--valid-from",
            "2024-01-01",
            "--valid-until",
            "2025-06-30T12:00:00Z",
        ])
        .unwrap();
        let Command::Ingest {
            valid_from,
            valid_until,
            ..
        } = cli.command
        else {
            panic!("not an ingest command");
        };
        assert_eq!(valid_from, parse_time("2024-01-01"));
        assert_eq!(valid_until, parse_time("2025-06-30T12:00:00"));
        assert!(Cli::try_parse_from(["lumen", "ingest", "docs/", "--valid-from", "soon"]).is_err());
    }

    #[test]
    fn a_web_build_older_than_its_sources_is_stale() {
        let web = std::env::temp_dir().join(format!("lumen-web-{}", std::process::id()));
        let (dist, src) = (web.join("dist"), web.join("src").join("lib"));
        std::fs::create_dir_all(&dist).unwrap();
        std::fs::create_dir_all(&src).unwrap();
        let touch = |path: std::path::PathBuf, age: u64| {
            let file = std::fs::File::create(path).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(age))
                .unwrap();
        };
        touch(dist.join("index.html"), 60);
        touch(src.join("labels.ts"), 120);
        assert!(!web_build_is_stale(&dist));
        touch(src.join("labels.ts"), 0);
        assert!(web_build_is_stale(&dist));
        std::fs::remove_dir_all(&web).unwrap();
        assert!(!web_build_is_stale(&dist));
    }

    #[test]
    fn dotenv_skips_comments_and_empty_values_and_unquotes() {
        let text = "# keys\nGROQ_API_KEY=\"abc\";\nGEMINI_API_KEY=\n  LUMEN_PIPELINE = default \nOPENROUTER_API_KEY='xyz'\nnot a pair";
        assert_eq!(
            dotenv_pairs(text),
            [
                ("GROQ_API_KEY", "abc"),
                ("LUMEN_PIPELINE", "default"),
                ("OPENROUTER_API_KEY", "xyz")
            ]
        );
    }
}
