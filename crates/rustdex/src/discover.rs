//! File discovery honoring `.rudexignore` (+ `.gitignore`) and language detection.

use crate::paths::{RudexPaths, RUDEX_DIR, RUDEX_IGNORE};
use anyhow::Result;
use ignore::WalkBuilder;
use std::path::{Path, PathBuf};

/// A discovered, indexable source file.
#[derive(Debug, Clone)]
pub struct DiscoveredFile {
    pub abs_path: PathBuf,
    /// Path relative to the project root (stored in the DB).
    pub rel_path: String,
    pub lang: String,
    pub size: u64,
    pub mtime: i64,
}

/// Map a file extension to a Rustdex language id. Returns `None` for unsupported files.
pub fn lang_for_path(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "rs" => "rust",
        "py" | "pyi" => "python",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "ts" => "typescript",
        "tsx" => "tsx",
        "go" => "go",
        "java" => "java",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => "cpp",
        "cs" => "csharp",
        "rb" => "ruby",
        "php" => "php",
        _ => return None,
    })
}

/// Walk the project tree and return all indexable source files.
pub fn discover(paths: &RudexPaths, respect_gitignore: bool, max_size: u64) -> Result<Vec<DiscoveredFile>> {
    let mut builder = WalkBuilder::new(&paths.root);
    builder
        .standard_filters(false)
        .hidden(false)
        .git_ignore(respect_gitignore)
        .git_global(false)
        .git_exclude(respect_gitignore)
        .parents(false);

    // Always honor `.rudexignore` at the project root, gitignore-style.
    let ignore_file = paths.ignore_file();
    if ignore_file.exists() {
        builder.add_ignore(ignore_file);
    }

    // Built-in defaults so we never crawl into noise even without an ignore file.
    let mut overrides = ignore::overrides::OverrideBuilder::new(&paths.root);
    for pat in DEFAULT_IGNORES {
        overrides.add(&format!("!{pat}"))?;
    }
    builder.overrides(overrides.build()?);

    let mut out = Vec::new();
    for result in builder.build() {
        let entry = match result {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.path();
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        // Never index inside `.rudex/`.
        if path.components().any(|c| c.as_os_str() == RUDEX_DIR) {
            continue;
        }
        let Some(lang) = lang_for_path(path) else {
            continue;
        };
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.len() > max_size {
            continue;
        }
        let rel_path = path
            .strip_prefix(&paths.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        if rel_path == RUDEX_IGNORE {
            continue;
        }
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        out.push(DiscoveredFile {
            abs_path: path.to_path_buf(),
            rel_path,
            lang: lang.to_string(),
            size: meta.len(),
            mtime,
        });
    }
    Ok(out)
}

/// Default ignore globs applied even without a `.rudexignore` file.
pub const DEFAULT_IGNORES: &[&str] = &[
    "**/.git/**",
    "**/.rudex/**",
    "**/target/**",
    "**/node_modules/**",
    "**/dist/**",
    "**/build/**",
    "**/.venv/**",
    "**/venv/**",
    "**/__pycache__/**",
    "**/vendor/**",
];

/// The default `.rudexignore` content written by `init`.
pub const DEFAULT_RUDEXIGNORE: &str = "# Rustdex ignore file — gitignore syntax.\n\
# Paths matched here are excluded from indexing.\n\
\n\
/.git/\n\
/.rudex/\n\
/target/\n\
node_modules/\n\
dist/\n\
build/\n\
.venv/\n\
venv/\n\
__pycache__/\n\
*.min.js\n\
*.lock\n";
