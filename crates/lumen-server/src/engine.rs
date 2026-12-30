use std::collections::{HashMap, VecDeque};
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use lumen_core::abstain::Calibration;
use lumen_core::config::PipelineConfig;
use lumen_core::traits::{Embedder, Reader, Reranker, Verifier};
use lumen_core::types::{Collection, IndexInfo, IndexStatus, LlmPolicy};
use lumen_core::{Error, Result};
use lumen_llm::LlmClient;
use lumen_models::{EmbedBatcher, Hardware, ModelsError};
use lumen_store::{
    FlatIndex, KeywordIndex, LOCAL_WORKSPACE, QdrantIndex, QdrantParams, Store, VectorIndex,
};
use lumen_verify::{Loaded, VerifyError};

use crate::access::Caller;
use crate::admission::Admission;
use crate::agent::tools::ProjectFolder;
use crate::agent::{Agent, Changes, Stop};
use crate::answer::AnswerRequest;
use crate::api::events::EventHub;
use crate::api::guard::StartSecret;
use crate::capture::model_entry;
use crate::certify::Certification;
use crate::config::ServerConfig;
use crate::metrics::Metrics;
use crate::repo::worktree::Worktrees;
use crate::secrets::Secrets;
use crate::sign_in::SignIns;
use crate::sources::SyncState;
use crate::usage::Ledger;

pub struct IndexHandle {
    pub info: IndexInfo,
    pub vector: Arc<dyn VectorIndex>,
    pub keyword: Arc<KeywordIndex>,
}

pub struct EmbedderHandle {
    pub model: Arc<dyn Embedder>,
    pub batcher: Arc<EmbedBatcher>,
}

pub(crate) const SHIPPED_CHECKER: &str = "nli-deberta-v3-xsmall";

pub struct Engine {
    pub config: ServerConfig,
    pub store: Arc<Store>,
    pub changes: Arc<Changes>,
    pub agent: Arc<Agent>,
    agent_stops: Mutex<HashMap<String, Stop>>,
    pub llm: LlmClient,
    pub metrics: Metrics,
    pub admission: Admission,
    pub events: EventHub,
    pub(crate) erasing: tokio::sync::Mutex<()>,
    embedders: tokio::sync::Mutex<HashMap<String, Arc<EmbedderHandle>>>,
    rerankers: tokio::sync::Mutex<HashMap<String, Arc<dyn Reranker>>>,
    verifiers: tokio::sync::Mutex<HashMap<String, Arc<dyn Verifier>>>,
    verifier_hashes: tokio::sync::Mutex<HashMap<String, Option<String>>>,
    pub verify_permits: Arc<tokio::sync::Semaphore>,
    readers: tokio::sync::Mutex<HashMap<String, Arc<dyn Reader>>>,
    indexes: tokio::sync::Mutex<HashMap<String, Arc<IndexHandle>>>,
    query_vectors: Mutex<QueryCache>,
    pub(crate) clusters: Mutex<HashMap<String, Clusters>>,
    pub(crate) syncs: Mutex<HashMap<String, SyncState>>,
    pub started_at: std::time::Instant,
    pub certification: std::sync::OnceLock<Certification>,
    pub start_secret: std::sync::OnceLock<StartSecret>,
    pub secrets: std::sync::OnceLock<Secrets>,
    pub(crate) connecting: Mutex<()>,
    pub(crate) sign_ins: SignIns,
    pub last_request: std::sync::atomic::AtomicI64,
    pub consolidating: std::sync::atomic::AtomicBool,
    pub background: crate::background::Signals,
}

const HEARTBEAT: std::time::Duration = std::time::Duration::from_secs(10);
const QUERY_CACHE: usize = 2048;
const VERIFY_PERMITS: usize = 2;

type QueryCache = (HashMap<String, Vec<f32>>, VecDeque<String>);
pub(crate) type Clusters = ((String, i64), Arc<HashMap<u64, u16>>);

impl Engine {
    pub(crate) fn agent_stops(&self) -> MutexGuard<'_, HashMap<String, Stop>> {
        self.agent_stops
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn project_folder(&self, root: &Path) -> Result<ProjectFolder> {
        let private = [&self.config.data_dir, &self.config.configs_dir].map(PathBuf::as_path);
        ProjectFolder::open(root, &private)
    }

    pub(crate) fn worktrees_folder(&self, project: &str) -> PathBuf {
        self.config.data_dir.join("worktrees").join(project)
    }

