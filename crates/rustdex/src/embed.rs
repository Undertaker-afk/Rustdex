//! Embedding backends. Pluggable via the `Embedder` trait.
//!
//! - `HashEmbedder` (default): deterministic feature-hashing embedder. Offline,
//!   instant, dependency-free — ideal for tests/CI and for environments without
//!   model downloads.
//! - `FastEmbedEmbedder` (feature `fastembed`): real semantic embeddings via the
//!   `fastembed` crate (ONNX, e.g. BAAI/bge-small-en-v1.5, 384-dim).

use crate::config::EmbeddingConfig;
use anyhow::Result;

/// A backend that turns text into fixed-dimension vectors.
pub trait Embedder: Send + Sync {
    fn dim(&self) -> usize;
    fn name(&self) -> &str;
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>>;

    fn embed_one(&self, text: &str) -> Result<Vec<f32>> {
        Ok(self.embed(&[text.to_string()])?.pop().unwrap_or_default())
    }
}

/// Build the configured embedder. Falls back to the hash embedder when the
/// `fastembed` feature is disabled or the model cannot be loaded.
pub fn make_embedder(cfg: &EmbeddingConfig) -> Box<dyn Embedder> {
    #[cfg(feature = "fastembed")]
    if cfg.backend == "fastembed" {
        match FastEmbedEmbedder::new(&cfg.model) {
            Ok(e) => return Box::new(e),
            Err(err) => {
                tracing::warn!("fastembed unavailable ({err:#}); using hash embedder");
            }
        }
    }
    Box::new(HashEmbedder::new(cfg.dim))
}

/// Deterministic feature-hashing embedder (bag-of-tokens, signed, L2-normalized).
pub struct HashEmbedder {
    dim: usize,
}

impl HashEmbedder {
    pub fn new(dim: usize) -> Self {
        HashEmbedder {
            dim: dim.max(16),
        }
    }
}

impl Embedder for HashEmbedder {
    fn dim(&self) -> usize {
        self.dim
    }
    fn name(&self) -> &str {
        "hash"
    }
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        Ok(texts.iter().map(|t| embed_hash(t, self.dim)).collect())
    }
}

fn embed_hash(text: &str, dim: usize) -> Vec<f32> {
    let mut v = vec![0f32; dim];
    for tok in tokenize(text) {
        let h = fnv1a(tok.as_bytes());
        let idx = (h % dim as u64) as usize;
        let sign = if (h >> 33) & 1 == 0 { 1.0 } else { -1.0 };
        v[idx] += sign;
    }
    l2_normalize(&mut v);
    v
}

/// Tokenize text into lowercased word pieces, splitting identifiers on case and
/// underscores so that `OrderService` ~ `order service` ~ `order_service`.
pub fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            // camelCase boundary -> split.
            if ch.is_uppercase() && prev_lower && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            cur.push(ch.to_ascii_lowercase());
            prev_lower = ch.is_lowercase();
        } else {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out.retain(|t| t.len() >= 2);
    out
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn l2_normalize(v: &mut [f32]) {
    let norm: f32 = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1e-8 {
        for x in v.iter_mut() {
            *x /= norm;
        }
    }
}

/// Cosine similarity for (assumed) L2-normalized vectors.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    let mut dot = 0f32;
    for i in 0..n {
        dot += a[i] * b[i];
    }
    dot
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizer_splits_identifiers() {
        assert_eq!(tokenize("OrderService"), vec!["order", "service"]);
        assert_eq!(tokenize("total_price()"), vec!["total", "price"]);
        assert_eq!(tokenize("apply_tax to ORDER"), vec!["apply", "tax", "to", "order"]);
    }

    #[test]
    fn similar_text_has_higher_cosine() {
        let e = HashEmbedder::new(384);
        let a = e.embed_one("calculate order total price").unwrap();
        let b = e.embed_one("order total price calculation").unwrap();
        let c = e.embed_one("render html canvas pixels").unwrap();
        assert!(cosine(&a, &b) > cosine(&a, &c));
    }
}

#[cfg(feature = "fastembed")]
pub use fastembed_impl::FastEmbedEmbedder;

#[cfg(feature = "fastembed")]
mod fastembed_impl {
    use super::*;
    use fastembed::{EmbeddingModel, InitOptions, TextEmbedding};
    use std::sync::Mutex;

    pub struct FastEmbedEmbedder {
        model: Mutex<TextEmbedding>,
        dim: usize,
        name: String,
    }

    impl FastEmbedEmbedder {
        pub fn new(model_name: &str) -> Result<Self> {
            // Map a few common names; default to BGE small.
            let (model, dim) = match model_name {
                m if m.contains("bge-small") => (EmbeddingModel::BGESmallENV15, 384),
                m if m.contains("bge-base") => (EmbeddingModel::BGEBaseENV15, 768),
                m if m.contains("all-MiniLM") => (EmbeddingModel::AllMiniLML6V2, 384),
                _ => (EmbeddingModel::BGESmallENV15, 384),
            };
            let te = TextEmbedding::try_new(
                InitOptions::new(model).with_show_download_progress(false),
            )?;
            Ok(FastEmbedEmbedder {
                model: Mutex::new(te),
                dim,
                name: model_name.to_string(),
            })
        }
    }

    impl Embedder for FastEmbedEmbedder {
        fn dim(&self) -> usize {
            self.dim
        }
        fn name(&self) -> &str {
            &self.name
        }
        fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
            let docs: Vec<&str> = texts.iter().map(|s| s.as_str()).collect();
            let mut model = self.model.lock().unwrap();
            let mut out = model.embed(docs, None)?;
            for v in out.iter_mut() {
                l2_normalize(v);
            }
            Ok(out)
        }
    }
}
