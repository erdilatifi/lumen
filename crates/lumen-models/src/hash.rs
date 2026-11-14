use lumen_core::Result;
use lumen_core::text::words;
use lumen_core::traits::{EmbedKind, Embedder, normalize};

pub struct HashEmbedder {
    dim: usize,
    id: String,
}

impl HashEmbedder {
    pub fn new(dim: usize) -> Self {
        Self {
            dim,
            id: format!("hash-{dim}"),
        }
    }

    fn add(&self, v: &mut [f32], feature: &str, weight: f32) {
        let h = fnv1a(feature.as_bytes());
        let sign = if h >> 63 == 1 { -1.0 } else { 1.0 };
        v[(h % self.dim as u64) as usize] += sign * weight;
    }

    fn vector(&self, text: &str) -> Vec<f32> {
        let mut v = vec![0.0; self.dim];
        let tokens: Vec<String> = words(text).collect();
        for (i, w) in tokens.iter().enumerate() {
            self.add(&mut v, w, 1.0);
            if let Some(next) = tokens.get(i + 1) {
                self.add(&mut v, &format!("{w} {next}"), 0.5);
            }
            let padded: Vec<char> = format!("^{w}$").chars().collect();
            for gram in padded.windows(3) {
                self.add(&mut v, &gram.iter().collect::<String>(), 0.25);
            }
        }
        normalize(&mut v);
        v
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, b| {
        (h ^ *b as u64).wrapping_mul(0x100000001b3)
    })
}

impl Embedder for HashEmbedder {
    fn id(&self) -> &str {
        &self.id
    }

    fn dim(&self) -> usize {
        self.dim
    }

    fn embed(&self, texts: &[String], _kind: EmbedKind) -> Result<Vec<Vec<f32>>> {
        Ok(texts.iter().map(|t| self.vector(t)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::traits::dot;

    #[test]
    fn similar_texts_score_higher() {
        let e = HashEmbedder::new(384);
        let v = e
            .embed(
                &[
                    "borrow checker rules".into(),
                    "rules of the borrow checker".into(),
                    "tokio runtime scheduler".into(),
                ],
                EmbedKind::Passage,
            )
            .unwrap();
        assert!(dot(&v[0], &v[1]) > dot(&v[0], &v[2]));
        assert!((dot(&v[0], &v[0]) - 1.0).abs() < 1e-5);
    }
}
