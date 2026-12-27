use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use lumen_certify::{
    Binding, CORPUS_RUN_FORMAT, CertificateState, CertifiedVerdict, CertifyError, ClaimLine,
    CorpusCertificate, CorpusDir, CorpusRun, ITEMS_FILE, JUDGEMENTS_FILE, Judgement, Ledger,
    Preset, Purpose, ReadLine, Setup, Snapshot, claims_sha256, not_certifiable, read_jsonl,
    rfc3339, sha256_hex, write_jsonl,
};
use lumen_core::traits::{EmbedKind, Embedder};
use lumen_core::types::{Chunk, Collection, LlmPolicy};
use lumen_server::ServerConfig;
use lumen_stats::corpus::CorpusVerdict;
use lumen_store::Store;
use lumen_verify::format::{Options, PassageInput};
use lumen_verify::{Checker, Limits, Request, VerdictName};
use serde_json::json;

use crate::verify;

const PAGE: usize = 1000;
const EMBED_BATCH: usize = 32;

pub struct StartArgs {
    pub name: String,
    pub collection: String,
    pub claims: PathBuf,
    pub preset: String,
    pub budget: usize,
}

struct Passage {
    key: String,
    text: String,
    indexed: String,
}

pub struct Session {
    config: ServerConfig,
    glossary: Option<PathBuf>,
    store: Store,
}

struct Live {
    setup: Setup,
    snapshot: Snapshot,
    passages: Vec<Passage>,
    embedder_id: String,
    checker: Checker,
}

struct Reader<'a> {
    live: &'a Live,
    embedder: std::sync::Arc<dyn Embedder>,
    vectors: Vec<Vec<f32>>,
    limits: Limits,
}

impl Session {
    pub fn open(config: ServerConfig, glossary: Option<PathBuf>) -> Result<Self> {
        let store = Store::open(&config.db_path())?;
        Ok(Self {
            config,
            glossary,
            store,
        })
    }

    fn dir(&self, name: &str) -> Result<CorpusDir> {
        Ok(CorpusDir::new(
            self.config.data_dir.join("certificates"),
            name,
        )?)
    }

    fn judged_elsewhere(&self, claims: &[ClaimLine]) -> Result<Ledger> {
        let mut ledger = Ledger::default();
        for claim in claims {
            let hash = lumen_store::claim_hash(&claim.text);
            for record in self.store.claims_by_hash(&hash, usize::MAX >> 1)? {
                if !self.store.judgements_for_claim(&record.id)?.is_empty() {
                    ledger.hold(&claim.key(), Purpose::Training, "the learning loop");
                }
            }
        }
        Ok(ledger)
    }

    fn passages(&self, collection: &Collection, index: &str) -> Result<Vec<Passage>> {
        let uris: std::collections::HashMap<String, String> = self
            .store
            .documents(&collection.id)?
            .into_iter()
            .map(|d| (d.id, d.uri))
            .collect();
        let context = self.config.pipeline.chunker.context;
        let mut found = Vec::new();
        let mut after = 0;
        loop {
            let page: Vec<(u64, Chunk)> = self.store.chunks_after(index, after, PAGE)?;
            let Some((last, _)) = page.last() else {
                break;
            };
            after = *last;
            for (_, chunk) in page {
                let uri = uris
                    .get(&chunk.document_id)
                    .with_context(|| format!("no document {}", chunk.document_id))?;
                let headed = format!(
                    "{uri}\n{}\n\n{}",
                    chunk.heading_path.join(" > "),
                    chunk.text
                );
                found.push(Passage {
                    key: format!("{uri}#{}", chunk.ordinal),
                    indexed: if context { headed } else { chunk.text.clone() },
                    text: chunk.text,
                });
            }
        }
        found.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(found)
    }

