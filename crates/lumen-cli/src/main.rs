mod bench;
mod certify;
mod corpus;
mod doctor;
mod evidence;
mod learn;
mod learn_engine;
mod proxy;
mod settings;
mod share;
mod start_input;
mod stats;
mod tier;
mod update;
mod verify;

use std::cell::Cell;
use std::io::{IsTerminal, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use clap::parser::ValueSource;
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use lumen_core::events::{AnswerStatus, QueryEvent, final_answer};
use lumen_core::temporal::{Validity, parse_time};
use lumen_core::types::{Collection, LlmPolicy, Verdict};
use lumen_ingest::{IngestSource, Loaded};
use lumen_server::answer::AnswerRequest;
use lumen_server::restore::Applied;
use lumen_server::retrieve::RetrieveRequest;
use lumen_server::{Engine, ServerConfig};

const NO_COLLECTIONS: &str =
    "no collections yet; index one with `lumen ingest <path> --collection <name>`";
const NO_INDEXES: &str = "no indexes yet; build one with `lumen ingest <path> --collection <name>`";

#[derive(Parser)]
#[command(
    name = "lumen",
    version,
    about = "A RAG engine in one binary that proves its answers and measures itself"
)]
struct Cli {
    #[arg(
        long,
        global = true,
        env = "LUMEN_DATA_DIR",
        help = "Where Lumen keeps its database and indexes [default: ./.lumen]"
    )]
    data_dir: Option<PathBuf>,
    #[arg(long, global = true, value_parser = parse_profile, help = "Hardware profile: lite, standard, workstation or server [default: picked from RAM and cores]")]
    profile: Option<lumen_models::Profile>,
    #[arg(long, global = true, value_parser = parse_accel, help = "Accelerator: none forces the CPU path, cuda uses the GPU when it works [default: detected]")]
    accel: Option<lumen_models::AcceleratorKind>,
    #[arg(
        long,
        global = true,
        help = "Let no LLM read document text; answers copy cited sentences from the sources (also LUMEN_NO_LLM=1)"
    )]
    no_llm: bool,
    #[arg(
        long,
        global = true,
        help = "A TSV of alias<TAB>canonical names that the typed guards treat as equal (verify, serve and query)"
    )]
    glossary: Option<PathBuf>,
    #[arg(
        long,
        global = true,
        help = "Read settings from this lumen.toml (also LUMEN_CONFIG) [default: ./lumen.toml when it exists]"
    )]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Check for a newer version and install it")]
    Update(update::UpdateArgs),
    #[command(about = "Index a folder, file, git repository or web page into a collection")]
    Ingest {
        #[arg(help = "A local path, a git URL or an http(s) URL")]
        source: String,
        #[arg(long, short, default_value = "docs", help = "Collection name")]
        collection: String,
        #[arg(
            long,
            help = "Pipeline from configs/pipelines [default: LUMEN_PIPELINE or default]"
        )]
        pipeline: Option<String>,
        #[arg(long, value_parser = ["local_only", "remote_allowed", "no_llm"], help = "Which LLMs may read this collection: local_only, remote_allowed, or no_llm for none; sets it on an existing one too [default for a new one: local_only]")]
        policy: Option<String>,
        #[arg(long, value_parser = date, help = "Date the documents become valid, such as 2024-06-30")]
        valid_from: Option<i64>,
        #[arg(long, value_parser = date, help = "Date the documents stop being valid")]
        valid_until: Option<i64>,
    },
    #[command(about = "Retrieve passages for a question, without an LLM")]
    Query {
        #[arg(help = "The question or search text")]
        query: String,
        #[arg(long, short, default_value = "docs", help = "Collection name")]
        collection: String,
        #[arg(
            long,
            short,
            default_value_t = 5,
            value_parser = hit_count,
            help = "Number of passages to return"
        )]
        k: usize,
        #[arg(long, help = "Rerank with the cross-encoder")]
        rerank: bool,
        #[arg(
            long,
            value_name = "DATE",
            help = "Search the documents as they stood on this date"
        )]
        as_of: Option<String>,
        #[arg(long, help = "Print JSON")]
        json: bool,
    },
    #[command(about = "Answer a question with cited, checked sentences")]
    Ask {
        #[arg(help = "The question")]
        query: String,
        #[arg(long, short, default_value = "docs", help = "Collection name")]
        collection: String,
        #[arg(
            long,
            help = "LLM provider from configs/providers.yaml, such as groq or mock [default: the first connected one]"
        )]
        provider: Option<String>,
        #[arg(long, help = "Rerank with the cross-encoder")]
        rerank: bool,
        #[arg(
            long,
            value_name = "DATE",
            help = "Answer from the documents as they stood on this date"
        )]
        as_of: Option<String>,
        #[arg(long, help = "Print JSON")]
        json: bool,
    },
    #[command(about = "Run the web app, the HTTP API and /mcp")]
    Serve {
        #[arg(
            long,
            help = "Address to listen on [default: LUMEN_HOST, else 127.0.0.1]"
        )]
        host: Option<String>,
        #[arg(long, short, default_value_t = 7700, help = "Port to listen on")]
        port: u16,
        #[arg(
            long,
            visible_alias = "verifier",
            help = "Verifier backend: a registry id, a directory under <models>/backends, or onnx:<dir> [default: the pipeline's verify model]"
        )]
        backend: Option<String>,
        #[arg(
            long,
            help = "Enforce a certificate.json: refuse to start on a configuration mismatch, release only sentences at its threshold"
        )]
        certificate: Option<PathBuf>,
        #[arg(
            long,
            value_name = "FILE",
            requires = "certificate",
            help = "Watch this monitor.json from certify monitor init: an alarm changes what is released"
        )]
        monitor: Option<PathBuf>,
        #[arg(
            long,
            value_name = "ACTION",
            requires = "monitor",
            help = "What an alarm does: abstain releases nothing, exact releases only verbatim quotes, annotate releases as certified with a notice [default: abstain, with a notice at start]"
        )]
        on_alarm: Option<lumen_certify::OnAlarm>,
        #[arg(
            long,
            value_name = "RUN_DIR",
            help = "Mount a certification run for blind labelling at /certify"
        )]
        certify: Option<PathBuf>,
        #[arg(
            long,
            value_name = "FILE",
            help = "Append every /v1/verify request and report to a local lumen-record/1 log"
        )]
        record: Option<PathBuf>,
        #[arg(
            long,
            help = "Read a secret from the first line of standard input; the API then answers only requests that send it, or an API key, as a bearer token"
        )]
        secret_stdin: bool,
        #[arg(
            long,
            help = "Run for a parent program: print the address on standard output when ready and stop when standard input closes"
        )]
        supervised: bool,
    },
    #[command(about = "Run the MCP server over stdio for a coding agent")]
    Mcp,
    #[command(
        about = "Run an offline OpenAI-compatible stand-in LLM on port 7701, the first provider Lumen tries"
    )]
    MockLlm {
        #[arg(long, short, default_value_t = 7701, help = "Port to listen on")]
        port: u16,
        #[arg(long, help = "Fail every Nth request, to test fallbacks")]
        fail_every: Option<u64>,
        #[arg(long, default_value_t = 15, help = "Delay between streamed tokens")]
        delay_ms: u64,
        #[arg(
            long,
            default_value_t = 0,
            help = "Delay before a whole reply; a streamed reply spreads it evenly over its words instead of --delay-ms"
        )]
        generation_ms: u64,
        #[arg(
            long,
            help = "Model id every reply carries, whatever the request asked for"
        )]
        reply_model: Option<String>,
        #[arg(
            long,
            help = "File whose text is every reply, instead of the extractive answer"
        )]
        reply_file: Option<PathBuf>,
        #[arg(long, help = "Sentence added to the end of every reply")]
        append: Option<String>,
    },
    #[command(
        about = "Run an OpenAI-compatible proxy on port 7702 that verifies each reply against the evidence in its request"
    )]
    Proxy(proxy::Args),
    #[command(
        about = "Copy the data directory into an empty folder; the database is copied consistently while the server runs"
    )]
    Backup {
        #[arg(help = "An empty or missing folder outside the data directory")]
        dir: PathBuf,
    },
    #[command(about = "Restore a backup into an empty data directory")]
    Restore {
        #[arg(help = "A folder written by `lumen backup`")]
        dir: PathBuf,
    },
    #[command(about = "Show the latest changes made through the API: who, what and the status")]
    Audit {
        #[arg(long, default_value_t = 50, help = "How many events to show")]
        limit: usize,
    },
    #[command(about = "Create, list and revoke API keys")]
    Key {
        #[command(subcommand)]
        action: KeyAction,
    },
    #[command(about = "List and remove indexes")]
    Index {
        #[command(subcommand)]
        action: IndexAction,
    },
    #[command(about = "List collections and set who may read them")]
    Collection {
        #[command(subcommand)]
        action: CollectionAction,
    },
    #[command(about = "Evaluation helpers used by the Python lab")]
    Lab {
        #[command(subcommand)]
        action: LabAction,
    },
    #[command(
        about = "Check the setup: config, profile, data folder, models, memory and proxy secrets; exit 1 when a check fails"
    )]
    Doctor {
        #[arg(long, help = "Print the checks as JSON")]
        json: bool,
    },
    #[command(about = "Show the settings in effect and where each one came from")]
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    #[command(
        about = "Show the hardware profile, accelerator, effective class and learning envelope"
    )]
    Profile {
        #[arg(long, help = "Print JSON")]
        json: bool,
    },
    #[command(about = "Write ./lumen.toml for a hardware profile")]
    Init {
        #[arg(long, value_parser = parse_profile, help = "lite, standard, workstation or server")]
        preset: lumen_models::Profile,
    },
    #[command(
        about = "Check an answer against its passages, sentence by sentence, with no network and no LLM",
        long_about = "Check an answer against its passages, sentence by sentence, with no network and no LLM.

