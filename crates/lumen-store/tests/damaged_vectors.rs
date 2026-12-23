use std::fs::OpenOptions;
use std::path::Path;
use std::time::{Duration, SystemTime};

use lumen_store::{FlatIndex, VectorIndex};

fn unit(at: usize) -> Vec<f32> {
    let mut v = vec![0.0; 8];
    v[at] = 1.0;
    v
}

async fn filled(dir: &Path) -> FlatIndex {
    let index = FlatIndex::open(dir, 8).unwrap();
    index
        .upsert(&[(1, unit(0)), (2, unit(1)), (3, unit(2))])
        .await
        .unwrap();
    index
}

fn modified(path: &Path) -> SystemTime {
    std::fs::metadata(path).unwrap().modified().unwrap()
}

fn set_modified(path: &Path, at: SystemTime) {
    let file = OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(at).unwrap();
}

fn change_bytes_of_entry(path: &Path, row: usize) {
    let written = modified(path);
    let mut bytes = std::fs::read(path).unwrap();
    let start = row * (8 + 8 * 4) + 12;
    bytes[start..start + 4]
        .iter_mut()
        .for_each(|byte| *byte ^= 0x5a);
    std::fs::write(path, bytes).unwrap();
    set_modified(path, written + Duration::from_secs(1));
}

fn change_bytes_and_keep_the_time_stamp(path: &Path, row: usize) {
    let written = modified(path);
    change_bytes_of_entry(path, row);
    set_modified(path, written);
}

async fn found(index: &FlatIndex) -> Vec<u64> {
    let mut ids: Vec<u64> = index
        .search(&unit(0), 8)
        .await
        .unwrap()
        .into_iter()
        .map(|hit| hit.0)
        .collect();
    ids.sort_unstable();
    ids
}

#[tokio::test]
async fn an_index_written_without_checksums_opens_and_is_guarded_from_then_on() {
    let dir = tempfile::tempdir().unwrap();
    let path = filled(dir.path()).await.path().to_path_buf();
    let _ = std::fs::remove_file(path.with_extension("sums"));

    let old = FlatIndex::open(dir.path(), 8).unwrap();
    assert_eq!(found(&old).await, [1, 2, 3]);
    assert_eq!(old.lost_rows().await.unwrap(), 0);
    drop(old);
    change_bytes_of_entry(&path, 0);

    let index = FlatIndex::open(dir.path(), 8).unwrap();
    assert_eq!(found(&index).await, [2, 3]);
    assert_eq!(index.lost_rows().await.unwrap(), 1);
}

#[tokio::test]
async fn bytes_changed_under_an_unchanged_time_stamp_are_caught_when_read() {
    let dir = tempfile::tempdir().unwrap();
    let index = filled(dir.path()).await;
    change_bytes_and_keep_the_time_stamp(index.path(), 0);

    assert_eq!(found(&index).await, [2, 3]);
    assert_eq!(index.lost_rows().await.unwrap(), 1);
    assert!(!index.holds(&[1]).await.unwrap());
}

#[tokio::test]
async fn a_damaged_entry_stays_counted_until_every_wanted_entry_is_written_again() {
    let dir = tempfile::tempdir().unwrap();
    let index = filled(dir.path()).await;
    change_bytes_of_entry(index.path(), 0);

    index.upsert(&[(4, unit(3))]).await.unwrap();
    assert_eq!(found(&index).await, [2, 3, 4]);
    assert_eq!(index.lost_rows().await.unwrap(), 1);
    let reopened = FlatIndex::open(dir.path(), 8).unwrap();
    assert_eq!(reopened.lost_rows().await.unwrap(), 1);

    index.upsert(&[(1, unit(0))]).await.unwrap();
    assert_eq!(found(&index).await, [1, 2, 3, 4]);
}

#[tokio::test]
async fn a_delete_that_moves_a_damaged_entry_succeeds_and_keeps_it_counted() {
    let dir = tempfile::tempdir().unwrap();
    let index = filled(dir.path()).await;
    change_bytes_and_keep_the_time_stamp(index.path(), 2);

    index.delete(&[1]).await.unwrap();
    assert_eq!(found(&index).await, [2]);
    assert_eq!(index.lost_rows().await.unwrap(), 1);
}