    async fn live(&self, collection: &str) -> Result<Live> {
        let collection = self
            .store
            .collection(collection)?
            .with_context(|| format!("no collection named {collection}"))?;
        let index_id = collection
            .default_index_id
            .as_deref()
            .with_context(|| format!("collection {} has no index", collection.name))?;
        let index = self
            .store
            .indexes(&collection.id)?
            .into_iter()
            .find(|i| i.id == index_id)
            .with_context(|| format!("no index {index_id}"))?;
        if index.outdated {
            bail!(
                "the index of {} is behind its documents; ingest again first",
                collection.name
            );
        }
        let passages = self.passages(&collection, &index.id)?;
        let snapshot = Snapshot(
            passages
                .iter()
                .map(|p| {
                    let both = format!("{}\n{}", sha256_hex(p.indexed.as_bytes()), p.text);
                    (p.key.clone(), sha256_hex(both.as_bytes()))
                })
                .collect(),
        );
        if snapshot.len() != passages.len() {
            bail!("two passages of {} share a key", collection.name);
        }
        let policy = if self.config.no_llm {
            LlmPolicy::NoLlm
        } else {
            collection.llm_policy
        };
        let pipeline = &self.config.pipeline;
        let models = &self.config.models_dir;
        let (verifier, sha256) = verify::open(&pipeline.verify.model, models, policy).await?;
        let cascade = pipeline.verify.cascade.clone().unwrap_or_default();
        let escalation_sha256 = lumen_models::weights_sha256(&cascade.model, models)
            .await
            .ok()
            .flatten();
        let checker = Checker {
            glossary: self.config.glossary.clone(),
            escalation: Some(verify::escalation(cascade, models, policy)),
            ..Checker::new(verifier, sha256)
        };
        let config = &self.config;
        let providers: Vec<_> = config
            .providers
            .iter()
            .map(|p| {
                let keyed = p
                    .api_key_env
                    .as_ref()
                    .map(|name| std::env::var(name).is_ok_and(|key| !key.is_empty()));
                json!({
                    "name": p.name,
                    "kind": p.kind,
                    "base_url": p.base_url,
                    "model": p.model,
                    "named_only": p.named_only,
                    "has_key": keyed,
                })
            })
            .collect();
        let collection_calibration = json_file(&config.collection_calibrations_path())?
            .and_then(|all| all.get(&collection.id).cloned());
        let setup = Setup {
            checker: Binding::of(&checker.info(None, escalation_sha256)),
            checker_settings: json!({
                "verify": pipeline.verify,
                "glossary_sha256": self.glossary.as_deref().map(file_sha256).transpose()?,
                "judge_prompt_sha256": sha256_hex(config.prompt("judge").as_bytes()),
                "lumen": env!("CARGO_PKG_VERSION"),
            }),
            calibration_files: json!({
                "global": json_file(&config.calibration_path())?,
                "collection": collection_calibration,
            }),
            search: json!({
                "embedder": index.embedder,
                "chunker": index.chunker,
                "backend": index.backend,
                "dim": index.dim,
                "pipeline": {
                    "embedder": pipeline.embedder,
                    "chunker": pipeline.chunker,
                    "retrieval": pipeline.retrieval,
                    "rerank": pipeline.rerank,
                    "pack": pipeline.pack,
                },
            }),
            prompt_sha256: sha256_hex(config.prompt(&pipeline.generation.prompt).as_bytes()),
            answer_model: json!({
                "generation": pipeline.generation,
                "providers": providers,
                "policy": policy,
            }),
        };
        Ok(Live {
            setup,
            snapshot,
            passages,
            embedder_id: index.embedder,
            checker,
        })
    }

