use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use futures::future::BoxFuture;
use lumen_core::{Error, Result, now_ms};
use lumen_ingest::folder::{FoundFile, ReadFile, Unread, drive_of, hash_file};
use lumen_store::{LOCAL_WORKSPACE, Source, SourceKind};

use crate::background::{Outcome, Turn, Work};
use crate::engine::Engine;
use crate::sources::{Place, blocking_failed, by_path, listing_of, scan_source};

pub const KIND: &str = "compare_folder";
pub const BEING_WRITTEN: &str = "The file is still being written. Lumen reads it the next time.";
const EVERY_MS: i64 = 4 * 60 * 60 * 1000;
const LOOK_EVERY: Duration = Duration::from_secs(5 * 60);
const SETTLE: Duration = Duration::from_secs(5);
const HASH_FILES: usize = 200;
const READ_FILES: usize = 25;
const READ_BYTES: u64 = 16 << 20;
const NEEDS_MB: u64 = 256;
const ASK_AGAIN: Duration = Duration::from_millis(100);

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
            let engine = turn.engine();
            let running = loop {
                if !turn.may_go_on().await {
                    return Ok(Outcome::Stopped);
                }
                match engine.claim(subject) {
                    Some(running) => break running,
                    None => tokio::time::sleep(ASK_AGAIN).await,
                }
            };
            let ended = match engine.store.source(LOCAL_WORKSPACE, subject) {
                Ok(Some(source)) => match compare(&source, self, turn).await {
                    Err(error) if !running.stopped(&source, &error) => Ok(Outcome::Done),
                    ended => ended,
                },
                Ok(None) => Ok(Outcome::Done),
                Err(error) => Err(error),
            };
            running.end().await;
            ended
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

fn mark(file: &Path) -> Option<(u64, Option<SystemTime>)> {
    let found = std::fs::metadata(file).ok()?;
    Some((found.len(), found.modified().ok()))
}

pub(crate) fn read_whole(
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
        .map_err(blocking_failed)
}

async fn compare(source: &Source, folders: &Folders, turn: &Turn) -> Result<Outcome> {
    let engine = turn.engine();
    let store = &engine.store;
    let run = match store.start_sync(LOCAL_WORKSPACE, &source.id) {
        Err(Error::NotFound(_)) => return Ok(Outcome::Done),
        run => run?,
    };
    let not_reachable = || -> Result<Outcome> {
        store.source_not_reachable(LOCAL_WORKSPACE, &run)?;
        Ok(Outcome::Done)
    };
    let prefix = engine.uri_prefix(source)?;
    let known = by_path(store.source_items(LOCAL_WORKSPACE, &source.id)?);
    turn.report(0.0, "looking for changes");
    let root = PathBuf::from(&source.location);
    let place = Place::new(root.clone(), folders.drive_of.clone());
    let location = source.location.clone();
    let scan = match blocking(move || scan_source(&location)).await? {
        Ok(scan) if known.is_empty() || !scan.is_empty() => scan,
        _ => return not_reachable(),
    };
    let Some(hashes) = hashes(&root, &scan.files, turn).await? else {
        return Ok(Outcome::Stopped);
    };
    if !scan.files.is_empty() && !place.is_reachable() {
        return not_reachable();
    }
    let listing = listing_of(&scan, &prefix, &known, hashes);
    let Some(changes) = engine.apply_listing(source, &run, &listing, &known, &place)? else {
        return Ok(Outcome::Done);
    };
    let collection = engine.collection(&source.collection_id)?;
    engine.forget_removed(&collection).await?;
    engine.record_left_out(source, &run, &scan, &known)?;
    let to_read: HashSet<String> = changes.to_read.into_iter().collect();
    let mut files = scan.files;
    files.retain(|file| to_read.contains(&file.path));
    let total = files.len();
    engine.report_reading(source, |reading| reading.total = total);
    while !files.is_empty() {
        if !turn.may_go_on().await {
            return Ok(Outcome::Stopped);
        }
        if !place.is_reachable() {
            return not_reachable();
        }
        let done = total - files.len();
        turn.report(
            done as f64 / total as f64,
            &format!("{done} of {total} files"),
        );
        let batch = next_batch(&mut files);
        if !engine
            .read_batch(source, &run, &root, &prefix, batch, folders.settle)
            .await?
        {
            return Ok(Outcome::Done);
        }
    }
    store.finish_sync(LOCAL_WORKSPACE, &run)?;
    Ok(Outcome::Done)
}

async fn hashes(
    root: &Path,
    files: &[FoundFile],
    turn: &Turn,
) -> Result<Option<Vec<Option<String>>>> {
    let mut hashes = Vec::with_capacity(files.len());
    for files in files.chunks(HASH_FILES) {
        if !turn.may_go_on().await {
            return Ok(None);
        }
        let (root, files) = (root.to_path_buf(), files.to_vec());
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

#[cfg(test)]
mod tests {
    use lumen_ingest::folder::read_file;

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
