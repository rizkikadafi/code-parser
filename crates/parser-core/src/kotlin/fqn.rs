use std::collections::HashMap;
use std::sync::Arc;

use ast_grep_core::{tree_sitter::StrDoc, AstGrep, Node};
use ast_grep_language::SupportLang;

use crate::fqn::{FQNPart, Fqn};
use crate::utils::{Position, Range};

/// Helper function to convert a tree-sitter node to a Range
/// This extracts both line/column information and byte offsets
fn node_to_range(node: &Node<StrDoc<SupportLang>>) -> Range {
    let start_pos = node.start_pos();
    let end_pos = node.end_pos();
    let byte_range = node.range();

    Range::new(
        Position::new(start_pos.line(), start_pos.column(node)),
        Position::new(end_pos.line(), end_pos.column(node)),
        (byte_range.start, byte_range.end),
    )
}

/// Kotlin-specific metadata for FQN parts
/// Contains information about the AST node that created this FQN part
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KotlinFqnMetadata {
    /// Optional receiver type reference for extension functions
    pub receiver_type_reference: Option<String>,
}

impl KotlinFqnMetadata {
    pub fn new() -> Self {
        Self {
            receiver_type_reference: None,
        }
    }

    pub fn with_extension_receiver_type(extension_receiver_type: String) -> Self {
        Self {
            receiver_type_reference: Some(extension_receiver_type),
        }
    }
}

/// Kotlin-specific FQN part with metadata
pub type KotlinFqnPart = FQNPart<String, KotlinFqnMetadata>;

/// Kotlin-specific FQN with rich metadata
pub type KotlinFqn = Fqn<KotlinFqnPart>;

/// Maps node ranges to their corresponding AST nodes and FQN parts
pub type KotlinNodeFqnMap<'a> =
    HashMap<Range, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<KotlinFqnPart>>)>;

/// Build FQN and node indices by traversing the AST
/// This function handles the core logic of building FQNs for all nodes in the AST
pub fn build_fqn_and_node_indices<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> KotlinNodeFqnMap<'a> {
    let mut node_fqn_map = HashMap::default();
    let mut initial_scope: Vec<KotlinFqnPart> = Vec::new();

    if let Some(package_declaration) = get_children_by_kind(&ast.root(), "package_header") {
        if let Some(package_name) = get_children_by_kind(&package_declaration, "identifier") {
            initial_scope.push(KotlinFqnPart::new(
                "package".to_string(),
                package_name.text().to_string(),
                node_to_range(&package_name),
            ));

            node_fqn_map.insert(
                node_to_range(&package_name),
                (package_name.clone(), Arc::new(initial_scope.clone())),
            );
        }
    }

    compute_fqns_and_index_recursive(ast.root(), &mut initial_scope, &mut node_fqn_map);

    node_fqn_map
}

/// Recursively compute FQNs and build node indices
/// This function traverses the AST and builds FQNs for each node
fn compute_fqns_and_index_recursive<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut Vec<KotlinFqnPart>,
    node_fqn_map: &mut KotlinNodeFqnMap<'a>,
) {
    let (node_type, path_to_name_node, creates_scope) = match node.kind().as_ref() {
        "class_declaration" => ("class", "type_identifier", true),
        "function_declaration" => ("function", "simple_identifier", true),
        "variable_declaration" => ("property", "simple_identifier", false),
        "class_parameter" => ("parameter", "simple_identifier", false),
        "companion_object" => ("companion", "", true),
        "primary_constructor" => ("constructor", "", false),
        "secondary_constructor" => ("constructor", "", false),
        _ => return traverse_children(&node, current_scope, node_fqn_map),
    };

    // If the node is a property, function, or class declaration, and the last scope is a function, ignore it as it cannot be referenced outside of the function.
    if [
        "variable_declaration",
        "function_declaration",
        "class_declaration",
        "companion_object",
    ]
    .contains(&node.kind().as_ref())
    {
        if let Some(scope) = current_scope.last() {
            if scope.node_type.as_str() == "function" {
                return;
            }
        }
    }

    let range = node_to_range(&node);
    let mut metadata = KotlinFqnMetadata::new();

    // Check if the function is an extension function
    if node_type == "function" {
        if let Some(extension_receiver_type) = get_children_by_kind(&node, "user_type") {
            metadata = KotlinFqnMetadata::with_extension_receiver_type(
                extension_receiver_type.text().to_string(),
            );
        }
    }

    let name_node = if !path_to_name_node.is_empty() {
        get_children_by_kind(&node, path_to_name_node)
    } else {
        None
    };

    let node_name = match node_type {
        "companion" => "Companion".to_string(),
        "constructor" => "<init>".to_string(),
        _ => get_children_by_kind(&node, path_to_name_node)
            .map(|n| n.text().to_string())
            .unwrap_or_default(),
    };

    let mut fqn_parts = current_scope.clone();
    let name_range = name_node
        .map(|n| node_to_range(&n))
        .unwrap_or(range.clone());

    let fnq_part = KotlinFqnPart::with_metadata(
        node_type.to_string(),
        node_name.clone(),
        node_to_range(&node),
        metadata.clone(),
    );

    fqn_parts.push(fnq_part.clone());

    node_fqn_map.insert(name_range.clone(), (node.clone(), Arc::new(fqn_parts)));

    if creates_scope {
        current_scope.push(fnq_part.clone());
    }

    traverse_children(&node, current_scope, node_fqn_map);

    if creates_scope {
        current_scope.pop();
    }
}

