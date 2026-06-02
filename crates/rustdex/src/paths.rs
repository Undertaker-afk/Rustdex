//! Filesystem layout for the `.rudex/` engine directory.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

pub const RUDEX_DIR: &str = ".rudex";
pub const RUDEX_IGNORE: &str = ".rudexignore";
pub const DB_FILE: &str = "rustdex.db";
pub const CONFIG_FILE: &str = "config.toml";
pub const OVERVIEW_FILE: &str = "overview.html";

/// Resolved paths for a Rustdex workspace rooted at `root`.
#[derive(Debug, Clone)]
pub struct RudexPaths {
    /// The project root (directory that contains `.rudex/`).
    pub root: PathBuf,
}

impl RudexPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Walk up from `start` looking for an existing `.rudex/` directory.
    pub fn discover(start: impl AsRef<Path>) -> Option<RudexPaths> {
        let mut cur = Some(start.as_ref().to_path_buf());
        while let Some(dir) = cur {
            if dir.join(RUDEX_DIR).is_dir() {
                return Some(RudexPaths::new(dir));
            }
            cur = dir.parent().map(|p| p.to_path_buf());
        }
        None
    }

    pub fn rudex_dir(&self) -> PathBuf {
        self.root.join(RUDEX_DIR)
    }
    pub fn ignore_file(&self) -> PathBuf {
        self.root.join(RUDEX_IGNORE)
    }
    pub fn db_path(&self) -> PathBuf {
        self.rudex_dir().join(DB_FILE)
    }
    pub fn config_path(&self) -> PathBuf {
        self.rudex_dir().join(CONFIG_FILE)
    }
    pub fn overview_path(&self) -> PathBuf {
        self.rudex_dir().join(OVERVIEW_FILE)
    }
    pub fn vectors_dir(&self) -> PathBuf {
        self.rudex_dir().join("vectors")
    }
    pub fn lexical_dir(&self) -> PathBuf {
        self.rudex_dir().join("lexical")
    }
    pub fn cache_dir(&self) -> PathBuf {
        self.rudex_dir().join("cache")
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.rudex_dir().join("logs")
    }

    /// Create the full `.rudex/` directory skeleton.
    pub fn create_skeleton(&self) -> Result<()> {
        for d in [
            self.rudex_dir(),
            self.vectors_dir(),
            self.lexical_dir(),
            self.cache_dir(),
            self.logs_dir(),
        ] {
            std::fs::create_dir_all(&d)
                .with_context(|| format!("creating directory {}", d.display()))?;
        }
        Ok(())
    }

    pub fn is_initialized(&self) -> bool {
        self.db_path().exists()
    }
}
