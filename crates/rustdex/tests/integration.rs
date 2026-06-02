//! End-to-end tests for the Rustdex engine over a synthetic multi-language repo.

use rustdex::Engine;
use std::fs;
use std::path::Path;

fn write(root: &Path, rel: &str, content: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

fn sample_repo(root: &Path) {
    write(
        root,
        "orders.py",
        r#"
def validate_order(order):
    return len(order["items"]) > 0

def total_price(order):
    return sum(i["price"] for i in order["items"])

class OrderService:
    def checkout(self, order):
        if not validate_order(order):
            raise ValueError("empty")
        return total_price(order)
"#,
    );
    write(
        root,
        "geometry.rs",
        r#"
pub struct Point { pub x: f64, pub y: f64 }
impl Point {
    pub fn new(x: f64, y: f64) -> Point { Point { x, y } }
    pub fn distance(&self, o: &Point) -> f64 {
        let dx = self.x - o.x;
        (dx * dx).sqrt()
    }
}
pub fn pair_distance(a: &Point, b: &Point) -> f64 { a.distance(b) }
"#,
    );
}

#[test]
fn init_index_query_graph_overview() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    sample_repo(root);

    // init
    let mut engine = Engine::init(root, false).unwrap();
    assert!(root.join(".rudex").is_dir());
    assert!(root.join(".rudexignore").is_file());

    // index
    let report = engine.index(false).unwrap();
    assert_eq!(report.scanned, 2, "two source files");
    assert_eq!(report.changed, 2);
    assert!(report.nodes >= 7, "expected several symbols, got {}", report.nodes);

    let stats = engine.stats().unwrap();
    assert_eq!(stats.files, 2);
    assert!(stats.embeddings > 0, "embeddings should be populated");

    // overview.html generated
    assert!(root.join(".rudex/overview.html").is_file());
    let html = fs::read_to_string(root.join(".rudex/overview.html")).unwrap();
    assert!(html.contains("const DATA ="), "data must be inlined");
    assert!(html.contains("checkout"), "symbols must appear in viz data");

    // hybrid query
    let results = engine.search("validate the order before checkout", 5, false).unwrap();
    assert!(!results.is_empty());
    let names: Vec<&str> = results.iter().map(|r| r.name.as_str()).collect();
    assert!(
        names.contains(&"validate_order") || names.contains(&"checkout"),
        "expected order-related symbol in {names:?}"
    );

    // graph: checkout calls validate_order and total_price
    let graph = engine.graph().unwrap();
    let callees: Vec<String> = graph
        .callees("checkout")
        .iter()
        .map(|n| n.name.clone())
        .collect();
    assert!(callees.contains(&"validate_order".to_string()), "callees={callees:?}");
    assert!(callees.contains(&"total_price".to_string()), "callees={callees:?}");

    // cross-language: pair_distance calls distance
    let d_callers: Vec<String> = graph
        .callers("distance")
        .iter()
        .map(|n| n.name.clone())
        .collect();
    assert!(d_callers.contains(&"pair_distance".to_string()), "callers={d_callers:?}");
}

#[test]
fn incremental_reindex_detects_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    sample_repo(root);

    let mut engine = Engine::init(root, false).unwrap();
    engine.index(false).unwrap();

    // No changes → nothing reparsed.
    let again = engine.index(false).unwrap();
    assert_eq!(again.changed, 0, "unchanged repo should reparse nothing");

    // Add a new function; only that file should reparse and the symbol appear.
    write(
        root,
        "orders.py",
        "def shipping(order, rate):\n    return len(order[\"items\"]) * rate\n",
    );
    let after = engine.index(false).unwrap();
    assert_eq!(after.changed, 1);
    let results = engine.search("shipping", 3, false).unwrap();
    assert!(results.iter().any(|r| r.name == "shipping"));
}

#[test]
fn deletion_removes_nodes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    sample_repo(root);
    let mut engine = Engine::init(root, false).unwrap();
    engine.index(false).unwrap();
    let before = engine.stats().unwrap().files;
    assert_eq!(before, 2);

    fs::remove_file(root.join("geometry.rs")).unwrap();
    let report = engine.index(false).unwrap();
    assert_eq!(report.removed, 1);
    assert_eq!(engine.stats().unwrap().files, 1);
    // The removed file's symbols are gone.
    let graph = engine.graph().unwrap();
    assert!(graph.callers("distance").is_empty());
}
