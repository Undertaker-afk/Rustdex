//! The indexing pipeline: discover → hash → parse → persist → resolve edges.

use crate::discover::{self, DiscoveredFile};
use crate::engine::Engine;
use crate::model::EdgeKind;
use crate::parse::{self, ParseResult};
use crate::util::{hash_bytes, now_ts};
use anyhow::Result;
use rayon::prelude::*;
use std::collections::HashMap;

#[derive(Debug, Default, Clone)]
pub struct IndexReport {
    pub scanned: usize,
    pub changed: usize,
    pub removed: usize,
    pub nodes: usize,
    pub edges: usize,
}

/// A file that has been read and parsed off the main thread.
struct Prepared {
    file: DiscoveredFile,
    hash: String,
    parsed: ParseResult,
}

impl Engine {
    /// Run a full (or incremental) index over the workspace.
    /// When `full` is true, every file is reparsed regardless of hash.
    pub fn index(&mut self, full: bool) -> Result<IndexReport> {
        let cfg = self.config.clone();
        let discovered = discover::discover(
            &self.paths,
            cfg.index.respect_gitignore,
            cfg.index.max_file_size,
        )?;
        let mut report = IndexReport {
            scanned: discovered.len(),
            ..Default::default()
        };

        // Existing hashes for incremental skip.
        let mut existing: HashMap<String, String> = HashMap::new();
        for path in self.store.all_file_paths()? {
            if let Some((_, h)) = self.store.file_hash(&path)? {
                existing.insert(path, h);
            }
        }

        // Read + parse changed files in parallel (no DB access here).
        let prepared: Vec<Prepared> = discovered
            .par_iter()
            .filter_map(|f| {
                let bytes = std::fs::read(&f.abs_path).ok()?;
                let hash = hash_bytes(&bytes);
                if !full {
                    if let Some(old) = existing.get(&f.rel_path) {
                        if old == &hash {
                            return None; // unchanged
                        }
                    }
                }
                let parsed = parse::parse_source(&f.lang, &f.rel_path, &bytes)?;
                Some(Prepared {
                    file: f.clone(),
                    hash,
                    parsed,
                })
            })
            .collect();

        report.changed = prepared.len();

        // Persist sequentially inside one transaction.
        self.store.conn.execute_batch("BEGIN")?;
        let result = (|| -> Result<()> {
            for p in &prepared {
                self.persist_file(p, &mut report)?;
            }

            // Remove files that no longer exist on disk.
            let on_disk: std::collections::HashSet<&str> =
                discovered.iter().map(|f| f.rel_path.as_str()).collect();
            for path in self.store.all_file_paths()? {
                if !on_disk.contains(path.as_str()) {
                    self.store.delete_file(&path)?;
                    report.removed += 1;
                }
            }
            Ok(())
        })();
        match result {
            Ok(()) => self.store.conn.execute_batch("COMMIT")?,
            Err(e) => {
                let _ = self.store.conn.execute_batch("ROLLBACK");
                return Err(e);
            }
        }

        // Resolve textual references into edges (calls, etc.).
        report.edges = self.resolve_edges()?;

        // Embed any nodes that don't yet have a vector.
        self.embed_pending()?;

        self.store.set_meta("last_index", &now_ts().to_string())?;

        // Refresh the visualization so it always reflects the latest index.
        if let Err(e) = self.write_overview() {
            tracing::warn!("failed to write overview.html: {e:#}");
        }
        Ok(report)
    }

    /// Persist a single parsed file: file row, nodes, contains edges, refs.
    fn persist_file(&self, p: &Prepared, report: &mut IndexReport) -> Result<()> {
        let f = &p.file;
        // Replace any prior nodes for this file (cascades edges/refs/embeddings).
        if let Some((id, _)) = self.store.file_hash(&f.rel_path)? {
            self.store.clear_file_nodes(id)?;
        }
        let file_id =
            self.store
                .upsert_file(&f.rel_path, &f.lang, &p.hash, f.size, f.mtime, now_ts())?;

        // Insert symbols, recording symbol-index -> node-id.
        let mut ids: Vec<i64> = Vec::with_capacity(p.parsed.symbols.len());
        for sym in &p.parsed.symbols {
            let node_id = self.store.insert_node(file_id, sym)?;
            ids.push(node_id);
            report.nodes += 1;
        }
        // Contains edges + refs.
        for (i, sym) in p.parsed.symbols.iter().enumerate() {
            if let Some(parent) = sym.parent {
                self.store
                    .insert_edge(ids[parent], ids[i], EdgeKind::Contains, 1.0)?;
            }
            for r in &sym.refs {
                self.store.insert_ref(ids[i], r.kind, &r.target_name)?;
            }
        }
        Ok(())
    }

    /// Embed all nodes lacking a vector, in batches, into the store.
    fn embed_pending(&self) -> Result<()> {
        let todo = self.store.nodes_needing_embedding()?;
        if todo.is_empty() {
            return Ok(());
        }
        let embedder = crate::embed::make_embedder(&self.config.embedding);
        self.store.set_meta("embed_backend", embedder.name())?;
        self.store.set_meta("embed_dim", &embedder.dim().to_string())?;

        for chunk in todo.chunks(256) {
            let texts: Vec<String> = chunk.iter().map(|(_, t)| t.clone()).collect();
            let vectors = embedder.embed(&texts)?;
            self.store.conn.execute_batch("BEGIN")?;
            let res = (|| -> Result<()> {
                for ((id, _), v) in chunk.iter().zip(vectors.iter()) {
                    self.store.upsert_embedding(*id, embedder.name(), v)?;
                }
                Ok(())
            })();
            match res {
                Ok(()) => self.store.conn.execute_batch("COMMIT")?,
                Err(e) => {
                    let _ = self.store.conn.execute_batch("ROLLBACK");
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    /// Rebuild non-containment edges by matching reference names to node names.
    fn resolve_edges(&self) -> Result<usize> {
        self.store.clear_resolved_edges()?;
        let nodes = self.store.all_nodes()?;
        // name -> node ids (functions/methods are the interesting call targets).
        let mut by_name: HashMap<&str, Vec<i64>> = HashMap::new();
        for n in &nodes {
            by_name.entry(n.name.as_str()).or_default().push(n.id);
        }

        let refs = self.store.all_refs()?;
        let mut count = 0usize;
        self.store.conn.execute_batch("BEGIN")?;
        let res = (|| -> Result<()> {
            for (src, kind, target) in &refs {
                if let Some(targets) = by_name.get(target.as_str()) {
                    // Cap fan-out to avoid noise from very common names.
                    for dst in targets.iter().take(16) {
                        if *dst == *src {
                            continue;
                        }
                        self.store.insert_edge(*src, *dst, *kind, 1.0)?;
                        count += 1;
                    }
                }
            }
            Ok(())
        })();
        match res {
            Ok(()) => self.store.conn.execute_batch("COMMIT")?,
            Err(e) => {
                let _ = self.store.conn.execute_batch("ROLLBACK");
                return Err(e);
            }
        }
        Ok(count)
    }
}
