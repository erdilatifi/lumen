use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use lumen_core::traits::EmbedKind;
use lumen_core::types::{ChunkDraft, Collection, LlmPolicy, SourceDoc};
use lumen_core::{Error, Result, content_hash};
use lumen_ingest::folder::{
    FolderScan, FoundFile, LeftOut, Unread, drive_of, hash_file, read_file, refusal, scan_folder,
    survey_folder,
};
use lumen_ingest::load::classify;
use lumen_ingest::{Loaded, build_chunker};
use lumen_store::{
    DEFAULT_PROJECT, ErasedText, FlatIndex, ItemState, KeywordIndex, LOCAL_WORKSPACE, NewSource,
    SeenFile, Source, SourceChanges, SourceItem, SourceListing, SourceStatus, Store, VectorIndex,
};
use serde::Serialize;
use utoipa::ToSchema;

use crate::engine::{Engine, IndexHandle};
use crate::watch::{DriveOf, read_whole};

const FIRST_BATCH: usize = 100;
const NEXT_BATCHES: usize = 400;
const EXAMPLES: usize = 3;
const SAMPLE_CHUNKS: usize = 32;
const SAMPLE_WRITES: usize = 64;
const SAMPLE_WRITING: Duration = Duration::from_secs(1);
const SAMPLING: Duration = Duration::from_secs(3);
const SAMPLING_LIMIT: Duration = Duration::from_secs(20);

