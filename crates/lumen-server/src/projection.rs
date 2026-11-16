use std::collections::HashMap;

use lumen_core::text::content_words;
use lumen_core::traits::{dot, normalize};
use lumen_core::{Result, now_ms};
use lumen_store::{Cluster, Projection};

pub fn quantize(
    index_id: &str,
    method: &str,
    mut points: Vec<(u64, [f32; 3], u16)>,
    clusters: Vec<Cluster>,
) -> Projection {
    points.sort_by_key(|p| p.0);
    let mut bounds = [f32::MAX, f32::MAX, f32::MAX, f32::MIN, f32::MIN, f32::MIN];
    for (_, p, _) in &points {
        for a in 0..3 {
            bounds[a] = bounds[a].min(p[a]);
            bounds[a + 3] = bounds[a + 3].max(p[a]);
        }
    }
    if points.is_empty() {
        bounds = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    }
    let positions = points
        .iter()
        .flat_map(|(_, p, _)| {
            (0..3).map(move |a| {
                let span = (bounds[a + 3] - bounds[a]).max(1e-9);
                (((p[a] - bounds[a]) / span) * 65535.0).round() as u16
            })
        })
        .collect();
    Projection {
        index_id: index_id.into(),
        method: method.into(),
        chunk_pks: points.iter().map(|p| p.0).collect(),
        positions,
        assignment: points.iter().map(|p| p.2).collect(),
        bounds,
        clusters,
        created_at: now_ms(),
    }
}

const PCA_ITERATIONS: usize = 60;
const PCA_SETTLED: f32 = 1.0 - 1e-6;

fn parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&[T]) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let size = items.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(size)
            .map(|part| scope.spawn(|| work(part)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    })
}

fn orthonormalize(axes: &mut [Vec<f32>; 3]) {
    for c in 0..3 {
        let (done, rest) = axes.split_at_mut(c);
        let axis = &mut rest[0];
        for prev in done.iter() {
            let p = dot(axis, prev);
            axis.iter_mut().zip(prev).for_each(|(x, q)| *x -= p * q);
        }
        normalize(axis);
    }
}

pub fn pca3(vectors: &[Vec<f32>]) -> Vec<[f32; 3]> {
    let n = vectors.len();
    if n == 0 {
        return Vec::new();
    }
    let dim = vectors[0].len();
    let mut mean = vec![0.0f32; dim];
    for v in vectors {
        mean.iter_mut().zip(v).for_each(|(m, x)| *m += x);
    }
    mean.iter_mut().for_each(|m| *m /= n as f32);
    let mut axes: [Vec<f32>; 3] = std::array::from_fn(|c| {
        (0..dim)
            .map(|i| ((i * 7919 + c * 104729) % 1000) as f32 / 1000.0 - 0.5)
            .collect()
    });
    orthonormalize(&mut axes);
    for _ in 0..PCA_ITERATIONS {
        let offsets = axes.each_ref().map(|a| dot(&mean, a));
        let partials = parallel(vectors, |rows| {
            let mut acc: [Vec<f32>; 3] = std::array::from_fn(|_| vec![0.0f32; dim]);
            let mut weights = [0.0f32; 3];
            for row in rows {
                for c in 0..3 {
                    let p = dot(row, &axes[c]) - offsets[c];
                    weights[c] += p;
                    acc[c].iter_mut().zip(row).for_each(|(s, x)| *s += p * x);
                }
            }
            (acc, weights)
        });
        let mut next: [Vec<f32>; 3] = std::array::from_fn(|_| vec![0.0f32; dim]);
        let mut weights = [0.0f32; 3];
        for (acc, w) in partials {
            for c in 0..3 {
                next[c].iter_mut().zip(&acc[c]).for_each(|(s, x)| *s += x);
                weights[c] += w[c];
            }
        }
        for c in 0..3 {
            next[c]
                .iter_mut()
                .zip(&mean)
                .for_each(|(s, m)| *s -= weights[c] * m);
        }
        orthonormalize(&mut next);
        let settled = (0..3).all(|c| dot(&next[c], &axes[c]).abs() >= PCA_SETTLED);
        axes = next;
        if settled {
            break;
        }
    }
    let offsets = axes.each_ref().map(|a| dot(&mean, a));
    parallel(vectors, |rows| {
        rows.iter()
            .map(|row| std::array::from_fn(|c| dot(row, &axes[c]) - offsets[c]))
            .collect::<Vec<[f32; 3]>>()
    })
    .concat()
}

