//! Hybrid semantic + lexical search with reciprocal-rank fusion (RRF).

use crate::embed::{self, cosine, make_embedder};
use crate::engine::Engine;
use crate::store::GraphNodeRow;
use anyhow::Result;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize)]
pub struct SearchResult {
    pub node_id: i64,
    pub kind: String,
    pub name: String,
    pub qualified_name: String,
    pub path: String,
    pub line: u32,
    pub score: f32,
    /// Why it matched: "vector", "lexical", "both", or "graph".
    pub via: String,
}

/// RRF constant: dampens the contribution of lower-ranked items.
const RRF_K: f32 = 60.0;

impl Engine {
    /// Hybrid search over the index. When `graph_expand` is true, the immediate
    /// graph neighbors of the top hits are appended for richer LLM context.
    pub fn search(&self, query: &str, k: usize, graph_expand: bool) -> Result<Vec<SearchResult>> {
        let pool = (k * 4).max(20);

        // ---- vector ranking ----
        let embedder = make_embedder(&self.config.embedding);
        let qvec = embedder.embed_one(query)?;
        let mut vec_scored: Vec<(i64, f32)> = self
            .store
            .all_embeddings()?
            .into_iter()
            .map(|(id, v)| (id, cosine(&qvec, &v)))
            .collect();
        vec_scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        vec_scored.truncate(pool);

        // ---- lexical ranking ----
        let match_expr = build_match_expr(query);
        let lex_scored = if match_expr.is_empty() {
            Vec::new()
        } else {
            match self.store.lexical_search(&match_expr, pool) {
                Ok(v) => v,
                Err(e) => {
                    tracing::warn!("lexical search failed: {e:#}");
                    Vec::new()
                }
            }
        };

        // ---- RRF fusion ----
        let mut fused: HashMap<i64, (f32, bool, bool)> = HashMap::new();
        for (rank, (id, _)) in vec_scored.iter().enumerate() {
            let e = fused.entry(*id).or_insert((0.0, false, false));
            e.0 += 1.0 / (RRF_K + rank as f32);
            e.1 = true;
        }
        for (rank, (id, _)) in lex_scored.iter().enumerate() {
            let e = fused.entry(*id).or_insert((0.0, false, false));
            e.0 += 1.0 / (RRF_K + rank as f32);
            e.2 = true;
        }

        let mut ranked: Vec<(i64, f32, bool, bool)> = fused
            .into_iter()
            .map(|(id, (s, v, l))| (id, s, v, l))
            .collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        ranked.truncate(k);

        // Node detail lookup.
        let detail: HashMap<i64, GraphNodeRow> = self
            .store
            .graph_nodes()?
            .into_iter()
            .map(|r| (r.id, r))
            .collect();

        let mut results = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (id, score, v, l) in &ranked {
            if let Some(r) = detail.get(id) {
                seen.insert(*id);
                results.push(to_result(
                    r,
                    *score,
                    match (v, l) {
                        (true, true) => "both",
                        (true, false) => "vector",
                        _ => "lexical",
                    },
                ));
            }
        }

        // Optional graph expansion of the top hits.
        if graph_expand && !results.is_empty() {
            let graph = self.graph()?;
            let seeds: Vec<String> = results.iter().take(3).map(|r| r.qualified_name.clone()).collect();
            for seed in seeds {
                for n in graph.neighborhood(&seed, 1) {
                    if seen.insert(n.id) {
                        results.push(SearchResult {
                            node_id: n.id,
                            kind: n.kind.clone(),
                            name: n.name.clone(),
                            qualified_name: n.qualified_name.clone(),
                            path: n.path.clone(),
                            line: n.start_line,
                            score: 0.0,
                            via: "graph".into(),
                        });
                    }
                }
            }
        }

        Ok(results)
    }
}

fn to_result(r: &GraphNodeRow, score: f32, via: &str) -> SearchResult {
    SearchResult {
        node_id: r.id,
        kind: r.kind.clone(),
        name: r.name.clone(),
        qualified_name: r.qualified_name.clone(),
        path: r.path.clone(),
        line: r.start_line,
        score,
        via: via.to_string(),
    }
}

/// Build an FTS5 MATCH expression from a free-text query: OR of quoted tokens.
fn build_match_expr(query: &str) -> String {
    let toks = embed::tokenize(query);
    let mut seen = std::collections::HashSet::new();
    let parts: Vec<String> = toks
        .into_iter()
        .filter(|t| seen.insert(t.clone()))
        .map(|t| format!("\"{}\"", t.replace('"', "")))
        .collect();
    parts.join(" OR ")
}