INPUT is a lumen-verify/0.1 request as JSON, or JSONL with one request per line; Ragas rows (response, retrieved_contexts) and DeepEval rows (actual_output, retrieval_context) are read as they are. Reports are written as JSONL. With --assurance exact a sentence is released only when it is a verbatim quote of a passage in a safe context, and no model is loaded. With --assurance high the uncertain band of verify.cascade is judged again by the larger cascade model, loaded on first use; it never falls back to the small model. Exit codes: 0 done, 1 a --fail-on expression is true, 2 input error, 3 a verifier model is not downloaded or cannot load, 4 the cascade model does not fit in free memory, 5 --certificate does not match the running configuration, is not certifiable, or does not cover a request's assurance, or --monitor is bound to another certificate or does not replay."
    )]
    Verify {
        #[arg(
            help = "A JSON or JSONL file, or - for stdin",
            conflicts_with = "answer"
        )]
        input: Option<String>,
        #[arg(long, help = "Check this answer instead of reading INPUT")]
        answer: Option<String>,
        #[arg(
            long = "passage",
            requires = "answer",
            help = "A passage for --answer; repeat for more (ids p1, p2, ...)"
        )]
        passages: Vec<String>,
        #[arg(long, requires = "answer", help = "The question for --answer")]
        question: Option<String>,
        #[arg(
            long,
            help = "Read request fields from other keys, such as answer=response,passages=contexts"
        )]
        map: Vec<String>,
        #[arg(long, help = "Write JSONL reports here instead of stdout")]
        out: Option<PathBuf>,
        #[arg(long, help = "Print the JSON report for --answer instead of a table")]
        json: bool,
        #[arg(
            long,
            help = "Exit 1 when METRIC > N or METRIC >= N holds; METRIC is a verdict count or <verdict>_rate, comma separated"
        )]
        fail_on: Vec<String>,
        #[arg(
            long,
            value_parser = ["standard", "exact", "high"],
            help = "standard checks entailment with the verifier model; high also sends the uncertain band to the cascade model; exact releases only verbatim quotes in a safe context and needs no model [default: each request's options.assurance]"
        )]
        assurance: Option<String>,
        #[arg(
            long,
            help = "Enforce this certificate.json: release only sentences at its threshold, exit 5 when it does not match"
        )]
        certificate: Option<PathBuf>,
        #[arg(
            long,
            value_name = "FILE",
            requires = "certificate",
            help = "Watch this monitor.json from certify monitor init: an alarm changes what is released"
        )]
        monitor: Option<PathBuf>,
        #[arg(
            long,
            value_name = "ACTION",
            requires = "monitor",
            help = "What an alarm does: abstain releases nothing, exact releases only verbatim quotes, annotate releases as certified with a notice [default: abstain, with a notice at start]"
        )]
        on_alarm: Option<lumen_certify::OnAlarm>,
        #[arg(
            long,
            help = "Most passages per request [default: LUMEN_VERIFY_MAX_PASSAGES or 64]"
        )]
        max_passages: Option<usize>,
        #[arg(
            long,
            help = "Most answer sentences per request [default: LUMEN_VERIFY_MAX_SENTENCES or 200]"
        )]
        max_sentences: Option<usize>,
        #[arg(
            long,
            help = "Most bytes per request [default: LUMEN_VERIFY_MAX_BYTES or 1048576]"
        )]
        max_bytes: Option<usize>,
        #[arg(
            long,
            visible_alias = "verifier",
            help = "Verifier backend: a registry id, a directory under <models>/backends, or onnx:<dir> [default: the pipeline's verify model]"
        )]
        backend: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["input", "answer", "map", "out", "json", "fail_on", "certificate"],
            help = "Read one request per line from stdin and write one report or error line per request to stdout"
        )]
        stdio: bool,
    },
    #[command(
        about = "Certify a verifier configuration from blind human labels",
        long_about = "Certify a verifier configuration from blind human labels.

Sample answers uniformly from a collection's traces or a --record log, build blind items with planted controls, label them in lumen serve --certify, then issue certificate.json. verify --certificate and serve --certificate enforce it. Exit codes: 0 done, 2 input error, 3 verifier error."
    )]
    Certify {
        #[command(subcommand)]
        action: CertifyAction,
    },
    #[command(
        about = "Portable evidence records: build, re-check and export",
        long_about = "Portable evidence records: build, re-check and export.

Records follow lumen-evidence/0.1 (schemas/evidence-0.1.json). Everything runs locally and sends nothing. Exit codes: 0 done, 2 input error."
    )]
    Evidence {
        #[command(subcommand)]
        action: evidence::EvidenceAction,
    },
    #[command(about = "Label model and estimators of the self-learning engine")]
    Learn {
        #[command(subcommand)]
        action: learn::LearnAction,
    },
    #[command(about = "Choose, redact and package claims to share; writes files, sends nothing")]
    Share {
        #[command(subcommand)]
        action: share::ShareAction,
    },
    #[command(about = "Statistics over exported reference answers")]
    Stats {
        #[command(subcommand)]
        action: StatsAction,
    },
    #[command(about = "Print the OpenAPI document")]
    Openapi,
    #[command(about = "Download a model ahead of first use")]
    Pull {
        #[arg(
            default_value = lumen_models::DEFAULT_READER,
            help = "Model id, such as nli-deberta-v3-xsmall (the verifier) or granite-embedding-small-english-r2 (the embedder); the default is the extractive reader"
        )]
        model: String,
    },
    #[command(about = "Delete old document revisions that nothing cites")]
    Gc {
        #[arg(
            long,
            default_value_t = 30,
            help = "Keep revisions superseded fewer than this many days ago"
        )]
        days: u32,
    },
}

