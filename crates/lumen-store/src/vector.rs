use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

use futures::future::BoxFuture;
use lumen_core::{Error, Result};

pub type Scored = Vec<(u64, f32)>;
pub type Vectors = Vec<(u64, Vec<f32>)>;

pub trait VectorIndex: Send + Sync {
    fn backend(&self) -> &'static str;
    fn upsert<'a>(&'a self, items: &'a [(u64, Vec<f32>)]) -> BoxFuture<'a, Result<()>>;
    fn delete<'a>(&'a self, ids: &'a [u64]) -> BoxFuture<'a, Result<()>>;
    fn search<'a>(&'a self, query: &'a [f32], k: usize) -> BoxFuture<'a, Result<Scored>>;
    fn len(&self) -> BoxFuture<'_, Result<usize>>;
    fn is_empty(&self) -> BoxFuture<'_, Result<bool>> {
        Box::pin(async move { Ok(self.len().await? == 0) })
    }
    fn vectors(&self, limit: usize) -> BoxFuture<'_, Result<Vectors>>;
}

struct Inner {
    ids: Vec<u64>,
    codes: Vec<i8>,
    scales: Vec<f32>,
    rows: HashMap<u64, usize>,
}

pub struct FlatIndex {
    dim: usize,
    path: PathBuf,
    inner: RwLock<Inner>,
    file: Mutex<File>,
}

const PARALLEL_FROM: usize = 20_000;
const RESCORE_FACTOR: usize = 4;

fn quantize(v: &[f32]) -> (Vec<i8>, f32) {
    let max = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let scale = if max > 0.0 { max / 127.0 } else { 1.0 };
    (
        v.iter()
            .map(|x| (x / scale).round().clamp(-127.0, 127.0) as i8)
            .collect(),
        scale,
    )
}

fn io(e: std::io::Error) -> Error {
    Error::Storage(e.to_string())
}

fn decode(bytes: &[u8]) -> impl Iterator<Item = f32> + '_ {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
}

