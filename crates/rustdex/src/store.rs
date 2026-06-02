//! SQLite-backed storage: the single source of truth for the index.

use crate::model::*;
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

pub const SCHEMA_VERSION: i64 = 1;

/// A node joined with its file metadata (for graph export / visualization).
#[derive(Debug, Clone)]
pub struct GraphNodeRow {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub qualified_name: String,
    pub lang: String,
    pub path: String,
    pub start_line: u32,
    pub summary: Option<String>,
}

pub struct Store {
    pub conn: Connection,
}

impl Store {
    /// Open (creating if missing) the database at `path` and ensure the schema exists.
    pub fn open(path: impl AsRef<Path>) -> Result<Store> {
        let conn = Connection::open(path.as_ref())
            .with_context(|| format!("opening db {}", path.as_ref().display()))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let store = Store { conn };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Store> {
        let conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let store = Store { conn };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS meta (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS files (
                id         INTEGER PRIMARY KEY,
                path       TEXT NOT NULL UNIQUE,
                lang       TEXT NOT NULL,
                hash       TEXT NOT NULL,
                size       INTEGER NOT NULL,
                mtime      INTEGER NOT NULL,
                summary    TEXT,
                indexed_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS nodes (
                id             INTEGER PRIMARY KEY,
                file_id        INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
                kind           TEXT NOT NULL,
                name           TEXT NOT NULL,
                qualified_name TEXT NOT NULL,
                signature      TEXT,
                doc            TEXT,
                start_line     INTEGER NOT NULL,
                end_line       INTEGER NOT NULL,
                byte_start     INTEGER NOT NULL,
                byte_end       INTEGER NOT NULL,
                content_hash   TEXT NOT NULL,
                summary        TEXT
            );

            CREATE TABLE IF NOT EXISTS edges (
                id     INTEGER PRIMARY KEY,
                src    INTEGER NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
                dst    INTEGER NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
                kind   TEXT NOT NULL,
                weight REAL NOT NULL DEFAULT 1.0,
                UNIQUE(src, dst, kind)
            );

            CREATE TABLE IF NOT EXISTS embeddings (
                node_id INTEGER PRIMARY KEY REFERENCES nodes(id) ON DELETE CASCADE,
                model   TEXT NOT NULL,
                dim     INTEGER NOT NULL,
                vector  BLOB NOT NULL
            );

            CREATE TABLE IF NOT EXISTS node_refs (
                id          INTEGER PRIMARY KEY,
                src         INTEGER NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
                kind        TEXT NOT NULL,
                target_name TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_refs_src ON node_refs(src);
            CREATE INDEX IF NOT EXISTS idx_refs_target ON node_refs(target_name);
            CREATE INDEX IF NOT EXISTS idx_nodes_file ON nodes(file_id);
            CREATE INDEX IF NOT EXISTS idx_nodes_qname ON nodes(qualified_name);
            CREATE INDEX IF NOT EXISTS idx_nodes_name ON nodes(name);
            CREATE INDEX IF NOT EXISTS idx_edges_src ON edges(src);
            CREATE INDEX IF NOT EXISTS idx_edges_dst ON edges(dst);

            -- Lexical (BM25) index over symbol text. rowid == nodes.id.
            CREATE VIRTUAL TABLE IF NOT EXISTS nodes_fts USING fts5(
                name, qualified_name, signature, doc,
                tokenize = 'unicode61'
            );
            "#,
        )?;
        self.set_meta("schema_version", &SCHEMA_VERSION.to_string())?;
        Ok(())
    }

    // ---- meta ----------------------------------------------------------

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta(key, value) VALUES(?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
                r.get::<_, String>(0)
            })
            .optional()?)
    }

    // ---- files ---------------------------------------------------------