#[derive(Subcommand)]
enum KeyAction {
    #[command(about = "Create a key and print it once")]
    Create {
        #[arg(help = "A name to recognise the key by")]
        name: String,
        #[arg(
            long,
            value_delimiter = ',',
            help = "Read groups, comma separated [default: open collections only]"
        )]
        groups: Vec<String>,
        #[arg(
            long,
            help = "reader, editor or admin [default: admin in group '*', editor otherwise]"
        )]
        role: Option<lumen_store::Role>,
    },
    #[command(about = "List keys")]
    List,
    #[command(about = "Revoke a key")]
    Revoke { id: String },
    #[command(about = "Set the read groups of a key")]
    Groups {
        id: String,
        #[arg(value_delimiter = ',', help = "Read groups, comma separated")]
        groups: Vec<String>,
    },
    #[command(about = "Set the role of a key: reader, editor or admin")]
    Role { id: String, role: lumen_store::Role },
}

#[derive(Subcommand)]
enum CollectionAction {
    #[command(about = "List collections")]
    List,
    #[command(about = "Set the read groups of a collection; none makes it open")]
    Groups {
        collection: String,
        #[arg(value_delimiter = ',', help = "Read groups, comma separated")]
        groups: Vec<String>,
    },
}

#[derive(Subcommand)]
enum IndexAction {
    #[command(about = "List indexes")]
    List,
    #[command(about = "Remove an index")]
    Rm { id: String },
}

#[derive(Subcommand)]
enum StatsAction {
    #[command(
        about = "Learn-then-test over a threshold path, printed as JSON",
        long_about = "Learn-then-test over a threshold path, printed as JSON.

ANSWERS is JSONL with one {\"sentences\": [{\"support\", \"flagged\"}]} object per answer. An answer is released at a threshold when one of its sentences has support at or above it, and it is an error when any released sentence is flagged. Grid points are tested in order with a binomial test at the target; a point that releases no answer is skipped, and the walk stops at the first point that fails; chosen is the last point that passed. Exit codes: 0 done, 2 input error."
    )]
    Ltt {
        #[arg(help = "A JSONL file of answers")]
        answers: PathBuf,
        #[arg(
            long,
            help = "Largest tolerated flagged share among released sentences"
        )]
        target: f64,
        #[arg(long, help = "Error level of the whole walk")]
        delta: f64,
        #[arg(
            long,
            default_value = "1,0.95,0.9,0.85,0.8,0.75,0.7,0.65,0.6,0.55,0.5",
            help = "Support thresholds, strictly decreasing, comma separated"
        )]
        grid: String,
    },
}

#[derive(Subcommand)]
enum CertifyAction {
    #[command(about = "Sample answers into a new run directory")]
    Sample {
        #[arg(long, help = "Run directory to create")]
        out: PathBuf,
        #[arg(
            long,
            conflicts_with = "from_log",
            required_unless_present = "from_log",
            help = "Sample from this collection's stored traces"
        )]
        collection: Option<String>,
        #[arg(
            long,
            help = "Sample from a lumen-record/1 log written by serve --record"
        )]
        from_log: Option<PathBuf>,
        #[arg(long, help = "Natural controls: JSONL of known unsupported sentences")]
        natural: Option<PathBuf>,
        #[arg(long, default_value = "certified", help = "Preset: certified or high")]
        preset: String,
        #[arg(long, help = "Sampling seed [default: random, recorded in run.json]")]
        seed: Option<u64>,
        #[arg(long, help = "Answers to sample [default: from the preset]")]
        answers: Option<usize>,
        #[arg(long, help = "Assurance the certificate binds to")]
        assurance: Option<String>,
    },
    #[command(about = "Verify the sampled answers and write blind items")]
    Build {
        #[arg(help = "Run directory")]
        run: PathBuf,
    },
    #[command(about = "Issue certificate.json from the reviewers' labels")]
    Issue {
        #[arg(help = "Run directory")]
        run: PathBuf,
        #[arg(
            long = "prior",
            help = "Earlier run directories whose controls estimate the miss rate"
        )]
        priors: Vec<PathBuf>,
        #[arg(
            long,
            help = "Model id that generated the certified answers; lumen proxy needs it"
        )]
        generator: Option<String>,
    },
    #[command(about = "Show labelling progress, the certificate and its monitor")]
    Status {
        #[arg(help = "Run directory")]
        run: PathBuf,
    },
    #[command(about = "Watch a certificate with a sampled label stream")]
    Monitor {
        #[command(subcommand)]
        action: MonitorAction,
    },
    #[command(
        about = "Certify that no passage of a collection contradicts a claim (developer tool)"
    )]
    Corpus {
        #[command(subcommand)]
        action: CorpusAction,
    },
}

#[derive(Subcommand)]
enum CorpusAction {
    #[command(about = "Read the corpus for a file of claims and write the claims to judge")]
    Start {
        #[arg(help = "Name of the certificate, [a-z0-9-]{1,32}")]
        name: String,
        #[arg(long, help = "Name of the collection to certify")]
        collection: String,
        #[arg(
            long,
            help = "JSONL of {text, purpose, answer?, control?}; purpose is calibration or certificate, control is synthetic or natural"
        )]
        claims: PathBuf,
        #[arg(long, default_value = "certified", help = "Preset: certified or high")]
        preset: String,
        #[arg(long, default_value_t = 50, help = "Most passages read for a claim")]
        budget: usize,
    },
    #[command(about = "Issue the certificate from the judgements of two reviewers")]
    Issue {
        #[arg(help = "Name of the certificate")]
        name: String,
        #[arg(
            long,
            required = true,
            help = "JSONL of {claim, reviewer, contradicted, passage?}; repeat for more files"
        )]
        judgements: Vec<PathBuf>,
    },
    #[command(about = "Compare the certificate with the running setup and the collection")]
    Status {
        #[arg(help = "Name of the certificate")]
        name: String,
    },
    #[command(about = "Check one claim under the certificate")]
    Check {
        #[arg(help = "Name of the certificate")]
        name: String,
        #[arg(help = "Text of the claim to check")]
        claim: String,
    },
    #[command(about = "Add judged evaluation claims to the drift alarm")]
    Watch {
        #[arg(help = "Name of the certificate")]
        name: String,
        #[arg(long, help = "JSONL of claims with the purpose evaluation")]
        claims: PathBuf,
        #[arg(
            long,
            required = true,
            help = "Judgements of the claims by two reviewers; repeat for more files"
        )]
        judgements: Vec<PathBuf>,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    #[command(
        about = "Print each setting with its value and source: flag, env, lumen.toml, .env, auto or default"
    )]
    Show {
        #[arg(long, help = "Print JSON")]
        json: bool,
    },
}

#[derive(Subcommand)]
enum MonitorAction {
    #[command(about = "Start RUN/monitor.json for the run's certificate")]
    Init {
        #[arg(help = "Run directory holding certificate.json")]
        run: PathBuf,
        #[arg(
            long,
            help = "Labels per day the stream will deliver; the stated detection delay is window / rate days"
        )]
        label_rate: f64,
    },
    #[command(about = "Add a labelled batch run to the stream and update the alarm")]
    Add {
        #[arg(help = "Run directory holding certificate.json and monitor.json")]
        run: PathBuf,
        #[arg(help = "A labelled run sampled after the certificate")]
        batch: PathBuf,
    },
}