    async fn reader<'a>(&self, live: &'a Live) -> Result<Reader<'a>> {
        let embedder = lumen_models::load_embedder(&live.embedder_id, &self.config.models_dir)
            .await
            .with_context(|| format!("loading embedder {}", live.embedder_id))?;
        let mut vectors = Vec::with_capacity(live.passages.len());
        for batch in live.passages.chunks(EMBED_BATCH) {
            let hashes: Vec<String> = batch
                .iter()
                .map(|p| lumen_core::content_hash(&p.indexed))
                .collect();
            let mut known = self.store.cached_vectors(&live.embedder_id, &hashes)?;
            let missing: Vec<usize> = (0..batch.len())
                .filter(|&i| !known.contains_key(&hashes[i]))
                .collect();
            if !missing.is_empty() {
                let texts: Vec<String> =
                    missing.iter().map(|&i| batch[i].indexed.clone()).collect();
                let made = embedder.embed(&texts, EmbedKind::Passage)?;
                known.extend(missing.iter().map(|&i| hashes[i].clone()).zip(made));
            }
            for hash in &hashes {
                let vector = known.get(hash).context("a passage has no vector")?;
                vectors.push(unit(vector));
            }
        }
        Ok(Reader {
            live,
            embedder,
            vectors,
            limits: self.config.verify_limits,
        })
    }

    pub async fn start(&self, args: StartArgs) -> Result<u8> {
        let preset = Preset::named(&args.preset)
            .with_context(|| format!("unknown preset {}; use certified or high", args.preset))?;
        if args.budget == 0 {
            bail!("--budget must be at least 1");
        }
        let claims: Vec<ClaimLine> = read_jsonl(&args.claims)?;
        let dir = self.dir(&args.name)?;
        let outside = self.judged_elsewhere(&claims)?;
        let live = self.live(&args.collection).await?;
        let reader = self.reader(&live).await?;
        let run = CorpusRun {
            format: CORPUS_RUN_FORMAT.to_string(),
            name: args.name,
            collection: args.collection,
            preset,
            budget: args.budget,
            setup: live.setup.clone(),
            corpus_sha256: live.snapshot.sha256(),
            claims_sha256: claims_sha256(&claims)?,
        };
        let items = tokio::task::block_in_place(|| {
            dir.start(&run, &live.snapshot, &claims, &outside, |claim| {
                reader.read(claim, args.budget)
            })
        })?;
        println!(
            "read {} passages for the claims; two reviewers judge the {items} claims of {}, then run lumen certify corpus issue {}",
            live.passages.len(),
            dir.path(ITEMS_FILE).display(),
            run.name
        );
        Ok(0)
    }

    pub async fn issue(&self, name: &str, judgements: &[PathBuf]) -> Result<u8> {
        let dir = self.dir(name)?;
        let run = dir.run()?;
        let claims: Vec<ClaimLine> = read_jsonl(&dir.path(lumen_certify::CLAIMS_FILE))?;
        if dir.path(lumen_certify::CERTIFICATE_FILE).exists() {
            bail!("certificate {name} is already issued and its judgements are spent");
        }
        write_jsonl(&dir.path(JUDGEMENTS_FILE), &read_judgements(judgements)?)?;
        let outside = self.judged_elsewhere(&claims)?;
        let live = self.live(&run.collection).await?;
        dir.issue(&outside, &rfc3339(lumen_core::now_ms()))?;
        let file = dir.review(&live.setup, &live.snapshot, lumen_core::now_ms())?;
        print(&file);
        Ok(0)
    }

    pub async fn status(&self, name: &str) -> Result<u8> {
        let (file, _) = self.review(name).await?;
        print(&file);
        Ok(0)
    }

    async fn review(&self, name: &str) -> Result<(CorpusCertificate, Option<Live>)> {
        let dir = self.dir(name)?;
        let file = dir.certificate()?;
        if file.state() == CertificateState::Withdrawn {
            return Ok((file, None));
        }
        let live = self.live(&file.collection).await?;
        let file = dir.review(&live.setup, &live.snapshot, lumen_core::now_ms())?;
        Ok((file, Some(live)))
    }

    async fn usable(
        &self,
        name: &str,
    ) -> Result<std::result::Result<(CorpusCertificate, Live), u8>> {
        let (file, live) = self.review(name).await?;
        match (file.threshold(), live) {
            (Ok(_), Some(live)) => Ok(Ok((file, live))),
            (Err(e), _) => Ok(Err(verify::certificate_refusal(&e))),
            (Ok(_), None) => bail!("certificate {name} was not reviewed"),
        }
    }

    pub async fn check(&self, name: &str, claim: &str) -> Result<u8> {
        let (file, live) = match self.usable(name).await? {
            Ok(ready) => ready,
            Err(code) => return Ok(code),
        };
        let reader = self.reader(&live).await?;
        let scores = reader.scores(claim)?;
        let mut failed = None;
        let verdict = tokio::task::block_in_place(|| {
            file.check(&scores, |p| {
                reader.contradicts(claim, p).unwrap_or_else(|e| {
                    failed = Some(e);
                    true
                })
            })
        })?;
        if let Some(e) = failed {
            return Err(e.into());
        }
        match verdict {
            CorpusVerdict::Certified { reads } => println!(
                "certified: no passage of {} contradicts the claim; {reads} of {} passages read",
                file.collection,
                live.passages.len()
            ),
            CorpusVerdict::Contradicted { passage, reads } => println!(
                "contradicted by {} after {reads} reads",
                live.passages[passage].key
            ),
            CorpusVerdict::Undetermined => println!(
                "undetermined: {} reads cannot reach the certified threshold",
                file.budget
            ),
        }
        print(&file);
        Ok(0)
    }

    pub async fn watch(&self, name: &str, claims: &Path, judgements: &[PathBuf]) -> Result<u8> {
        let (file, live) = match self.usable(name).await? {
            Ok(ready) => ready,
            Err(code) => return Ok(code),
        };
        let dir = self.dir(name)?;
        let claims: Vec<ClaimLine> = read_jsonl(claims)?;
        let outside = self.judged_elsewhere(&claims)?;
        dir.check_watch(&claims, &outside)?;
        let judgements = read_judgements(judgements)?;
        let reader = self.reader(&live).await?;
        let reads = tokio::task::block_in_place(|| {
            claims
                .iter()
                .map(|claim| reader.read(claim, file.budget))
                .collect::<std::result::Result<Vec<_>, _>>()
        })?;
        let (file, labels) =
            dir.watch(&claims, &reads, &judgements, &outside, lumen_core::now_ms())?;
        println!("added {labels} certified answers to the drift stream");
        print(&file);
        Ok(0)
    }
}