fn nearest(v: &[f32], centroids: &[Vec<f32>]) -> usize {
    centroids
        .iter()
        .map(|c| dot(v, c))
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0, |(i, _)| i)
}

pub fn kmeans(vectors: &[Vec<f32>], k: usize, iterations: usize) -> Vec<usize> {
    let n = vectors.len();
    if n == 0 || k == 0 {
        return vec![0; n];
    }
    let k = k.min(n);
    let dim = vectors[0].len();
    let mut centroids: Vec<Vec<f32>> = (0..k).map(|i| vectors[i * n / k].clone()).collect();
    let mut assignment = vec![0usize; n];
    for round in 0..iterations {
        let next = parallel(vectors, |rows| {
            rows.iter()
                .map(|v| nearest(v, &centroids))
                .collect::<Vec<_>>()
        })
        .concat();
        if round > 0 && next == assignment {
            break;
        }
        assignment = next;
        let mut sums = vec![vec![0.0f32; dim]; k];
        let mut counts = vec![0usize; k];
        for (v, &c) in vectors.iter().zip(&assignment) {
            sums[c].iter_mut().zip(v).for_each(|(s, x)| *s += x);
            counts[c] += 1;
        }
        for (c, mut sum) in sums.into_iter().enumerate() {
            if counts[c] > 0 {
                normalize(&mut sum);
                centroids[c] = sum;
            }
        }
    }
    assignment
}

fn distinct_words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = content_words(text)
        .into_iter()
        .filter(|w| !w.chars().all(|c| c.is_numeric()))
        .collect();
    words.sort_unstable();
    words.dedup();
    words
}

const LABEL_SAMPLE: usize = 256;

pub fn label_clusters(
    texts: &[String],
    assignment: &[usize],
    positions: &[[f32; 3]],
) -> Vec<Cluster> {
    let k = assignment.iter().copied().max().map_or(0, |m| m + 1);
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); k];
    let mut centroids = vec![[0.0f32; 3]; k];
    for (i, (&c, p)) in assignment.iter().zip(positions).enumerate() {
        members[c].push(i);
        for a in 0..3 {
            centroids[c][a] += p[a];
        }
    }
    let sizes: Vec<usize> = members.iter().map(Vec::len).collect();
    for m in &mut members {
        let stride = m.len().div_ceil(LABEL_SAMPLE).max(1);
        *m = m.iter().copied().step_by(stride).collect();
    }
    let counts = parallel(&members, |part| {
        part.iter()
            .map(|m| {
                let mut counts: HashMap<String, usize> = HashMap::new();
                for &i in m {
                    for w in distinct_words(&texts[i]) {
                        *counts.entry(w).or_default() += 1;
                    }
                }
                counts
            })
            .collect::<Vec<_>>()
    })
    .concat();
    let total = texts.len().max(1) as f32;
    let mut overall: HashMap<&str, f32> = HashMap::new();
    for (c, local) in counts.iter().enumerate() {
        let weight = sizes[c] as f32 / members[c].len().max(1) as f32 / total;
        for (w, &n) in local {
            *overall.entry(w.as_str()).or_default() += n as f32 * weight;
        }
    }
    (0..k)
        .filter(|&c| sizes[c] > 0)
        .map(|c| {
            let sampled = members[c].len() as f32;
            let mut terms: Vec<(f32, &str)> = counts[c]
                .iter()
                .filter(|(_, n)| **n >= 2 || sizes[c] < 4)
                .map(|(w, &n)| {
                    let in_cluster = n as f32 / sampled;
                    let rate = overall[w.as_str()];
                    (in_cluster * (in_cluster / rate).ln().max(0.0), w.as_str())
                })
                .collect();
            terms.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));
            let terms: Vec<String> = terms.into_iter().take(5).map(|t| t.1.to_string()).collect();
            Cluster {
                id: c,
                label: terms
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" · "),
                terms,
                centroid: centroids[c].map(|x| x / sizes[c] as f32),
                size: sizes[c],
            }
        })
        .collect()
}

pub fn cluster_count(n: usize) -> usize {
    ((n as f32 / 2.0).sqrt() as usize).clamp(2, 24)
}

pub const MAX_POINTS: usize = 20_000;

