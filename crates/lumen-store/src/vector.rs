use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{File, OpenOptions};
use std::io::{BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, RwLock};
use std::time::SystemTime;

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
    fn count_held<'a>(&'a self, ids: &'a [u64]) -> BoxFuture<'a, Result<usize>>;
    fn holds<'a>(&'a self, ids: &'a [u64]) -> BoxFuture<'a, Result<bool>> {
        Box::pin(async move { Ok(self.count_held(ids).await? == ids.len()) })
    }
    fn is_empty(&self) -> BoxFuture<'_, Result<bool>> {
        Box::pin(async move { Ok(self.len().await? == 0) })
    }
    fn vectors(&self, limit: usize) -> BoxFuture<'_, Result<Vectors>>;
    fn lost_rows(&self) -> BoxFuture<'_, Result<usize>> {
        Box::pin(async { Ok(0) })
    }
    fn forget_lost<'a>(&'a self, _wanted: &'a [u64]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async { Ok(()) })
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

type Stamp = (u64, Option<SystemTime>);

#[derive(Default)]
struct Inner {
    ids: Vec<u64>,
    codes: Vec<u8>,
    scales: Vec<f32>,
    slacks: Vec<f32>,
    sums: Vec<u64>,
    rows: HashMap<u64, usize>,
    damaged: Mutex<BTreeSet<usize>>,
    lost: usize,
    stamp: Option<Stamp>,
}

impl Inner {
    fn set(&mut self, row: usize, width: usize, code: Code, sum: u64) {
        self.codes[row * width..(row + 1) * width].copy_from_slice(&code.bytes);
        self.scales[row] = code.scale;
        self.slacks[row] = code.slack;
        self.sums[row] = sum;
    }

    fn push(&mut self, id: u64, code: Code, sum: u64) {
        self.ids.push(id);
        self.codes.extend(code.bytes);
        self.scales.push(code.scale);
        self.slacks.push(code.slack);
        self.sums.push(sum);
    }

    fn damaged(&self) -> MutexGuard<'_, BTreeSet<usize>> {
        self.damaged.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn count_held(&self, ids: &[u64]) -> usize {
        let damaged = self.damaged();
        ids.iter()
            .filter(|id| self.rows.get(id).is_some_and(|row| !damaged.contains(row)))
            .count()
    }
}

struct Rows<'a> {
    file: &'a mut File,
    written: BTreeMap<usize, Vec<u8>>,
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
    probe: File,
    seen: AtomicU64,
    rescored: Mutex<Rescored>,
}

const PARALLEL_FROM: usize = 20_000;
const ROUNDING: f32 = 1e-4;

fn io(e: std::io::Error) -> Error {
    Error::Storage(e.to_string())
}

fn stamp(file: &File) -> Result<Stamp> {
    let metadata = file.metadata().map_err(io)?;
    Ok((metadata.len(), metadata.modified().ok()))
}

