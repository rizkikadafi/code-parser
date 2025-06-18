use std::collections::HashMap;
use std::sync::Arc;

use ast_grep_core::{tree_sitter::StrDoc, AstGrep, Node};
use ast_grep_language::SupportLang;
use smallvec::{smallvec, SmallVec};

use crate::kotlin::types::{KotlinFqn, KotlinFqnMetadata, KotlinFqnPart, KotlinNodeFqnMap};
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

mod node_types {
    pub const CLASS: &str = "class";
    pub const OBJECT: &str = "object";
    pub const FUNCTION: &str = "function";
    pub const PROPERTY: &str = "property";
    pub const COMPANION_OBJECT: &str = "companion_object";
    pub const PACKAGE: &str = "package";
    pub const ENUM_ENTRY: &str = "enum_entry";
    pub const CLASS_PARAMETER: &str = "parameter";
    pub const CONSTRUCTOR: &str = "constructor";
}

/// Stack entry for iterative traversal
struct StackEntry<'a> {
    node: Node<'a, StrDoc<SupportLang>>,
    scope_depth: usize,
    is_exiting: bool, // is true when we're exiting the node
}

/// Use SmallVec for scope stack since Kotlin nesting is typically shallow
type ScopeStack = SmallVec<[KotlinFqnPart; 8]>;

/// Result of processing a node
struct FQNResult {
    creates_scope: bool,
    new_scope_part: Option<KotlinFqnPart>,
}

impl FQNResult {
    fn no_scope() -> Self {
        Self {
            creates_scope: false,
            new_scope_part: None,
        }
    }

    fn with_scope(scope_part: KotlinFqnPart) -> Self {
        Self {
            creates_scope: true,
            new_scope_part: Some(scope_part),
        }
    }
}

/// Store an FQN mapping for a node
fn store_fqn_mapping<'a>(
    name_node: Node<'a, StrDoc<SupportLang>>,
    fqn_parts: Vec<KotlinFqnPart>,
    node_fqn_map: &mut KotlinNodeFqnMap<'a>,
) {
    let name_range = node_to_range(&name_node);
    node_fqn_map.insert(name_range, (name_node, Arc::new(fqn_parts)));
}

/// Stores an FQN mapping for a node in the Kotlin AST.
///
/// Maps a name node to its full qualified name parts in the node-FQN mapping.
/// The mapping uses the node's range as the key and stores both the node and its FQN parts.
///
/// # Arguments
///
/// * `name_node` - AST node containing the definition name
/// * `fqn_parts` - Vector of FQN parts making up the full qualified name
/// * `node_fqn_map` - Map storing node-to-FQN mappings
fn get_node_information(node_kind: &str) -> Option<(String, &'static str, bool)> {
    match node_kind {
        "class_declaration" => Some((node_types::CLASS.to_string(), "type_identifier", true)),
        "object_declaration" => Some((node_types::OBJECT.to_string(), "type_identifier", true)),
        "function_declaration" => {
            Some((node_types::FUNCTION.to_string(), "simple_identifier", true))
        }
        "class_parameter" => Some((
            node_types::CLASS_PARAMETER.to_string(),
            "simple_identifier",
            false,
        )),
        "enum_entry" => Some((
            node_types::ENUM_ENTRY.to_string(),
            "simple_identifier",
            false,
        )),
        "property_declaration" => Some((
            node_types::PROPERTY.to_string(),
            "variable_declaration, simple_identifier",
            false,
        )),
        "companion_object" => Some((node_types::COMPANION_OBJECT.to_string(), "", true)),
        "primary_constructor" => Some((node_types::CONSTRUCTOR.to_string(), "", false)),
        "secondary_constructor" => Some((node_types::CONSTRUCTOR.to_string(), "", false)),
        _ => None,
    }
}

/// Returns the metadata for a node based on its type and children
fn get_node_metadata<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    node_type: &str,
) -> KotlinFqnMetadata {
    if node_type != node_types::FUNCTION && node_type != node_types::PROPERTY {
        return KotlinFqnMetadata::default();
    }

    if let Some(extension_receiver_type) = get_child_by_kind(node, "user_type") {
        return KotlinFqnMetadata::with_extension_receiver_type(
            extension_receiver_type.text().to_string(),
        );
    }

    KotlinFqnMetadata::default()
}

fn get_node_name<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    node_type: &str,
    path_to_name_node: &str,
) -> String {
    match node_type {
        node_types::COMPANION_OBJECT => "Companion".to_string(),
        node_types::CONSTRUCTOR => "<init>".to_string(),
        _ => get_child_by_kind(node, path_to_name_node)
            .map(|n| n.text().to_string())
            .unwrap_or_default(),
    }
}