pub enum SyncState {
    Reading(Reading),
    Stopped(String),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct Reading {
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LeftOutGroup {
    pub reason: String,
    pub count: usize,
    pub examples: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FolderEstimate {
    pub location: String,
    pub files: usize,
    pub bytes: u64,
    pub seconds: Option<f64>,
    pub left_out: Vec<LeftOutGroup>,
}

struct Look {
    scan: FolderScan,
    listing: SourceListing,
}

struct Outcome {
    file: FoundFile,
    uri: String,
    hash: Option<String>,
    state: ItemState,
    reason: Option<String>,
}

pub(crate) struct Running {
    engine: Arc<Engine>,
    source: String,
}

const UNFINISHED_ERASURES: &str = "unfinished_erasures";

impl Running {
    pub(crate) fn stopped(&self, source: &Source, error: &Error) -> bool {
        let connected = self.engine.is_connected(source);
        if connected {
            let stopped = SyncState::Stopped(error.to_string());
            self.engine.syncs().insert(self.source.clone(), stopped);
        }
        connected
    }

    pub(crate) async fn end(self) {
        let (engine, source) = (self.engine.clone(), self.source.clone());
        drop(self);
        engine.finish_removal_or_warn(&source).await;
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let mut syncs = self.engine.syncs();
        if matches!(syncs.get(&self.source), Some(SyncState::Reading(_))) {
            syncs.remove(&self.source);
        }
    }
}

pub(crate) fn folder_name(location: &str) -> &str {
    let name = Path::new(location).file_name().and_then(|n| n.to_str());
    name.unwrap_or_else(|| location.trim_end_matches([':', '/', '\\']))
}

fn plain(path: &Path) -> String {
    let path = path.to_string_lossy();
    match path.strip_prefix(r"\\?\") {
        Some(local) if !local.starts_with("UNC") => local.to_string(),
        _ => path.into_owned(),
    }
}

fn typed_folder(location: &str) -> Result<PathBuf> {
    let location = location.trim();
    let path = match location.strip_prefix("~/").zip(std::env::home_dir()) {
        Some((rest, home)) => home.join(rest),
        None => PathBuf::from(location),
    };
    if !path.is_absolute() {
        return Err(Error::Invalid("Type the full path of the folder.".into()));
    }
    let folder = path
        .canonicalize()
        .map_err(|_| Error::Invalid(format!("Lumen cannot reach the folder {location}.")))?;
    if !folder.is_dir() {
        return Err(Error::Invalid(format!("{location} is not a folder.")));
    }
    Ok(folder)
}

pub(crate) fn scan_source(location: &str) -> Result<FolderScan> {
    let folder = typed_folder(location)?;
    let found = plain(&folder);
    let same = match cfg!(windows) {
        true => found.to_lowercase() == location.to_lowercase(),
        false => found == location,
    };
    if !same || refusal(&folder).is_some() {
        return Err(Error::Invalid(format!(
            "{location} is not the folder that was added."
        )));
    }
    Ok(scan_folder(Path::new(location))?)
}

pub(crate) fn by_path(items: Vec<SourceItem>) -> HashMap<String, SourceItem> {
    items
        .into_iter()
        .filter(|item| item.state != ItemState::Removed)
        .map(|item| (item.path.clone(), item))
        .collect()
}

fn is_read(state: ItemState) -> bool {
    matches!(state, ItemState::Ok | ItemState::Partial)
}

fn look(location: &str, prefix: &str, known: &HashMap<String, SourceItem>) -> Option<Look> {
    let root = Path::new(location);
    let scan = scan_source(location).ok()?;
    if scan.is_empty() && !known.is_empty() {
        return None;
    }
    let present: HashSet<&str> = scan.files.iter().map(|f| f.path.as_str()).collect();
    let some_missing = known.keys().any(|path| !present.contains(path.as_str()));
    let hash = |file: &FoundFile| match known.get(&file.path) {
        Some(item)
            if item.state == ItemState::Ok
                && item.size == Some(file.size as i64)
                && item.modified_at.is_some()
                && item.modified_at == file.modified_at =>
        {
            item.content_hash.clone()
        }
        None if !some_missing => None,
        _ => hash_file(root, &file.file),
    };
    let hashes = scan.files.iter().map(hash).collect();
    let listing = listing_of(&scan, prefix, known, hashes);
    Some(Look { scan, listing })
}

pub(crate) struct Place {
    root: PathBuf,
    drive: Option<u64>,
    drive_of: DriveOf,
}

impl Place {
    pub(crate) fn new(root: PathBuf, drive_of: DriveOf) -> Self {
        Self {
            drive: drive_of(&root),
            root,
            drive_of,
        }
    }

    pub(crate) fn is_reachable(&self) -> bool {
        (self.drive_of)(&self.root) == self.drive
            && std::fs::read_dir(&self.root).is_ok_and(|mut entries| entries.next().is_some())
    }
}

fn most_are_gone(known: &HashMap<String, SourceItem>, listing: &SourceListing) -> bool {
    let files = listing.files.iter();
    let paths: HashSet<&str> = files.clone().map(|f| f.path.as_str()).collect();
    let hashes: HashSet<&str> = files.filter_map(|f| f.content_hash.as_deref()).collect();
    let is_unreadable = |path: &str| {
        let mut folders = listing.unreadable_folders.iter();
        folders.any(|folder| Path::new(path).starts_with(folder))
    };
    let is_gone = |item: &&SourceItem| {
        let hash = item.content_hash.as_deref();
        !paths.contains(item.path.as_str())
            && !hash.is_some_and(|hash| hashes.contains(hash))
            && !is_unreadable(&item.path)
    };
    known.values().filter(is_gone).count() * 2 > known.len()
}

pub(crate) fn listing_of(
    scan: &FolderScan,
    prefix: &str,
    known: &HashMap<String, SourceItem>,
    hashes: Vec<Option<String>>,
) -> SourceListing {
    let present: HashSet<&str> = scan.files.iter().map(|f| f.path.as_str()).collect();
    let missing: HashMap<&str, &SourceItem> = known
        .values()
        .filter(|item| !present.contains(item.path.as_str()))
        .filter_map(|item| Some((item.content_hash.as_deref()?, item)))
        .collect();
    let is_usable = |file: &FoundFile, hash: &String| match known.get(&file.path) {
        Some(item) => is_read(item.state),
        None => missing.get(hash.as_str()).is_none_or(|old| {
            is_read(old.state) && classify(Path::new(&old.path)) == classify(&file.file)
        }),
    };
    let read = scan.files.iter().zip(hashes).map(|(file, hash)| SeenFile {
        path: file.path.clone(),
        uri: format!("{prefix}{}", file.path),
        size: Some(file.size as i64),
        modified_at: file.modified_at,
        content_hash: hash.filter(|hash| is_usable(file, hash)),
    });
    let left_out = scan.left_out.iter().chain(&scan.unreadable_folders);
    let left_out = left_out.map(|left| SeenFile {
        path: left.path.clone(),
        uri: format!("{prefix}{}", left.path),
        ..SeenFile::default()
    });
    let unreadable_folders = scan.unreadable_folders.iter().map(|f| f.path.clone());
    SourceListing {
        files: read.chain(left_out).collect(),
        unreadable_folders: unreadable_folders.collect(),
    }
}

fn group_left_out(left_out: &[LeftOut]) -> Vec<LeftOutGroup> {
    let mut groups: BTreeMap<&str, LeftOutGroup> = BTreeMap::new();
    for left in left_out {
        let group = groups.entry(&left.reason).or_insert_with(|| LeftOutGroup {
            reason: left.reason.clone(),
            count: 0,
            examples: Vec::new(),
        });
        group.count += 1;
        if group.examples.len() < EXAMPLES {
            group.examples.push(left.path.clone());
        }
    }
    let mut groups: Vec<_> = groups.into_values().collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g.count));
    groups
}

fn samples(files: &[FoundFile]) -> Vec<(u64, Vec<FoundFile>)> {
    let mut kinds: BTreeMap<String, Vec<&FoundFile>> = BTreeMap::new();
    for file in files {
        let ending = file.path.rsplit('.').next().unwrap_or_default();
        let kind = match ending.to_ascii_lowercase() {
            slow if slow == "pdf" || slow == "docx" => slow,
            _ => String::new(),
        };
        kinds.entry(kind).or_default().push(file);
    }
    kinds
        .into_values()
        .map(|mut files| {
            files.sort_by_key(|f| f.size);
            let bytes = files.iter().map(|f| f.size).sum();
            let mut picked = [files.len() / 2, files.len() / 6, files.len() * 5 / 6].to_vec();
            let mut seen = HashSet::new();
            picked.retain(|i| seen.insert(*i));
            (
                bytes,
                picked.into_iter().map(|i| files[i].clone()).collect(),
            )
        })
        .collect()
}

struct WritingTime {
    file: f64,
    commit: f64,
}

fn without_stalls(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    times.truncate(times.len() - times.len() / 8);
    times.iter().sum::<f64>() / times.len().max(1) as f64
}

async fn writing_time(dim: usize, read: Vec<(SourceDoc, Vec<ChunkDraft>)>) -> Result<WritingTime> {
    let scratch = tempfile::tempdir()?;
    let store = Store::open(&scratch.path().join("sample.db"))?;
    let vector = FlatIndex::open(&scratch.path().join("vectors"), dim)?;
    let keyword = KeywordIndex::open(&scratch.path().join("keyword"))?;
    let collection = store.create_collection("sample", LlmPolicy::LocalOnly)?;
    let nothing = serde_json::Value::Null;
    let (index, _) = store.find_or_create_index(&collection.id, "", "", "flat", dim, &nothing)?;
    let new = NewSource {
        project_id: DEFAULT_PROJECT.into(),
        collection_id: collection.id.clone(),
        location: "sample".into(),
        ..NewSource::default()
    };
    let source = store.create_source(LOCAL_WORKSPACE, &new, "")?;
    let run = store.start_sync(LOCAL_WORKSPACE, &source.id)?;
    let began = Instant::now();
    let mut times = Vec::with_capacity(SAMPLE_WRITES);
    for (doc, drafts) in read.iter().cycle().take(SAMPLE_WRITES) {
        if times.len() >= read.len() && began.elapsed() > SAMPLE_WRITING {
            break;
        }
        let started = Instant::now();
        let doc = SourceDoc {
            uri: times.len().to_string(),
            ..doc.clone()
        };
        let (document, _) = store.upsert_document(&collection.id, &doc)?;
        let (_, chunks) = store.replace_chunks(&index.id, &document.id, drafts)?;
        let texts: Vec<(u64, String)> = chunks.into_iter().map(|(pk, c)| (pk, c.text)).collect();
        let vectors: Vec<(u64, Vec<f32>)> =
            texts.iter().map(|(pk, _)| (*pk, vec![1.0; dim])).collect();
        let cached = texts.iter().map(|(_, text)| content_hash(text));
        let cached: Vec<_> = cached.zip(vectors.iter().map(|(_, v)| v.clone())).collect();
        store.cache_vectors("", &cached)?;
        vector.upsert(&vectors).await?;
        keyword.replace_document(&document.id, &texts)?;
        let item = SourceItem {
            path: doc.uri,
            document_id: Some(document.id),
            state: ItemState::Ok,
            ..SourceItem::default()
        };
        store.record_item(LOCAL_WORKSPACE, &run, &item)?;
        times.push(started.elapsed().as_secs_f64());
    }
    let file = without_stalls(times);
    let started = Instant::now();
    keyword.commit()?;
    let commit = started.elapsed().as_secs_f64();
    Ok(WritingTime { file, commit })
}

pub(crate) fn blocking_failed(e: tokio::task::JoinError) -> Error {
    Error::Io(std::io::Error::other(e))
}

impl Engine {
    pub(crate) fn syncs(&self) -> MutexGuard<'_, HashMap<String, SyncState>> {
        self.syncs.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn add_folder(
        self: &Arc<Self>,
        collection: &Collection,
        location: &str,
        workspace: &str,
        project: &str,
        created_by: &str,
    ) -> Result<Source> {
        let folder = self.new_folder(collection, location, workspace)?;
        let new = NewSource {
            project_id: project.into(),
            collection_id: collection.id.clone(),
            location: plain(&folder),
            ..NewSource::default()
        };
        let source = self.store.create_source(workspace, &new, created_by)?;
        self.start_source_sync(&source, None);
        Ok(source)
    }

