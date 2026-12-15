use lumen_store::{FlatIndex, VectorIndex};

fn unit(at: usize) -> Vec<f32> {
    let mut v = vec![0.0; 8];
    v[at] = 1.0;
    v
}

async fn ids(index: &FlatIndex, at: usize) -> Vec<u64> {
    let mut hits: Vec<u64> = index
        .search(&unit(at), 8)
        .await
        .unwrap()
        .into_iter()
        .filter(|(_, score)| *score > 0.5)
        .map(|(id, _)| id)
        .collect();
    hits.sort_unstable();
    hits
}

#[tokio::test]
async fn two_writers_of_one_index_never_overwrite_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let a = FlatIndex::open(dir.path(), 8).unwrap();
    let b = FlatIndex::open(dir.path(), 8).unwrap();
    a.upsert(&[(1, unit(0)), (2, unit(1))]).await.unwrap();
    b.upsert(&[(3, unit(2))]).await.unwrap();
    for index in [&a, &b, &FlatIndex::open(dir.path(), 8).unwrap()] {
        assert_eq!(index.len().await.unwrap(), 3);
        assert_eq!(ids(index, 0).await, [1]);
        assert_eq!(ids(index, 1).await, [2]);
        assert_eq!(ids(index, 2).await, [3]);
    }
    b.delete(&[1]).await.unwrap();
    a.upsert(&[(4, unit(3))]).await.unwrap();
    for index in [&a, &b, &FlatIndex::open(dir.path(), 8).unwrap()] {
        assert_eq!(index.len().await.unwrap(), 3);
        assert!(ids(index, 0).await.is_empty());
        assert_eq!(ids(index, 1).await, [2]);
        assert_eq!(ids(index, 3).await, [4]);
    }
}