fn process_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut KotlinNodeFqnMap<'a>,
) -> FQNResult {
    let (node_type, path_to_name_node, creates_scope) =
        match get_node_information(node.kind().as_ref()) {
            Some(information) => information,
            None => return FQNResult::no_scope(),
        };

    if node_type == node_types::PROPERTY {
        if let Some(multi_declaration_node) = get_child_by_kind(node, "multi_variable_declaration")
        {
            return process_multi_variable_declaration_node(
                node,
                &multi_declaration_node,
                current_scope,
                node_fqn_map,
            );
        }
    }

    let metadata = get_node_metadata(node, &node_type);
    let node_name = get_node_name(node, &node_type, path_to_name_node);

    let definition_node = if !path_to_name_node.is_empty() {
        get_child_by_kind(node, path_to_name_node)
    } else {
        Some(node.clone())
    };

    let mut fqn_parts = current_scope.iter().cloned().collect::<Vec<_>>();

    let fqn_part =
        KotlinFqnPart::with_metadata(node_type, node_name, node_to_range(node), metadata);

    fqn_parts.push(fqn_part.clone());

    if let Some(name_node) = definition_node {
        store_fqn_mapping(name_node, fqn_parts, node_fqn_map);
    }

    if creates_scope {
        FQNResult::with_scope(fqn_part)
    } else {
        FQNResult::no_scope()
    }
}

fn process_multi_variable_declaration_node<'a>(
    property_node: &Node<'a, StrDoc<SupportLang>>,
    multi_declaration_node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut KotlinNodeFqnMap<'a>,
) -> FQNResult {
    let children = get_children_by_kind(multi_declaration_node, "variable_declaration");

    for child in children {
        let metadata = get_node_metadata(property_node, node_types::PROPERTY);
        let node_name = get_node_name(&child, node_types::PROPERTY, "simple_identifier");

        let mut fqn_parts = current_scope.iter().cloned().collect::<Vec<_>>();
        let fqn_part = KotlinFqnPart::with_metadata(
            node_types::PROPERTY.to_string(),
            node_name,
            node_to_range(property_node),
            metadata,
        );
        fqn_parts.push(fqn_part);

        store_fqn_mapping(child, fqn_parts, node_fqn_map);
    }

    FQNResult::no_scope()
}

fn compute_fqns_and_index_iterative<'a>(
    root: Node<'a, StrDoc<SupportLang>>,
    node_fqn_map: &mut KotlinNodeFqnMap<'a>,
) {
    let mut current_scope: ScopeStack = smallvec![];

    // Use SmallVec for the traversal stack - most Kotlin files don't have deep nesting
    let mut stack: SmallVec<[StackEntry; 32]> = smallvec![StackEntry {
        node: root,
        scope_depth: 0,
        is_exiting: false,
    }];

    // Add the package name to the current scope if specified at the top level
    if let Some(package_declaration) =
        get_child_by_kind(&stack.last().unwrap().node, "package_header")
    {
        if let Some(package_name) = get_child_by_kind(&package_declaration, "identifier") {
            current_scope.push(KotlinFqnPart::new(
                node_types::PACKAGE.to_string(),
                package_name.text().to_string(),
                node_to_range(&package_name),
            ));
        }
    }

    while let Some(entry) = stack.pop() {
        let StackEntry {
            node,
            scope_depth,
            is_exiting,
        } = entry;

        if is_exiting {
            // Restore scope when exiting a node that created a new scope
            current_scope.truncate(scope_depth);
            continue;
        }

        // Process the node and determine if it creates a new scope
        let result = process_node(&node, &current_scope, node_fqn_map);

        // If this node creates a new scope, push an exit marker first
        if result.creates_scope {
            stack.push(StackEntry {
                node: node.clone(),
                scope_depth: current_scope.len(), // Store current depth for restoration
                is_exiting: true,
            });
        }

        // Collect children and push to stack in reverse order for correct left-to-right traversal
        let children: Vec<_> = node.children().collect();

        // Helps to avoid reallocations
        stack.reserve(children.len());

        // Push children in reverse order
        for child in children.into_iter().rev() {
            stack.push(StackEntry {
                node: child,
                scope_depth: current_scope.len(),
                is_exiting: false,
            });
        }

        // Update current scope if this node creates a new scope
        if result.creates_scope {
            if let Some(scope_part) = result.new_scope_part {
                current_scope.push(scope_part);
            }
        }
    }
}

