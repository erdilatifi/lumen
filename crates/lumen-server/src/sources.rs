use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use lumen_core::traits::EmbedKind;
use lumen_core::types::Collection;
use lumen_core::{Error, Result};
use lumen_ingest::folder::{
    FolderScan, FoundFile, LeftOut, Unread, hash_file, read_file, refusal, scan_folder,
};
use lumen_ingest::{Loaded, build_chunker};
use lumen_store::{ItemState, NewSource, SeenFile, Source, SourceItem, SourceListing};
use serde::Serialize;
use utoipa::ToSchema;

use crate::engine::{Engine, IndexHandle};

const FIRST_BATCH: usize = 100;
const NEXT_BATCHES: usize = 400;
const EXAMPLES: usize = 3;
const SAMPLE_CHUNKS: usize = 32;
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

struct Running {
    engine: Arc<Engine>,
    source: String,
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

fn look(root: &Path, prefix: &str, known: Vec<SourceItem>) -> Option<Look> {
    let scan = scan_folder(root).ok()?;
    let known: HashMap<String, SourceItem> = known
        .into_iter()
        .filter(|i| i.state != ItemState::Removed)
        .map(|i| (i.path.clone(), i))
        .collect();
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
    let left_out = scan.left_out.iter().chain(&scan.unreadable_folders);
    let files = scan
        .files
        .iter()
        .map(|file| SeenFile {
            path: file.path.clone(),
            uri: format!("{prefix}{}", file.path),
            size: Some(file.size as i64),
            modified_at: file.modified_at,
            content_hash: hash(file),
        })
        .chain(left_out.map(|left| SeenFile {
            path: left.path.clone(),
            uri: format!("{prefix}{}", left.path),
            ..SeenFile::default()
        }))
        .collect();
    let unreadable_folders = scan.unreadable_folders.iter().map(|f| f.path.clone());
    let listing = SourceListing {
        files,
        unreadable_folders: unreadable_folders.collect(),
    };
    Some(Look { scan, listing })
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

fn blocking_failed(e: tokio::task::JoinError) -> Error {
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
        self.start_source_sync(&source);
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
        let scan = tokio::task::spawn_blocking(move || scan_folder(&root))
            .await
            .map_err(blocking_failed)??;
        let measured = self.reading_time(&folder, &scan.files);
        let seconds = match tokio::time::timeout(SAMPLING_LIMIT, measured).await {
            Ok(Ok(seconds)) => seconds,
            _ => None,
        };
        let left_out: Vec<LeftOut> = [scan.left_out, scan.unreadable_folders].concat();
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
        let mut texts = Vec::new();
        for (bytes, picked) in samples(files) {
            let (mut read_bytes, mut read_seconds, mut read_chunks) = (0, 0.0, 0);
            for file in picked {
                if read_bytes > 0 && started.elapsed() > SAMPLING {
                    break;
                }
                let (root, chunker, size) = (root.to_path_buf(), chunker.clone(), file.size);
                let (took, found) = tokio::task::spawn_blocking(move || {
                    let started = Instant::now();
                    let found = match read_file(&root, &file.file, file.path) {
                        Ok(read) => chunker.chunk(&read.doc),
                        Err(_) => Vec::new(),
                    };
                    (started.elapsed().as_secs_f64(), found)
                })
                .await
                .map_err(blocking_failed)?;
                read_bytes += size;
                read_seconds += took;
                read_chunks += found.len();
                texts.extend(found.into_iter().map(|c| c.text));
            }
            let share = bytes as f64 / read_bytes.max(1) as f64;
            seconds += read_seconds * share;
            chunks += read_chunks as f64 * share;
        }
        texts.truncate(SAMPLE_CHUNKS);
        if texts.is_empty() {
            return Ok(None);
        }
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

    pub fn start_source_sync(self: &Arc<Self>, source: &Source) {
        {
            let mut syncs = self.syncs();
            if matches!(syncs.get(&source.id), Some(SyncState::Reading(_))) {
                return;
            }
            syncs.insert(source.id.clone(), SyncState::Reading(Reading::default()));
        }
        let source = source.clone();
        let running = Running {
            engine: self.clone(),
            source: source.id.clone(),
        };
        tokio::spawn(async move {
            let engine = running.engine.clone();
            if let Err(e) = engine.sync_source(&source).await
                && engine.is_connected(&source)
            {
                let stopped = SyncState::Stopped(e.to_string());
                engine.syncs().insert(source.id.clone(), stopped);
            }
            drop(running);
        });
    }

    fn is_connected(&self, source: &Source) -> bool {
        let found = self.store.source(&source.workspace_id, &source.id);
        matches!(found, Ok(Some(_)))
    }

    pub async fn delete_source(&self, source: &Source) -> Result<()> {
        self.store.delete_source(&source.workspace_id, &source.id)?;
        self.syncs().remove(&source.id);
        match self.store.collection(&source.collection_id)? {
            Some(collection) => self.forget_removed(&collection).await,
            None => Ok(()),
        }
    }

    fn uri_prefix(&self, source: &Source) -> Result<String> {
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

    async fn sync_source(self: &Arc<Self>, source: &Source) -> Result<()> {
        let (store, workspace) = (&self.store, source.workspace_id.as_str());
        let run = store.start_sync(workspace, &source.id)?;
        let known = store.source_items(workspace, &source.id)?;
        let prefix = self.uri_prefix(source)?;
        let root = PathBuf::from(&source.location);
        let looked = {
            let (root, prefix) = (root.clone(), prefix.clone());
            tokio::task::spawn_blocking(move || look(&root, &prefix, known))
                .await
                .map_err(blocking_failed)?
        };
        let Some(Look { scan, listing }) = looked else {
            return store.source_not_reachable(workspace, &run);
        };
        let changes = store.apply_listing(workspace, &run, &listing)?;
        if !changes.removed.is_empty() {
            self.forget_removed(&self.collection(&source.collection_id)?)
                .await?;
        }
        let left_out = scan.left_out.into_iter().map(|l| (l, ItemState::Skipped));
        let unreadable = scan.unreadable_folders.into_iter();
        for (left, state) in left_out.chain(unreadable.map(|l| (l, ItemState::Failed))) {
            let item = SourceItem {
                path: left.path,
                state,
                reason: Some(left.reason),
                ..SourceItem::default()
            };
            store.record_item(workspace, &run, &item)?;
        }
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
            if !self.read_batch(source, &run, &root, &prefix, batch).await? {
                return Ok(());
            }
        }
        store.finish_sync(workspace, &run)
    }

    fn report_reading(&self, source: &Source, change: impl FnOnce(&mut Reading)) {
        if let Some(SyncState::Reading(reading)) = self.syncs().get_mut(&source.id) {
            change(reading);
        }
    }

    async fn read_batch(
        self: &Arc<Self>,
        source: &Source,
        run: &str,
        root: &Path,
        prefix: &str,
        batch: Vec<FoundFile>,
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
                    let (doc, hash, state, reason) = match read_file(&root, &file.file, uri.clone())
                    {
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
        let read: Vec<String> = items.into_iter().filter_map(|i| i.document_id).collect();
        self.store.drop_unheld(&source.workspace_id, &read)?;
        self.forget_removed(&collection).await?;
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
            let Some(&first) = chunks.first() else {
                continue;
            };
            if index.keyword.has_chunk(first)? {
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
