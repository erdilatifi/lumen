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

pub fn pca3(vectors: &[Vec<f32>]) -> Vec<[f32; 3]> {
    let n = vectors.len();
    if n == 0 {
        return Vec::new();
    }
    let dim = vectors[0].len();
    let mut mean = vec![0.0f32; dim];
    for v in vectors {
        mean.iter_mut().zip(v).for_each(|(m, x)| *m += x / n as f32);
    }
    let centered: Vec<Vec<f32>> = vectors
        .iter()
        .map(|v| v.iter().zip(&mean).map(|(x, m)| x - m).collect())
        .collect();
    let mut components: Vec<Vec<f32>> = Vec::new();
    for c in 0..3 {
        let mut axis: Vec<f32> = (0..dim)
            .map(|i| ((i * 7919 + c * 104729) % 1000) as f32 / 1000.0 - 0.5)
            .collect();
        normalize(&mut axis);
        for _ in 0..60 {
            let mut next = vec![0.0f32; dim];
            for row in &centered {
                let p = dot(row, &axis);
                next.iter_mut().zip(row).for_each(|(acc, x)| *acc += p * x);
            }
            for prev in &components {
                let p = dot(&next, prev);
                next.iter_mut().zip(prev).for_each(|(x, q)| *x -= p * q);
            }
            normalize(&mut next);
            axis = next;
        }
        components.push(axis);
    }
    centered
        .iter()
        .map(|row| {
            [
                dot(row, &components[0]),
                dot(row, &components[1]),
                dot(row, &components[2]),
            ]
        })
        .collect()
}

pub fn kmeans(vectors: &[Vec<f32>], k: usize, iterations: usize) -> Vec<usize> {
    let n = vectors.len();
    if n == 0 || k == 0 {
        return vec![0; n];
    }
    let k = k.min(n);
    let mut centroids: Vec<Vec<f32>> = (0..k).map(|i| vectors[i * n / k].clone()).collect();
    let mut assignment = vec![0usize; n];
    for _ in 0..iterations {
        for (i, v) in vectors.iter().enumerate() {
            assignment[i] = (0..k)
                .max_by(|&a, &b| dot(v, &centroids[a]).total_cmp(&dot(v, &centroids[b])))
                .unwrap_or(0);
        }
        let dim = vectors[0].len();
        let mut sums = vec![vec![0.0f32; dim]; k];
        let mut counts = vec![0usize; k];
        for (v, &c) in vectors.iter().zip(&assignment) {
            sums[c].iter_mut().zip(v).for_each(|(s, x)| *s += x);
            counts[c] += 1;
        }
        for c in 0..k {
            if counts[c] > 0 {
                normalize(&mut sums[c]);
                centroids[c] = std::mem::take(&mut sums[c]);
            }
        }
    }
    assignment
}

pub fn label_clusters(
    texts: &[String],
    assignment: &[usize],
    positions: &[[f32; 3]],
) -> Vec<Cluster> {
    let k = assignment.iter().copied().max().map_or(0, |m| m + 1);
    let mut global: HashMap<String, usize> = HashMap::new();
    let mut local: Vec<HashMap<String, usize>> = vec![HashMap::new(); k];
    let mut sizes = vec![0usize; k];
    let mut centroids = vec![[0.0f32; 3]; k];
    for ((text, &c), p) in texts.iter().zip(assignment).zip(positions) {
        sizes[c] += 1;
        for a in 0..3 {
            centroids[c][a] += p[a];
        }
        let mut seen: Vec<String> = content_words(text)
            .into_iter()
            .filter(|w| !w.chars().all(|c| c.is_numeric()))
            .collect();
        seen.sort();
        seen.dedup();
        for w in seen {
            *global.entry(w.clone()).or_default() += 1;
            *local[c].entry(w).or_default() += 1;
        }
    }
    let total = texts.len().max(1) as f32;
    (0..k)
        .filter(|&c| sizes[c] > 0)
        .map(|c| {
            let size = sizes[c] as f32;
            let mut terms: Vec<(f32, String)> = local[c]
                .iter()
                .filter(|(_, n)| **n >= 2 || sizes[c] < 4)
                .map(|(w, &n)| {
                    let in_cluster = n as f32 / size;
                    let overall = global[w] as f32 / total;
                    (in_cluster * (in_cluster / overall).ln().max(0.0), w.clone())
                })
                .collect();
            terms.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            let terms: Vec<String> = terms.into_iter().take(5).map(|t| t.1).collect();
            Cluster {
                id: c,
                label: terms
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" · "),
                terms,
                centroid: centroids[c].map(|x| x / size),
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
    let vectors: Vec<Vec<f32>> = items.iter().map(|i| i.1.clone()).collect();
    let texts: Vec<String> = items.iter().map(|i| i.2.clone()).collect();
    let positions = pca3(&vectors);
    let assignment = kmeans(&vectors, cluster_count(vectors.len()), 12);
    let clusters = label_clusters(&texts, &assignment, &positions);
    let points = items
        .iter()
        .zip(positions)
        .zip(&assignment)
        .map(|((i, p), &c)| (i.0, p, c as u16))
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
        let index = self.index(index_id).await?;
        let vectors = index.vector.vectors(MAX_POINTS).await?;
        let pks: Vec<u64> = vectors.iter().map(|(pk, _)| *pk).collect();
        let texts: HashMap<u64, String> = self
            .store
            .chunks_by_pks(&pks)?
            .into_iter()
            .map(|(pk, c)| (pk, format!("{} {}", c.heading_path.join(" "), c.text)))
            .collect();
        let items: Vec<(u64, Vec<f32>, String)> = vectors
            .into_iter()
            .filter_map(|(pk, v)| texts.get(&pk).map(|t| (pk, v, t.clone())))
            .collect();
        let id = index_id.to_string();
        let p = tokio::task::spawn_blocking(move || compute(&id, items))
            .await
            .map_err(|e| lumen_core::Error::Model(e.to_string()))??;
        self.store.put_projection(&p)?;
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