/// Get a child node by following a path of node kinds
/// The path is specified as a comma-separated string of node kinds
fn get_child_by_kind<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    path_to_name_node: &str,
) -> Option<Node<'a, StrDoc<SupportLang>>> {
    let path_parts: Vec<&str> = path_to_name_node
        .split(',')
        .map(|part| part.trim())
        .collect();

    let mut current_node = Some(node.clone());

    for part in path_parts {
        current_node = current_node?
            .children()
            .find(|child| child.kind().as_ref() == part);
    }

    current_node
}

fn get_children_by_kind<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    node_name: &str,
) -> Vec<Node<'a, StrDoc<SupportLang>>> {
    node.children()
        .filter(|child| child.kind().as_ref() == node_name)
        .collect()
}

/// Build FQN and node indices by traversing the AST
/// This function handles the core logic of building FQNs for all nodes in the AST
pub fn build_fqn_and_node_indices<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> KotlinNodeFqnMap<'a> {
    let mut node_fqn_map = HashMap::default();

    compute_fqns_and_index_iterative(ast.root(), &mut node_fqn_map);

    node_fqn_map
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
        println!("found_fqns: {:?}", found_fqns);
        assert_eq!(found_fqns.len(), 9);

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
    fn test_includes_declarations_inside_functions() {
        let kotlin_code = r#"
        fun main() {
            val myProperty = 1;

            fun myMethod() {
                val myMethodProperty = 1;
            }

            class MyClass {
                val myClassProperty = 1;
            }

            println(myProperty)
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 6);

        assert!(found_fqns.contains(&"main".to_string()));
        assert!(found_fqns.contains(&"main.myProperty".to_string()));
        assert!(found_fqns.contains(&"main.myMethod".to_string()));
        assert!(found_fqns.contains(&"main.myMethod.myMethodProperty".to_string()));
        assert!(found_fqns.contains(&"main.MyClass".to_string()));
        assert!(found_fqns.contains(&"main.MyClass.myClassProperty".to_string()));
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
            .next()
            .unwrap()
            .1
             .1
            .first()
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

    #[test]
    fn object_declarations_are_included_in_fqn() {
        let kotlin_code = r#"
        object MyObject {
            fun myMethod() {
                println("Hello, World!")
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 2);

        assert!(found_fqns.contains(&"MyObject".to_string()));
        assert!(found_fqns.contains(&"MyObject.myMethod".to_string()));
    }

    #[test]
    fn annotation_classes_are_included_in_fqn() {
        let kotlin_code = r#"
        @Target(AnnotationTarget.CLASS)
        annotation class MyAnnotation(
            val myProperty: Int
        )

        @MyAnnotation(1)
        class MyClass {
            fun myMethod() {
                println("Hello, World!")
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 5);

        assert!(found_fqns.contains(&"MyAnnotation".to_string()));
        assert!(found_fqns.contains(&"MyAnnotation.myProperty".to_string()));
        assert!(found_fqns.contains(&"MyAnnotation.<init>".to_string()));
        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.myMethod".to_string()));
    }

    #[test]
    fn enum_entries_are_included_in_fqn() {
        let kotlin_code = r#"
        enum class MyEnum(val myProperty: Int) {
            ENTRY1(1),
            ENTRY2(2)
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 5);

        assert!(found_fqns.contains(&"MyEnum".to_string()));
        assert!(found_fqns.contains(&"MyEnum.<init>".to_string()));
        assert!(found_fqns.contains(&"MyEnum.myProperty".to_string()));
        assert!(found_fqns.contains(&"MyEnum.ENTRY1".to_string()));
        assert!(found_fqns.contains(&"MyEnum.ENTRY2".to_string()));
    }

    #[test]
    fn extension_properties_are_included_in_fqn() {
        let kotlin_code = r#"
        val String.count: Int
            get() = length
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let fqn_part = kotlin_node_fqn_map
            .iter()
            .next()
            .unwrap()
            .1
             .1
            .first()
            .unwrap();

        assert_eq!(fqn_part.node_name, "count");
        assert_eq!(
            fqn_part.metadata.as_ref().unwrap().receiver_type_reference,
            Some("String".to_string())
        );
    }

    #[test]
    fn destructuring_declarations_are_included_in_fqn() {
        let kotlin_code = r#"
        class MyClass {
            val (a, b) = Pair(1, 2)
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.a".to_string()));
        assert!(found_fqns.contains(&"MyClass.b".to_string()));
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
