use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use lumen_core::Result;
use lumen_core::traits::Verifier;

use crate::check::Pairs;

type Pair = (String, String);

pub struct Recorder {
    id: String,
    pairs: Mutex<Vec<Pair>>,
}

impl Recorder {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_string(),
            pairs: Mutex::new(Vec::new()),
        }
    }

    pub fn into_pairs(self) -> Vec<Pair> {
        let pairs = self
            .pairs
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        let mut seen = HashSet::new();
        pairs
            .into_iter()
            .filter(|pair| seen.insert(pair.clone()))
            .collect()
    }
}

impl Verifier for Recorder {
    fn id(&self) -> &str {
        &self.id
    }

    fn entailment(&self, claim: &str, premises: &[String]) -> Result<Vec<f32>> {
        let mut pairs = self.pairs.lock().unwrap_or_else(PoisonError::into_inner);
        pairs.extend(premises.iter().map(|p| (claim.to_string(), p.clone())));
        Ok(vec![0.0; premises.len()])
    }
}

pub struct Prefetched {
    inner: Arc<dyn Verifier>,
    cache: HashMap<Pair, f32>,
    used: Mutex<HashSet<Pair>>,
    live: AtomicUsize,
}

impl Prefetched {
    pub fn new(inner: Arc<dyn Verifier>, pairs: Vec<Pair>) -> Self {
        let scores = if pairs.is_empty() {
            Vec::new()
        } else {
            inner.entailment_pairs(&pairs).unwrap_or_default()
        };
        Self {
            inner,
            cache: pairs.into_iter().zip(scores).collect(),
            used: Mutex::new(HashSet::new()),
            live: AtomicUsize::new(0),
        }
    }

    pub fn pairs(&self) -> Pairs {
        let used = self
            .used
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len();
        Pairs {
            batched: self.cache.len(),
            live: self.live.load(Ordering::Relaxed),
            unused: self.cache.len() - used,
        }
    }
}

impl Verifier for Prefetched {
    fn id(&self) -> &str {
        self.inner.id()
    }

    fn entailment(&self, claim: &str, premises: &[String]) -> Result<Vec<f32>> {
        let mut out = vec![0.0; premises.len()];
        let mut missing = Vec::new();
        {
            let mut used = self.used.lock().unwrap_or_else(PoisonError::into_inner);
            for (i, premise) in premises.iter().enumerate() {
                let key = (claim.to_string(), premise.clone());
                match self.cache.get(&key) {
                    Some(score) => {
                        out[i] = *score;
                        used.insert(key);
                    }
                    None => missing.push(i),
                }
            }
        }
        if !missing.is_empty() {
            self.live.fetch_add(missing.len(), Ordering::Relaxed);
            let texts: Vec<String> = missing.iter().map(|&i| premises[i].clone()).collect();
            let scores = self.inner.entailment(claim, &texts)?;
            for (i, score) in missing.into_iter().zip(scores) {
                out[i] = score;
            }
        }
        Ok(out)
    }
}
