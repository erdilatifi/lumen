use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use futures::future::BoxFuture;
use lumen_core::types::SourceDoc;
use lumen_core::{Error, Result, now_ms};
use lumen_ingest::folder::{
    FolderScan, FoundFile, ReadFile, Unread, drive_of, hash_file, read_file, scan_folder,
};
use lumen_ingest::load::classify;
use lumen_store::{
    ItemState, LOCAL_WORKSPACE, SeenFile, Source, SourceItem, SourceKind, SourceListing,
};

use crate::background::{Outcome, Turn, Work};
use crate::engine::Engine;

pub const KIND: &str = "compare_folder";
pub const BEING_WRITTEN: &str = "The file is still being written. Lumen reads it the next time.";
const EVERY_MS: i64 = 4 * 60 * 60 * 1000;
const LOOK_EVERY: Duration = Duration::from_secs(5 * 60);
const SETTLE: Duration = Duration::from_secs(5);
const HASH_FILES: usize = 200;
const READ_FILES: usize = 25;
const READ_BYTES: u64 = 16 << 20;
const NEEDS_MB: u64 = 256;

pub type DriveOf = Arc<dyn Fn(&Path) -> Option<u64> + Send + Sync>;

pub struct Folders {
    pub settle: Duration,
    pub drive_of: DriveOf,
}

impl Default for Folders {
    fn default() -> Self {
        Self {
            settle: SETTLE,
            drive_of: Arc::new(drive_of),
        }
    }
}

impl Work for Folders {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn needs_mb(&self) -> u64 {
        NEEDS_MB
    }

    fn run<'a>(&'a self, subject: &'a str, turn: &'a Turn) -> BoxFuture<'a, Result<Outcome>> {
        Box::pin(async move {
            let Some(source) = turn.engine().store.source(LOCAL_WORKSPACE, subject)? else {
                return Ok(Outcome::Done);
            };
            let run = match turn.engine().store.start_sync(LOCAL_WORKSPACE, &source.id) {
                Err(Error::NotFound(_)) => return Ok(Outcome::Done),
                run => run?,
            };
            let root = PathBuf::from(&source.location);
            let compare = Compare {
                drive: (self.drive_of)(&root),
                drive_of: self.drive_of.clone(),
                root,
                prefix: prefix_of(turn.engine(), &source)?,
                settle: self.settle,
                source,
                run,
                turn,
            };
            compare.run().await
        })
    }
}

pub fn spawn(engine: Arc<Engine>) {
    tokio::spawn(async move {
        let mut asked = HashMap::new();
        loop {
            if let Err(error) = queue_due(&engine, &mut asked, now_ms()) {
                tracing::warn!(%error, "connected folders could not be queued");
            }
            tokio::time::sleep(LOOK_EVERY).await;
        }
    });
}

pub fn queue_due(engine: &Engine, asked: &mut HashMap<String, i64>, now: i64) -> Result<()> {
    for source in connected_folders(engine)? {
        let last = asked.get(&source.id).copied();
        if last.is_some_and(|at| (at..at + EVERY_MS).contains(&now)) {
            continue;
        }
        engine.queue_background(KIND, &source.id, Some(&source.collection_id))?;
        asked.insert(source.id, now);
    }
    Ok(())
}

fn connected_folders(engine: &Engine) -> Result<Vec<Source>> {
    let mut found = Vec::new();
    for project in engine.store.projects(LOCAL_WORKSPACE)? {
        found.extend(engine.store.sources(LOCAL_WORKSPACE, &project.id)?);
    }
    found.retain(|source| source.kind == SourceKind::Folder);
    found.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
    Ok(found)
}

fn used_prefix(engine: &Engine, source: &str) -> Result<Option<String>> {
    for item in engine.store.source_items(LOCAL_WORKSPACE, source)? {
        if let Some(id) = &item.document_id
            && let Some(document) = engine.store.document(id)?
            && let Some(prefix) = document.uri.strip_suffix(&item.path)
        {
            return Ok(Some(prefix.to_owned()));
        }
    }
    Ok(None)
}

fn folder_name(location: &str) -> &str {
    let name = Path::new(location).file_name().and_then(|n| n.to_str());
    name.unwrap_or_else(|| location.trim_end_matches([':', '/', '\\']))
}