    fn new_folder(
        &self,
        collection: &Collection,
        location: &str,
        workspace: &str,
    ) -> Result<PathBuf> {
        let folder = typed_folder(location)?;
        if let Some(reason) = refusal(&folder) {
            return Err(Error::Invalid(format!(
                "This folder cannot be added. {reason}"
            )));
        }
        let shown = PathBuf::from(plain(&folder));
        let sources = self.store.sources_of(workspace, &collection.id)?;
        let overlapping = sources
            .iter()
            .find(|s| shown.starts_with(&s.location) || Path::new(&s.location).starts_with(&shown));
        match overlapping {
            Some(source) => Err(Error::Invalid(format!(
                "This folder overlaps with {}, which is already added.",
                source.location
            ))),
            None => Ok(folder),
        }
    }

    pub async fn estimate_folder(
        &self,
        collection: &Collection,
        location: &str,
        workspace: &str,
    ) -> Result<FolderEstimate> {
        let folder = self.new_folder(collection, location, workspace)?;
        let root = folder.clone();
        let (scan, passed) = tokio::task::spawn_blocking(move || survey_folder(&root))
            .await
            .map_err(blocking_failed)??;
        let measured = self.reading_time(&folder, &scan.files);
        let seconds = match tokio::time::timeout(SAMPLING_LIMIT, measured).await {
            Ok(Ok(seconds)) => seconds,
            _ => None,
        };
        let left_out: Vec<LeftOut> = [scan.left_out, scan.unreadable_folders, passed].concat();
        Ok(FolderEstimate {
            location: plain(&folder),
            files: scan.files.len(),
            bytes: scan.files.iter().map(|f| f.size).sum(),
            seconds,
            left_out: group_left_out(&left_out),
        })
    }