impl Reader<'_> {
    fn scores(&self, claim: &str) -> Result<Vec<f32>, CertifyError> {
        let query = self
            .embedder
            .embed(&[claim.to_string()], EmbedKind::Query)
            .map_err(|e| CertifyError::Corpus(e.to_string()))?;
        let query = unit(&query[0]);
        Ok(self
            .vectors
            .iter()
            .map(|v| v.iter().zip(&query).map(|(a, b)| a * b).sum())
            .collect())
    }

    fn contradicts(&self, claim: &str, passage: usize) -> Result<bool, CertifyError> {
        let request = Request {
            format: lumen_verify::FORMAT.to_string(),
            id: None,
            question: None,
            answer: claim.to_string(),
            passages: vec![PassageInput::Text(self.live.passages[passage].text.clone())],
            answer_sentences: None,
            citations: Vec::new(),
            options: Options::default(),
        };
        let outcome = self
            .live
            .checker
            .check(&request, &self.limits)
            .map_err(|e| CertifyError::Corpus(e.to_string()))?;
        Ok(outcome.report.status == VerdictName::Contradicted)
    }

    fn read(&self, claim: &ClaimLine, budget: usize) -> Result<(ReadLine, Vec<f32>), CertifyError> {
        let scores = self.scores(&claim.text)?;
        let line = ReadLine::read(&claim.key(), &scores, budget, |p| {
            self.contradicts(&claim.text, p)
        })?;
        Ok((line, scores))
    }
}

fn unit(vector: &[f32]) -> Vec<f32> {
    let norm = vector.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        vector.iter().map(|x| x / norm).collect()
    } else {
        vector.to_vec()
    }
}

fn read_judgements(paths: &[PathBuf]) -> Result<Vec<Judgement>> {
    let mut all = Vec::new();
    for path in paths {
        all.extend(read_jsonl::<Judgement>(path)?);
    }
    Ok(all)
}

fn json_file(path: &Path) -> Result<Option<serde_json::Value>> {
    if !path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path)?;
    let value = serde_json::from_str(&text).with_context(|| path.display().to_string())?;
    Ok(Some(value))
}

fn file_sha256(path: &Path) -> Result<String> {
    Ok(sha256_hex(&std::fs::read(path)?))
}

fn print(file: &CorpusCertificate) {
    let life = &file.lifecycle;
    println!("certificate {}: {}", file.name, life.state);
    match file.verdict {
        CertifiedVerdict::Certified {
            threshold,
            released_share,
        } => println!(
            "issued {} for {} at α = {}, δ = {}: threshold {threshold}, {:.1}% of answers certified, {} of {} sampled answers contradicted",
            file.issued_at,
            file.collection,
            file.preset.alpha,
            file.preset.delta,
            100.0 * released_share,
            file.counts.contradicted_answers,
            file.counts.answers
        ),
        CertifiedVerdict::NotCertifiable { certifiable_alpha } => {
            println!("{}", not_certifiable(file.preset.alpha, certifiable_alpha));
        }
    }
    println!(
        "bound {:.4} when issued; target {:.4}; {} drift labels",
        life.issued_bound,
        life.target,
        life.labels()
    );
    if life.changed_share > 0.0 {
        println!(
            "{:.4} of the corpus changed since: the bound is not proven for the corpus as it is now",
            life.changed_share
        );
    }
    if let Some(withdrawal) = &life.withdrawn {
        println!(
            "withdrawn on {}: {}",
            withdrawal.at,
            withdrawal.reasons.join("; ")
        );
    }
}
