//! Top-level orchestration: ties paths, config, and the store together.

use crate::config::Config;
use crate::discover::DEFAULT_RUDEXIGNORE;
use crate::paths::RudexPaths;
use crate::store::{Store, SCHEMA_VERSION};
use crate::util::now_ts;
use anyhow::{bail, Context, Result};
use std::path::PathBuf;

pub struct Engine {
    pub paths: RudexPaths,
    pub config: Config,
    pub store: Store,
}

/// Summary statistics for `status`.
#[derive(Debug, Clone)]
pub struct Stats {
    pub root: PathBuf,
    pub schema_version: i64,
    pub files: i64,
    pub nodes: i64,
    pub edges: i64,
    pub embeddings: i64,
    pub last_index: Option<String>,
    pub embed_backend: String,
}

impl Engine {
    /// Initialize a new `.rudex/` workspace at `root`. Errors if already initialized.
    pub fn init(root: impl Into<PathBuf>, force: bool) -> Result<Engine> {
        let paths = RudexPaths::new(root);
        if paths.is_initialized() && !force {
            bail!(
                "Rustdex already initialized at {} (use --force to reinitialize)",
                paths.rudex_dir().display()
            );
        }
        paths.create_skeleton()?;

        // Write a default .rudexignore if one doesn't exist yet.
        let ignore_file = paths.ignore_file();
        if !ignore_file.exists() {
            std::fs::write(&ignore_file, DEFAULT_RUDEXIGNORE)
                .with_context(|| format!("writing {}", ignore_file.display()))?;
        }

        let config = Config::default();
        config.save(paths.config_path())?;

        let store = Store::open(paths.db_path())?;
        store.set_meta("created_at", &now_ts().to_string())?;
        store.set_meta("embed_backend", &config.embedding.backend)?;
        store.set_meta("embed_dim", &config.embedding.dim.to_string())?;

        Ok(Engine {
            paths,
            config,
            store,
        })
    }

    /// Open an existing workspace, discovering `.rudex/` from `start`.
    pub fn open(start: impl Into<PathBuf>) -> Result<Engine> {
        let start = start.into();
        let paths = RudexPaths::discover(&start).ok_or_else(|| {
            anyhow::anyhow!(
                "no .rudex/ found in {} or any parent (run `rustdex init`)",
                start.display()
            )
        })?;
        let config = Config::load(paths.config_path()).unwrap_or_default();
        let store = Store::open(paths.db_path())?;
        Ok(Engine {
            paths,
            config,
            store,
        })
    }

    pub fn stats(&self) -> Result<Stats> {
        Ok(Stats {
            root: self.paths.root.clone(),
            schema_version: self
                .store
                .get_meta("schema_version")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(SCHEMA_VERSION),
            files: self.store.count("files")?,
            nodes: self.store.count("nodes")?,
            edges: self.store.count("edges")?,
            embeddings: self.store.count("embeddings")?,
            last_index: self.store.get_meta("last_index")?,
            embed_backend: self
                .store
                .get_meta("embed_backend")?
                .unwrap_or_else(|| self.config.embedding.backend.clone()),
        })
    }
}