    async fn reading_time(&self, root: &Path, files: &[FoundFile]) -> Result<Option<f64>> {
        let pipeline = self.pipeline(None)?;
        let embedder = self.embedder(&pipeline.embedder).await?;
        let chunker = Arc::new(build_chunker(&pipeline, embedder.model.clone()));
        let started = Instant::now();
        let (mut seconds, mut chunks) = (0.0, 0.0);
        let mut sampled = Vec::new();
        for (bytes, picked) in samples(files) {
            let (mut read_bytes, mut read_seconds, mut read_chunks) = (0, 0.0, 0);
            for file in picked {
                if read_bytes > 0 && started.elapsed() > SAMPLING {
                    break;
                }
                let (root, chunker, size) = (root.to_path_buf(), chunker.clone(), file.size);
                let (took, found) = tokio::task::spawn_blocking(move || {
                    let started = Instant::now();
                    let found = read_file(&root, &file.file, file.path).ok().map(|read| {
                        let drafts = chunker.chunk(&read.doc);
                        (read.doc, drafts)
                    });
                    (started.elapsed().as_secs_f64(), found)
                })
                .await
                .map_err(blocking_failed)?;
                read_bytes += size;
                read_seconds += took;
                read_chunks += found.as_ref().map_or(0, |(_, drafts)| drafts.len());
                sampled.extend(found);
            }
            let share = bytes as f64 / read_bytes.max(1) as f64;
            seconds += read_seconds * share;
            chunks += read_chunks as f64 * share;
        }
        let drafts = sampled.iter().flat_map(|(_, drafts)| drafts);
        let texts: Vec<String> = drafts.take(SAMPLE_CHUNKS).map(|c| c.text.clone()).collect();
        if texts.is_empty() {
            return Ok(None);
        }
        let dim = embedder.model.dim();
        let writing = writing_time(dim, sampled).await?;
        let commits = 1 + files
            .len()
            .saturating_sub(FIRST_BATCH)
            .div_ceil(NEXT_BATCHES);
        seconds += files.len() as f64 * writing.file + commits as f64 * writing.commit;
        let model = embedder.model.clone();
        let each = tokio::task::spawn_blocking(move || {
            model.embed(&texts[..1], EmbedKind::Passage)?;
            let started = Instant::now();
            model.embed(&texts, EmbedKind::Passage)?;
            Ok::<_, Error>(started.elapsed().as_secs_f64() / texts.len() as f64)
        })
        .await
        .map_err(blocking_failed)??;
        Ok(Some(seconds + chunks * each))
    }

