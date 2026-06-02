//! Tree-sitter driven extraction of symbols and references from a source file.

use crate::lang;
use crate::model::{EdgeKind, NodeKind, ParsedSymbol, RawRef};
use crate::util::hash_bytes;
use tree_sitter::{Node, Parser};

/// The result of parsing a single file. `symbols[0]` is always the File node.
pub struct ParseResult {
    pub symbols: Vec<ParsedSymbol>,
}

/// Parse `source` (the raw file bytes) for the given language and relative path.
/// Returns `None` if the language is unsupported or the grammar fails to load.
pub fn parse_source(lang: &str, rel_path: &str, source: &[u8]) -> Option<ParseResult> {
    let language = lang::language(lang)?;
    let mut parser = Parser::new();
    parser.set_language(&language).ok()?;
    let tree = parser.parse(source, None)?;

    // Symbol 0 is the file container.
    let mut symbols = vec![ParsedSymbol {
        kind: NodeKind::File,
        name: rel_path.to_string(),
        qualified_name: rel_path.to_string(),
        signature: None,
        doc: None,
        start_line: 1,
        end_line: tree.root_node().end_position().row as u32 + 1,
        byte_start: 0,
        byte_end: source.len(),
        content_hash: hash_bytes(source),
        parent: None,
        refs: Vec::new(),
    }];

    let root = tree.root_node();
    let mut cursor = root.walk();
    walk(lang, source, &mut cursor, 0, 0, &mut symbols);
    Some(ParseResult { symbols })
}

/// Recursively walk the tree, creating symbols for definitions and attaching
/// call references to the nearest enclosing function/method (or the file).
fn walk(
    lang: &str,
    src: &[u8],
    cursor: &mut tree_sitter::TreeCursor,
    container: usize,
    enclosing_fn: usize,
    symbols: &mut Vec<ParsedSymbol>,
) {
    let node = cursor.node();
    let mut child_container = container;
    let mut child_fn = enclosing_fn;

    if let Some(kind) = lang::def_kind(lang, node.kind()) {
        if let Some(name) = node_name(node, lang, src) {
            let parent_qname = &symbols[container].qualified_name;
            let qualified_name = if container == 0 {
                format!("{}::{}", symbols[0].name, name)
            } else {
                format!("{parent_qname}::{name}")
            };
            let idx = symbols.len();
            symbols.push(ParsedSymbol {
                kind,
                name,
                qualified_name,
                signature: Some(signature(node, src)),
                doc: None,
                start_line: node.start_position().row as u32 + 1,
                end_line: node.end_position().row as u32 + 1,
                byte_start: node.start_byte(),
                byte_end: node.end_byte(),
                content_hash: hash_bytes(node_text(node, src).as_bytes()),
                parent: Some(container),
                refs: Vec::new(),
            });
            child_container = idx;
            if matches!(kind, NodeKind::Function | NodeKind::Method) {
                child_fn = idx;
            }
        }
    } else if lang::is_call_node(lang, node.kind()) {
        if let Some(callee) = callee_name(node, lang, src) {
            symbols[child_fn].refs.push(RawRef {
                kind: EdgeKind::Calls,
                target_name: callee,
            });
        }
    }

    if cursor.goto_first_child() {
        loop {
            walk(lang, src, cursor, child_container, child_fn, symbols);
            if !cursor.goto_next_sibling() {
                break;
            }
        }
        cursor.goto_parent();
    }
}

fn node_text(node: Node, src: &[u8]) -> String {
    String::from_utf8_lossy(&src[node.byte_range()]).into_owned()
}

/// First line of the node's text, trimmed and capped — used as a signature preview.
fn signature(node: Node, src: &[u8]) -> String {
    let text = node_text(node, src);
    let first = text.lines().next().unwrap_or("").trim();
    let first = first.trim_end_matches('{').trim();
    let mut s = first.to_string();
    if s.len() > 200 {
        s.truncate(200);
    }
    s
}

/// Extract the declared name of a definition node.
fn node_name(node: Node, lang: &str, src: &[u8]) -> Option<String> {
    // Most grammars expose a `name` field.
    if let Some(name_node) = node.child_by_field_name("name") {
        return Some(node_text(name_node, src).trim().to_string());
    }
    // C / C++ function definitions nest the name inside a declarator.
    if matches!(lang, "c" | "cpp") && node.kind() == "function_definition" {
        if let Some(decl) = node.child_by_field_name("declarator") {
            if let Some(id) = find_first_identifier(decl, src) {
                return Some(id);
            }
        }
    }
    // Go type_declaration → type_spec → name.
    if lang == "go" && node.kind() == "type_declaration" {
        let mut c = node.walk();
        for child in node.named_children(&mut c) {
            if child.kind() == "type_spec" {
                if let Some(n) = child.child_by_field_name("name") {
                    return Some(node_text(n, src).trim().to_string());
                }
            }
        }
    }
    // Fallback: first identifier-like descendant near the top.
    find_first_identifier(node, src)
}

/// Search the immediate subtree for the first identifier-like token.
fn find_first_identifier(node: Node, src: &[u8]) -> Option<String> {
    let mut cursor = node.walk();
    let mut stack: Vec<Node> = node.named_children(&mut cursor).collect();
    let mut i = 0;
    while i < stack.len() {
        let n = stack[i];
        i += 1;
        let k = n.kind();
        if k.ends_with("identifier") || k == "name" || k == "word" || k == "constant" {
            return Some(node_text(n, src).trim().to_string());
        }
        // Descend a bounded amount into declarators/qualified names.
        if k.contains("declarator") || k.contains("qualified") || k == "scoped_identifier" {
            let mut c2 = n.walk();
            for ch in n.named_children(&mut c2) {
                stack.push(ch);
            }
        }
    }
    None
}

/// Extract the simple callee name from a call node (last identifier segment).
fn callee_name(node: Node, lang: &str, src: &[u8]) -> Option<String> {
    let callee = lang::callee_field(lang)
        .and_then(|f| node.child_by_field_name(f))
        .or_else(|| node.named_child(0))?;
    last_identifier(callee, src)
}

/// Walk to the rightmost identifier in an expression (e.g. `a.b.c` → `c`).
fn last_identifier(node: Node, src: &[u8]) -> Option<String> {
    let k = node.kind();
    if k.ends_with("identifier") || k == "name" || k == "word" {
        return Some(node_text(node, src).trim().to_string());
    }
    // For member/field/attribute access, prefer the property/field child.
    for field in ["name", "property", "field", "right"] {
        if let Some(child) = node.child_by_field_name(field) {
            if let Some(id) = last_identifier(child, src) {
                return Some(id);
            }
        }
    }
    // Otherwise take the last named child that yields an identifier.
    let mut c = node.walk();
    let children: Vec<Node> = node.named_children(&mut c).collect();
    for child in children.into_iter().rev() {
        if let Some(id) = last_identifier(child, src) {
            return Some(id);
        }
    }
    None
}