    pub(crate) fn worktrees(&self, project: &str) -> Result<Worktrees> {
        Worktrees::new(&self.worktrees_folder(project))
    }

    pub fn new(config: ServerConfig) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&config.data_dir)?;
        let store = Arc::new(Store::open(&config.db_path())?);
        store.set_retention_days(config.retention_days);
        store.apply_retention(lumen_core::now_ms())?;
        Store::keep_leases(&store, HEARTBEAT);
        Store::fill_search_index(&store);
        store.save_prompt("answer", &config.prompt("answer"))?;
        let changes = Arc::new(Changes::open(
            &config.data_dir,
            Arc::clone(&store),
            LOCAL_WORKSPACE,
        ));
        let agent = Arc::new(Agent::new(Arc::new(Secrets::open()), Arc::clone(&changes)));
        let budget = config.latency_budget_ms;
        Ok(Arc::new(Self {
            llm: match LlmClient::new(config.providers.clone())?.with_meter(Arc::new(Ledger::new(
                store.clone(),
                config.configs_dir.join("model-catalogue.yaml"),
            ))) {
                llm if config.no_llm => llm.without_generation(),
                llm => llm,
            },
            store,
            changes,
            agent,
            agent_stops: Mutex::default(),
            config,
            metrics: Metrics::default(),
            admission: Admission::new(budget),
            events: Default::default(),
            embedders: Default::default(),
            rerankers: Default::default(),
            verifiers: Default::default(),
            verifier_hashes: Default::default(),
            verify_permits: Arc::new(tokio::sync::Semaphore::new(VERIFY_PERMITS)),
            readers: Default::default(),
            indexes: Default::default(),
            erasing: Default::default(),
            query_vectors: Mutex::new((HashMap::new(), VecDeque::new())),
            clusters: Mutex::new(HashMap::new()),
            syncs: Default::default(),
            started_at: std::time::Instant::now(),
            certification: std::sync::OnceLock::new(),
            start_secret: std::sync::OnceLock::new(),
            secrets: std::sync::OnceLock::new(),
            connecting: Default::default(),
            sign_ins: Default::default(),
            last_request: Default::default(),
            consolidating: Default::default(),
            background: Default::default(),
        }))
    }

    pub fn pipeline(&self, name: Option<&str>) -> Result<PipelineConfig> {
        match name {
            None | Some("") => Ok(self.config.pipeline.clone()),
            Some(n) => ServerConfig::pipeline_named(&self.config.configs_dir, n),
        }
    }

    pub fn calibration(&self) -> Calibration {
        read_json(&self.config.calibration_path()).unwrap_or_default()
    }

    pub fn set_calibration(&self, c: Calibration) -> Result<()> {
        write_json(&self.config.calibration_path(), &c)
    }

    pub fn calibration_for(&self, collection_id: &str) -> Calibration {
        read_json::<HashMap<String, Calibration>>(&self.config.collection_calibrations_path())
            .and_then(|mut all| all.remove(collection_id))
            .unwrap_or_else(|| self.calibration())
    }

    pub fn set_collection_calibration(&self, collection_id: &str, c: Calibration) -> Result<()> {
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.config.data_dir.join("calibrations.lock"))?;
        lock.lock()?;
        let path = self.config.collection_calibrations_path();
        let mut all: HashMap<String, Calibration> = read_json(&path).unwrap_or_default();
        all.insert(collection_id.to_string(), c);
        write_json(&path, &all)
    }

    pub fn collection(&self, id_or_name: &str) -> Result<Collection> {
        self.store
            .collection(id_or_name)?
            .ok_or_else(|| {
                Error::NotFound(format!(
                    "collection '{id_or_name}'; index it with `lumen ingest <path> --collection {id_or_name}` and list collections with `lumen collection list`, see {}#bad-input",
                    lumen_core::TROUBLESHOOTING
                ))
            })
    }

    pub fn collection_or_create(&self, caller: &Caller, name: &str) -> Result<Collection> {
        if self.store.collection(name)?.is_some() {
            return self.writable(caller, name);
        }
        if !valid_collection_name(name) {
            return Err(Error::Invalid(
                "collection name must be 1-64 characters of letters, digits, '-' or '_'".into(),
            ));
        }
        self.create_owned(caller, name, LlmPolicy::default())
    }

    pub fn admit_provider(&self, collection: &Collection, provider: Option<&str>) -> Result<()> {
        match provider {
            Some(name) if !self.llm.generation_allowed(collection.llm_policy) => {
                Err(Error::Policy(format!(
                    "provider '{name}' was requested, but no LLM may read collection '{}'",
                    collection.name
                )))
            }
            _ => Ok(()),
        }
    }

    pub async fn require_model(&self, collection: &Collection, req: &AnswerRequest) -> Result<()> {
        if !self.llm.generation_allowed(collection.llm_policy) {
            return Ok(());
        }
        let provider = match &req.provider {
            Some(name) => name.clone(),
            None => self.effective_pipeline(&req.retrieve)?.generation.provider,
        };
        self.llm.require_connected(&provider).await
    }

    pub async fn embedder(&self, id: &str) -> Result<Arc<EmbedderHandle>> {
        let mut map = self.embedders.lock().await;
        if let Some(h) = map.get(id) {
            return Ok(h.clone());
        }
        let model = lumen_models::load_embedder(id, &self.config.models_dir)
            .await
            .map_err(|e| with_way_out(id, e))?;
        let settings = lumen_models::system().settings;
        let batcher = Arc::new(EmbedBatcher::new(
            model.clone(),
            Duration::from_millis(settings.embed_window_ms),
            settings.embed_batch,
        ));
        let handle = Arc::new(EmbedderHandle { model, batcher });
        map.insert(id.to_string(), handle.clone());
        Ok(handle)
    }

    pub async fn reranker(&self, id: &str) -> Result<Arc<dyn Reranker>> {
        let mut map = self.rerankers.lock().await;
        if let Some(r) = map.get(id) {
            return Ok(r.clone());
        }
        let r = lumen_models::load_reranker(id, &self.config.models_dir)
            .await
            .map_err(|e| with_way_out(id, e))?;
        map.insert(id.to_string(), r.clone());
        Ok(r)
    }

    pub fn checker_policy(&self, policy: LlmPolicy) -> LlmPolicy {
        if self.config.no_llm {
            LlmPolicy::NoLlm
        } else {
            policy
        }
    }

    pub fn collection_policy(&self, id: Option<&str>) -> Result<LlmPolicy> {
        let Some(id) = id else {
            return Ok(LlmPolicy::LocalOnly);
        };
        Ok(self
            .store
            .collection(id)?
            .map_or(LlmPolicy::NoLlm, |c| c.llm_policy))
    }

    pub async fn bind_verifier(
        &self,
        verifier: Arc<dyn Verifier>,
        policy: LlmPolicy,
    ) -> Result<Arc<dyn Verifier>> {
        let policy = self.checker_policy(policy);
        tokio::task::spawn_blocking(move || lumen_core::traits::under(verifier, policy))
            .await
            .map_err(|e| Error::Model(e.to_string()))?
    }

    pub async fn verifier(&self, id: &str, policy: LlmPolicy) -> Result<Arc<dyn Verifier>> {
        let verifier = self.unbound_verifier(id).await?;
        self.bind_verifier(verifier, policy).await
    }

    async fn unbound_verifier(&self, id: &str) -> Result<Arc<dyn Verifier>> {
        let mut map = self.verifiers.lock().await;
        if let Some(v) = map.get(id) {
            return Ok(v.clone());
        }
        let v = lumen_models::load_verifier(id, &self.config.models_dir)
            .await
            .map_err(|e| with_way_out(id, e))?;
        map.insert(id.to_string(), v.clone());
        Ok(v)
    }

    pub async fn served_verifier(&self, configured: &str) -> String {
        if configured != SHIPPED_CHECKER {
            return configured.to_string();
        }
        let Ok(Some(adapter)) = self.store.champion_adapter() else {
            return configured.to_string();
        };
        if self.model_hash(&adapter.backend).await.as_deref() == Some(adapter.onnx_sha256.as_str())
        {
            adapter.backend
        } else {
            tracing::warn!(backend = %adapter.backend, "the promoted adapter does not match its pinned hash; serving the shipped checker");
            configured.to_string()
        }
    }

    pub async fn model_hash(&self, id: &str) -> Option<String> {
        if let Some(known) = self.verifier_hashes.lock().await.get(id) {
            return known.clone();
        }
        let sha256 = lumen_models::weights_sha256(id, &self.config.models_dir)
            .await
            .ok()?;
        self.verifier_hashes
            .lock()
            .await
            .insert(id.to_string(), sha256.clone());
        sha256
    }

    pub async fn model_id(&self, models: &[(&str, String)]) -> String {
        let mut entries = Vec::with_capacity(models.len());
        for (role, id) in models {
            let sha256 = match *role {
                "verifier" => self.model_hash(id).await,
                _ => lumen_models::spec(id).map(|s| s.sha256[0].to_string()),
            };
            entries.push(model_entry(role, id, sha256.as_deref()));
        }
        entries.join(";")
    }

    pub async fn strict_verifier(
        &self,
        id: &str,
        policy: LlmPolicy,
    ) -> Result<(Arc<dyn Verifier>, Option<String>)> {
        let (verifier, sha256) = self.open_unbound(id).await?;
        Ok((self.bind_verifier(verifier, policy).await?, sha256))
    }

    async fn open_unbound(&self, id: &str) -> Result<(Arc<dyn Verifier>, Option<String>)> {
        let root = &self.config.models_dir;
        let mut map = self.verifiers.lock().await;
        let mut hashes = self.verifier_hashes.lock().await;
        if let Some(v) = map.get(id).cloned() {
            let sha256 = match hashes.get(id) {
                Some(known) => known.clone(),
                None => lumen_models::weights_sha256(id, root).await?,
            };
            hashes.insert(id.to_string(), sha256.clone());
            return Ok((v, sha256));
        }
        let (v, sha256) = lumen_models::open_verifier(id, root).await?;
        map.insert(id.to_string(), v.clone());
        hashes.insert(id.to_string(), sha256.clone());
        Ok((v, sha256))
    }

    pub async fn escalation_verifier(
        &self,
        id: &str,
        policy: LlmPolicy,
    ) -> std::result::Result<Loaded, VerifyError> {
        if !self.verifiers.lock().await.contains_key(id) {
            let hardware = lumen_models::Hardware::detect();
            lumen_models::admit_verifier(id, &self.config.models_dir, &hardware).map_err(|e| {
                match e {
                    ModelsError::DoesNotFit { .. } => VerifyError::DoesNotFit(e.to_string()),
                    ModelsError::Weights { .. } => {
                        VerifyError::Unavailable(format!("{e}; run `lumen pull {id}`"))
                    }
                }
            })?;
        }
        let (verifier, sha256) = self.open_unbound(id).await.map_err(|e| {
            VerifyError::Unavailable(format!(
                "verifier '{id}' cannot load ({e}); {}",
                way_out(id)
            ))
        })?;
        let verifier = self
            .bind_verifier(verifier, policy)
            .await
            .map_err(|e| VerifyError::Failed(format!("verifier '{id}': {e}")))?;
        Ok((verifier, sha256))
    }

    pub async fn reader(&self, id: &str) -> Option<Arc<dyn Reader>> {
        let mut map = self.readers.lock().await;
        if let Some(r) = map.get(id) {
            return Some(r.clone());
        }
        let root = self.config.models_dir.clone();
        let model = id.to_string();
        let loaded = tokio::task::spawn_blocking(move || lumen_models::load_reader(&model, &root))
            .await
            .map_err(|e| Error::Model(e.to_string()))
            .and_then(|r| r);
        match loaded {
            Ok(Some(r)) => {
                map.insert(id.to_string(), r.clone());
                Some(r)
            }
            Ok(None) => {
                tracing::info!(reader = id, "reader not downloaded; run `lumen pull {id}`");
                None
            }
            Err(e) => {
                tracing::warn!(reader = id, error = %e, "reader unavailable");
                None
            }
        }
    }

    pub async fn index(&self, id: &str) -> Result<Arc<IndexHandle>> {
        if let Some(h) = self.indexes.lock().await.get(id) {
            return Ok(h.clone());
        }
        let info = self
            .store
            .index(id)?
            .ok_or_else(|| Error::NotFound(format!("index '{id}'")))?;
        let mut map = self.indexes.lock().await;
        if let Some(h) = map.get(id) {
            return Ok(h.clone());
        }
        let dir = self.config.index_dir(id);
        let vector: Arc<dyn VectorIndex> = match info.backend.as_str() {
            "qdrant" => {
                let url = self
                    .config
                    .qdrant_url
                    .clone()
                    .ok_or_else(|| Error::Config("QDRANT_URL is not set".into()))?;
                Arc::new(
                    QdrantIndex::create(
                        &url,
                        &format!("lumen_{id}"),
                        info.dim,
                        QdrantParams::default(),
                    )
                    .await?,
                )
            }
            _ => Arc::new(FlatIndex::open(&dir.join("vectors"), info.dim)?),
        };
        let keyword = Arc::new(KeywordIndex::open(&dir.join("keyword")).map_err(|e| {
            unless_full(e, |cause| {
                self.damaged(&info, &format!("is damaged: {cause}"), "")
            })
        })?);
        let handle = Arc::new(IndexHandle {
            info,
            vector,
            keyword,
        });
        map.insert(id.to_string(), handle.clone());
        Ok(handle)
    }

    pub(crate) async fn require_filled(
        &self,
        index: &IndexHandle,
        dense: bool,
        no_vectors_found: bool,
        no_words_found: bool,
    ) -> Result<()> {
        if dense && index.vector.lost_rows().await? > 0 {
            let wanted = self.store.index_chunks(&index.info.id)?;
            index.vector.forget_lost(&wanted).await?;
            let rows = index.vector.lost_rows().await?;
            if rows > 0 {
                return Err(self.damaged(
                    &index.info,
                    &format!("has lost {rows} vector entries"),
                    "index the collection's sources again to repair it while Lumen runs; if that fails, ",
                ));
            }
        }
        if !no_words_found && !no_vectors_found {
            return Ok(());
        }
        let Some(info) = self.store.index(&index.info.id)? else {
            return Ok(());
        };
        if info.status != IndexStatus::Ready || info.chunk_count == 0 {
            return Ok(());
        }
        let lost = if no_words_found && index.keyword.is_empty() {
            "keyword"
        } else if no_vectors_found && index.vector.len().await? == 0 {
            "vector"
        } else {
            return Ok(());
        };
        Err(self.damaged(
            &info,
            &format!(
                "has no {lost} entries although the database holds {} chunks for it",
                info.chunk_count
            ),
            "",
        ))
    }

    fn damaged(&self, info: &IndexInfo, problem: &str, first: &str) -> Error {
        let name = match self.store.collection(&info.collection_id) {
            Ok(Some(collection)) => collection.name,
            _ => info.collection_id.clone(),
        };
        Error::Storage(format!(
            "the search index of collection '{name}' {problem}; {first}stop Lumen, delete the folder {}, start it again and index the collection's sources again; your documents are kept",
            self.config.index_dir(&info.id).display()
        ))
    }

    pub async fn remove_index(&self, id: &str) -> Result<IndexInfo> {
        let info = self
            .store
            .index(id)?
            .ok_or_else(|| Error::NotFound(format!("index '{id}'")))?;
        self.qdrant_of(&info)?;
        let info = self.store.remove_index(id)?;
        self.drop_index_files(&info).await?;
        Ok(info)
    }

    pub async fn delete_collection(&self, id: &str) -> Result<()> {
        for index in self.store.indexes(id)? {
            self.qdrant_of(&index)?;
        }
        let indexes = self.store.delete_collection(LOCAL_WORKSPACE, id)?;
        self.drop_indexes(&indexes).await.map_or(Ok(()), |index| {
            Err(Error::Storage(format!(
                "the collection is removed, but its search index is still in use; stop Lumen and delete the folder {}",
                self.config.index_dir(&index.id).display()
            )))
        })
    }

    pub(crate) async fn drop_indexes<'a>(&self, indexes: &'a [IndexInfo]) -> Option<&'a IndexInfo> {
        let mut left = None;
        for index in indexes {
            if let Err(error) = self.drop_index_files(index).await {
                tracing::warn!(index = %index.id, %error, "a search index is left behind");
                left = Some(index);
            }
        }
        left
    }

    fn qdrant_of(&self, info: &IndexInfo) -> Result<Option<&str>> {
        match (info.backend.as_str(), &self.config.qdrant_url) {
            ("qdrant", None) => Err(Error::Config(
                "QDRANT_URL is not set; the index lives in Qdrant".into(),
            )),
            ("qdrant", Some(url)) => Ok(Some(url.as_str())),
            _ => Ok(None),
        }
    }

    async fn drop_index_files(&self, info: &IndexInfo) -> Result<()> {
        let qdrant = self.qdrant_of(info)?;
        self.indexes.lock().await.remove(&info.id);
        let dir = self.config.index_dir(&info.id);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        if let Some(url) = qdrant {
            QdrantIndex::create(
                url,
                &format!("lumen_{}", info.id),
                info.dim,
                QdrantParams::default(),
            )
            .await?
            .drop_collection()
            .await?;
        }
        Ok(())
    }

    pub async fn warm_checker(&self) -> Result<()> {
        let id = self
            .served_verifier(&self.config.pipeline.verify.model)
            .await;
        lumen_models::admit_verifier(&id, &self.config.models_dir, &Hardware::detect())
            .map_err(|e| Error::Model(e.to_string()))?;
        self.unbound_verifier(&id).await.map(drop)
    }

    pub async fn refresh_index(&self, id: &str) -> Result<()> {
        let Some(info) = self.store.index(id)? else {
            return Ok(());
        };
        let mut map = self.indexes.lock().await;
        if let Some(h) = map.get(id).cloned() {
            let handle = IndexHandle {
                info,
                vector: h.vector.clone(),
                keyword: h.keyword.clone(),
            };
            map.insert(id.to_string(), Arc::new(handle));
        }
        Ok(())
    }

    pub fn default_index(&self, collection: &Collection) -> Result<String> {
        if let Some(id) = &collection.default_index_id {
            return Ok(id.clone());
        }
        self.store
            .indexes(&collection.id)?
            .into_iter()
            .next()
            .map(|i| i.id)
            .ok_or_else(|| {
                Error::NotFound(format!(
                    "collection '{}' has no index yet; ingest documents first",
                    collection.name
                ))
            })
    }

    pub async fn query_vector(
        &self,
        embedder: &EmbedderHandle,
        query: &str,
    ) -> Result<(Vec<f32>, f64)> {
        let key = format!("{}\u{0}{query}", embedder.model.id());
        if let Some(v) = self
            .query_vectors
            .lock()
            .ok()
            .and_then(|c| c.0.get(&key).cloned())
        {
            self.metrics
                .inc("query_embedding_cache_total", "result=\"hit\"");
            return Ok((v, 0.0));
        }
        self.metrics
            .inc("query_embedding_cache_total", "result=\"miss\"");
        let queued = embedder.batcher.embed(query.to_string()).await?;
        let v = queued.vector;
        if let Ok(mut cache) = self.query_vectors.lock() {
            if cache.0.insert(key.clone(), v.clone()).is_none() {
                cache.1.push_back(key);
            }
            while cache.1.len() > QUERY_CACHE {
                if let Some(old) = cache.1.pop_front() {
                    cache.0.remove(&old);
                }
            }
        }
        Ok((v, queued.queue_ms))
    }

    pub fn batch_stats(&self) -> Vec<(String, u64, u64, u64)> {
        let Ok(map) = self.embedders.try_lock() else {
            return Vec::new();
        };
        map.iter()
            .map(|(id, h)| {
                let s = &h.batcher.stats;
                use std::sync::atomic::Ordering::Relaxed;
                (
                    id.clone(),
                    s.batches.load(Relaxed),
                    s.items.load(Relaxed),
                    s.pending.load(Relaxed),
                )
            })
            .collect()
    }
}

