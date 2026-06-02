//! Rustdex — a Codebase Context Understanding Engine (CCUE).
//!
//! Turns a codebase into a queryable knowledge graph + vector index, kept up to
//! date in realtime. SQLite is the single source of truth.

pub mod config;
pub mod discover;
pub mod embed;
pub mod engine;
pub mod graph;
pub mod index;
pub mod lang;
pub mod model;
pub mod parse;
pub mod paths;
pub mod query;
pub mod store;
pub mod util;
pub mod viz;
pub mod watch;

pub use engine::{Engine, Stats};
pub use graph::CodeGraph;
pub use index::IndexReport;
pub use query::SearchResult;
