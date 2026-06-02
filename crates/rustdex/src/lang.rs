//! Per-language tree-sitter configuration: grammars and node-type mappings.

use crate::model::NodeKind;
use tree_sitter::Language;

/// Return the tree-sitter `Language` for a Rustdex language id.
pub fn language(lang: &str) -> Option<Language> {
    Some(match lang {
        "rust" => tree_sitter_rust::LANGUAGE.into(),
        "python" => tree_sitter_python::LANGUAGE.into(),
        "javascript" => tree_sitter_javascript::LANGUAGE.into(),
        "typescript" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        "tsx" => tree_sitter_typescript::LANGUAGE_TSX.into(),
        "go" => tree_sitter_go::LANGUAGE.into(),
        "java" => tree_sitter_java::LANGUAGE.into(),
        "c" => tree_sitter_c::LANGUAGE.into(),
        "cpp" => tree_sitter_cpp::LANGUAGE.into(),
        "csharp" => tree_sitter_c_sharp::LANGUAGE.into(),
        "ruby" => tree_sitter_ruby::LANGUAGE.into(),
        "php" => tree_sitter_php::LANGUAGE_PHP.into(),
        _ => return None,
    })
}

/// Is this language id supported by the parser?
pub fn is_supported(lang: &str) -> bool {
    language(lang).is_some()
}

/// Map a tree-sitter node type to the kind of definition it introduces, if any.
pub fn def_kind(lang: &str, node_type: &str) -> Option<NodeKind> {
    use NodeKind::*;
    let k = match lang {
        "rust" => match node_type {
            "function_item" => Function,
            "struct_item" => Struct,
            "enum_item" => Enum,
            "trait_item" => Trait,
            "mod_item" => Module,
            "union_item" => Struct,
            "macro_definition" => Function,
            _ => return None,
        },
        "python" => match node_type {
            "function_definition" => Function,
            "class_definition" => Class,
            _ => return None,
        },
        "javascript" => match node_type {
            "function_declaration" | "generator_function_declaration" => Function,
            "method_definition" => Method,
            "class_declaration" => Class,
            _ => return None,
        },
        "typescript" | "tsx" => match node_type {
            "function_declaration" | "generator_function_declaration" => Function,
            "method_definition" | "method_signature" => Method,
            "class_declaration" | "abstract_class_declaration" => Class,
            "interface_declaration" => Interface,
            "enum_declaration" => Enum,
            "type_alias_declaration" => Struct,
            _ => return None,
        },
        "go" => match node_type {
            "function_declaration" => Function,
            "method_declaration" => Method,
            "type_declaration" => Struct,
            _ => return None,
        },
        "java" => match node_type {
            "class_declaration" => Class,
            "interface_declaration" => Interface,
            "enum_declaration" => Enum,
            "method_declaration" => Method,
            "constructor_declaration" => Method,
            _ => return None,
        },
        "c" => match node_type {
            "function_definition" => Function,
            "struct_specifier" => Struct,
            "enum_specifier" => Enum,
            "union_specifier" => Struct,
            _ => return None,
        },
        "cpp" => match node_type {
            "function_definition" => Function,
            "struct_specifier" => Struct,
            "class_specifier" => Class,
            "enum_specifier" => Enum,
            "union_specifier" => Struct,
            "namespace_definition" => Module,
            _ => return None,
        },
        "csharp" => match node_type {
            "class_declaration" => Class,
            "interface_declaration" => Interface,
            "struct_declaration" => Struct,
            "enum_declaration" => Enum,
            "method_declaration" => Method,
            "constructor_declaration" => Method,
            "namespace_declaration" => Module,
            _ => return None,
        },
        "ruby" => match node_type {
            "method" | "singleton_method" => Method,
            "class" => Class,
            "module" => Module,
            _ => return None,
        },
        "php" => match node_type {
            "function_definition" => Function,
            "method_declaration" => Method,
            "class_declaration" => Class,
            "interface_declaration" => Interface,
            "trait_declaration" => Trait,
            "enum_declaration" => Enum,
            _ => return None,
        },
        _ => return None,
    };
    Some(k)
}

/// Tree-sitter node types that represent a function/method call for this language.
pub fn is_call_node(lang: &str, node_type: &str) -> bool {
    match lang {
        "rust" => matches!(node_type, "call_expression" | "macro_invocation"),
        "python" => node_type == "call",
        "javascript" | "typescript" | "tsx" => node_type == "call_expression",
        "go" => node_type == "call_expression",
        "java" => matches!(node_type, "method_invocation" | "object_creation_expression"),
        "c" | "cpp" => node_type == "call_expression",
        "csharp" => matches!(node_type, "invocation_expression" | "object_creation_expression"),
        "ruby" => matches!(node_type, "call" | "method_call"),
        "php" => matches!(
            node_type,
            "function_call_expression" | "member_call_expression" | "scoped_call_expression"
        ),
        _ => false,
    }
}

/// The field name that holds the callee within a call node, if the grammar uses one.
pub fn callee_field(lang: &str) -> Option<&'static str> {
    match lang {
        "rust" | "python" | "javascript" | "typescript" | "tsx" | "go" | "c" | "cpp" => {
            Some("function")
        }
        "java" => Some("name"),
        "csharp" => Some("function"),
        "ruby" => Some("method"),
        "php" => Some("function"),
        _ => None,
    }
}
