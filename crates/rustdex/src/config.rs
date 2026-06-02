//! Engine configuration persisted to `.rudex/config.toml`.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Embedding configuration.
    pub embedding: EmbeddingConfig,
    /// AI summarization configuration (deferred feature; stored for forward-compat).
    pub ai: AiConfig,
    /// Indexing behavior.
    pub index: IndexConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EmbeddingConfig {
    /// Backend: "hash" (offline, deterministic) or "fastembed" (semantic, needs model).
    pub backend: String,
    /// Model name when backend = "fastembed".
    pub model: String,
    /// Vector dimensionality.
    pub dim: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    /// Enable LLM summarization (deferred; default off).
    pub enabled: bool,
    /// Provider: "ollama" | "anthropic" | "openai".
    pub provider: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexConfig {
    /// Maximum file size (bytes) to index.
    pub max_file_size: u64,
    /// Whether to honor `.gitignore` in addition to `.rudexignore`.
    pub respect_gitignore: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            embedding: EmbeddingConfig::default(),
            ai: AiConfig::default(),
            index: IndexConfig::default(),
        }
    }
}

impl Default for EmbeddingConfig {
    fn default() -> Self {
        EmbeddingConfig {
            backend: "hash".into(),
            model: "BAAI/bge-small-en-v1.5".into(),
            dim: 384,
        }
    }
}

impl Default for AiConfig {
    fn default() -> Self {
        AiConfig {
            enabled: false,
            provider: "ollama".into(),
            model: "llama3.1".into(),
        }
    }
}

impl Default for IndexConfig {
    fn default() -> Self {
        IndexConfig {
            max_file_size: 1_500_000,
            respect_gitignore: true,
        }
    }
}

impl Config {
    pub fn load(path: impl AsRef<Path>) -> Result<Config> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading config {}", path.display()))?;
        let cfg: Config = toml::from_str(&text).context("parsing config.toml")?;
        Ok(cfg)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let text = toml::to_string_pretty(self).context("serializing config")?;
        std::fs::write(path.as_ref(), text)
            .with_context(|| format!("writing config {}", path.as_ref().display()))?;
        Ok(())
    }
}