impl FlatIndex {
    pub fn open(dir: &Path, dim: usize) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join("vectors.f32");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(io)?;
        let row = 8 + dim * 4;
        let count = file.metadata().map_err(io)?.len() as usize / row;
        let mut inner = Inner {
            ids: Vec::with_capacity(count),
            codes: Vec::with_capacity(count * dim),
            scales: Vec::with_capacity(count),
            rows: HashMap::with_capacity(count),
        };
        let mut reader = BufReader::with_capacity(1 << 20, &file);
        let mut buf = vec![0u8; row];
        let mut v = Vec::with_capacity(dim);
        for _ in 0..count {
            reader.read_exact(&mut buf).map_err(io)?;
            let id = u64::from_le_bytes(buf[..8].try_into().unwrap_or_default());
            v.clear();
            v.extend(decode(&buf[8..]));
            let (codes, scale) = quantize(&v);
            inner.rows.insert(id, inner.ids.len());
            inner.ids.push(id);
            inner.codes.extend(codes);
            inner.scales.push(scale);
        }
        Ok(Self {
            dim,
            path,
            inner: RwLock::new(inner),
            file: Mutex::new(file),
        })
    }

    fn row_bytes(&self) -> usize {
        8 + self.dim * 4
    }

    fn write_row(&self, file: &mut File, row: usize, id: u64, v: &[f32]) -> Result<()> {
        let mut buf = Vec::with_capacity(self.row_bytes());
        buf.extend(id.to_le_bytes());
        v.iter().for_each(|x| buf.extend(x.to_le_bytes()));
        file.seek(SeekFrom::Start((row * self.row_bytes()) as u64))
            .map_err(io)?;
        file.write_all(&buf).map_err(io)
    }

    fn read_row(&self, file: &mut File, row: usize) -> Result<Vec<f32>> {
        let mut buf = vec![0u8; self.row_bytes()];
        file.seek(SeekFrom::Start((row * self.row_bytes()) as u64))
            .map_err(io)?;
        file.read_exact(&mut buf).map_err(io)?;
        Ok(decode(&buf[8..]).collect())
    }

    fn upsert_sync(&self, items: &[(u64, Vec<f32>)]) -> Result<()> {
        let mut inner = self
            .inner
            .write()
            .map_err(|e| Error::Storage(e.to_string()))?;
        let mut file = self
            .file
            .lock()
            .map_err(|e| Error::Storage(e.to_string()))?;
        for (id, v) in items {
            if v.len() != self.dim {
                return Err(Error::Invalid(format!(
                    "vector has {} dims, index expects {}",
                    v.len(),
                    self.dim
                )));
            }
            let (codes, scale) = quantize(v);
            let row = match inner.rows.get(id) {
                Some(&row) => {
                    inner.codes[row * self.dim..(row + 1) * self.dim].copy_from_slice(&codes);
                    inner.scales[row] = scale;
                    row
                }
                None => {
                    let row = inner.ids.len();
                    inner.rows.insert(*id, row);
                    inner.ids.push(*id);
                    inner.codes.extend(codes);
                    inner.scales.push(scale);
                    row
                }
            };
            self.write_row(&mut file, row, *id, v)?;
        }
        file.flush().map_err(io)
    }

    fn delete_sync(&self, ids: &[u64]) -> Result<()> {
        let mut inner = self
            .inner
            .write()
            .map_err(|e| Error::Storage(e.to_string()))?;
        let mut file = self
            .file
            .lock()
            .map_err(|e| Error::Storage(e.to_string()))?;
        for id in ids {
            let Some(row) = inner.rows.remove(id) else {
                continue;
            };
            let last = inner.ids.len() - 1;
            if row != last {
                let moved = inner.ids[last];
                let tail = self.read_row(&mut file, last)?;
                inner.ids[row] = moved;
                inner
                    .codes
                    .copy_within(last * self.dim..(last + 1) * self.dim, row * self.dim);
                inner.scales[row] = inner.scales[last];
                inner.rows.insert(moved, row);
                self.write_row(&mut file, row, moved, &tail)?;
            }
            inner.ids.pop();
            inner.codes.truncate(last * self.dim);
            inner.scales.pop();
        }
        file.set_len((inner.ids.len() * self.row_bytes()) as u64)
            .map_err(io)?;
        file.flush().map_err(io)
    }

    fn search_sync(&self, query: &[f32], k: usize) -> Result<Vec<(u64, f32)>> {
        let inner = self
            .inner
            .read()
            .map_err(|e| Error::Storage(e.to_string()))?;
        let n = inner.ids.len();
        if n == 0 || k == 0 {
            return Ok(Vec::new());
        }
        let shortlist = (k * RESCORE_FACTOR).max(k + 16).min(n);
        let score_range = |from: usize, to: usize| -> Vec<(usize, f32)> {
            let mut out: Vec<(usize, f32)> = (from..to)
                .map(|row| {
                    let codes = &inner.codes[row * self.dim..(row + 1) * self.dim];
                    let s: f32 = codes.iter().zip(query).map(|(&c, &q)| c as f32 * q).sum();
                    (row, s * inner.scales[row])
                })
                .collect();
            top(&mut out, shortlist);
            out
        };
        let mut candidates = if n >= PARALLEL_FROM {
            let parts = 4;
            let step = n.div_ceil(parts);
            std::thread::scope(|scope| {
                let handles: Vec<_> = (0..parts)
                    .map(|p| scope.spawn(move || score_range(p * step, ((p + 1) * step).min(n))))
                    .collect();
                handles
                    .into_iter()
                    .flat_map(|h| h.join().unwrap_or_default())
                    .collect::<Vec<_>>()
            })
        } else {
            score_range(0, n)
        };
        top(&mut candidates, shortlist);
        let mut file = self
            .file
            .lock()
            .map_err(|e| Error::Storage(e.to_string()))?;
        let mut exact = Vec::with_capacity(candidates.len());
        for (row, _) in candidates {
            let v = self.read_row(&mut file, row)?;
            exact.push((inner.ids[row], lumen_core::traits::dot(&v, query)));
        }
        exact.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        exact.truncate(k);
        Ok(exact)
    }

    fn vectors_sync(&self, limit: usize) -> Result<Vec<(u64, Vec<f32>)>> {
        let inner = self
            .inner
            .read()
            .map_err(|e| Error::Storage(e.to_string()))?;
        let mut file = self
            .file
            .lock()
            .map_err(|e| Error::Storage(e.to_string()))?;
        let n = inner.ids.len();
        let m = n.min(limit);
        (0..m)
            .map(|i| i * n / m)
            .map(|row| Ok((inner.ids[row], self.read_row(&mut file, row)?)))
            .collect()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn top<T>(items: &mut Vec<(T, f32)>, k: usize) {
    if items.len() > k {
        items.select_nth_unstable_by(k, |a, b| b.1.total_cmp(&a.1));
        items.truncate(k);
    }
}

impl VectorIndex for FlatIndex {
    fn backend(&self) -> &'static str {
        "flat"
    }

    fn upsert<'a>(&'a self, items: &'a [(u64, Vec<f32>)]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { self.upsert_sync(items) })
    }

    fn delete<'a>(&'a self, ids: &'a [u64]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { self.delete_sync(ids) })
    }

    fn search<'a>(&'a self, query: &'a [f32], k: usize) -> BoxFuture<'a, Result<Scored>> {
        Box::pin(async move { self.search_sync(query, k) })
    }

    fn len(&self) -> BoxFuture<'_, Result<usize>> {
        Box::pin(async move {
            Ok(self
                .inner
                .read()
                .map_err(|e| Error::Storage(e.to_string()))?
                .ids
                .len())
        })
    }

    fn vectors(&self, limit: usize) -> BoxFuture<'_, Result<Vectors>> {
        Box::pin(async move { self.vectors_sync(limit) })
    }
}