#[derive(Subcommand)]
enum LabAction {
    #[command(about = "Turn a trace into a test case")]
    Promote {
        trace_id: String,
        #[arg(long, default_value = "promoted", help = "Eval set to add it to")]
        eval_set: String,
    },
    #[command(about = "Score verifiers on a JSONL file of labelled claims")]
    VerifyBench {
        claims: PathBuf,
        #[arg(
            long,
            value_delimiter = ',',
            visible_alias = "backend",
            default_value = "lexical,nli-deberta-v3-xsmall,nli-deberta-v3-small",
            help = "Verifier backends to score, comma separated"
        )]
        verifiers: Vec<String>,
        #[arg(long, help = "Write scores as JSONL here")]
        out: Option<PathBuf>,
    },
    #[command(about = "Embed the lines of a text file")]
    Embed {
        input: PathBuf,
        #[arg(
            long,
            default_value = "granite-embedding-small-english-r2",
            help = "Embedding model"
        )]
        model: String,
        #[arg(long, help = "Embed as queries rather than passages")]
        query: bool,
        #[arg(long, help = "Write vectors as JSONL here")]
        out: PathBuf,
    },
    #[command(
        about = "Score the {query, passage} lines of a JSONL file with a cross-encoder, one pair at a time"
    )]
    Rerank {
        input: PathBuf,
        #[arg(
            long,
            default_value = "granite-reranker-english-r2",
            help = "Cross-encoder"
        )]
        model: String,
        #[arg(long, help = "Write one {score, ms} JSON line per pair here")]
        out: PathBuf,
    },
    #[command(about = "Run the typed guards on a JSONL file of {id, claim, evidence} items")]
    Guards {
        input: PathBuf,
        #[arg(long, help = "Write one {id, fired} JSON line per item here")]
        out: PathBuf,
    },
    #[command(about = "Re-anchor spans across revision pairs with every method")]
    Remap {
        input: PathBuf,
        #[arg(long, help = "Write one JSON line per span here")]
        out: PathBuf,
    },
}

fn fallback_hint(generator: &str) -> Option<&'static str> {
    match generator {
        "extractive (provider unavailable)" => Some(
            "no LLM answered, so the answer copies sentences from the sources. Check the local model server, or add a key to .env (see .env.example), allow hosted models with `lumen ingest <path> --collection <name> --policy remote_allowed` and restart",
        ),
        "extractive (no_llm)" => Some(
            "no LLM may read this collection (no_llm policy or LUMEN_NO_LLM), so the answer copies cited sentences from the sources",
        ),
        "extractive (llm_policy)" => Some(
            "this collection is local_only, so no hosted LLM may read it. Allow it with `lumen ingest <path> --collection <name> --policy remote_allowed` or in Settings",
        ),
        _ => None,
    }
}

fn date(text: &str) -> std::result::Result<i64, String> {
    parse_time(text).ok_or_else(|| format!("`{text}` is not a date such as 2024-06-30"))
}