    pub fn continue_reading(self: &Arc<Self>) -> Result<()> {
        let removed = self.store.unfinished_removals()?;
        let unerased = self.unfinished_erasures()?;
        if let Err(error) = lumen_ingest::sweep_clones(&self.config.data_dir.join("scratch")) {
            tracing::warn!(%error, "scratch copies are removed at the next start");
        }
        let engine = self.clone();
        tokio::spawn(async move {
            for source in removed {
                engine.finish_removal_or_warn(&source).await;
            }
            for id in unerased {
                let retried = match engine.store.collection(&id) {
                    Ok(Some(collection)) => engine.erase_removed_text(&collection).await.map(drop),
                    Ok(None) => engine.note_unfinished(&id, false),
                    Err(error) => Err(error),
                };
                if let Err(error) = retried {
                    tracing::warn!(%error, collection = id, "erasing is tried again at the next start");
                }
            }
        });
        self.continue_erasing()?;
        for source in self.store.sources_to_continue(LOCAL_WORKSPACE)? {
            self.start_source_sync(&source, None);
        }
        let imports = self.store.unindexed_imports()?;
        let engine = self.clone();
        tokio::spawn(async move {
            for collection in imports {
                if let Err(error) = engine.finish_import(&collection).await {
                    tracing::warn!(%collection, %error, "an imported project is not fully searchable yet");
                }
            }
        });
        Ok(())
    }

    async fn finish_import(self: &Arc<Self>, collection_id: &str) -> Result<()> {
        if let Some(collection) = self.store.collection(collection_id)? {
            let loaded = self.stored_documents(&collection.id)?;
            let pipeline = self.pipeline(None)?;
            self.ingest(&collection, loaded, &pipeline, |_, _| {})
                .await?;
        }
        self.store.import_indexed(collection_id)
    }

    pub(crate) fn stored_documents(&self, collection_id: &str) -> Result<Loaded> {
        let mut documents = Vec::new();
        let mut dated = HashMap::new();
        for document in self.store.documents(collection_id)? {
            let Some(text) = self.store.document_text(&document.id)? else {
                continue;
            };
            dated.insert(document.uri.clone(), document.validity);
            documents.push(SourceDoc {
                uri: document.uri,
                title: document.title,
                kind: document.kind,
                language: document.language,
                text,
            });
        }
        Ok(Loaded {
            dated,
            ..documents.into()
        })
    }

    pub(crate) fn claim(self: &Arc<Self>, source: &str) -> Option<Running> {
        let mut syncs = self.syncs();
        if matches!(syncs.get(source), Some(SyncState::Reading(_))) {
            return None;
        }
        syncs.insert(source.into(), SyncState::Reading(Reading::default()));
        Some(Running {
            engine: self.clone(),
            source: source.into(),
        })
    }

    pub fn start_source_sync(self: &Arc<Self>, source: &Source, only: Option<String>) {
        let Some(running) = self.claim(&source.id) else {
            return;
        };
        let (engine, source) = (self.clone(), source.clone());
        tokio::spawn(async move {
            if let Err(e) = engine.sync_source(&source, only.as_deref()).await {
                running.stopped(&source, &e);
            }
            running.end().await;
        });
    }

    pub(crate) fn is_connected(&self, source: &Source) -> bool {
        let found = self.store.source(&source.workspace_id, &source.id);
        matches!(found, Ok(Some(_)))
    }

    pub async fn delete_source(&self, source: &Source) -> Result<()> {
        self.store.delete_source(&source.workspace_id, &source.id)?;
        let being_read = matches!(self.syncs().get(&source.id), Some(SyncState::Reading(_)));
        if !being_read {
            self.finish_removal_or_warn(&source.id).await;
        }
        Ok(())
    }

    pub async fn erase_removed_text(&self, collection: &Collection) -> Result<ErasedText> {
        self.note_unfinished(&collection.id, true)?;
        self.forget_removed(collection).await?;
        let mut files_gone = true;
        for info in self.store.indexes(&collection.id)? {
            let _lock = self.lock_index(&info.id, &|_, _| {}).await?;
            let index = self.index(&info.id).await?;
            files_gone &= index.keyword.compact()?;
        }
        files_gone &= lumen_ingest::sweep_clones(&self.config.data_dir.join("scratch"))?.is_empty();
        let store = self.store.clone();
        let id = collection.id.clone();
        let mut erased =
            tokio::task::spawn_blocking(move || store.erase_removed_text(LOCAL_WORKSPACE, &id))
                .await
                .map_err(|_| Error::Storage("erasing stopped before it was done".into()))??;
        erased.finished &= files_gone;
        self.note_unfinished(&collection.id, !erased.finished)?;
        self.say_what_is_kept(&mut erased)?;
        Ok(erased)
    }