#[cfg(test)]
pub mod conformance {
    use super::*;
    use lumen_core::traits::normalize;

    fn vector(seed: u64, dim: usize) -> Vec<f32> {
        let mut state = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let mut v: Vec<f32> = (0..dim)
            .map(|_| {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((state >> 33) as f32 / (1u64 << 31) as f32) - 0.5
            })
            .collect();
        normalize(&mut v);
        v
    }

    pub async fn run(index: &dyn VectorIndex, dim: usize) {
        let items: Vec<(u64, Vec<f32>)> = (1..=300).map(|i| (i, vector(i, dim))).collect();
        index.upsert(&items).await.unwrap();
        assert_eq!(index.len().await.unwrap(), 300);

        let hits = index.search(&items[41].1, 5).await.unwrap();
        assert_eq!(hits[0].0, 42, "exact vector must rank first");
        assert!((hits[0].1 - 1.0).abs() < 1e-3);
        assert!(
            hits.windows(2).all(|w| w[0].1 >= w[1].1),
            "scores must be sorted"
        );

        let mut truth: Vec<(u64, f32)> = items
            .iter()
            .map(|(i, v)| (*i, lumen_core::traits::dot(v, &items[7].1)))
            .collect();
        truth.sort_by(|a, b| b.1.total_cmp(&a.1));
        let got: Vec<u64> = index
            .search(&items[7].1, 10)
            .await
            .unwrap()
            .into_iter()
            .map(|h| h.0)
            .collect();
        let expected: Vec<u64> = truth[..10].iter().map(|t| t.0).collect();
        let recall = got.iter().filter(|g| expected.contains(g)).count();
        assert!(recall >= 9, "recall@10 {recall}/10");

        index.delete(&[42, 7]).await.unwrap();
        assert_eq!(index.len().await.unwrap(), 298);
        let hits = index.search(&items[41].1, 5).await.unwrap();
        assert!(hits.iter().all(|h| h.0 != 42));

        let replaced = vector(9999, dim);
        index.upsert(&[(5, replaced.clone())]).await.unwrap();
        assert_eq!(index.len().await.unwrap(), 298);
        assert_eq!(index.search(&replaced, 1).await.unwrap()[0].0, 5);

        assert!(index.search(&replaced, 0).await.unwrap().is_empty());
        assert_eq!(index.vectors(usize::MAX).await.unwrap().len(), 298);
        assert_eq!(index.vectors(100).await.unwrap().len(), 100);
    }

    #[tokio::test]
    async fn flat_index_passes_conformance() {
        let dir = tempfile::tempdir().unwrap();
        let index = FlatIndex::open(dir.path(), 64).unwrap();
        run(&index, 64).await;
    }

    #[tokio::test]
    async fn flat_index_persists_across_reopen() {
        let dir = tempfile::tempdir().unwrap();
        {
            let index = FlatIndex::open(dir.path(), 16).unwrap();
            index
                .upsert(&[(1, vector(1, 16)), (2, vector(2, 16)), (3, vector(3, 16))])
                .await
                .unwrap();
            index.delete(&[1]).await.unwrap();
        }
        let index = FlatIndex::open(dir.path(), 16).unwrap();
        assert_eq!(index.len().await.unwrap(), 2);
        assert_eq!(index.search(&vector(3, 16), 1).await.unwrap()[0].0, 3);
    }

    #[tokio::test]
    async fn qdrant_passes_conformance_when_available() {
        let Ok(url) = std::env::var("QDRANT_URL") else {
            return;
        };
        let name = format!("conformance_{}", crate::new_id());
        let index = crate::QdrantIndex::create(&url, &name, 64, crate::QdrantParams::default())
            .await
            .unwrap();
        run(&index, 64).await;
        index.drop_collection().await.unwrap();
    }
}