fn prefix_of(engine: &Engine, source: &Source) -> Result<String> {
    if let Some(prefix) = used_prefix(engine, &source.id)? {
        return Ok(prefix);
    }
    let mut taken = HashSet::new();
    let mut earlier = true;
    for other in connected_folders(engine)? {
        if other.id == source.id {
            earlier = false;
        } else if other.collection_id != source.collection_id {
            continue;
        } else if let Some(prefix) = used_prefix(engine, &other.id)? {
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

fn is_read(state: ItemState) -> bool {
    matches!(state, ItemState::Ok | ItemState::Partial)
}

fn mark(file: &Path) -> Option<(u64, Option<SystemTime>)> {
    let found = std::fs::metadata(file).ok()?;
    Some((found.len(), found.modified().ok()))
}

fn read_whole(
    file: &Path,
    settle: Duration,
    read: impl FnOnce() -> std::result::Result<ReadFile, Unread>,
) -> std::result::Result<ReadFile, Unread> {
    let before = mark(file);
    let just_written = before
        .and_then(|(_, modified)| modified)
        .and_then(|at| at.elapsed().ok())
        .is_some_and(|age| age < settle);
    if just_written {
        return Err(Unread::Failed(BEING_WRITTEN.into()));
    }
    let done = read();
    if before.is_some() && mark(file) != before {
        return Err(Unread::Failed(BEING_WRITTEN.into()));
    }
    done
}

fn next_batch(files: &mut Vec<FoundFile>) -> Vec<FoundFile> {
    let mut bytes = 0;
    let fits = files
        .iter()
        .take(READ_FILES)
        .take_while(|file| {
            bytes += file.size;
            bytes <= READ_BYTES
        })
        .count();
    let rest = files.split_off(fits.max(1).min(files.len()));
    std::mem::replace(files, rest)
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| Error::Io(std::io::Error::other(e)))
}

struct Compare<'a> {
    source: Source,
    run: String,
    root: PathBuf,
    drive: Option<u64>,
    drive_of: DriveOf,
    prefix: String,
    settle: Duration,
    turn: &'a Turn,
}

impl Compare<'_> {
    async fn run(&self) -> Result<Outcome> {
        let engine = self.turn.engine();
        let known: HashMap<String, SourceItem> = engine
            .store
            .source_items(LOCAL_WORKSPACE, &self.source.id)?
            .into_iter()
            .filter(|item| item.state != ItemState::Removed)
            .map(|item| (item.path.clone(), item))
            .collect();
        self.turn.report(0.0, "looking for changes");
        let root = self.root.clone();
        let Ok(scan) = blocking(move || scan_folder(&root)).await? else {
            return self.not_reachable();
        };
        let Some(hashes) = self.hashes(&scan).await? else {
            return Ok(Outcome::Stopped);
        };
        if !self.is_reachable() {
            return self.not_reachable();
        }
        let listing = self.listing(&scan, &known, hashes);
        let last_drive = engine.store.drive_of_source(&self.source.id)?;
        if last_drive.is_some() && last_drive != self.drive && most_are_gone(&known, &listing) {
            return self.not_reachable();
        }
        let changes = engine
            .store
            .apply_listing(LOCAL_WORKSPACE, &self.run, &listing)?;
        if let Some(drive) = self.drive {
            engine.store.set_drive_of_source(&self.source.id, drive)?;
        }
        let collection = engine.collection(&self.source.collection_id)?;
        engine.forget_removed(&collection).await?;
        self.record_left_out(&scan, &known)?;
        let to_read: HashSet<String> = changes.to_read.into_iter().collect();
        let mut files = scan.files;
        files.retain(|file| to_read.contains(&file.path));
        let total = files.len();
        while !files.is_empty() {
            if !self.turn.may_go_on().await {
                return Ok(Outcome::Stopped);
            }
            if !self.is_reachable() {
                return self.not_reachable();
            }
            let done = (total - files.len()) as f64 / total as f64;
            self.turn
                .report(done, &format!("{} of {total} files", total - files.len()));
            self.read(next_batch(&mut files)).await?;
        }
        engine.store.finish_sync(LOCAL_WORKSPACE, &self.run)?;
        Ok(Outcome::Done)
    }

    fn is_reachable(&self) -> bool {
        (self.drive_of)(&self.root) == self.drive
            && std::fs::read_dir(&self.root).is_ok_and(|mut entries| entries.next().is_some())
    }

    fn not_reachable(&self) -> Result<Outcome> {
        let store = &self.turn.engine().store;
        store.source_not_reachable(LOCAL_WORKSPACE, &self.run)?;
        Ok(Outcome::Done)
    }

    async fn hashes(&self, scan: &FolderScan) -> Result<Option<Vec<Option<String>>>> {
        let mut hashes = Vec::with_capacity(scan.files.len());
        for files in scan.files.chunks(HASH_FILES) {
            if !self.turn.may_go_on().await {
                return Ok(None);
            }
            let (root, files) = (self.root.clone(), files.to_vec());
            let found = blocking(move || {
                files
                    .iter()
                    .map(|file| hash_file(&root, &file.file))
                    .collect::<Vec<_>>()
            });
            hashes.extend(found.await?);
        }
        Ok(Some(hashes))
    }

    fn listing(
        &self,
        scan: &FolderScan,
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
            uri: format!("{}{}", self.prefix, file.path),
            size: Some(file.size as i64),
            modified_at: file.modified_at,
            content_hash: hash.filter(|hash| is_usable(file, hash)),
        });
        let left_out = scan.left_out.iter().chain(&scan.unreadable_folders);
        let left_out = left_out.map(|left| SeenFile {
            path: left.path.clone(),
            uri: format!("{}{}", self.prefix, left.path),
            ..SeenFile::default()
        });
        SourceListing {
            files: read.chain(left_out).collect(),
            unreadable_folders: scan
                .unreadable_folders
                .iter()
                .map(|folder| folder.path.clone())
                .collect(),
        }
    }

    fn record_left_out(
        &self,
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
                self.record(SourceItem {
                    path: left.path.clone(),
                    state,
                    reason: Some(left.reason.clone()),
                    ..SourceItem::default()
                })?;
            }
        }
        Ok(())
    }

    fn record(&self, item: SourceItem) -> Result<()> {
        let store = &self.turn.engine().store;
        store.record_item(LOCAL_WORKSPACE, &self.run, &item)
    }

    async fn read(&self, batch: Vec<FoundFile>) -> Result<()> {
        let engine = self.turn.engine();
        let (root, prefix, settle) = (self.root.clone(), self.prefix.clone(), self.settle);
        let (docs, items): (Vec<Option<SourceDoc>>, Vec<SourceItem>) = blocking(move || {
            batch
                .into_iter()
                .map(|file| {
                    let uri = format!("{prefix}{}", file.path);
                    let read = read_whole(&file.file, settle, || read_file(&root, &file.file, uri));
                    outcome_of(file, read)
                })
                .unzip()
        })
        .await?;
        let docs: Vec<SourceDoc> = docs.into_iter().flatten().collect();
        if !docs.is_empty() {
            let collection = engine.collection(&self.source.collection_id)?;
            engine
                .ingest(&collection, docs.into(), &engine.pipeline(None)?, |_, _| {})
                .await?;
        }
        items.into_iter().try_for_each(|item| self.record(item))
    }
}

