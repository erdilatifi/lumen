mod folder;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use folder::Lumen;
use lumen_server::watch::{BEING_WRITTEN, DriveOf, Folders, queue_due};
use lumen_store::{ItemState, Source, SourceStatus, SyncRun};

const HOUR_MS: i64 = 3_600_000;

struct Desk {
    _dir: tempfile::TempDir,
    notes: PathBuf,
    lumen: Lumen,
    source: Source,
}

fn desk() -> Desk {
    desk_with_settle(Duration::ZERO)
}

fn desk_with_settle(settle: Duration) -> Desk {
    desk_with(settle, Folders::default().drive_of)
}

fn desk_with(settle: Duration, drive_of: DriveOf) -> Desk {
    let dir = folder::new_dir();
    let notes = dir.path().join("notes");
    fs::create_dir(&notes).unwrap();
    let lumen = Lumen::with(&dir.path().join("data"), settle, drive_of);
    let source = lumen.connect(&notes);
    Desk {
        _dir: dir,
        notes,
        lumen,
        source,
    }
}

fn note(n: usize) -> String {
    format!("# Note {n}\n\nThis note is about topic{n}x and nothing else.\n")
}

impl Desk {
    fn write(&self, path: &str, text: &str) {
        let file = self.notes.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn write_notes(&self, count: usize) {
        for n in 0..count {
            self.write(&format!("part{}/n{n}.md", n % 7), &note(n));
        }
    }

    async fn compare(&self) {
        self.lumen.compare(&self.source).await;
    }

    async fn is_right(&self) {
        self.lumen.equals_a_fresh_import(&self.source).await;
    }

    fn status(&self) -> SourceStatus {
        self.lumen.source(&self.source).status
    }

    fn reading(&self) -> usize {
        let items = self.lumen.items(&self.source);
        items.iter().filter(|i| i.state == ItemState::Ok).count()
    }

    fn state(&self, path: &str) -> (ItemState, String) {
        let items = self.lumen.items(&self.source);
        let item = items.into_iter().find(|i| i.path == path).unwrap();
        (item.state, item.reason.unwrap_or_default())
    }

    fn runs(&self) -> Vec<SyncRun> {
        let store = &self.lumen.engine.store;
        store.sync_runs("local", &self.source.id, 10).unwrap()
    }

    async fn read_some(&self, total: usize) -> String {
        let id = self.lumen.ask_to_compare(&self.source);
        self.lumen
            .until("some files are read", || self.reading() > 0)
            .await;
        assert!(self.reading() < total);
        id
    }
}

#[tokio::test]
async fn a_thousand_changes_end_like_a_fresh_import() {
    let desk = desk();
    desk.write_notes(1000);
    desk.compare().await;
    assert_eq!(desk.reading(), 1000);
    let moved = desk.lumen.document("notes/part0/n0.md").unwrap();
    for n in 0..1000 {
        let file = desk.notes.join(format!("part{}/n{n}.md", n % 7));
        match n % 4 {
            0 => fs::rename(&file, desk.notes.join(format!("moved{n}.md"))).unwrap(),
            1 => fs::write(&file, note(n + 5000)).unwrap(),
            2 => fs::remove_file(&file).unwrap(),
            _ => desk.write(&format!("new/n{n}.md"), &note(n + 9000)),
        }
    }
    desk.compare().await;
    desk.is_right().await;
    assert_eq!(desk.lumen.document("notes/moved0.md"), Some(moved));
    for (word, found) in [("topic5001x", true), ("topic1x", false), ("topic2x", false)] {
        assert_eq!(desk.lumen.finds(word).await, found, "{word}");
    }
    let run = &desk.runs()[0];
    let counts = (run.added, run.changed, run.removed, run.failed);
    assert_eq!(counts, (250, 500, 250, 0));
}

#[tokio::test]
async fn a_change_that_keeps_size_and_time_is_seen() {
    let desk = desk();
    desk.write("a.md", &note(1));
    desk.compare().await;
    let file = desk.notes.join("a.md");
    let time = fs::metadata(&file).unwrap().modified().unwrap();
    fs::write(&file, note(2)).unwrap();
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(time)
        .unwrap();
    desk.compare().await;
    desk.is_right().await;
    assert!(desk.lumen.finds("topic2x").await);
}

#[tokio::test]
async fn a_file_replaced_again_and_again_while_it_is_read_ends_right() {
    let desk = desk();
    desk.write_notes(60);
    let over = Arc::new(AtomicBool::new(false));
    let writer = {
        let (over, file) = (over.clone(), desk.notes.join("part3/n3.md"));
        std::thread::spawn(move || {
            let mut n = 10_000;
            while !over.load(Ordering::Relaxed) {
                fs::write(&file, note(n).repeat(1 + n % 50)).unwrap();
                n += 1;
            }
        })
    };
    for _ in 0..4 {
        desk.compare().await;
    }
    over.store(true, Ordering::Relaxed);
    writer.join().unwrap();
    desk.compare().await;
    desk.is_right().await;
}

#[tokio::test]
async fn a_file_that_was_just_written_waits_for_the_next_compare() {
    let desk = desk_with_settle(Duration::from_secs(600));
    let old = std::time::SystemTime::now() - Duration::from_secs(3600);
    let set_old = |path: &str| {
        let file = fs::File::options().write(true).open(desk.notes.join(path));
        file.unwrap().set_modified(old).unwrap();
    };
    desk.write("a.md", &note(1));
    desk.write("b.md", &note(2));
    set_old("a.md");
    desk.compare().await;
    assert_eq!(desk.state("a.md").0, ItemState::Ok);
    let waits = (ItemState::Failed, BEING_WRITTEN.to_owned());
    assert_eq!(desk.state("b.md"), waits);
    desk.write("a.md", &note(3));
    set_old("b.md");
    desk.compare().await;
    assert_eq!(desk.state("a.md"), waits);
    assert!(desk.lumen.finds("topic1x").await && desk.lumen.finds("topic2x").await);
    set_old("a.md");
    desk.compare().await;
    desk.is_right().await;
    assert!(desk.lumen.finds("topic3x").await && !desk.lumen.finds("topic1x").await);
}

#[tokio::test]
async fn a_folder_that_disappears_deletes_nothing() {
    let desk = desk();
    desk.write_notes(20);
    desk.compare().await;
    let before = desk.lumen.content(&desk.source).await;
    let away = desk.notes.with_file_name("away");
    fs::rename(&desk.notes, &away).unwrap();
    desk.compare().await;
    assert_eq!(desk.status(), SourceStatus::NotReachable);
    assert_eq!(desk.lumen.content(&desk.source).await, before);
    fs::create_dir(&desk.notes).unwrap();
    desk.compare().await;
    assert_eq!(desk.status(), SourceStatus::NotReachable);
    assert_eq!(desk.lumen.content(&desk.source).await, before);
    fs::remove_dir(&desk.notes).unwrap();
    fs::rename(&away, &desk.notes).unwrap();
    fs::remove_file(desk.notes.join("part1/n1.md")).unwrap();
    desk.compare().await;
    assert_eq!(desk.status(), SourceStatus::Ready);
    desk.is_right().await;
}

#[tokio::test]
async fn a_folder_replaced_by_a_link_is_not_compared() {
    let desk = desk();
    desk.write_notes(20);
    desk.compare().await;
    let before = desk.lumen.content(&desk.source).await;
    let away = desk.notes.with_file_name("away");
    fs::rename(&desk.notes, &away).unwrap();
    fs::write(away.join("private.md"), note(77)).unwrap();
    folder::link(&away, &desk.notes);
    desk.compare().await;
    assert_eq!(desk.status(), SourceStatus::NotReachable);
    assert_eq!(desk.lumen.content(&desk.source).await, before);
}

#[tokio::test]
async fn a_connected_drive_that_is_gone_deletes_nothing_even_with_a_file_in_its_place() {
    let drive = Arc::new(AtomicU64::new(7));
    let seen = drive.clone();
    let desk = desk_with(
        Duration::ZERO,
        Arc::new(move |_: &Path| Some(seen.load(Ordering::SeqCst))),
    );
    desk.write_notes(20);
    desk.compare().await;
    let before = desk.lumen.content(&desk.source).await;
    let away = desk.notes.with_file_name("away");
    fs::rename(&desk.notes, &away).unwrap();
    desk.write("stray.md", &note(77));
    drive.store(1, Ordering::SeqCst);
    for _ in 0..2 {
        desk.compare().await;
        assert_eq!(desk.status(), SourceStatus::NotReachable);
        assert_eq!(desk.lumen.content(&desk.source).await, before);
    }
    fs::remove_dir_all(&desk.notes).unwrap();
    fs::rename(&away, &desk.notes).unwrap();
    drive.store(9, Ordering::SeqCst);
    fs::remove_file(desk.notes.join("part1/n1.md")).unwrap();
    desk.compare().await;
    assert_eq!(desk.status(), SourceStatus::Ready);
    desk.is_right().await;
    for n in 2..20 {
        fs::remove_file(desk.notes.join(format!("part{}/n{n}.md", n % 7))).unwrap();
    }
    desk.compare().await;
    assert_eq!(desk.reading(), 1);
    desk.is_right().await;
}

#[tokio::test]
async fn a_folder_that_disappears_while_it_is_read_deletes_nothing() {
    let desk = desk();
    desk.write_notes(400);
    let id = desk.read_some(400).await;
    let away = desk.notes.with_file_name("away");
    move_between_reads(&desk.notes, &away);
    desk.lumen.finished(&id).await;
    assert_eq!(desk.status(), SourceStatus::NotReachable);
    let read = desk.reading();
    desk.compare().await;
    assert_eq!(desk.reading(), read);
    fs::rename(&away, &desk.notes).unwrap();
    desk.compare().await;
    desk.is_right().await;
}

#[tokio::test]
async fn a_compare_stopped_in_the_middle_is_finished_after_a_restart() {
    let mut desk = desk();
    desk.write_notes(400);
    let id = desk.read_some(400).await;
    desk.lumen.stop().await;
    assert_eq!(desk.lumen.job(&id).status, "waiting");
    let read = desk.reading();
    assert!((1..400).contains(&read), "{read}");
    fs::remove_file(desk.notes.join("part0/n0.md")).unwrap();
    fs::rename(
        desk.notes.join("part1/n1.md"),
        desk.notes.join("part1/other.md"),
    )
    .unwrap();
    desk.lumen = desk.lumen.restart().await;
    desk.lumen.finished(&id).await;
    desk.is_right().await;
}

#[tokio::test]
async fn a_renamed_file_of_another_kind_is_read_again() {
    let desk = desk();
    desk.write("page.txt", "<h1>Title</h1><p>Some words about topic1x.</p>");
    desk.compare().await;
    fs::rename(desk.notes.join("page.txt"), desk.notes.join("page.html")).unwrap();
    desk.compare().await;
    desk.is_right().await;
}

#[tokio::test]
async fn a_file_that_was_empty_for_a_while_is_read_again() {
    let desk = desk();
    desk.write("a.md", &note(1));
    desk.write("b.md", &note(2));
    desk.compare().await;
    desk.write("a.md", "");
    desk.compare().await;
    assert_eq!(desk.state("a.md").0, ItemState::Skipped);
    desk.write("a.md", &note(1));
    desk.compare().await;
    desk.is_right().await;
}

#[tokio::test]
async fn secrets_large_files_and_links_are_skipped_with_a_reason() {
    let desk = desk();
    desk.write("a.md", &note(1));
    let secret = "-----BEGIN PRIVATE KEY-----\nhunter2x\n";
    let left_out = [
        ".env",
        "id_rsa",
        "server.pem",
        "passwords.txt",
        "key.txt",
        "big.md",
    ];
    for path in left_out {
        desk.write(path, secret);
    }
    desk.write("big.md", &"hunter2x ".repeat(200_000));
    let outside = desk.notes.with_file_name("outside.md");
    fs::write(&outside, "hunter2x").unwrap();
    let mut paths = left_out.to_vec();
    if link(&outside, &desk.notes.join("link.md")) {
        paths.push("link.md");
    }
    desk.compare().await;
    for path in paths {
        let (state, reason) = desk.state(path);
        assert_eq!(state, ItemState::Skipped, "{path}");
        assert!(!reason.is_empty(), "{path}");
    }
    assert!(desk.state("big.md").1.contains("larger than 1 MB"));
    assert_eq!(desk.reading(), 1);
    assert!(!desk.lumen.finds("hunter2x").await);
    desk.is_right().await;
}

fn move_between_reads(from: &Path, to: &Path) {
    let started = Instant::now();
    while let Err(error) = fs::rename(from, to) {
        assert!(started.elapsed() < Duration::from_secs(20), "{error}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[cfg(unix)]
fn link(target: &Path, at: &Path) -> bool {
    std::os::unix::fs::symlink(target, at).is_ok()
}

#[cfg(not(unix))]
fn link(_: &Path, _: &Path) -> bool {
    false
}

#[tokio::test]
async fn two_folders_of_one_name_do_not_share_documents() {
    let desk = desk();
    desk.write("a.md", &note(1));
    let other = desk.notes.with_file_name("more").join("notes");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("a.md"), note(2)).unwrap();
    let second = desk.lumen.connect(&other);
    desk.lumen.compare(&second).await;
    desk.compare().await;
    assert!(desk.lumen.finds("topic1x").await && desk.lumen.finds("topic2x").await);
    fs::write(other.join("a.md"), note(3)).unwrap();
    desk.lumen.compare(&second).await;
    assert!(desk.lumen.finds("topic1x").await && desk.lumen.finds("topic3x").await);
    let documents = desk.lumen.engine.store.documents(&desk.lumen.collection.id);
    assert_eq!(documents.unwrap().len(), 2);
}

#[tokio::test]
async fn folders_are_queued_at_the_start_and_every_four_hours() {
    let mut desk = desk();
    desk.lumen.stop().await;
    let engine = &desk.lumen.engine;
    let mut asked = HashMap::new();
    let now = 1_000 * HOUR_MS;
    let mut queued_at = |now| {
        queue_due(engine, &mut asked, now).unwrap();
        let job = engine.store.jobs(1).unwrap().pop();
        let waits = job.as_ref().is_some_and(|j| j.status == "waiting");
        if let Some(job) = job {
            let done = engine.store.update_job(&job.id, "succeeded", 1.0, None);
            done.unwrap();
        }
        waits
    };
    assert!(queued_at(now));
    assert!(!queued_at(now + 4 * HOUR_MS - 1));
    assert!(queued_at(now + 4 * HOUR_MS));
    assert!(queued_at(now));
}

#[tokio::test]
async fn a_check_asked_for_during_a_compare_starts_no_second_run() {
    let desk = desk();
    desk.write_notes(400);
    let id = desk.read_some(400).await;
    desk.lumen.engine.start_source_sync(&desk.source, None);
    desk.lumen.finished(&id).await;
    assert_eq!(desk.runs().len(), 1);
    desk.is_right().await;
}

#[tokio::test]
async fn a_compare_waits_for_the_check_that_reads_the_folder() {
    let desk = desk();
    desk.write_notes(400);
    desk.lumen.engine.start_source_sync(&desk.source, None);
    desk.compare().await;
    let runs = desk.runs();
    assert_eq!(runs.len(), 2);
    let (compare, check) = (&runs[0], &runs[1]);
    assert!(check.ended_at.unwrap() <= compare.started_at);
    assert_eq!((check.added, compare.added), (400, 0));
    desk.is_right().await;
}

#[tokio::test]
async fn a_folder_removed_while_it_is_compared_leaves_nothing() {
    let desk = desk();
    desk.write_notes(400);
    let id = desk.read_some(400).await;
    let engine = &desk.lumen.engine;
    engine
        .store
        .delete_source("local", &desk.source.id)
        .unwrap();
    desk.lumen.finished(&id).await;
    let left = engine.store.documents(&desk.lumen.collection.id).unwrap();
    assert!(left.is_empty(), "{}", left.len());
}
