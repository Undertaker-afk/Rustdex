# Rustdex

A **Codebase Context Understanding Engine (CCUE)** written in Rust. Rustdex turns a
whole codebase into a queryable **knowledge graph + vector index**, kept up to date in
**realtime**, so AI agents (and humans) get fast, structured, semantic context.

It works like `git`: run `rustdex init` and it creates a `.rudex/` folder (all engine
state) and a `.rudexignore` file (same syntax as `.gitignore`). SQLite is the single
source of truth.

## Features

- **Multi-language parsing** via tree-sitter — Rust, Python, JavaScript, TypeScript/TSX,
  Go, Java, C, C++, C#, Ruby, PHP.
- **Knowledge graph** — every file, module, class, struct, enum, trait/interface,
  function and method becomes a node; `contains` and `calls` edges connect them.
- **Hybrid search** — semantic vector search (embeddings) fused with BM25 lexical search
  (SQLite FTS5) via Reciprocal Rank Fusion, with optional graph-neighbor expansion.
- **Realtime watcher** — a filesystem watcher incrementally re-indexes changed files and
  keeps SQLite + vectors + lexical index + graph + `overview.html` consistent.
- **Auto `overview.html`** — a self-contained, offline, force-directed graph view of the
  whole codebase (Obsidian-style), regenerated on every index.
- **SQLite-centric** — nodes, edges, embeddings, and the FTS index all live in one
  `.rudex/rustdex.db`; nothing else is required.

## Install / Build

```bash
cargo build --release
# binary: target/release/rustdex
```

The default embedding backend is an offline, deterministic **hash embedder** (no model
download, instant). To use real semantic embeddings (BAAI/bge-small-en-v1.5 via ONNX):

```bash
cargo build --release --features fastembed
# then set embedding.backend = "fastembed" in .rudex/config.toml
```

## Usage

```bash
rustdex init                       # create .rudex/ and .rudexignore
rustdex index [--full]             # index (incremental by default)
rustdex query "validate an order"  # hybrid semantic + lexical search
rustdex query "..." --graph --json # expand with graph neighbors, emit JSON
rustdex graph checkout --callees   # graph traversal
rustdex graph distance --depth 2   # N-hop neighborhood
rustdex export --format dot        # export graph (json | dot | html)
rustdex watch                      # realtime incremental indexing
rustdex status                     # index stats
```

Open `.rudex/overview.html` in any browser to explore the graph (zoom / pan / drag /
hover / filter).

## Architecture

A Cargo workspace: `rustdex` (library) + `rustdex-cli` (the `rustdex` binary). The
library is organized into focused modules:

| Module | Responsibility |
|--------|----------------|
| `store` | SQLite schema + DAO (files, nodes, edges, embeddings, FTS5) — source of truth |
| `discover` | gitignore-style file discovery + language detection |
| `lang` | per-language tree-sitter grammar + node-type mappings |
| `parse` | CST walker → symbols + `contains` + call references |
| `index` | discover → hash → parse (parallel) → persist → resolve edges → embed |
| `embed` | `Embedder` trait: `HashEmbedder` (default) + optional `FastEmbedEmbedder` |
| `query` | hybrid vector + BM25 search with RRF fusion |
| `graph` | petgraph model: callers / callees / neighborhood / export |
| `viz` | self-contained `overview.html` force-directed renderer |
| `watch` | notify-based realtime incremental re-index |

### Indexing pipeline

```
discover (ignore crate) → blake3 hash (skip unchanged) → tree-sitter parse (rayon)
  → persist nodes + contains edges + refs (transactional)
  → resolve refs → calls edges
  → embed new nodes (batched) → SQLite BLOBs
  → regenerate overview.html
```

## Roadmap

- **AI summarization** (`rustdex-ai`): bottom-up LLM summaries (Ollama / Anthropic /
  OpenAI), cached by content hash — schema fields and config are already in place.
- ANN index (usearch/HNSW) for very large repos; richer cross-file import resolution;
  `rustdex serve` (MCP/HTTP) for agents.

## Testing

```bash
cargo test            # unit + end-to-end integration tests
```

`sample-repo/` is a small multi-language fixture used to exercise the engine end-to-end.
