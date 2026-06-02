//! In-memory code graph (petgraph) loaded from the store, plus traversals and export.

use crate::model::EdgeKind;
use crate::store::{GraphNodeRow, Store};
use anyhow::Result;
use petgraph::graph::NodeIndex;
use petgraph::stable_graph::StableDiGraph;
use petgraph::visit::{EdgeRef, IntoEdgeReferences};
use petgraph::Direction;
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Serialize)]
pub struct GraphNode {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub qualified_name: String,
    pub lang: String,
    pub path: String,
    pub start_line: u32,
    pub summary: Option<String>,
    /// Total degree (in + out), populated on load.
    pub degree: u32,
}

pub struct CodeGraph {
    pub g: StableDiGraph<GraphNode, EdgeKind>,
    by_name: HashMap<String, Vec<NodeIndex>>,
}

impl CodeGraph {
    /// Build the graph from the store.
    pub fn load(store: &Store) -> Result<CodeGraph> {
        let rows = store.graph_nodes()?;
        let edges = store.all_edges()?;

        let mut g = StableDiGraph::<GraphNode, EdgeKind>::new();
        let mut by_id = HashMap::new();
        let mut by_name: HashMap<String, Vec<NodeIndex>> = HashMap::new();

        for r in rows {
            let GraphNodeRow {
                id,
                kind,
                name,
                qualified_name,
                lang,
                path,
                start_line,
                summary,
            } = r;
            let idx = g.add_node(GraphNode {
                id,
                kind,
                name: name.clone(),
                qualified_name,
                lang,
                path,
                start_line,
                summary,
                degree: 0,
            });
            by_id.insert(id, idx);
            by_name.entry(name).or_default().push(idx);
        }

        for e in &edges {
            if let (Some(&s), Some(&d)) = (by_id.get(&e.src), by_id.get(&e.dst)) {
                g.add_edge(s, d, e.kind);
            }
        }

        // Populate degree.
        let indices: Vec<NodeIndex> = g.node_indices().collect();
        for idx in indices {
            let deg = (g.edges_directed(idx, Direction::Outgoing).count()
                + g.edges_directed(idx, Direction::Incoming).count()) as u32;
            g[idx].degree = deg;
        }

        Ok(CodeGraph { g, by_name })
    }

    pub fn node_count(&self) -> usize {
        self.g.node_count()
    }
    pub fn edge_count(&self) -> usize {
        self.g.edge_count()
    }

    fn resolve(&self, symbol: &str) -> Vec<NodeIndex> {
        // Match by exact name first, then by qualified_name suffix.
        if let Some(v) = self.by_name.get(symbol) {
            return v.clone();
        }
        self.g
            .node_indices()
            .filter(|&i| self.g[i].qualified_name == symbol || self.g[i].qualified_name.ends_with(&format!("::{symbol}")))
            .collect()
    }

    /// Direct callees (outgoing `calls` edges) of a symbol.
    pub fn callees(&self, symbol: &str) -> Vec<&GraphNode> {
        self.directed(symbol, Direction::Outgoing, Some(EdgeKind::Calls))
    }

    /// Direct callers (incoming `calls` edges) of a symbol.
    pub fn callers(&self, symbol: &str) -> Vec<&GraphNode> {
        self.directed(symbol, Direction::Incoming, Some(EdgeKind::Calls))
    }

    fn directed(&self, symbol: &str, dir: Direction, kind: Option<EdgeKind>) -> Vec<&GraphNode> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for start in self.resolve(symbol) {
            for edge in self.g.edges_directed(start, dir) {
                if let Some(k) = kind {
                    if *edge.weight() != k {
                        continue;
                    }
                }
                let other = if dir == Direction::Outgoing {
                    edge.target()
                } else {
                    edge.source()
                };
                if seen.insert(other) {
                    out.push(&self.g[other]);
                }
            }
        }
        out
    }

    /// All nodes within `depth` hops of the symbol (any edge direction/kind).
    pub fn neighborhood(&self, symbol: &str, depth: usize) -> Vec<&GraphNode> {
        let mut visited = HashSet::new();
        let mut queue: VecDeque<(NodeIndex, usize)> = VecDeque::new();
        for start in self.resolve(symbol) {
            if visited.insert(start) {
                queue.push_back((start, 0));
            }
        }
        let mut out = Vec::new();
        while let Some((idx, d)) = queue.pop_front() {
            out.push(&self.g[idx]);
            if d >= depth {
                continue;
            }
            for dir in [Direction::Outgoing, Direction::Incoming] {
                for n in self.g.neighbors_directed(idx, dir) {
                    if visited.insert(n) {
                        queue.push_back((n, d + 1));
                    }
                }
            }
        }
        out
    }

    /// Export the whole graph as a serializable structure (for JSON / viz).
    pub fn to_export(&self) -> GraphExport {
        let nodes: Vec<GraphNode> = self.g.node_weights().cloned().collect();
        let edges: Vec<ExportEdge> = self
            .g
            .edge_references()
            .map(|e| ExportEdge {
                source: self.g[e.source()].id,
                target: self.g[e.target()].id,
                kind: e.weight().as_str().to_string(),
            })
            .collect();
        GraphExport { nodes, edges }
    }

    /// Export as Graphviz DOT.
    pub fn to_dot(&self) -> String {
        let mut s = String::from("digraph rustdex {\n  node [shape=box];\n");
        for w in self.g.node_weights() {
            s.push_str(&format!("  n{} [label=\"{}\"];\n", w.id, escape(&w.name)));
        }
        for e in self.g.edge_references() {
            s.push_str(&format!(
                "  n{} -> n{} [label=\"{}\"];\n",
                self.g[e.source()].id,
                self.g[e.target()].id,
                e.weight().as_str()
            ));
        }
        s.push_str("}\n");
        s
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphExport {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<ExportEdge>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportEdge {
    pub source: i64,
    pub target: i64,
    pub kind: String,
}