fn checksum(bytes: &[u8]) -> u64 {
    let (words, tail) = bytes.as_chunks::<8>();
    let mut last = [0; 8];
    last[..tail.len()].copy_from_slice(tail);
    words.iter().chain([&last]).fold(0, |sum, word| {
        (sum ^ u64::from_le_bytes(*word))
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .rotate_left(23)
    })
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
        let probe = File::open(&path).map_err(io)?;
        let index = Self {
            dim,
            bits,
            rotation: Rotation::new(dim),
            path,
            inner: RwLock::new(Inner::default()),
            file: Mutex::new(file),
            probe,
            seen: AtomicU64::new(0),
            rescored: Mutex::new(Rescored::default()),
        };
        index.seal_if_unsealed()?;
        Ok(index)
    }

    fn seal_if_unsealed(&self) -> Result<()> {
        {
            let _shared = self.current(false)?;
            let sealed = self.sealed(self.generation()).len();
            let inner = self
                .inner
                .read()
                .map_err(|e| Error::Storage(e.to_string()))?;
            if sealed > 0 && sealed >= inner.ids.len() {
                return Ok(());
            }
        }
        let _exclusive = self.current(true)?;
        let inner = self
            .inner
            .read()
            .map_err(|e| Error::Storage(e.to_string()))?;
        self.seal(&inner.sums, self.generation())
    }

    fn sealed(&self, generation: u64) -> Vec<u64> {
        let bytes = std::fs::read(self.path.with_extension("sums")).unwrap_or_default();
        match bytes.as_chunks::<8>().0.split_first() {
            Some((written_at, sums)) if u64::from_le_bytes(*written_at) == generation => {
                sums.iter().map(|sum| u64::from_le_bytes(*sum)).collect()
            }
            _ => Vec::new(),
        }
    }

    fn seal(&self, sums: &[u64], generation: u64) -> Result<()> {
        let bytes: Vec<u8> = std::iter::once(&generation)
            .chain(sums)
            .flat_map(|n| n.to_le_bytes())
            .collect();
        std::fs::write(self.path.with_extension("sums"), bytes).map_err(io)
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
            .map_err(io)
    }

    fn current(&self, exclusive: bool) -> Result<File> {
        let held = loop {
            let held = self.hold(exclusive)?;
            if !self.path.with_extension("redo").exists() {
                break held;
            }
            if exclusive {
                self.recover()?;
                break held;
            }
            drop(held);
            let _exclusive = self.hold(true)?;
            self.recover()?;
        };
        let generation = self.generation();
        if self.seen.load(Ordering::Acquire) != generation || self.touched()? {
            self.load(generation)?;
        }
        Ok(held)
    }

    fn recover(&self) -> Result<()> {
        let mut file = self
            .file
            .lock()
            .map_err(|e| Error::Storage(e.to_string()))?;
        self.finish(&mut file)
    }

    fn touched(&self) -> Result<bool> {
        let inner = self
            .inner
            .read()
            .map_err(|e| Error::Storage(e.to_string()))?;
        Ok(inner.stamp != Some(stamp(&self.probe)?))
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
        let stamp = stamp(&file)?;
        let count = stamp.0 as usize / row;
        let outside = inner.stamp.is_some() && self.seen.load(Ordering::Acquire) == generation;
        let (expected, known) = match outside {
            true => (inner.sums.clone(), inner.ids.len() + inner.lost),
            false => {
                let sealed = self.sealed(generation);
                let rows = sealed.len();
                (sealed, rows)
            }
        };
        let mut fresh = Inner {
            ids: Vec::with_capacity(count),
            codes: Vec::with_capacity(count * self.width()),
            scales: Vec::with_capacity(count),
            slacks: Vec::with_capacity(count),
            sums: Vec::with_capacity(count),
            rows: HashMap::with_capacity(count),
            damaged: Mutex::default(),
            lost: known.max(self.recorded(generation)).saturating_sub(count),
            stamp: Some(stamp),
        };
        file.seek(SeekFrom::Start(0)).map_err(io)?;
        let mut reader = BufReader::with_capacity(1 << 20, &mut *file);
        let mut buf = vec![0u8; row];
        let mut v = Vec::with_capacity(self.dim);
        for at in 0..count {
            reader.read_exact(&mut buf).map_err(io)?;
            let id = u64::from_le_bytes(buf[..8].try_into().unwrap_or_default());
            v.clear();
            v.extend(decode(&buf[8..]));
            let found = checksum(&buf);
            let sum = expected.get(at).copied();
            if sum.map_or(!outside, |sum| sum == found) {
                fresh.rows.insert(id, at);
            } else {
                fresh.damaged().insert(at);
            }
            let code = encode(&self.rotation.apply(&v), self.bits);
            fresh.push(id, code, sum.unwrap_or(found));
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

    fn stage(&self, inner: &Inner, written: &BTreeMap<usize, Vec<u8>>) -> Result<()> {
        let rows = inner.ids.len();
        let head = [self.generation(), rows as u64, inner.lost as u64];
        let mut redo: Vec<u8> = head
            .iter()
            .chain(&inner.sums)
            .flat_map(|n| n.to_le_bytes())
            .collect();
        for (&row, bytes) in written.range(..rows) {
            redo.extend((row as u64).to_le_bytes());
            redo.extend(bytes);
        }
        let draft = self.path.with_extension("redo.new");
        std::fs::write(&draft, redo).map_err(io)?;
        std::fs::rename(draft, self.path.with_extension("redo")).map_err(io)
    }

    fn finish(&self, file: &mut File) -> Result<()> {
        let path = self.path.with_extension("redo");
        let redo = match std::fs::read(&path) {
            Ok(redo) => redo,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(io(e)),
        };
        let generation = self.generation();
        if let Some(([written_at, rows, lost], rest)) = redo
            .as_chunks::<8>()
            .0
            .split_first_chunk::<3>()
            .map(|(head, _)| (head.map(u64::from_le_bytes), &redo[24..]))
            && written_at == generation
            && let Some((sums, entries)) = rest.split_at_checked(rows as usize * 8)
        {
            for entry in entries.chunks_exact(8 + self.row_bytes()) {
                let (row, bytes) = entry.split_at(8);
                let row = u64::from_le_bytes(row.try_into().unwrap_or_default());
                file.seek(self.offset(row as usize)).map_err(io)?;
                file.write_all(bytes).map_err(io)?;
            }
            file.set_len(rows * self.row_bytes() as u64).map_err(io)?;
            file.flush().map_err(io)?;
            let record = format!("{} {}", rows + lost, generation + 1);
            std::fs::write(self.path.with_extension("rows"), record).map_err(io)?;
            let sums: Vec<u64> = sums
                .as_chunks::<8>()
                .0
                .iter()
                .map(|sum| u64::from_le_bytes(*sum))
                .collect();
            self.seal(&sums, generation + 1)?;
            self.advance()?;
        }
        std::fs::remove_file(path).map_err(io)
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

    fn offset(&self, row: usize) -> SeekFrom {
        SeekFrom::Start((row * self.row_bytes()) as u64)
    }

    fn read_bytes(&self, file: &mut File, row: usize) -> Result<Option<Vec<u8>>> {
        let mut buf = vec![0u8; self.row_bytes()];
        file.seek(self.offset(row)).map_err(io)?;
        match file.read_exact(&mut buf) {
            Ok(()) => Ok(Some(buf)),
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => Ok(None),
            Err(e) => Err(io(e)),
        }
    }

    fn read_row(&self, file: &mut File, row: usize, sum: u64) -> Result<Option<Vec<u8>>> {
        let bytes = self.read_bytes(file, row)?;
        Ok(bytes.filter(|bytes| checksum(bytes) == sum))
    }

    fn drop_row(&self, inner: &mut Inner, rows: &mut Rows, row: usize) -> Result<()> {
        let last = inner.ids.len() - 1;
        let width = self.width();
        if inner.rows.get(&inner.ids[row]) == Some(&row) {
            inner.rows.remove(&inner.ids[row]);
        }
        if row != last {
            let moved = match rows.written.get(&last) {
                Some(bytes) => bytes.clone(),
                None => self
                    .read_bytes(rows.file, last)?
                    .ok_or_else(|| Error::Storage("the vector file changed while in use".into()))?,
            };
            rows.written.insert(row, moved);
            inner.ids[row] = inner.ids[last];
            inner
                .codes
                .copy_within(last * width..(last + 1) * width, row * width);
            inner.scales[row] = inner.scales[last];
            inner.slacks[row] = inner.slacks[last];
            inner.sums[row] = inner.sums[last];
            if inner.rows.get(&inner.ids[row]) == Some(&last) {
                inner.rows.insert(inner.ids[row], row);
            }
        }
        inner.ids.pop();
        inner.codes.truncate(last * width);
        inner.scales.pop();
        inner.slacks.pop();
        inner.sums.pop();
        Ok(())
    }

    fn change(&self, apply: impl FnOnce(&mut Inner, &mut Rows) -> Result<()>) -> Result<()> {
        let _exclusive = self.current(true)?;
        let mut inner = self
            .inner
            .write()
            .map_err(|e| Error::Storage(e.to_string()))?;
        let mut file = self
            .file
            .lock()
            .map_err(|e| Error::Storage(e.to_string()))?;
        let damaged = std::mem::take(&mut *inner.damaged());
        inner.lost += damaged.len();
        inner.stamp = None;
        let mut rows = Rows {
            file: &mut file,
            written: BTreeMap::new(),
        };
        for row in damaged.into_iter().rev() {
            self.drop_row(&mut inner, &mut rows, row)?;
        }
        apply(&mut inner, &mut rows)?;
        self.stage(&inner, &rows.written)?;
        self.finish(&mut file)?;
        inner.stamp = Some(stamp(&file)?);
        self.seen.store(self.generation(), Ordering::Release);
        Ok(())
    }

    fn upsert_sync(&self, items: &[(u64, Vec<f32>)]) -> Result<()> {
        if let Some((_, v)) = items.iter().find(|(_, v)| v.len() != self.dim) {
            return Err(Error::Invalid(format!(
                "vector has {} dims, index expects {}",
                v.len(),
                self.dim
            )));
        }
        self.change(|inner, rows| {
            for (id, v) in items {
                let code = encode(&self.rotation.apply(v), self.bits);
                let mut bytes = Vec::with_capacity(self.row_bytes());
                bytes.extend(id.to_le_bytes());
                v.iter().for_each(|x| bytes.extend(x.to_le_bytes()));
                let sum = checksum(&bytes);
                let row = match inner.rows.get(id) {
                    Some(&row) => {
                        inner.set(row, self.width(), code, sum);
                        row
                    }
                    None => {
                        let row = inner.ids.len();
                        inner.rows.insert(*id, row);
                        inner.push(*id, code, sum);
                        row
                    }
                };
                rows.written.insert(row, bytes);
            }
            Ok(())
        })
    }

    fn delete_sync(&self, ids: &[u64]) -> Result<()> {
        self.change(|inner, rows| {
            for id in ids {
                if let Some(&row) = inner.rows.get(id) {
                    self.drop_row(inner, rows, row)?;
                }
            }
            Ok(())
        })
    }

    fn count_held_sync(&self, ids: &[u64]) -> Result<usize> {
        let _shared = self.current(false)?;
        let inner = self
            .inner
            .read()
            .map_err(|e| Error::Storage(e.to_string()))?;
        Ok(inner.count_held(ids))
    }

    fn forget_lost_sync(&self, wanted: &[u64]) -> Result<()> {
        if self.count_held_sync(wanted)? < wanted.len() {
            return Ok(());
        }
        self.change(|inner, _| {
            if inner.count_held(wanted) == wanted.len() {
                inner.lost = 0;
            }
            Ok(())
        })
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
            if inner.damaged().contains(&row) {
                continue;
            }
            let Some(bytes) = self.read_row(&mut file, row, inner.sums[row])? else {
                inner.damaged().insert(row);
                continue;
            };
            let v: Vec<f32> = decode(&bytes[8..]).collect();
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
        let mut sample = Vec::with_capacity(m);
        for row in (0..m).map(|i| i * n / m) {
            if inner.damaged().contains(&row) {
                continue;
            }
            match self.read_row(&mut file, row, inner.sums[row])? {
                Some(bytes) => sample.push((inner.ids[row], decode(&bytes[8..]).collect())),
                None => {
                    inner.damaged().insert(row);
                }
            }
        }
        Ok(sample)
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
            let inner = self
                .inner
                .read()
                .map_err(|e| Error::Storage(e.to_string()))?;
            let damaged = inner.damaged().len();
            Ok(inner.ids.len() - damaged)
        })
    }

    fn count_held<'a>(&'a self, ids: &'a [u64]) -> BoxFuture<'a, Result<usize>> {
        Box::pin(async move { self.count_held_sync(ids) })
    }

    fn vectors(&self, limit: usize) -> BoxFuture<'_, Result<Vectors>> {
        Box::pin(async move { self.vectors_sync(limit) })
    }

    fn lost_rows(&self) -> BoxFuture<'_, Result<usize>> {
        Box::pin(async move {
            let _shared = self.current(false)?;
            let inner = self
                .inner
                .read()
                .map_err(|e| Error::Storage(e.to_string()))?;
            let damaged = inner.damaged().len();
            Ok(inner.lost + damaged)
        })
    }

    fn forget_lost<'a>(&'a self, wanted: &'a [u64]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { self.forget_lost_sync(wanted) })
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
