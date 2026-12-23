use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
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
    fn holds<'a>(&'a self, ids: &'a [u64]) -> BoxFuture<'a, Result<bool>>;
    fn is_empty(&self) -> BoxFuture<'_, Result<bool>> {
        Box::pin(async move { Ok(self.len().await? == 0) })
    }
    fn vectors(&self, limit: usize) -> BoxFuture<'_, Result<Vectors>>;
    fn lost_rows(&self) -> BoxFuture<'_, Result<usize>> {
        Box::pin(async { Ok(0) })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeBits {
    Eight,
    Four,
}

impl CodeBits {
    pub fn from_env() -> Self {
        match std::env::var("LUMEN_VECTOR_BITS").as_deref() {
            Ok("4") => Self::Four,
            _ => Self::Eight,
        }
    }

    fn levels(self) -> f32 {
        match self {
            Self::Eight => 127.0,
            Self::Four => 7.0,
        }
    }

    pub fn row_bytes(self, dim: usize) -> usize {
        match self {
            Self::Eight => dim,
            Self::Four => dim.div_ceil(2),
        }
    }
}

struct Rotation {
    signs: Vec<f32>,
    block: usize,
}

impl Rotation {
    fn new(dim: usize) -> Self {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let signs = (0..dim)
            .map(|_| {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                if state >> 63 == 0 { 1.0 } else { -1.0 }
            })
            .collect();
        Self {
            signs,
            block: 1 << dim.trailing_zeros().min(7),
        }
    }

    fn apply(&self, v: &[f32]) -> Vec<f32> {
        let mut out: Vec<f32> = v.iter().zip(&self.signs).map(|(x, s)| x * s).collect();
        let norm = (self.block as f32).sqrt().recip();
        for block in out.chunks_mut(self.block) {
            walsh_hadamard(block);
            block.iter_mut().for_each(|x| *x *= norm);
        }
        out
    }
}

fn walsh_hadamard(a: &mut [f32]) {
    let mut h = 1;
    while h < a.len() {
        for i in (0..a.len()).step_by(2 * h) {
            for j in i..i + h {
                let (x, y) = (a[j], a[j + h]);
                a[j] = x + y;
                a[j + h] = x - y;
            }
        }
        h *= 2;
    }
}

struct Code {
    bytes: Vec<u8>,
    scale: f32,
    slack: f32,
}

fn encode(v: &[f32], bits: CodeBits) -> Code {
    let levels = bits.levels();
    let max = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let scale = if max > 0.0 { max / levels } else { 1.0 };
    let q: Vec<i8> = v
        .iter()
        .map(|x| (x / scale).round().clamp(-levels, levels) as i8)
        .collect();
    let slack = v
        .iter()
        .zip(&q)
        .map(|(x, &c)| (x - c as f32 * scale).powi(2))
        .sum::<f32>()
        .sqrt();
    let bytes = match bits {
        CodeBits::Eight => q.iter().map(|&c| c as u8).collect(),
        CodeBits::Four => q
            .chunks(2)
            .map(|pair| {
                let lo = (pair[0] + 8) as u8;
                let hi = pair.get(1).map_or(8, |&c| (c + 8) as u8);
                lo | hi << 4
            })
            .collect(),
    };
    Code {
        bytes,
        scale,
        slack,
    }
}

fn estimate(bytes: &[u8], bits: CodeBits, q: &[f32]) -> f32 {
    match bits {
        CodeBits::Eight => bytes.iter().zip(q).map(|(&b, &x)| b as i8 as f32 * x).sum(),
        CodeBits::Four => bytes
            .iter()
            .zip(q.chunks(2))
            .map(|(&b, pair)| {
                let lo = (b & 15) as f32 - 8.0;
                let hi = (b >> 4) as f32 - 8.0;
                lo * pair[0] + pair.get(1).map_or(0.0, |&x| hi * x)
            })
            .sum(),
    }
}

#[derive(Default)]
struct Inner {
    ids: Vec<u64>,
    codes: Vec<u8>,
    scales: Vec<f32>,
    slacks: Vec<f32>,
    rows: HashMap<u64, usize>,
    lost: usize,
}

impl Inner {
    fn set(&mut self, row: usize, width: usize, code: Code) {
        self.codes[row * width..(row + 1) * width].copy_from_slice(&code.bytes);
        self.scales[row] = code.scale;
        self.slacks[row] = code.slack;
    }