fn collection_line(c: &Collection) -> String {
    format!(
        "{}  {}  {} documents  {}  [{}]",
        c.id,
        c.name,
        c.document_count,
        c.llm_policy.as_str(),
        open_or(&c.read_groups)
    )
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

async fn certify_corpus(
    action: CorpusAction,
    config: ServerConfig,
    glossary: Option<PathBuf>,
) -> Result<u8> {
    let session = corpus::Session::open(config, glossary)?;
    match action {
        CorpusAction::Start {
            name,
            collection,
            claims,
            preset,
            budget,
        } => {
            let args = corpus::StartArgs {
                name,
                collection,
                claims,
                preset,
                budget,
            };
            session.start(args).await
        }
        CorpusAction::Issue { name, judgements } => session.issue(&name, &judgements).await,
        CorpusAction::Status { name } => session.status(&name).await,
        CorpusAction::Check { name, claim } => session.check(&name, &claim).await,
        CorpusAction::Watch {
            name,
            claims,
            judgements,
        } => session.watch(&name, &claims, &judgements).await,
    }
}

fn init(preset: lumen_models::Profile) -> Result<()> {
    let path = Path::new("lumen.toml");
    if path.exists() {
        eprintln!("error: lumen.toml already exists; edit it or remove it first");
        std::process::exit(2);
    }
    std::fs::write(path, settings::template(preset))?;
    println!("wrote lumen.toml with profile = \"{}\"", preset.name());
    Ok(())
}

fn parse_profile(text: &str) -> std::result::Result<lumen_models::Profile, String> {
    lumen_models::Profile::parse(text)
        .ok_or_else(|| "expected lite, standard, workstation or server".to_string())
}

fn parse_accel(text: &str) -> std::result::Result<lumen_models::AcceleratorKind, String> {
    lumen_models::AcceleratorKind::parse(text).ok_or_else(|| "expected none or cuda".to_string())
}

fn accel_var() -> Option<lumen_models::AcceleratorKind> {
    let text = std::env::var("LUMEN_ACCEL").ok()?;
    let kind = lumen_models::AcceleratorKind::parse(&text);
    if kind.is_none() {
        eprintln!("ignoring LUMEN_ACCEL={text}: expected none or cuda");
    }
    kind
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
    let accel_from_process = std::env::var_os("LUMEN_ACCEL").is_some();
    let env_accel = accel_var();
    let matches = Cli::command().get_matches();
    let cli = Cli::from_arg_matches(&matches)?;
    let typed = |id: &str| matches.value_source(id) == Some(ValueSource::CommandLine);
    let flags: Vec<(&'static str, String)> = [
        (
            "LUMEN_PROFILE",
            cli.profile
                .filter(|_| typed("profile"))
                .map(|p| p.name().to_string()),
        ),
        (
            "LUMEN_ACCEL",
            cli.accel
                .filter(|_| typed("accel"))
                .map(|a| a.name().to_string()),
        ),
        (
            "LUMEN_DATA_DIR",
            cli.data_dir
                .as_ref()
                .filter(|_| typed("data_dir"))
                .map(|d| d.display().to_string()),
        ),
    ]
    .into_iter()
    .filter_map(|(variable, value)| Some((variable, value?)))
    .collect();
    let mut settings = settings::load(cli.config.as_deref(), &flags);
    if let Err(e) = &settings
        && !matches!(cli.command, Command::Doctor { .. })
    {
        eprintln!("error: {e:#}");
        std::process::exit(2);
    }
    load_dotenv();
    if let Ok(s) = &mut settings {
        s.mark_dotenv();
    }
    let config_profile = if from_process { None } else { profile_var() };
    let config_accel = if accel_from_process {
        None
    } else {
        accel_var()
    };
    lumen_models::init_system(
        lumen_models::Layers::new(cli.profile, env_profile, config_profile),
        lumen_models::Layers::new(cli.accel, env_accel, config_accel),
    );
    let budget = lumen_models::cpu_budget();
    if std::env::var_os("RAYON_NUM_THREADS").is_none() {
        unsafe { std::env::set_var("RAYON_NUM_THREADS", budget.rayon.to_string()) };
    }
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(budget.tokio)
        .enable_all()
        .build()?
        .block_on(run(cli, settings))
}

async fn run(cli: Cli, settings: Result<settings::Settings>) -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,lumen=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    match &cli.command {
        Command::Init { preset } => return init(*preset),
        Command::Update(args) => {
            let data = ServerConfig::load(cli.data_dir.as_deref())?.data_dir;
            return update::run(args, data).await;
        }
        Command::Profile { json } => return tier::run(*json),
        Command::Evidence { action } => std::process::exit(i32::from(evidence::run(action))),
        Command::Learn {
            action: learn::LearnAction::Fit { input },
        } => return learn::print(learn::fit(input)),
        Command::Learn {
            action: learn::LearnAction::Calibrate { input },
        } => return learn::print(learn::calibrate(input)),
        Command::Learn {
            action: learn::LearnAction::Rerank { input },
        } => return learn::print(learn::rerank(input)),
        Command::Learn {
            action: learn::LearnAction::Cap { input },
        } => return learn::print(learn::cap(input)),
        Command::Learn {
            action: learn::LearnAction::Memory { input },
        } => return learn::print(learn::memory(input)),
        Command::Learn {
            action: learn::LearnAction::Estimate { units, level },
        } => return learn::print(learn::estimate(units, *level)),
        Command::Config {
            action: ConfigAction::Show { json },
        } => return settings?.show(*json),
        Command::Doctor { json } => {
            let first = doctor::config(&settings);
            let config = ServerConfig::load(cli.data_dir.as_deref());
            let code = doctor::run(first, config.as_ref().ok(), *json)?;
            if let Err(e) = config {
                eprintln!("error: {e:#}");
                std::process::exit(1);
            }
            std::process::exit(i32::from(code));
        }
        _ => {}
    }
    let mut config = ServerConfig::load(cli.data_dir.as_deref())?;
    lumen_core::crash::record_panics(&config.data_dir, "lumen");
    config.no_llm |= cli.no_llm;
    if let Some(path) = &cli.glossary {
        config.glossary = Arc::new(lumen_verify::typed::Glossary::load(path)?);
    }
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
            ingest(
                config,
                &source,
                &collection,
                pipeline,
                policy.as_deref(),
                validity,
            )
            .await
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
            if let Some(c) = engine.store.collection(&req.retrieve.collection)? {
                engine.admit_provider(&c, req.provider.as_deref())?;
                engine.require_model(&c, &req).await?;
            }
            let code = ask(engine, req, json).await?;
            std::io::stdout().flush()?;
            if code != 0 {
                std::process::exit(code);
            }
            Ok(())
        }
        Command::Serve {
            host,
            port,
            backend,
            certificate,
            monitor,
            on_alarm,
            certify,
            record,
            secret_stdin,
            supervised,
        } => {
            let (secret, input) = start_input::read(secret_stdin)?;
            let stop = supervised.then(|| input.stop_when_closed());
            if let Some(backend) = backend {
                config.pipeline.verify.model = backend;
            }
            let host = host
                .or_else(|| std::env::var("LUMEN_HOST").ok().filter(|h| !h.is_empty()))
                .unwrap_or_else(|| "127.0.0.1".into());
            let addr = listen_address(&host, port).await?;
            let listener = tokio::net::TcpListener::bind(addr).await?;
            let addr = listener.local_addr()?;
            eprintln!("{}", serve_banner(&config, addr));
            match lumen_server::restore::apply(&config.data_dir, lumen_core::now_ms())? {
                Applied::Nothing => {}
                Applied::Restored(Some(kept)) => {
                    eprintln!("restored; the earlier data is in {}", kept.display());
                }
                Applied::Restored(None) => eprintln!("restored"),
                Applied::Failed(error) => {
                    eprintln!("restore failed, the data is unchanged: {error}");
                }
            }
            let engine = Engine::new(config)?;
            if let Some(secret) = secret {
                engine.start_secret.get_or_init(|| secret);
            }
            let mount = lumen_server::certify::Mount {
                certificate,
                monitor,
                on_alarm,
                run: certify,
                record,
            };
            match lumen_server::certify::mount(&engine, mount).await {
                Ok(()) => {}
                Err(lumen_server::certify::MountError::Certify(e)) => {
                    std::process::exit(i32::from(verify::certificate_refusal(&e)));
                }
                Err(e) => return Err(e.into()),
            }
            if stop.is_some() {
                println!("{addr}");
            }
            let stop = async {
                match stop {
                    Some(closed) => closed.await,
                    None => std::future::pending().await,
                }
            };
            lumen_server::api::serve(engine, listener, stop).await?;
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
            generation_ms,
            reply_model,
            reply_file,
            append,
        } => {
            let reply = match reply_file {
                Some(path) => Some(std::fs::read_to_string(&path).with_context(|| {
                    format!(
                        "cannot read --reply-file {}; check the path",
                        path.display()
                    )
                })?),
                None => None,
            };
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
            eprintln!("mock LLM (OpenAI-compatible, extractive) on http://127.0.0.1:{port}/v1");
            let options = lumen_server::mock::MockOptions {
                fail_every,
                delay_ms,
                generation_ms,
                reply_model,
                reply,
                append,
                ..Default::default()
            };
            axum::serve(listener, lumen_server::mock::router(options)).await?;
            Ok(())
        }
        Command::Proxy(args) => match proxy::run(args, &config).await? {
            0 => Ok(()),
            code => std::process::exit(i32::from(code)),
        },
        Command::Backup { dir } => {
            let db = config.db_path();
            anyhow::ensure!(db.is_file(), "no database at {}", db.display());
            anyhow::ensure!(
                !dir.exists() || std::fs::read_dir(&dir)?.next().is_none(),
                "{} is not empty",
                dir.display()
            );
            let store = lumen_store::Store::open(&db)?;
            let files = lumen_server::backup::copy(&store, &config.data_dir, &dir)?;
            println!(
                "backed up {} and {files} index and calibration files into {}",
                db.display(),
                dir.display()
            );
            Ok(())
        }
        Command::Restore { dir } => {
            anyhow::ensure!(
                dir.join("lumen.db").is_file(),
                "{} holds no lumen.db",
                dir.display()
            );
            anyhow::ensure!(
                !config.db_path().exists(),
                "{} already holds a database; restore into an empty data directory",
                config.data_dir.display()
            );
            let files = lumen_server::backup::copy_tree(&dir, &config.data_dir, &|path| {
                path == dir.join(lumen_server::backup::MARKER)
            })?;
            println!("restored {files} files into {}", config.data_dir.display());
            Ok(())
        }
        Command::Audit { limit } => {
            let engine = Engine::new(config)?;
            for ev in engine.store.audit_events(limit, None)? {
                println!(
                    "{}  {}  {}  {} {}  {}",
                    ev.id, ev.at, ev.actor, ev.method, ev.path, ev.status
                );
            }
            Ok(())
        }
        Command::Key { action } => {
            let engine = Engine::new(config)?;
            match action {
                KeyAction::Create { name, groups, role } => {
                    let key = lumen_server::api::guard::generate_key();
                    let record = engine.store.insert_api_key(
                        &name,
                        &key[..12],
                        &lumen_server::api::guard::hash_key(&key),
                        &groups,
                        role,
                    )?;
                    eprintln!(
                        "created {} key {} ({}) in groups [{}]; it is shown once:",
                        record.role.as_str(),
                        record.id,
                        record.name,
                        record.groups.join(",")
                    );
                    println!("{key}");
                }
                KeyAction::List => {
                    for k in engine.store.api_keys()? {
                        println!(
                            "{}  {}  {}…  {}  {}  [{}]",
                            k.id,
                            k.name,
                            k.prefix,
                            if k.revoked { "revoked" } else { "active" },
                            k.role.as_str(),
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
                KeyAction::Role { id, role } => {
                    let key = engine.store.set_key_role(&id, role)?;
                    println!("{}  {}", key.id, key.role.as_str());
                }
            }
            Ok(())
        }
        Command::Collection { action } => {
            let engine = Engine::new(config)?;
            match action {
                CollectionAction::List => {
                    let collections = engine.store.collections()?;
                    if collections.is_empty() {
                        eprintln!("{NO_COLLECTIONS}");
                    }
                    for c in collections {
                        println!("{}", collection_line(&c));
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
                    let rows = index_rows(&engine.store)?;
                    if rows.is_empty() {
                        eprintln!("{NO_INDEXES}");
                    }
                    for row in rows {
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
            let policy = verify::policy(config.no_llm);
            bench::verify_bench(&claims, &verifiers, &config.models_dir, policy, &mut sink).await?;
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
        Command::Lab {
            action: LabAction::Rerank { input, model, out },
        } => {
            let mut sink = std::io::BufWriter::new(std::fs::File::create(out)?);
            bench::rerank_file(&model, &input, &config.models_dir, &mut sink).await?;
            sink.flush()?;
            Ok(())
        }
        Command::Lab {
            action: LabAction::Guards { input, out },
        } => {
            let mut sink = std::io::BufWriter::new(std::fs::File::create(out)?);
            bench::guards_file(&input, &config.glossary, &mut sink)?;
            sink.flush()?;
            Ok(())
        }
        Command::Lab {
            action: LabAction::Remap { input, out },
        } => {
            let mut sink = std::io::BufWriter::new(std::fs::File::create(out)?);
            bench::remap_file(&input, &mut sink)?;
            sink.flush()?;
            Ok(())
        }
        Command::Verify {
            input,
            answer,
            passages,
            question,
            map,
            out,
            json,
            fail_on,
            assurance,
            certificate,
            monitor,
            on_alarm,
            max_passages,
            max_sentences,
            max_bytes,
            backend,
            stdio,
        } => {
            let defaults = config.verify_limits;
            let args = verify::Args {
                input,
                answer,
                passages,
                question,
                map,
                out,
                json,
                fail_on,
                assurance,
                certificate,
                monitor,
                on_alarm,
                stdio,
                limits: lumen_verify::Limits {
                    max_passages: max_passages.unwrap_or(defaults.max_passages),
                    max_sentences: max_sentences.unwrap_or(defaults.max_sentences),
                    max_bytes: max_bytes.unwrap_or(defaults.max_bytes),
                },
            };
            let id = backend.unwrap_or_else(|| config.pipeline.verify.model.clone());
            let cascade = config.pipeline.verify.cascade.clone().unwrap_or_default();
            let code = verify::run(
                args,
                &id,
                &config.models_dir,
                config.glossary.clone(),
                cascade,
                verify::policy(config.no_llm),
            )
            .await?;
            if code != 0 {
                std::process::exit(i32::from(code));
            }
            Ok(())
        }
        Command::Doctor { .. }
        | Command::Config { .. }
        | Command::Init { .. }
        | Command::Profile { .. }
        | Command::Evidence { .. }
        | Command::Update(_) => unreachable!(),
        Command::Certify {
            action: CertifyAction::Corpus { action },
        } => match certify_corpus(action, config, cli.glossary).await {
            Ok(0) => Ok(()),
            Ok(code) => std::process::exit(i32::from(code)),
            Err(e) => {
                eprintln!("error: {e:#}");
                std::process::exit(i32::from(verify::INPUT_ERROR));
            }
        },
        Command::Certify { action } => {
            let cascade = config.pipeline.verify.cascade.clone().unwrap_or_default();
            let verifying = certify::Verifying {
                verifier_id: config.pipeline.verify.model.clone(),
                models_dir: config.models_dir.clone(),
                glossary: config.glossary.clone(),
                cascade,
                limits: config.verify_limits,
                policy: verify::policy(config.no_llm),
            };
            let outcome = match action {
                CertifyAction::Sample {
                    out,
                    collection,
                    from_log,
                    natural,
                    preset,
                    seed,
                    answers,
                    assurance,
                } => {
                    let origin = match (collection, from_log) {
                        (_, Some(path)) => certify::Origin::Log(path),
                        (Some(name), None) => certify::Origin::Collection(name),
                        (None, None) => anyhow::bail!("give --collection or --from-log"),
                    };
                    let store = match &origin {
                        certify::Origin::Collection(_) => {
                            Some(lumen_store::Store::open(&config.db_path())?)
                        }
                        certify::Origin::Log(_) => None,
                    };
                    let args = certify::SampleArgs {
                        out,
                        origin,
                        natural,
                        preset,
                        seed,
                        answers,
                        assurance,
                    };
                    certify::sample(args, store.as_ref(), verifying).await
                }
                CertifyAction::Build { run } => certify::build_run(&run, verifying).await,
                CertifyAction::Issue {
                    run,
                    priors,
                    generator,
                } => certify::issue_run(&run, &priors, generator.as_deref()),
                CertifyAction::Status { run } => certify::status(&run),
                CertifyAction::Corpus { .. } => unreachable!(),
                CertifyAction::Monitor {
                    action: MonitorAction::Init { run, label_rate },
                } => certify::monitor_init(&run, label_rate),
                CertifyAction::Monitor {
                    action: MonitorAction::Add { run, batch },
                } => certify::monitor_add(&run, &batch),
            };
            match outcome {
                Ok(0) => Ok(()),
                Ok(code) => std::process::exit(i32::from(code)),
                Err(e) => {
                    eprintln!("error: {e:#}");
                    std::process::exit(i32::from(verify::INPUT_ERROR));
                }
            }
        }
        Command::Stats {
            action:
                StatsAction::Ltt {
                    answers,
                    target,
                    delta,
                    grid,
                },
        } => match stats::ltt(&answers, target, delta, &grid) {
            Ok(body) => {
                println!("{body}");
                Ok(())
            }
            Err(e) => {
                eprintln!("error: {e:#}");
                std::process::exit(i32::from(verify::INPUT_ERROR));
            }
        },
        Command::Share { action } => {
            let db = config.db_path();
            anyhow::ensure!(db.is_file(), "no database at {}", db.display());
            let store = lumen_store::Store::open(&db)?;
            learn::print(share::run(&store, &config.data_dir, &action))
        }
        Command::Learn {
            action: learn::LearnAction::Labels(args),
        } => {
            let db = config.db_path();
            anyhow::ensure!(db.is_file(), "no database at {}", db.display());
            let store = lumen_store::Store::open(&db)?;
            learn::print(learn::labels_report(&store, &args))
        }
        Command::Learn {
            action: action @ (learn::LearnAction::Status | learn::LearnAction::Artefacts),
        } => {
            let db = config.db_path();
            anyhow::ensure!(db.is_file(), "no database at {}", db.display());
            let store = lumen_store::Store::open(&db)?;
            learn::print(match action {
                learn::LearnAction::Status => learn_engine::status(&store),
                _ => learn_engine::artefacts(&store),
            })
        }
        Command::Learn {
            action: learn::LearnAction::Failures { collection },
        } => learn::print(learn::failures(&config.db_path(), collection.as_deref())),
        Command::Learn {
            action: learn::LearnAction::Shadow { action },
        } => {
            let db = config.db_path();
            anyhow::ensure!(db.is_file(), "no database at {}", db.display());
            let store = lumen_store::Store::open(&db)?;
            learn::print(learn::shadow(&store, &config.models_dir, action).await)
        }
        Command::Learn {
            action: learn::LearnAction::Recipe { file, domain },
        } => {
            let db = config.db_path();
            anyhow::ensure!(db.is_file(), "no database at {}", db.display());
            let store = lumen_store::Store::open(&db)?;
            learn::print(learn::recipe(&store, file.as_deref(), domain.as_deref()))
        }
        Command::Learn {
            action: learn::LearnAction::Update,
        } => {
            let db = config.db_path();
            anyhow::ensure!(db.is_file(), "no database at {}", db.display());
            let engine = Engine::new(config)?;
            let calibration = learn_engine::update(&engine.store)?;
            let reranker =
                lumen_server::rerank::update(&engine, &lumen_store::LearnSettings::default())
                    .await?;
            learn::print(Ok(serde_json::json!({
                "calibration": calibration,
                "reranker": reranker,
            })))
        }
        Command::Learn {
            action:
                learn::LearnAction::Export {
                    out,
                    allow_ineligible,
                },
        } => {
            let db = config.db_path();
            anyhow::ensure!(db.is_file(), "no database at {}", db.display());
            let store = lumen_store::Store::open(&db)?;
            learn::print(learn::export(
                &store,
                &out,
                config.consolidation.local_training,
                allow_ineligible,
            ))
        }
        Command::Learn {
            action: learn::LearnAction::Consolidate,
        } => {
            let min_free_mb = config.consolidation.min_free_mb;
            let engine = Engine::new(config)?;
            let halt = move || {
                lumen_server::consolidate::low_memory(min_free_mb)
                    .then_some("too little free memory")
            };
            match lumen_server::consolidate::run(engine, &halt).await? {
                Some(report) => learn::print(Ok(serde_json::to_value(report)?)),
                None => anyhow::bail!(
                    "another consolidation or an ingest job is running; run it again when that ends"
                ),
            }
        }
        Command::Learn {
            action: learn::LearnAction::PromoteAdapter { gate_report },
        } => {
            let db = config.db_path();
            anyhow::ensure!(db.is_file(), "no database at {}", db.display());
            let text = std::fs::read_to_string(&gate_report)
                .with_context(|| gate_report.display().to_string())?;
            let floors: serde_json::Value = serde_json::from_str(&text)?;
            let engine = Engine::new(config)?;
            learn::print(
                lumen_server::promote::promote(
                    &engine,
                    &lumen_store::LearnSettings::default(),
                    &floors,
                )
                .await
                .map_err(Into::into),
            )
        }
        Command::Learn {
            action: learn::LearnAction::Forget { trace },
        } => {
            let db = config.db_path();
            anyhow::ensure!(db.is_file(), "no database at {}", db.display());
            let store = lumen_store::Store::open(&db)?;
            let forgotten = store
                .forget_trace(&trace, lumen_core::now_ms())?
                .with_context(|| format!("no trace {trace}"))?;
            learn::print(Ok(serde_json::to_value(forgotten)?))
        }
        Command::Learn {
            action: learn::LearnAction::Anonymise { labeller },
        } => {
            let db = config.db_path();
            anyhow::ensure!(db.is_file(), "no database at {}", db.display());
            let store = lumen_store::Store::open(&db)?;
            anyhow::ensure!(
                store.anonymise_labeller(&labeller)?,
                "no labeller with a principal matches {labeller}"
            );
            learn::print(Ok(serde_json::json!({ "anonymised": labeller })))
        }
        Command::Learn { .. } => Ok(()),
        Command::Openapi => {
            println!("{}", lumen_server::api::openapi_json());
            Ok(())
        }
        Command::Pull { model } => {
            if let Some(spec) = lumen_models::spec(&model) {
                spec.repair(&config.models_dir, |file| {
                    println!(
                        "replaced {}: it did not match its pinned sha256",
                        file.display()
                    );
                })
                .await?;
            }
            let dir = lumen_models::pull(&model, &config.models_dir).await?;
            println!("{model} is in {}", dir.display());
            Ok(())
        }
        Command::Gc { days } => {
            let store = lumen_store::Store::open(&config.db_path())?;
            let cutoff = lumen_core::now_ms() - i64::from(days) * 86_400_000;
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

async fn listen_address(host: &str, port: u16) -> Result<SocketAddr> {
    let name = host.trim_start_matches('[').trim_end_matches(']');
    let found: Vec<SocketAddr> = tokio::net::lookup_host((name, port))
        .await
        .with_context(|| {
            format!(
                "cannot listen on `{host}` (--host, LUMEN_HOST or `host` in lumen.toml); give an IP address such as 127.0.0.1 or ::1"
            )
        })?
        .collect();
    found
        .iter()
        .find(|a| a.is_ipv4())
        .or_else(|| found.first())
        .copied()
        .with_context(|| format!("`{host}` names no address"))
}

fn hit_count(text: &str) -> std::result::Result<usize, String> {
    text.parse()
        .ok()
        .filter(|k| (1..=100).contains(k))
        .ok_or_else(|| format!("`{text}` is not a number of hits from 1 to 100"))
}

fn serve_banner(config: &ServerConfig, addr: SocketAddr) -> String {
    let web = match &config.web_dir {
        Some(dir) if web_build_is_stale(dir) => format!(
            "web app   http://{addr}  ({})\n          STALE: web/src changed after this build; run `pnpm --dir web build`",
            dir.display()
        ),
        Some(dir) => format!("web app   http://{addr}  ({})", dir.display()),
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
        format!("api       http://{addr}/v1  (docs at /openapi.json)"),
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
    policy: Option<&str>,
    validity: Validity,
) -> Result<()> {
    let engine = Engine::new(config)?;
    let pipeline = engine.pipeline(pipeline.as_deref())?;
    anyhow::ensure!(
        engine.store.collection(collection)?.is_some()
            || lumen_server::engine::valid_collection_name(collection),
        "collection name `{collection}` must be 1-64 characters of letters, digits, '-' or '_'"
    );
    let scratch = engine.config.data_dir.join("scratch");
    let loaded = lumen_ingest::load(&IngestSource::parse(source), &scratch, &|done, total| {
        if done == total || done.is_multiple_of(25) {
            eprintln!("  fetched {done} of {total} pages");
        }
    })
    .await
    .with_context(|| format!("loading {source}"))?;
    let loaded = Loaded { validity, ..loaded };
    let wanted = policy.map(LlmPolicy::parse);
    let c = engine
        .store
        .create_collection(collection, wanted.unwrap_or_default())?;
    if let Some(policy) = wanted.filter(|p| *p != c.llm_policy) {
        engine.store.set_policy(&c.id, policy)?;
        eprintln!("collection {collection} is now {}", policy.as_str());
    }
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

#[derive(Debug, PartialEq, Eq)]
struct Rendered {
    stdout: String,
    stderr: String,
    code: i32,
}

fn render(events: &[QueryEvent]) -> Rendered {
    let mut stderr = String::new();
    for event in events {
        match event {
            QueryEvent::ClaimCheck(c) => {
                let mark = match c.verdict {
                    Verdict::Supported => "supported",
                    Verdict::Partial => "partial",
                    Verdict::Unsupported => "UNSUPPORTED",
                };
                stderr.push_str(&format!(
                    "  [claim {}] {mark} ({:.2})\n",
                    c.sentence_index + 1,
                    c.score
                ));
            }
            QueryEvent::ModelFailed { message, next } => {
                stderr.push_str(&format!("{message}\n"));
                if let Some(next) = next {
                    stderr.push_str(&format!(
                        "to ask the next model, {}/{}, add --provider {}\n",
                        next.name, next.model, next.provider
                    ));
                }
            }
            QueryEvent::Abstain {
                reason, message, ..
            } => stderr.push_str(&format!("abstain ({}): {message}\n", reason.name())),
            QueryEvent::Done {
                confidence,
                coverage,
                generator,
                timings,
                status,
                ..
            } => {
                stderr.push_str(&format!(
                    "{}  confidence {:.2}  coverage {}  generator {generator}  total {:.0} ms\n",
                    status.as_str(),
                    confidence,
                    coverage.map(|c| format!("{c:.2}")).unwrap_or("-".into()),
                    timings.total_ms
                ));
                if let Some(hint) = fallback_hint(generator) {
                    stderr.push_str(&format!("{hint}\n"));
                }
            }
            _ => {}
        }
    }
    let (stdout, code) = match final_answer(events) {
        Ok(answer) if answer.status == AnswerStatus::Abstained => {
            (format!("Not answered: {}\n", answer.text), 2)
        }
        Ok(answer) => (format!("{}\n", answer.display()), 0),
        Err(e) => {
            stderr.push_str(&format!("error: {e}\n"));
            (String::new(), 1)
        }
    };
    Rendered {
        stdout,
        stderr,
        code,
    }
}

fn progress(phase: &str) {
    if std::io::stderr().is_terminal() {
        eprint!("\r\x1b[2K{phase}");
    }
}

async fn ask(engine: Arc<Engine>, req: AnswerRequest, json: bool) -> Result<i32> {
    let mut rx = engine.answer(req, "cli");
    let mut events = Vec::new();
    if !json {
        progress("searching…");
    }
    while let Some(event) = rx.recv().await {
        if !json {
            match &event {
                QueryEvent::Retrieval { .. } => progress("drafting…"),
                QueryEvent::ClaimCheck(_) => progress("checking…"),
                _ => {}
            }
        }
        events.push(event);
    }
    let rendered = render(&events);
    if json {
        println!("{}", serde_json::to_string_pretty(&events)?);
    } else {
        progress("");
        eprint!("{}", rendered.stderr);
        print!("{}", rendered.stdout);
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
    Ok(rendered.code)
}

#[cfg(test)]
mod tests {
    use super::{
        Cli, Command, IndexAction, collection_line, dotenv_pairs, fallback_hint, index_rows,
        render, web_build_is_stale,
    };
    use clap::{CommandFactory, Parser};
    use lumen_core::abstain::AbstainReason;
    use lumen_core::events::{AnswerStatus, PROVISIONAL_PREFIX, QueryEvent, StageTimings};
    use lumen_core::temporal::parse_time;
    use lumen_core::types::{Collection, LlmPolicy};
    use std::time::{Duration, SystemTime};

    fn undocumented(command: &clap::Command, path: &str, missing: &mut Vec<String>) {
        let path = format!("{path} {}", command.get_name());
        for arg in command.get_arguments() {
            let builtin = matches!(arg.get_id().as_str(), "help" | "version");
            if !builtin && arg.get_help().is_none() && !arg.is_positional() {
                missing.push(format!("{path} --{}", arg.get_id()));
            }
        }
        for sub in command.get_subcommands().filter(|c| c.get_name() != "help") {
            if sub.get_about().is_none() {
                missing.push(format!("{path} {}", sub.get_name()));
            }
            undocumented(sub, &path, missing);
        }
    }

    #[test]
    fn every_command_and_option_has_help() {
        let mut missing = Vec::new();
        undocumented(&Cli::command(), "", &mut missing);
        assert!(missing.is_empty(), "no help text: {missing:?}");
    }

    #[test]
    fn a_fallback_answer_says_what_to_do_next() {
        assert!(
            fallback_hint("extractive (provider unavailable)")
                .unwrap()
                .contains("local model server")
        );
        assert!(
            fallback_hint("extractive (llm_policy)")
                .unwrap()
                .contains("remote_allowed")
        );
        assert!(
            fallback_hint("extractive (no_llm)")
                .unwrap()
                .contains("no LLM")
        );
        assert_eq!(fallback_hint("groq/llama-3.3-70b-versatile"), None);
    }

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

    #[test]
    fn collection_list_shows_whether_hosted_models_may_read_it() {
        let c = Collection {
            id: "c1".into(),
            name: "docs".into(),
            llm_policy: LlmPolicy::LocalOnly,
            default_index_id: None,
            document_count: 4,
            created_at: 0,
            read_groups: Vec::new(),
        };
        assert_eq!(
            collection_line(&c),
            "c1  docs  4 documents  local_only  [open]"
        );
    }

    fn done(status: AnswerStatus, verified: Option<&str>, error: Option<&str>) -> QueryEvent {
        QueryEvent::Done {
            trace_id: "t1".into(),
            answer: "Draft [S1]. Invented [S1].".into(),
            verified_answer: verified.map(String::from),
            abstained: status == AnswerStatus::Abstained,
            confidence: 0.8,
            coverage: Some(0.5),
            relevance: None,
            generator: "mock".into(),
            timings: StageTimings::default(),
            status,
            error: error.map(String::from),
            support: None,
            completeness: None,
            reader: None,
            dropped: Vec::new(),
            repairs: Vec::new(),
        }
    }

    #[test]
    fn a_repaired_sentence_is_printed_with_the_checked_text() {
        let mut event = done(
            AnswerStatus::Verified,
            Some("Draft [S1]. Corrected [S1]."),
            None,
        );
        if let QueryEvent::Done { repairs, .. } = &mut event {
            repairs.push(lumen_core::events::RepairRecord {
                sentence_index: 1,
                original: "Invented.".into(),
                original_verdict: lumen_core::types::Verdict::Unsupported,
                original_status: None,
                original_evidence: Vec::new(),
                attempts: Vec::new(),
                outcome: lumen_core::events::RepairOutcome::Repaired,
                text: Some("Corrected [S1].".into()),
                generator: None,
                generator_calls: 0,
                ms: 0.0,
            });
        }
        let out = render(&[event]);
        assert_eq!(out.stdout, "Draft [S1]. Corrected [S1].\n");
        assert_eq!(out.code, 0);
    }

    #[test]
    fn a_verified_answer_prints_only_the_checked_text() {
        let out = render(&[done(AnswerStatus::Verified, Some("Draft [S1]."), None)]);
        assert_eq!(
            out.stdout,
            "Draft [S1].
"
        );
        assert_eq!(out.code, 0);
        assert!(out.stderr.starts_with("verified"), "{}", out.stderr);
    }

    #[test]
    fn a_provisional_answer_says_it_is_unchecked() {
        let out = render(&[done(AnswerStatus::Provisional, None, None)]);
        assert!(out.stdout.starts_with(PROVISIONAL_PREFIX), "{}", out.stdout);
        assert!(out.stdout.contains("Invented [S1]."));
        assert_eq!(out.code, 0);
    }

    #[test]
    fn an_abstained_answer_prints_the_notice_and_exits_two() {
        let abstain = QueryEvent::Abstain {
            reason: AbstainReason::WeakRetrieval,
            confidence: 0.1,
            message: "The retrieved evidence is too weak.".into(),
        };
        let out = render(&[abstain, done(AnswerStatus::Abstained, None, None)]);
        assert_eq!(
            out.stdout,
            "Not answered: The retrieved evidence is too weak.
"
        );
        assert!(!out.stdout.contains("Draft"));
        assert!(out.stderr.contains("abstain (weak_retrieval)"));
        assert_eq!(out.code, 2);
    }

    #[test]
    fn a_failed_answer_prints_nothing_and_exits_one() {
        let out = render(&[done(AnswerStatus::Failed, None, Some("upstream closed"))]);
        assert_eq!(out.stdout, "");
        assert!(
            out.stderr
                .contains("error: generation failed: upstream closed"),
            "{}",
            out.stderr
        );
        assert_eq!(out.code, 1);
    }

    #[test]
    fn a_stream_without_done_is_an_error() {
        let out = render(&[]);
        assert_eq!(out.stdout, "");
        assert!(out.stderr.starts_with("error: "));
        assert_eq!(out.code, 1);
    }

    #[tokio::test]
    async fn serve_accepts_a_host_name_and_an_ipv6_address() {
        let addr = super::listen_address("localhost", 7700).await.unwrap();
        assert!(addr.ip().is_loopback() && addr.port() == 7700);
        for host in ["::1", "[::1]"] {
            let addr = super::listen_address(host, 1).await.unwrap();
            assert_eq!(addr.to_string(), "[::1]:1");
        }
        let err = super::listen_address("no such host", 1).await.unwrap_err();
        assert!(err.to_string().contains("cannot listen on `no such host`"));
    }

    #[test]
    fn a_field_map_that_stdio_would_ignore_is_refused() {
        let args = ["lumen", "verify", "--stdio", "--map", "answer=response"];
        assert!(Cli::try_parse_from(args).is_err());
    }

    #[test]
    fn counts_that_would_show_nothing_or_overflow_are_refused() {
        for args in [
            ["lumen", "query", "x", "-k", "0"],
            ["lumen", "query", "x", "-k", "101"],
        ] {
            assert!(Cli::try_parse_from(args).is_err(), "{args:?}");
        }
        assert!(Cli::try_parse_from(["lumen", "query", "x", "-k", "100"]).is_ok());
        assert!(Cli::try_parse_from(["lumen", "gc", "--days", "-1"]).is_err());
        assert!(Cli::try_parse_from(["lumen", "gc", "--days", "99999999999"]).is_err());
    }
}