fn write_json<T: serde::Serialize>(path: &std::path::Path, value: &T) -> Result<()> {
    let partial = path.with_extension(format!("{}.part", std::process::id()));
    std::fs::write(
        &partial,
        serde_json::to_string_pretty(value).unwrap_or_default(),
    )?;
    std::fs::rename(&partial, path)?;
    Ok(())
}

fn read_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Option<T> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

fn unless_full(error: Error, damaged: impl FnOnce(String) -> Error) -> Error {
    match error {
        Error::Storage(cause) if !Error::Storage(cause.clone()).is_full_disk() => damaged(cause),
        other => other,
    }
}

pub fn way_out(id: &str) -> String {
    match lumen_models::spec(id) {
        Some(_) => {
            format!("run `lumen pull {id}`, which checks the files and replaces a damaged one")
        }
        None => format!("check the files of '{id}' in the models folder"),
    }
}

fn with_way_out(id: &str, error: Error) -> Error {
    match error {
        Error::Model(cause) if lumen_models::spec(id).is_some() => {
            Error::Model(format!("{cause}; {}", way_out(id)))
        }
        other => other,
    }
}

pub fn valid_collection_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_not_called_a_damaged_index() {
        let damaged = |_| Error::Storage("damaged".into());
        let full = Error::Storage("database or disk is full".into());

        assert!(
            unless_full(full, damaged)
                .to_string()
                .contains("free some space")
        );
        assert_eq!(
            unless_full(Error::Storage("bad meta".into()), damaged).to_string(),
            "storage: damaged"
        );
    }
}