    fn push(&mut self, id: u64, code: Code) {
        self.rows.insert(id, self.ids.len());
        self.ids.push(id);
        self.codes.extend(code.bytes);
        self.scales.push(code.scale);
        self.slacks.push(code.slack);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rescored {
    pub searches: usize,
    pub rows: usize,
}

pub struct FlatIndex {
    dim: usize,
    bits: CodeBits,
    rotation: Rotation,
    path: PathBuf,
    inner: RwLock<Inner>,
    file: Mutex<File>,
    seen: AtomicU64,
    rescored: Mutex<Rescored>,
}

const PARALLEL_FROM: usize = 20_000;
const ROUNDING: f32 = 1e-4;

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
        Self::open_with(dir, dim, CodeBits::from_env())
    }

    pub fn open_with(dir: &Path, dim: usize, bits: CodeBits) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join("vectors.f32");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(io)?;
        let index = Self {
            dim,
            bits,
            rotation: Rotation::new(dim),
            path,
            inner: RwLock::new(Inner::default()),
            file: Mutex::new(file),
            seen: AtomicU64::new(0),
            rescored: Mutex::new(Rescored::default()),
        };
        let _shared = index.hold(false)?;
        index.load(index.generation())?;
        Ok(index)
    }

    fn hold(&self, exclusive: bool) -> Result<File> {
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.path.with_extension("lock"))
            .map_err(io)?;
        match exclusive {
            true => lock.lock(),
            false => lock.lock_shared(),
        }
        .map_err(io)?;
        Ok(lock)
    }

    fn generation(&self) -> u64 {
        std::fs::metadata(self.path.with_extension("generation")).map_or(0, |m| m.len())
    }

    fn advance(&self) -> Result<()> {
        OpenOptions::new()
            .append(true)
            .create(true)
            .open(self.path.with_extension("generation"))
            .and_then(|mut f| f.write_all(b"."))
            .map_err(io)?;
        self.seen.store(self.generation(), Ordering::Release);
        Ok(())
    }

    fn current(&self, exclusive: bool) -> Result<File> {
        let held = self.hold(exclusive)?;
        let generation = self.generation();
        if self.seen.load(Ordering::Acquire) != generation {
            self.load(generation)?;
        }
        Ok(held)
    }

    fn load(&self, generation: u64) -> Result<()> {
        let mut inner = self
            .inner
            .write()
            .map_err(|e| Error::Storage(e.to_string()))?;
        let mut file = self
            .file
            .lock()
            .map_err(|e| Error::Storage(e.to_string()))?;
        let row = self.row_bytes();
        let count = file.metadata().map_err(io)?.len() as usize / row;
        let mut fresh = Inner {
            ids: Vec::with_capacity(count),
            codes: Vec::with_capacity(count * self.width()),
            scales: Vec::with_capacity(count),
            slacks: Vec::with_capacity(count),
            rows: HashMap::with_capacity(count),
            lost: self.recorded(generation).saturating_sub(count),
        };
        file.seek(SeekFrom::Start(0)).map_err(io)?;
        let mut reader = BufReader::with_capacity(1 << 20, &mut *file);
        let mut buf = vec![0u8; row];
        let mut v = Vec::with_capacity(self.dim);
        for _ in 0..count {
            reader.read_exact(&mut buf).map_err(io)?;
            let id = u64::from_le_bytes(buf[..8].try_into().unwrap_or_default());
            v.clear();
            v.extend(decode(&buf[8..]));
            fresh.push(id, encode(&self.rotation.apply(&v), self.bits));
        }
        *inner = fresh;
        self.seen.store(generation, Ordering::Release);
        Ok(())
    }

    fn recorded(&self, generation: u64) -> usize {
        std::fs::read_to_string(self.path.with_extension("rows"))
            .ok()
            .and_then(|record| {
                let (rows, written_at) = record.split_once(' ')?;
                (written_at.parse() == Ok(generation)).then(|| rows.parse().ok())?
            })
            .unwrap_or(0)
    }

    fn record(&self, inner: &Inner) -> Result<()> {
        let rows = inner.ids.len() + inner.lost;
        let record = format!("{rows} {}", self.generation() + 1);
        std::fs::write(self.path.with_extension("rows"), record).map_err(io)
    }

    fn width(&self) -> usize {
        self.bits.row_bytes(self.dim)
    }

    pub fn bits(&self) -> CodeBits {
        self.bits
    }

    pub fn rescored(&self) -> Rescored {
        *self.rescored.lock().unwrap_or_else(|e| e.into_inner())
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
        let _exclusive = self.current(true)?;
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
            let code = encode(&self.rotation.apply(v), self.bits);
            let row = match inner.rows.get(id) {
                Some(&row) => {
                    inner.set(row, self.width(), code);
                    row
                }
                None => {
                    inner.push(*id, code);
                    inner.ids.len() - 1
                }
            };
            self.write_row(&mut file, row, *id, v)?;
        }
        file.flush().map_err(io)?;
        self.record(&inner)?;
        self.advance()
    }

    fn delete_sync(&self, ids: &[u64]) -> Result<()> {
        let _exclusive = self.current(true)?;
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
            let width = self.width();
            if row != last {
                let moved = inner.ids[last];
                let tail = self.read_row(&mut file, last)?;
                inner.ids[row] = moved;
                inner
                    .codes
                    .copy_within(last * width..(last + 1) * width, row * width);
                inner.scales[row] = inner.scales[last];
                inner.slacks[row] = inner.slacks[last];
                inner.rows.insert(moved, row);
                self.write_row(&mut file, row, moved, &tail)?;
            }
            inner.ids.pop();
            inner.codes.truncate(last * width);
            inner.scales.pop();
            inner.slacks.pop();
        }
        self.record(&inner)?;
        file.set_len((inner.ids.len() * self.row_bytes()) as u64)
            .map_err(io)?;
        file.flush().map_err(io)?;
        self.advance()
    }

    fn search_sync(&self, query: &[f32], k: usize) -> Result<Vec<(u64, f32)>> {
        let _shared = self.current(false)?;
        let inner = self
            .inner
            .read()
            .map_err(|e| Error::Storage(e.to_string()))?;
        let n = inner.ids.len();
        if n == 0 || k == 0 {
            return Ok(Vec::new());
        }
        let rotated = self.rotation.apply(query);
        let query_norm = lumen_core::traits::dot(query, query).sqrt();
        let width = self.width();
        let bound = |from: usize, to: usize| -> Vec<(usize, f32)> {
            (from..to)
                .map(|row| {
                    let codes = &inner.codes[row * width..(row + 1) * width];
                    let estimate = estimate(codes, self.bits, &rotated) * inner.scales[row];
                    (row, estimate + query_norm * inner.slacks[row] + ROUNDING)
                })
                .collect()
        };
        let mut upper = if n >= PARALLEL_FROM {
            let parts = 4;
            let step = n.div_ceil(parts);
            std::thread::scope(|scope| {
                let handles: Vec<_> = (0..parts)
                    .map(|p| scope.spawn(move || bound(p * step, ((p + 1) * step).min(n))))
                    .collect();
                handles
                    .into_iter()
                    .flat_map(|h| h.join().unwrap_or_default())
                    .collect::<Vec<_>>()
            })
        } else {
            bound(0, n)
        };
        upper.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
        let mut file = self
            .file
            .lock()
            .map_err(|e| Error::Storage(e.to_string()))?;
        let mut exact: Vec<(u64, f32)> = Vec::with_capacity(k + 1);
        let mut read = 0;
        for (row, ceiling) in upper {
            if exact.len() == k && ceiling < exact[k - 1].1 {
                break;
            }
            let v = self.read_row(&mut file, row)?;
            read += 1;
            exact.push((inner.ids[row], lumen_core::traits::dot(&v, query)));
            exact.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            exact.truncate(k);
        }
        let mut rescored = self.rescored.lock().unwrap_or_else(|e| e.into_inner());
        rescored.searches += 1;
        rescored.rows += read;
        Ok(exact)
    }

    fn vectors_sync(&self, limit: usize) -> Result<Vec<(u64, Vec<f32>)>> {
        let _shared = self.current(false)?;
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
            let _shared = self.current(false)?;
            Ok(self
                .inner
                .read()
                .map_err(|e| Error::Storage(e.to_string()))?
                .ids
                .len())
        })
    }

    fn holds<'a>(&'a self, ids: &'a [u64]) -> BoxFuture<'a, Result<bool>> {
        Box::pin(async move {
            let _shared = self.current(false)?;
            let inner = self
                .inner
                .read()
                .map_err(|e| Error::Storage(e.to_string()))?;
            Ok(ids.iter().all(|id| inner.rows.contains_key(id)))
        })
    }

    fn vectors(&self, limit: usize) -> BoxFuture<'_, Result<Vectors>> {
        Box::pin(async move { self.vectors_sync(limit) })
    }

    fn lost_rows(&self) -> BoxFuture<'_, Result<usize>> {
        Box::pin(async move {
            let _shared = self.current(false)?;
            Ok(self
                .inner
                .read()
                .map_err(|e| Error::Storage(e.to_string()))?
                .lost)
        })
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
        assert!(index.holds(&[1, 42, 300]).await.unwrap());
        assert!(!index.holds(&[1, 301]).await.unwrap());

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
    async fn four_bit_index_passes_conformance() {
        let dir = tempfile::tempdir().unwrap();
        let index = FlatIndex::open_with(dir.path(), 64, CodeBits::Four).unwrap();
        run(&index, 64).await;
    }

    #[test]
    fn rotation_keeps_inner_products() {
        let rotation = Rotation::new(384);
        let (a, b) = (vector(1, 384), vector(2, 384));
        let (ra, rb) = (rotation.apply(&a), rotation.apply(&b));
        let before = lumen_core::traits::dot(&a, &b);
        assert!((lumen_core::traits::dot(&ra, &rb) - before).abs() < 1e-5);
    }

    #[test]
    fn slack_bounds_the_estimate_error() {
        for bits in [CodeBits::Eight, CodeBits::Four] {
            for seed in 1..50 {
                let (v, q) = (vector(seed, 96), vector(seed + 1000, 96));
                let code = encode(&v, bits);
                let estimate = estimate(&code.bytes, bits, &q) * code.scale;
                let error = (estimate - lumen_core::traits::dot(&v, &q)).abs();
                assert!(
                    error <= code.slack + 1e-5,
                    "{bits:?} {error} > {}",
                    code.slack
                );
            }
        }
    }

    #[tokio::test]
    async fn certified_search_returns_the_exact_top_k() {
        for bits in [CodeBits::Eight, CodeBits::Four] {
            let dir = tempfile::tempdir().unwrap();
            let index = FlatIndex::open_with(dir.path(), 48, bits).unwrap();
            let items: Vec<(u64, Vec<f32>)> = (1..=500).map(|i| (i, vector(i, 48))).collect();
            index.upsert(&items).await.unwrap();
            for probe in [3usize, 77, 250] {
                let query = vector(probe as u64 + 5000, 48);
                let mut truth: Vec<(u64, f32)> = items
                    .iter()
                    .map(|(i, v)| (*i, lumen_core::traits::dot(v, &query)))
                    .collect();
                truth.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
                let got: Vec<u64> = index
                    .search(&query, 10)
                    .await
                    .unwrap()
                    .into_iter()
                    .map(|h| h.0)
                    .collect();
                let expected: Vec<u64> = truth[..10].iter().map(|t| t.0).collect();
                assert_eq!(got, expected, "{bits:?}");
            }
            assert_eq!(index.rescored().searches, 3);
        }
    }

    #[test]
    #[ignore = "needs LUMEN_CODES_DIR and LUMEN_CODES_DIM pointing at a built index"]
    fn codes_on_a_real_index() {
        let dir = std::path::PathBuf::from(std::env::var("LUMEN_CODES_DIR").unwrap());
        let dim: usize = std::env::var("LUMEN_CODES_DIM").unwrap().parse().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        for bits in [CodeBits::Eight, CodeBits::Four] {
            let index = FlatIndex::open_with(&dir, dim, bits).unwrap();
            let rows = runtime.block_on(index.vectors(200)).unwrap();
            let started = std::time::Instant::now();
            for (_, v) in &rows {
                runtime.block_on(index.search(v, 40)).unwrap();
            }
            let n = runtime.block_on(index.len()).unwrap();
            let r = index.rescored();
            println!(
                "{bits:?} rows={n} code_bytes_per_row={} rescored_per_search={:.1} share={:.4} ms_per_search={:.3}",
                bits.row_bytes(dim) + 8,
                r.rows as f64 / r.searches as f64,
                r.rows as f64 / r.searches as f64 / n as f64,
                started.elapsed().as_secs_f64() * 1000.0 / rows.len() as f64
            );
        }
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
    async fn lost_rows_are_counted_until_the_index_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let open = || FlatIndex::open(dir.path(), 16).unwrap();
        let index = open();
        index
            .upsert(&[(1, vector(1, 16)), (2, vector(2, 16)), (3, vector(3, 16))])
            .await
            .unwrap();
        index.delete(&[2]).await.unwrap();
        assert_eq!(open().lost_rows().await.unwrap(), 0);

        let file = OpenOptions::new().write(true).open(index.path()).unwrap();
        file.set_len(index.row_bytes() as u64).unwrap();
        assert_eq!(open().lost_rows().await.unwrap(), 1);

        open().upsert(&[(4, vector(4, 16))]).await.unwrap();
        open().delete(&[1]).await.unwrap();
        assert_eq!(open().lost_rows().await.unwrap(), 1);
    }

    #[tokio::test]
    async fn rows_removed_by_a_writer_that_keeps_no_record_are_not_called_lost() {
        let dir = tempfile::tempdir().unwrap();
        let index = FlatIndex::open(dir.path(), 16).unwrap();
        index
            .upsert(&[(1, vector(1, 16)), (2, vector(2, 16))])
            .await
            .unwrap();
        let file = OpenOptions::new().write(true).open(index.path()).unwrap();
        file.set_len(index.row_bytes() as u64).unwrap();
        index.advance().unwrap();
        let reopened = FlatIndex::open(dir.path(), 16).unwrap();
        assert_eq!(reopened.lost_rows().await.unwrap(), 0);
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
