//! Core domain types for the Rustdex knowledge graph.

use serde::{Deserialize, Serialize};
use std::fmt;

/// The kind of a graph node (a symbol or container in the codebase).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    File,
    Module,
    Class,
    Struct,
    Enum,
    Trait,
    Interface,
    Function,
    Method,
    Field,
    Import,
}

impl NodeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            NodeKind::File => "file",
            NodeKind::Module => "module",
            NodeKind::Class => "class",
            NodeKind::Struct => "struct",
            NodeKind::Enum => "enum",
            NodeKind::Trait => "trait",
            NodeKind::Interface => "interface",
            NodeKind::Function => "function",
            NodeKind::Method => "method",
            NodeKind::Field => "field",
            NodeKind::Import => "import",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        Some(match s {
            "file" => NodeKind::File,
            "module" => NodeKind::Module,
            "class" => NodeKind::Class,
            "struct" => NodeKind::Struct,
            "enum" => NodeKind::Enum,
            "trait" => NodeKind::Trait,
            "interface" => NodeKind::Interface,
            "function" => NodeKind::Function,
            "method" => NodeKind::Method,
            "field" => NodeKind::Field,
            "import" => NodeKind::Import,
            _ => return None,
        })
    }
}

impl fmt::Display for NodeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The kind of a directed edge between two nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    /// Structural containment: file -> class -> method.
    Contains,
    /// A calls B.
    Calls,
    /// A imports B (module/file level).
    Imports,
    /// A references B (use of an identifier).
    References,
    /// A inherits from B.
    Inherits,
    /// A implements trait/interface B.
    Implements,
}

impl EdgeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EdgeKind::Contains => "contains",
            EdgeKind::Calls => "calls",
            EdgeKind::Imports => "imports",
            EdgeKind::References => "references",
            EdgeKind::Inherits => "inherits",
            EdgeKind::Implements => "implements",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        Some(match s {
            "contains" => EdgeKind::Contains,
            "calls" => EdgeKind::Calls,
            "imports" => EdgeKind::Imports,
            "references" => EdgeKind::References,
            "inherits" => EdgeKind::Inherits,
            "implements" => EdgeKind::Implements,
            _ => return None,
        })
    }
}

/// A file record tracked by the index.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRecord {
    pub id: i64,
    pub path: String,
    pub lang: String,
    pub hash: String,
    pub size: u64,
    pub mtime: i64,
    pub summary: Option<String>,
    pub indexed_at: i64,
}

/// A symbol/container node in the graph.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub id: i64,
    pub file_id: i64,
    pub kind: NodeKind,
    pub name: String,
    pub qualified_name: String,
    pub signature: Option<String>,
    pub doc: Option<String>,
    pub start_line: u32,
    pub end_line: u32,
    pub byte_start: usize,
    pub byte_end: usize,
    pub content_hash: String,
    pub summary: Option<String>,
}

/// A symbol extracted by the parser, before it is assigned a database id.
#[derive(Debug, Clone)]
pub struct ParsedSymbol {
    pub kind: NodeKind,
    pub name: String,
    pub qualified_name: String,
    pub signature: Option<String>,
    pub doc: Option<String>,
    pub start_line: u32,
    pub end_line: u32,
    pub byte_start: usize,
    pub byte_end: usize,
    pub content_hash: String,
    /// Index into the parse result's symbol list of the parent (for contains edges).
    pub parent: Option<usize>,
    /// Raw textual references (callee names / imports) for later cross-file resolution.
    pub refs: Vec<RawRef>,
}

/// An unresolved reference captured during parsing.
#[derive(Debug, Clone)]
pub struct RawRef {
    pub kind: EdgeKind,
    pub target_name: String,
}

/// A directed edge.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Edge {
    pub src: i64,
    pub dst: i64,
    pub kind: EdgeKind,
    pub weight: f32,
}