fn outcome_of(
    file: FoundFile,
    read: std::result::Result<ReadFile, Unread>,
) -> (Option<SourceDoc>, SourceItem) {
    let mut item = SourceItem {
        path: file.path,
        size: Some(file.size as i64),
        modified_at: file.modified_at,
        ..SourceItem::default()
    };
    let doc = match read {
        Ok(read) => {
            item.state = match read.missing {
                Some(_) => ItemState::Partial,
                None => ItemState::Ok,
            };
            item.reason = read.missing;
            item.content_hash = Some(read.hash);
            Some(read.doc)
        }
        Err(Unread::Skipped(why)) => {
            (item.state, item.reason) = (ItemState::Skipped, Some(why));
            None
        }
        Err(Unread::Failed(why)) => {
            (item.state, item.reason) = (ItemState::Failed, Some(why));
            None
        }
    };
    (doc, item)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_replaced_while_it_is_read_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.md");
        std::fs::write(&file, "old words").unwrap();
        let read = || read_file(dir.path(), &file, "a.md".into());
        let kept = read_whole(&file, Duration::ZERO, read).unwrap();
        assert_eq!(kept.doc.text, "old words");
        let replaced = read_whole(&file, Duration::ZERO, || {
            let done = read();
            std::fs::write(&file, "new and longer words").unwrap();
            done
        });
        assert_eq!(replaced.unwrap_err(), Unread::Failed(BEING_WRITTEN.into()));
        let early = read_whole(&file, Duration::from_secs(600), read);
        assert_eq!(early.unwrap_err(), Unread::Failed(BEING_WRITTEN.into()));
    }
}