/// Traverse all children of a node and compute their FQNs
fn traverse_children<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut Vec<KotlinFqnPart>,
    node_fqn_map: &mut KotlinNodeFqnMap<'a>,
) {
    for child in node.children() {
        compute_fqns_and_index_recursive(child, current_scope, node_fqn_map);
    }
}

/// Get a child node by following a path of node kinds
/// The path is specified as a comma-separated string of node kinds
fn get_children_by_kind<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    path_to_name_node: &str,
) -> Option<Node<'a, StrDoc<SupportLang>>> {
    let path_parts: Vec<&str> = path_to_name_node
        .split(',')
        .map(|part| part.trim())
        .collect();

    let mut current_node = Some(node.clone());

    for part in path_parts {
        current_node = current_node
            .unwrap()
            .children()
            .find(|child| child.kind().as_ref() == part);

        if current_node.is_none() {
            return None;
        }
    }

    current_node
}

/// Find FQN for a node by looking up its range in the FQN map
pub fn find_kotlin_fqn_for_node<'a>(
    range: Range,
    node_fqn_map: &KotlinNodeFqnMap<'a>,
) -> Option<KotlinFqn> {
    node_fqn_map
        .get(&range)
        .map(|(_name_node, fqn_parts_arc)| KotlinFqn {
            parts: Arc::clone(fqn_parts_arc),
        })
}