async fn interrupted_before_the_checksums<T>(path: &Path, change: impl Future<Output = T>) -> T {
    let sums = path.with_extension("sums");
    let writable = std::fs::metadata(&sums).unwrap().permissions();
    let mut locked = writable.clone();
    locked.set_readonly(true);
    std::fs::set_permissions(&sums, locked).unwrap();
    let outcome = change.await;
    std::fs::set_permissions(&sums, writable).unwrap();
    outcome
}

#[tokio::test]
async fn an_interrupted_rewrite_loses_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let index = filled(dir.path()).await;
    let cut = interrupted_before_the_checksums(index.path(), index.upsert(&[(1, unit(3))])).await;
    assert!(cut.is_err());

    let reopened = FlatIndex::open(dir.path(), 8).unwrap();
    for seen_by in [&reopened, &index] {
        assert_eq!(found(seen_by).await, [1, 2, 3]);
        assert_eq!(seen_by.lost_rows().await.unwrap(), 0);
        assert_eq!(seen_by.search(&unit(3), 1).await.unwrap()[0].0, 1);
    }
}

#[tokio::test]
async fn an_interrupted_move_loses_nothing_and_repeats_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let index = filled(dir.path()).await;
    let cut = interrupted_before_the_checksums(index.path(), index.delete(&[1])).await;
    assert!(cut.is_err());

    let reopened = FlatIndex::open(dir.path(), 8).unwrap();
    for seen_by in [&reopened, &index] {
        assert_eq!(found(seen_by).await, [2, 3]);
        assert_eq!(seen_by.lost_rows().await.unwrap(), 0);
    }
}

#[tokio::test]
async fn damage_is_still_counted_after_an_interrupted_change() {
    let dir = tempfile::tempdir().unwrap();
    let index = filled(dir.path()).await;
    change_bytes_of_entry(index.path(), 0);
    let cut = interrupted_before_the_checksums(index.path(), index.upsert(&[(4, unit(3))])).await;
    assert!(cut.is_err());

    let reopened = FlatIndex::open(dir.path(), 8).unwrap();
    assert_eq!(found(&reopened).await, [2, 3, 4]);
    assert_eq!(reopened.lost_rows().await.unwrap(), 1);
    change_bytes_of_entry(reopened.path(), 0);
    assert_eq!(found(&reopened).await.len(), 2);
    assert_eq!(reopened.lost_rows().await.unwrap(), 2);
}

#[tokio::test]
async fn a_cut_is_counted_from_the_checksums_when_no_entry_count_was_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let path = filled(dir.path()).await.path().to_path_buf();
    for added_later in ["sums", "rows"] {
        std::fs::remove_file(path.with_extension(added_later)).unwrap();
    }
    drop(FlatIndex::open(dir.path(), 8).unwrap());
    let file = OpenOptions::new().write(true).open(&path).unwrap();
    file.set_len(8 + 8 * 4).unwrap();

    for _ in 0..2 {
        let index = FlatIndex::open(dir.path(), 8).unwrap();
        assert_eq!(found(&index).await, [1]);
        assert_eq!(index.lost_rows().await.unwrap(), 2);
    }
    let index = FlatIndex::open(dir.path(), 8).unwrap();
    index.upsert(&[(4, unit(3))]).await.unwrap();
    let reopened = FlatIndex::open(dir.path(), 8).unwrap();
    assert_eq!(reopened.lost_rows().await.unwrap(), 2);
}

#[tokio::test]
async fn checksums_cut_short_while_first_written_are_completed_on_the_next_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = filled(dir.path()).await.path().to_path_buf();
    let sums = path.with_extension("sums");
    OpenOptions::new()
        .write(true)
        .open(&sums)
        .unwrap()
        .set_len(2 * 8)
        .unwrap();
    drop(FlatIndex::open(dir.path(), 8).unwrap());
    change_bytes_of_entry(&path, 2);

    let index = FlatIndex::open(dir.path(), 8).unwrap();
    assert_eq!(found(&index).await, [1, 2]);
    assert_eq!(index.lost_rows().await.unwrap(), 1);
}