    fn unfinished_erasures(&self) -> Result<BTreeSet<String>> {
        Ok(self
            .store
            .setting(UNFINISHED_ERASURES)?
            .and_then(|stored| serde_json::from_str(&stored).ok())
            .unwrap_or_default())
    }

    fn note_unfinished(&self, collection: &str, unfinished: bool) -> Result<()> {
        let mut ids = self.unfinished_erasures()?;
        let changed = if unfinished {
            ids.insert(collection.to_owned())
        } else {
            ids.remove(collection)
        };
        if changed {
            let stored = serde_json::to_string(&ids).map_err(|e| Error::Storage(e.to_string()))?;
            self.store.set_setting(UNFINISHED_ERASURES, &stored)?;
        }
        Ok(())
    }

    fn say_what_is_kept(&self, erased: &mut ErasedText) -> Result<()> {
        if !erased.finished {
            erased.kept.push(
                "Not finished yet: a file was in use. Lumen tries again when it next starts."
                    .into(),
            );
        }
        erased.kept.push(
            "Messages, tool results, outputs and answer records keep the passages they quoted."
                .into(),
        );
        if let Some(folder) = crate::backup::folder() {
            let daily = crate::backup::still_holding(&self.config.data_dir, &folder)?;
            if daily > 0 {
                erased.kept.push(format!(
                    "{daily} daily backups in {} may still hold the text. The last of them is removed after {} more daily backups.",
                    folder.display(),
                    crate::backup::KEPT,
                ));
            }
        }
        erased.copies.extend(
            crate::restore::previous(&self.config.data_dir)?
                .iter()
                .map(|path| path.display().to_string()),
        );
        if !erased.copies.is_empty() {
            erased.kept.push(format!(
                "{} copies of all your data, made before an upgrade or a restore, may still hold the text and no schedule removes them. DELETE /v1/backup/old-copies deletes them.",
                erased.copies.len(),
            ));
        }
        erased
            .kept
            .push("Backups you exported yourself stay where you put them.".into());
        Ok(())
    }

    async fn finish_removal(&self, source: &str) -> Result<()> {
        let Some(collection) = self.store.remove_late_documents(source)? else {
            return Ok(());
        };
        self.syncs().remove(source);
        if let Some(collection) = self.store.collection(&collection)? {
            self.forget_removed(&collection).await?;
        }
        self.store.close_removal(source)
    }

    async fn finish_removal_or_warn(&self, source: &str) {
        if let Err(error) = self.finish_removal(source).await {
            tracing::warn!(%error, source, "a removed folder is cleared at the next start");
        }
    }

    pub(crate) fn uri_prefix(&self, source: &Source) -> Result<String> {
        let workspace = &source.workspace_id;
        if let Some(prefix) = self.store.source_prefix(workspace, &source.id)? {
            return Ok(prefix);
        }
        let mut taken = HashSet::new();
        let mut earlier = true;
        for other in self.store.sources_of(workspace, &source.collection_id)? {
            if other.id == source.id {
                earlier = false;
            } else if let Some(prefix) = self.store.source_prefix(workspace, &other.id)? {
                taken.insert(prefix);
            } else if earlier {
                taken.insert(format!("{}/", folder_name(&other.location)));
            }
        }
        let name = folder_name(&source.location);
        let numbered = (2..).map(|n| format!("{name} ({n})/"));
        let mut free = std::iter::once(format!("{name}/"))
            .chain(numbered)
            .filter(|prefix| !taken.contains(prefix));
        Ok(free.next().unwrap_or_default())
    }