    /// Look up a file's stored hash by path.
    pub fn file_hash(&self, path: &str) -> Result<Option<(i64, String)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, hash FROM files WHERE path = ?1",
                params![path],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?)
    }

    /// Insert or update a file row, returning its id.
    pub fn upsert_file(
        &self,
        path: &str,
        lang: &str,
        hash: &str,
        size: u64,
        mtime: i64,
        indexed_at: i64,
    ) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO files(path, lang, hash, size, mtime, indexed_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(path) DO UPDATE SET
                lang=excluded.lang, hash=excluded.hash, size=excluded.size,
                mtime=excluded.mtime, indexed_at=excluded.indexed_at",
            params![path, lang, hash, size as i64, mtime, indexed_at],
        )?;
        Ok(self
            .conn
            .query_row("SELECT id FROM files WHERE path = ?1", params![path], |r| {
                r.get(0)
            })?)
    }

    pub fn delete_file(&self, path: &str) -> Result<()> {
        // Keep the FTS index in sync first (not covered by FK cascade).
        self.conn.execute(
            "DELETE FROM nodes_fts WHERE rowid IN (
                 SELECT n.id FROM nodes n JOIN files f ON n.file_id = f.id WHERE f.path = ?1
             )",
            params![path],
        )?;
        // Node/edge/embedding rows cascade on file delete.
        self.conn
            .execute("DELETE FROM files WHERE path = ?1", params![path])?;
        Ok(())
    }

    /// Remove all nodes (and cascading edges/embeddings) belonging to a file,
    /// keeping the FTS index in sync.
    pub fn clear_file_nodes(&self, file_id: i64) -> Result<()> {
        self.conn.execute(
            "DELETE FROM nodes_fts WHERE rowid IN (SELECT id FROM nodes WHERE file_id = ?1)",
            params![file_id],
        )?;
        self.conn
            .execute("DELETE FROM nodes WHERE file_id = ?1", params![file_id])?;
        Ok(())
    }

    pub fn all_file_paths(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT path FROM files")?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    // ---- nodes ---------------------------------------------------------

    pub fn insert_node(&self, file_id: i64, s: &ParsedSymbol) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO nodes(file_id, kind, name, qualified_name, signature, doc,
                               start_line, end_line, byte_start, byte_end, content_hash)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                file_id,
                s.kind.as_str(),
                s.name,
                s.qualified_name,
                s.signature,
                s.doc,
                s.start_line,
                s.end_line,
                s.byte_start as i64,
                s.byte_end as i64,
                s.content_hash,
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        // Mirror into the lexical index (rowid == node id).
        self.conn.execute(
            "INSERT INTO nodes_fts(rowid, name, qualified_name, signature, doc)
             VALUES(?1, ?2, ?3, ?4, ?5)",
            params![
                id,
                s.name,
                s.qualified_name,
                s.signature.clone().unwrap_or_default(),
                s.doc.clone().unwrap_or_default()
            ],
        )?;
        Ok(id)
    }

    pub fn insert_ref(&self, src: i64, kind: EdgeKind, target_name: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO node_refs(src, kind, target_name) VALUES(?1,?2,?3)",
            params![src, kind.as_str(), target_name],
        )?;
        Ok(())
    }

    /// All unresolved references as (src_node_id, kind, target_name).
    pub fn all_refs(&self) -> Result<Vec<(i64, EdgeKind, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT src, kind, target_name FROM node_refs")?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    EdgeKind::from_str(&r.get::<_, String>(1)?).unwrap_or(EdgeKind::Calls),
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Delete all resolved edges so they can be rebuilt from node_refs.
    pub fn clear_resolved_edges(&self) -> Result<()> {
        self.conn.execute(
            "DELETE FROM edges WHERE kind != 'contains'",
            [],
        )?;
        Ok(())
    }

    pub fn insert_edge(&self, src: i64, dst: i64, kind: EdgeKind, weight: f32) -> Result<()> {
        self.conn.execute(
            "INSERT INTO edges(src, dst, kind, weight) VALUES(?1,?2,?3,?4)
             ON CONFLICT(src, dst, kind) DO UPDATE SET weight = excluded.weight",
            params![src, dst, kind.as_str(), weight],
        )?;
        Ok(())
    }

    /// All nodes, as lightweight (id, name, qualified_name, kind, file path) tuples.
    pub fn all_nodes(&self) -> Result<Vec<Node>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, file_id, kind, name, qualified_name, signature, doc,
                    start_line, end_line, byte_start, byte_end, content_hash, summary
             FROM nodes",
        )?;
        let rows = stmt
            .query_map([], Self::map_node)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn get_node(&self, id: i64) -> Result<Option<Node>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, file_id, kind, name, qualified_name, signature, doc,
                        start_line, end_line, byte_start, byte_end, content_hash, summary
                 FROM nodes WHERE id = ?1",
                params![id],
                Self::map_node,
            )
            .optional()?)
    }

    /// Find nodes by exact name or qualified_name.
    pub fn find_nodes_by_name(&self, name: &str) -> Result<Vec<Node>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, file_id, kind, name, qualified_name, signature, doc,
                    start_line, end_line, byte_start, byte_end, content_hash, summary
             FROM nodes WHERE name = ?1 OR qualified_name = ?1",
        )?;
        let rows = stmt
            .query_map(params![name], Self::map_node)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    fn map_node(r: &rusqlite::Row) -> rusqlite::Result<Node> {
        Ok(Node {
            id: r.get(0)?,
            file_id: r.get(1)?,
            kind: NodeKind::from_str(&r.get::<_, String>(2)?).unwrap_or(NodeKind::Function),
            name: r.get(3)?,
            qualified_name: r.get(4)?,
            signature: r.get(5)?,
            doc: r.get(6)?,
            start_line: r.get(7)?,
            end_line: r.get(8)?,
            byte_start: r.get::<_, i64>(9)? as usize,
            byte_end: r.get::<_, i64>(10)? as usize,
            content_hash: r.get(11)?,
            summary: r.get(12)?,
        })
    }

    /// Lightweight node rows joined with their file's language and path,
    /// used for graph export and the overview visualization.
    pub fn graph_nodes(&self) -> Result<Vec<GraphNodeRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT n.id, n.kind, n.name, n.qualified_name, f.lang, f.path,
                    n.start_line, n.summary
             FROM nodes n JOIN files f ON n.file_id = f.id",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(GraphNodeRow {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    name: r.get(2)?,
                    qualified_name: r.get(3)?,
                    lang: r.get(4)?,
                    path: r.get(5)?,
                    start_line: r.get(6)?,
                    summary: r.get(7)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    // ---- edges ---------------------------------------------------------

    pub fn all_edges(&self) -> Result<Vec<Edge>> {
        let mut stmt = self
            .conn
            .prepare("SELECT src, dst, kind, weight FROM edges")?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Edge {
                    src: r.get(0)?,
                    dst: r.get(1)?,
                    kind: EdgeKind::from_str(&r.get::<_, String>(2)?)
                        .unwrap_or(EdgeKind::References),
                    weight: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn neighbors(&self, node_id: i64, outgoing: bool) -> Result<Vec<(i64, EdgeKind)>> {
        let sql = if outgoing {
            "SELECT dst, kind FROM edges WHERE src = ?1"
        } else {
            "SELECT src, kind FROM edges WHERE dst = ?1"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt
            .query_map(params![node_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    EdgeKind::from_str(&r.get::<_, String>(1)?).unwrap_or(EdgeKind::References),
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    // ---- embeddings ----------------------------------------------------

    pub fn upsert_embedding(&self, node_id: i64, model: &str, vector: &[f32]) -> Result<()> {
        let bytes: Vec<u8> = vector.iter().flat_map(|f| f.to_le_bytes()).collect();
        self.conn.execute(
            "INSERT INTO embeddings(node_id, model, dim, vector) VALUES(?1,?2,?3,?4)
             ON CONFLICT(node_id) DO UPDATE SET model=excluded.model, dim=excluded.dim, vector=excluded.vector",
            params![node_id, model, vector.len() as i64, bytes],
        )?;
        Ok(())
    }

    /// Load all embeddings as (node_id, vector) pairs.
    pub fn all_embeddings(&self) -> Result<Vec<(i64, Vec<f32>)>> {
        let mut stmt = self.conn.prepare("SELECT node_id, vector FROM embeddings")?;
        let rows = stmt
            .query_map([], |r| {
                let id: i64 = r.get(0)?;
                let bytes: Vec<u8> = r.get(1)?;
                Ok((id, bytes_to_vec(&bytes)))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Nodes that do not yet have an embedding, with the text to embed.
    pub fn nodes_needing_embedding(&self) -> Result<Vec<(i64, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT n.id,
                    n.kind || ' ' || n.qualified_name || ' ' ||
                    COALESCE(n.signature,'') || ' ' || COALESCE(n.doc,'')
             FROM nodes n
             LEFT JOIN embeddings e ON e.node_id = n.id
             WHERE e.node_id IS NULL AND n.kind != 'file'",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// BM25 lexical search. `match_expr` must be a valid FTS5 MATCH expression.
    /// Returns (node_id, score) where a lower BM25 value is a better match;
    /// we negate it so a higher returned score is better.
    pub fn lexical_search(&self, match_expr: &str, k: usize) -> Result<Vec<(i64, f32)>> {
        let mut stmt = self.conn.prepare(
            "SELECT rowid, bm25(nodes_fts) FROM nodes_fts
             WHERE nodes_fts MATCH ?1 ORDER BY bm25(nodes_fts) LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![match_expr, k as i64], |r| {
                Ok((r.get::<_, i64>(0)?, -r.get::<_, f64>(1)? as f32))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    // ---- stats ---------------------------------------------------------

    pub fn count(&self, table: &str) -> Result<i64> {
        let sql = format!("SELECT COUNT(*) FROM {table}");
        Ok(self.conn.query_row(&sql, [], |r| r.get(0))?)
    }
}

fn bytes_to_vec(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}
