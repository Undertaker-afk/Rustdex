//! Realtime filesystem watcher that keeps the index in sync incrementally.

use crate::discover::lang_for_path;
use crate::engine::Engine;
use crate::paths::RUDEX_DIR;
use anyhow::Result;
use notify_debouncer_mini::{new_debouncer, notify::RecursiveMode, DebounceEventResult};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

/// Watch the workspace root and re-index incrementally on relevant changes.
/// Runs until interrupted (Ctrl-C). Events inside `.rudex/` are ignored to
/// avoid a feedback loop with the engine's own writes.
pub fn watch(engine: &mut Engine, debounce_ms: u64) -> Result<()> {
    let root = engine.paths.root.clone();

    // Initial index so the graph is current before watching.
    let report = engine.index(false)?;
    println!(
        "Initial index: {} files, {} nodes, {} edges. Watching {} …",
        report.scanned,
        report.nodes,
        report.edges,
        root.display()
    );

    let (tx, rx) = mpsc::channel();
    let mut debouncer = new_debouncer(
        Duration::from_millis(debounce_ms),
        move |res: DebounceEventResult| {
            let _ = tx.send(res);
        },
    )?;
    debouncer
        .watcher()
        .watch(&root, RecursiveMode::Recursive)?;

    for res in rx {
        match res {
            Ok(events) => {
                let relevant = events.iter().any(|e| is_relevant(&e.path));
                if !relevant {
                    continue;
                }
                match engine.index(false) {
                    Ok(r) if r.changed > 0 || r.removed > 0 => {
                        println!(
                            "↻ reindexed: {} changed, {} removed → {} nodes, {} edges",
                            r.changed, r.removed, r.nodes, r.edges
                        );
                    }
                    Ok(_) => {}
                    Err(e) => eprintln!("reindex error: {e:#}"),
                }
            }
            Err(e) => eprintln!("watch error: {e:?}"),
        }
    }
    Ok(())
}

/// A change is relevant if it touches a supported source file outside `.rudex/`.
fn is_relevant(path: &Path) -> bool {
    if path.components().any(|c| c.as_os_str() == RUDEX_DIR) {
        return false;
    }
    // Deleted files won't have a detectable extension reliably, but most do;
    // accept any path with a supported source extension.
    lang_for_path(path).is_some()
}