    async fn sync_source(self: &Arc<Self>, source: &Source, only: Option<&str>) -> Result<()> {
        if let Some(path) = only
            && let Some(file) = self.file_to_read(source, path).await?
        {
            return self.read_one(source, file).await;
        }
        let (store, workspace) = (&self.store, source.workspace_id.as_str());
        let run = store.start_sync(workspace, &source.id)?;
        let known = Arc::new(by_path(store.source_items(workspace, &source.id)?));
        let prefix = self.uri_prefix(source)?;
        let root = PathBuf::from(&source.location);
        let place = Place::new(root.clone(), Arc::new(drive_of));
        let looked = {
            let (location, prefix, known) =
                (source.location.clone(), prefix.clone(), known.clone());
            tokio::task::spawn_blocking(move || look(&location, &prefix, &known))
                .await
                .map_err(blocking_failed)?
        };
        let Some(Look { scan, listing }) = looked else {
            return store.source_not_reachable(workspace, &run);
        };
        if !scan.files.is_empty() && !place.is_reachable() {
            return store.source_not_reachable(workspace, &run);
        }
        let Some(changes) = self.apply_listing(source, &run, &listing, &known, &place)? else {
            return Ok(());
        };
        if !changes.removed.is_empty() {
            self.forget_removed(&self.collection(&source.collection_id)?)
                .await?;
        }
        self.record_left_out(source, &run, &scan, &known)?;
        let to_read: HashSet<String> = changes.to_read.into_iter().collect();
        let mut files = scan.files;
        files.retain(|f| to_read.contains(&f.path));
        files.sort_by(|a, b| {
            let newest_first = b.modified_at.cmp(&a.modified_at);
            newest_first.then_with(|| a.path.cmp(&b.path))
        });
        self.report_reading(source, |r| r.total = files.len());
        let mut size = FIRST_BATCH;
        while !files.is_empty() {
            let rest = files.split_off(size.min(files.len()));
            let batch = std::mem::replace(&mut files, rest);
            size = NEXT_BATCHES;
            if !self
                .read_batch(source, &run, &root, &prefix, batch, Duration::ZERO)
                .await?
            {
                return Ok(());
            }
        }
        store.finish_sync(workspace, &run)
    }

    pub(crate) fn apply_listing(
        &self,
        source: &Source,
        run: &str,
        listing: &SourceListing,
        known: &HashMap<String, SourceItem>,
        place: &Place,
    ) -> Result<Option<SourceChanges>> {
        let (store, workspace) = (&self.store, &source.workspace_id);
        let last_drive = store.drive_of_source(&source.id)?;
        if last_drive.is_some() && last_drive != place.drive && most_are_gone(known, listing) {
            store.source_not_reachable(workspace, run)?;
            return Ok(None);
        }
        let changes = store.apply_listing(workspace, run, listing)?;
        if let Some(drive) = place.drive {
            store.set_drive_of_source(&source.id, drive)?;
        }
        Ok(Some(changes))
    }

    pub(crate) fn record_left_out(
        &self,
        source: &Source,
        run: &str,
        scan: &FolderScan,
        known: &HashMap<String, SourceItem>,
    ) -> Result<()> {
        let skipped = scan.left_out.iter().map(|l| (l, ItemState::Skipped));
        let unreadable = scan.unreadable_folders.iter();
        for (left, state) in skipped.chain(unreadable.map(|l| (l, ItemState::Failed))) {
            let same = known.get(&left.path).is_some_and(|item| {
                item.state == state && item.reason.as_ref() == Some(&left.reason)
            });
            if !same {
                let item = SourceItem {
                    path: left.path.clone(),
                    state,
                    reason: Some(left.reason.clone()),
                    ..SourceItem::default()
                };
                self.store.record_item(&source.workspace_id, run, &item)?;
            }
        }
        Ok(())
    }

    async fn file_to_read(&self, source: &Source, path: &str) -> Result<Option<FoundFile>> {
        let (store, workspace) = (&self.store, source.workspace_id.as_str());
        let runs = store.sync_runs(workspace, &source.id, 1)?;
        let finished = runs.first().is_some_and(|run| run.ended_at.is_some());
        let known = store.source_items(workspace, &source.id)?;
        if !finished
            || source.status != SourceStatus::Ready
            || !known
                .iter()
                .any(|i| i.path == path && i.state != ItemState::Removed)
        {
            return Ok(None);
        }
        let location = source.location.clone();
        let scan = tokio::task::spawn_blocking(move || scan_source(&location))
            .await
            .map_err(blocking_failed)?;
        let files = scan.map(|scan| scan.files).unwrap_or_default();
        Ok(files.into_iter().find(|f| f.path == path))
    }

    async fn read_one(self: &Arc<Self>, source: &Source, file: FoundFile) -> Result<()> {
        let (store, workspace) = (&self.store, source.workspace_id.as_str());
        let prefix = self.uri_prefix(source)?;
        let run = store.start_sync(workspace, &source.id)?;
        self.report_reading(source, |r| r.total = 1);
        let root = Path::new(&source.location);
        if self
            .read_batch(source, &run, root, &prefix, vec![file], Duration::ZERO)
            .await?
        {
            store.finish_file(workspace, &run)?;
        }
        Ok(())
    }

    pub(crate) fn report_reading(&self, source: &Source, change: impl FnOnce(&mut Reading)) {
        if let Some(SyncState::Reading(reading)) = self.syncs().get_mut(&source.id) {
            change(reading);
        }
    }