pub fn compute(index_id: &str, items: Vec<(u64, Vec<f32>, String)>) -> Result<Projection> {
    let mut pks = Vec::with_capacity(items.len());
    let mut vectors = Vec::with_capacity(items.len());
    let mut texts = Vec::with_capacity(items.len());
    for (pk, v, t) in items {
        pks.push(pk);
        vectors.push(v);
        texts.push(t);
    }
    let positions = pca3(&vectors);
    let assignment = kmeans(&vectors, cluster_count(vectors.len()), 12);
    let clusters = label_clusters(&texts, &assignment, &positions);
    let points = pks
        .into_iter()
        .zip(positions)
        .zip(&assignment)
        .map(|((pk, p), &c)| (pk, p, c as u16))
        .collect();
    Ok(quantize(index_id, "pca", points, clusters))
}

pub fn position(p: &Projection, i: usize) -> [f32; 3] {
    let mut out = [0.0; 3];
    for (a, slot) in out.iter_mut().enumerate() {
        let q = p.positions[i * 3 + a] as f32 / 65535.0;
        *slot = p.bounds[a] + q * (p.bounds[a + 3] - p.bounds[a]);
    }
    out
}

impl crate::engine::Engine {
    pub async fn projection(
        self: &std::sync::Arc<Self>,
        index_id: &str,
        method: Option<&str>,
    ) -> Result<Projection> {
        let info = self
            .store
            .index(index_id)?
            .ok_or_else(|| lumen_core::Error::NotFound(format!("index '{index_id}'")))?;
        if let Some(p) = self.store.projection(index_id, method)?
            && (p.method != "pca"
                || p.chunk_pks.len() == (info.chunk_count as usize).min(MAX_POINTS))
        {
            return Ok(p);
        }
        if method.is_some_and(|m| m != "pca") {
            return Err(lumen_core::Error::NotFound(format!(
                "projection '{}' for index '{index_id}'",
                method.unwrap_or_default()
            )));
        }
        let started = std::time::Instant::now();
        let index = self.index(index_id).await?;
        let vectors = index.vector.vectors(MAX_POINTS).await?;
        let pks: Vec<u64> = vectors.iter().map(|(pk, _)| *pk).collect();
        let mut texts: HashMap<u64, String> = self
            .store
            .chunks_by_pks(&pks)?
            .into_iter()
            .map(|(pk, c)| (pk, format!("{} {}", c.heading_path.join(" "), c.text)))
            .collect();
        let items: Vec<(u64, Vec<f32>, String)> = vectors
            .into_iter()
            .filter_map(|(pk, v)| texts.remove(&pk).map(|t| (pk, v, t)))
            .collect();
        let loaded = started.elapsed();
        let id = index_id.to_string();
        let p = tokio::task::spawn_blocking(move || compute(&id, items))
            .await
            .map_err(|e| lumen_core::Error::Model(e.to_string()))??;
        self.store.put_projection(&p)?;
        tracing::info!(
            index = index_id,
            points = p.chunk_pks.len(),
            load_ms = loaded.as_millis() as u64,
            total_ms = started.elapsed().as_millis() as u64,
            "projection computed"
        );
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pca_separates_two_groups() {
        let mut vectors = Vec::new();
        for i in 0..20 {
            let mut v = vec![0.0f32; 8];
            v[if i < 10 { 0 } else { 1 }] = 1.0;
            v[2] = (i % 3) as f32 * 0.01;
            vectors.push(v);
        }
        let p = pca3(&vectors);
        let a = p[0][0];
        let b = p[15][0];
        assert!((a - b).abs() > 0.5);
        let assignment = kmeans(&vectors, 2, 5);
        assert_ne!(assignment[0], assignment[15]);
        assert_eq!(assignment[0], assignment[9]);
    }

    #[test]
    fn quantize_round_trips_within_tolerance() {
        let p = quantize(
            "i",
            "pca",
            vec![(2, [1.0, 2.0, 3.0], 1), (1, [-1.0, 0.0, 5.0], 0)],
            vec![],
        );
        assert_eq!(p.chunk_pks, vec![1, 2]);
        assert_eq!(p.assignment, vec![0, 1]);
        let back = position(&p, 1);
        assert!((back[0] - 1.0).abs() < 1e-3 && (back[2] - 3.0).abs() < 1e-3);
    }

    #[test]
    fn labels_prefer_distinctive_terms() {
        let texts: Vec<String> = [
            "borrow checker borrow",
            "borrow lifetimes checker",
            "async runtime tokio",
            "tokio async executor",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let clusters = label_clusters(&texts, &[0, 0, 1, 1], &[[0.0; 3]; 4]);
        assert!(clusters[0].terms.contains(&"borrow".to_string()));
        assert!(clusters[1].terms.contains(&"tokio".to_string()));
    }
}