/// Convert a Kotlin FQN to its string representation
/// The parts are joined by '.' to form the full FQN string
pub fn kotlin_fqn_to_string(fqn: &KotlinFqn) -> String {
    fqn.parts
        .iter()
        .map(|part| part.node_name.clone())
        .collect::<Vec<_>>()
        .join(".")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};

    #[test]
    fn test_kotlin_code_outside_a_package() {
        let kotlin_code = r#"
        class MyClass {
            val myProperty = 1;

            fun myMethod() {
                println("Hello, World!")
            }
        }

        fun main() {
            MyClass().myMethod()
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 4);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.myProperty".to_string()));
        assert!(found_fqns.contains(&"MyClass.myMethod".to_string()));
        assert!(found_fqns.contains(&"main".to_string()));
    }

    #[test]
    fn test_kotlin_code_in_a_package() {
        let kotlin_code = r#"
        package com.example.test;

        const val MY_CONSTANT = 1;
        val myFileProperty = 2;

        class MyClass(
            val myConstructorProperty1: Int = 1,
            val myConstructorProperty2: Int
        ) {
            val myProperty = 1;

            fun myMethod() {
                println("Hello, World!")
            }
        }

        fun main() {
            MyClass().myMethod()
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 10);

        assert!(found_fqns.contains(&"com.example.test".to_string()));
        assert!(found_fqns.contains(&"com.example.test.MyClass".to_string()));
        assert!(found_fqns.contains(&"com.example.test.MyClass.<init>".to_string()));
        assert!(found_fqns.contains(&"com.example.test.MyClass.myConstructorProperty1".to_string()));
        assert!(found_fqns.contains(&"com.example.test.MyClass.myConstructorProperty2".to_string()));
        assert!(found_fqns.contains(&"com.example.test.MyClass.myProperty".to_string()));
        assert!(found_fqns.contains(&"com.example.test.MyClass.myMethod".to_string()));
        assert!(found_fqns.contains(&"com.example.test.main".to_string()));
        assert!(found_fqns.contains(&"com.example.test.MY_CONSTANT".to_string()));
        assert!(found_fqns.contains(&"com.example.test.myFileProperty".to_string()));
    }

    #[test]
    fn test_ignores_declarations_inside_functions() {
        let kotlin_code = r#"
        fun main() {
            val myProperty = 1;

            fun myMethod() {
                val myProperty = 1;
            }

            class MyClass {
                val myProperty = 1;
            }

            println(myProperty)
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 1);

        assert!(found_fqns.contains(&"main".to_string()));
    }

    #[test]
    fn test_extension_receiver_type_is_included_in_fqn() {
        let kotlin_code = r#"
        fun String.myExtensionMethod() {
            println("Hello, World!")
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let fqn_part = kotlin_node_fqn_map
            .iter()
            .nth(0)
            .unwrap()
            .1
             .1
            .iter()
            .nth(0)
            .unwrap();
        assert_eq!(fqn_part.node_name, "myExtensionMethod");
        assert_eq!(
            fqn_part.metadata.as_ref().unwrap().receiver_type_reference,
            Some("String".to_string())
        );
    }

    #[test]
    fn test_nested_classes_are_included_in_fqn() {
        let kotlin_code = r#"
        class MyClass {
            class MyNestedClass {
                fun myMethod() {
                    println("Hello, World!")
                }
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.MyNestedClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.MyNestedClass.myMethod".to_string()));
    }

    #[test]
    fn test_companion_objects_are_included_in_fqn() {
        let kotlin_code = r#"
        class MyClass {
            companion object {
                fun myMethod() {
                    println("Hello, World!")
                }
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.Companion".to_string()));
        assert!(found_fqns.contains(&"MyClass.Companion.myMethod".to_string()));
    }

    #[test]
    fn test_operator_functions_are_included_in_fqn() {
        let kotlin_code = r#"
        class MyClass {
            operator fun plus(other: MyClass) = MyClass()
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 2);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.plus".to_string()));
    }

    #[test]
    fn test_function_overloading_have_the_same_fqn() {
        let kotlin_code = r#"
        class MyClass {
            fun myMethod(a: Int) = 1
            fun myMethod(a: String) = 2
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.myMethod".to_string()));
    }

    #[test]
    fn test_secondary_constructors_are_included_in_fqn() {
        let kotlin_code = r#"
        class MyClass {
            constructor(a: Int) = This()
            constructor(a: String) = This()
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.<init>".to_string()));
    }

    #[test]
    fn test_handles_class_with_modifiers() {
        let kotlin_code = r#"
        data class MyClass(
            val myProperty: Int
        )
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.myProperty".to_string()));
        assert!(found_fqns.contains(&"MyClass.<init>".to_string()));
    }

    #[test]
    fn test_interface_definitions_are_included_in_fqn() {
        let kotlin_code = r#"
        interface Repository<T> {
            fun findById(id: String): T
            fun save(entity: T): T
        }

        class UserRepository : Repository<User> {
            override fun findById(id: String): User {
                return User(id)
            }

            override fun save(entity: User): User {
                return entity
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 6);

        assert!(found_fqns.contains(&"Repository".to_string()));
        assert!(found_fqns.contains(&"Repository.findById".to_string()));
        assert!(found_fqns.contains(&"Repository.save".to_string()));
        assert!(found_fqns.contains(&"UserRepository".to_string()));
        assert!(found_fqns.contains(&"UserRepository.findById".to_string()));
        assert!(found_fqns.contains(&"UserRepository.save".to_string()));
    }

    fn kotlin_fqn_map_to_string(node_fqn_map: &KotlinNodeFqnMap) -> Vec<String> {
        node_fqn_map
            .iter()
            .map(|(_, (_, fqn_parts))| {
                fqn_parts
                    .iter()
                    .map(|part| part.node_name.clone())
                    .collect::<Vec<String>>()
                    .join(".")
            })
            .collect()
    }
}