    pub(crate) async fn read_batch(
        self: &Arc<Self>,
        source: &Source,
        run: &str,
        root: &Path,
        prefix: &str,
        batch: Vec<FoundFile>,
        settle: Duration,
    ) -> Result<bool> {
        let collection = self.collection(&source.collection_id)?;
        let total = batch.len();
        let outcomes: Arc<Mutex<Vec<Outcome>>> = Arc::default();
        let docs = {
            let (engine, source, outcomes) = (self.clone(), source.clone(), outcomes.clone());
            let (root, prefix) = (root.to_path_buf(), prefix.to_string());
            batch
                .into_iter()
                .take_while({
                    let (engine, source) = (engine.clone(), source.clone());
                    move |_| engine.is_connected(&source)
                })
                .filter_map(move |file| {
                    let uri = format!("{prefix}{}", file.path);
                    let read = || read_file(&root, &file.file, uri.clone());
                    let read = read_whole(&file.file, settle, read);
                    let (doc, hash, state, reason) = match read {
                        Ok(read) => {
                            let state = match read.missing {
                                Some(_) => ItemState::Partial,
                                None => ItemState::Ok,
                            };
                            (Some(read.doc), Some(read.hash), state, read.missing)
                        }
                        Err(Unread::Skipped(why)) => (None, None, ItemState::Skipped, Some(why)),
                        Err(Unread::Failed(why)) => (None, None, ItemState::Failed, Some(why)),
                    };
                    let outcome = Outcome {
                        file,
                        uri,
                        hash,
                        state,
                        reason,
                    };
                    outcomes
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(outcome);
                    engine.report_reading(&source, |r| r.done += 1);
                    doc.map(Ok)
                })
        };
        let loaded = Loaded {
            docs: Box::new(docs),
            total,
            ..Loaded::default()
        };
        self.ingest(&collection, loaded, &self.pipeline(None)?, |_, _| {})
            .await?;
        let outcomes = std::mem::take(&mut *outcomes.lock().unwrap_or_else(|e| e.into_inner()));
        let mut items = Vec::with_capacity(outcomes.len());
        for outcome in outcomes {
            let document_id = match outcome.hash {
                Some(_) => self.store.source_document(&collection.id, &outcome.uri)?,
                None => None,
            };
            items.push(SourceItem {
                path: outcome.file.path,
                document_id,
                size: Some(outcome.file.size as i64),
                modified_at: outcome.file.modified_at,
                content_hash: outcome.hash,
                source_date: None,
                state: outcome.state,
                reason: outcome.reason,
            });
        }
        let recorded = items
            .iter()
            .try_for_each(|i| self.store.record_item(&source.workspace_id, run, i));
        if self.is_connected(source) {
            return recorded.map(|()| true);
        }
        Ok(false)
    }

    pub async fn forget_removed(&self, collection: &Collection) -> Result<()> {
        for info in self.store.indexes(&collection.id)? {
            if self.store.removed_chunks(&info.id)?.is_empty() {
                continue;
            }
            let _lock = self.lock_index(&info.id, &|_, _| {}).await?;
            let index = self.index(&info.id).await?;
            let cleared = self.clear_removed(&index).await;
            index.keyword.release();
            if cleared? {
                self.refresh_index(&info.id).await?;
            }
        }
        Ok(())
    }

    async fn clear_removed(&self, index: &IndexHandle) -> Result<bool> {
        let mut cleared = false;
        for (document, chunks) in self.store.removed_chunks(&index.info.id)? {
            if index.keyword.has_any_chunk(&chunks)? || index.vector.count_held(&chunks).await? > 0
            {
                index.vector.delete(&chunks).await?;
                index.keyword.replace_document(&document, &[])?;
                cleared = true;
            }
        }
        if cleared {
            index.keyword.commit()?;
        }
        Ok(cleared)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::types::DocKind;

    #[test]
    fn a_stall_of_the_disk_does_not_change_the_time_of_a_file() {
        let mut times = vec![0.5; 8];
        times[3] = 700.0;
        assert_eq!(without_stalls(times), 0.5);
        assert_eq!(without_stalls(vec![0.5, 1.5]), 1.0);
        assert_eq!(without_stalls(Vec::new()), 0.0);
    }

    #[tokio::test]
    async fn writing_is_measured_with_and_without_text() {
        let doc = |text: &str| SourceDoc {
            uri: "a".into(),
            title: "a".into(),
            kind: DocKind::Markdown,
            language: None,
            text: text.into(),
        };
        let draft = ChunkDraft {
            start: 0,
            end: 4,
            heading_path: vec![],
            text: "Text".into(),
        };
        let read = vec![(doc("Text"), vec![draft]), (doc(""), vec![])];
        let time = writing_time(8, read).await.unwrap();
        assert!(time.file > 0.0 && time.commit > 0.0);
    }
}
