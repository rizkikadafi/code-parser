use crate::typescript::types::TypeScriptNodeFqnMap;
use crate::typescript::types::{TypeScriptDefinitionType, TypeScriptFqn, TypeScriptFqnPart};
use crate::utils::{Range, node_to_range};

use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;
use smallvec::{SmallVec, smallvec};

type ScopeStack = SmallVec<[TypeScriptFqnPart; 8]>;
pub const TS_FQN_SEPARATOR: &str = "::";

/// FQN indexing and computation functionality for JS/TS
/// This handles the core logic for building FQN maps from AST traversal
/// Returns a tuple of (js_node_fqn_map) where:
/// - js_node_fqn_map: Maps byte ranges to (Node, FQN parts with metadata)
pub fn build_fqn_and_node_indices<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> TypeScriptNodeFqnMap<'a> {
    let mut node_fqn_map = FxHashMap::default();
    let mut current_scope: ScopeStack = smallvec![]; // Start with empty scope

    // Stack of nodes to process
    let mut stack: Vec<Option<Node<StrDoc<SupportLang>>>> = vec![];
    stack.push(Some(ast.root()));

    while let Some(node_option) = stack.pop() {
        if let Some(node) = node_option {
            let children: Vec<_> = node.children().collect();
            stack.reserve(children.len());

            if let Some(new_scope) = process_node(node, &mut current_scope, &mut node_fqn_map) {
                current_scope.push(new_scope);
                stack.push(None); // Sentinel indicating end of scope
            }

            // Push children in reverse order to maintain left-to-right traversal
            for child in children.into_iter().rev() {
                stack.push(Some(child));
            }
        } else {
            // Sentinel found - pop from scope stack
            current_scope.pop();
        }
    }

    node_fqn_map
}

/// Process a node and returns the FQN part if the node creates a scope
fn process_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    node_fqn_map: &mut TypeScriptNodeFqnMap<'a>,
) -> Option<TypeScriptFqnPart> {
    let node_kind = node.kind();

    match node_kind.as_ref() {
        // Handle anonymous classes with a name assignment E.g with `const foo = class {}`
        "class" => {
            if let Some(parent) = node.parent() {
                let parent_kind = parent.kind();
                let name_node = if parent_kind == "variable_declarator"
                    || parent_kind == "public_field_definition"
                {
                    parent.field("name")
                } else {
                    None
                };

                if let Some(name_node) = name_node {
                    let def_type =
                        TypeScriptDefinitionType::from_node_kind(node_kind.as_ref()).unwrap();
                    return handle_named_declaration(
                        &name_node,
                        &node,
                        def_type,
                        current_scope,
                        node_fqn_map,
                    );
                }
            }
        }

        // Handle named declarations E.g with `* {}`
        "class_declaration"
        | "method_definition"
        | "function_declaration"
        | "generator_function_declaration"
        | "enum_declaration" => {
            if let Some(name_node) = node.field("name") {
                // if name_node.kind() == "computed_property_name" {
                //     return None;
                // }
                let def_type =
                    TypeScriptDefinitionType::from_node_kind(node_kind.as_ref()).unwrap();
                return handle_named_declaration(
                    &name_node,
                    &node,
                    def_type,
                    current_scope,
                    node_fqn_map,
                );
            }
        }

        // Handle anonymous declarations with a name assignment E.g with `() => {}`
        "arrow_function" | "function_expression" | "generator_function" => {
            if let Some(parent) = node.parent() {
                let parent_kind = parent.kind();
                let name_node = if parent_kind == "variable_declarator"
                    || parent_kind == "public_field_definition"
                {
                    parent.field("name")
                } else {
                    None
                };
                if let Some(name_node) = name_node {
                    let def_type =
                        TypeScriptDefinitionType::from_node_kind(node_kind.as_ref()).unwrap();
                    return handle_named_declaration(
                        &name_node,
                        &parent,
                        def_type,
                        current_scope,
                        node_fqn_map,
                    );
                }
            }
        }

        // Capture type declarations
        "type_alias_declaration" | "interface_declaration" | "internal_module" => {
            if let Some(name_node) = node.field("name") {
                let def_type =
                    TypeScriptDefinitionType::from_node_kind(node_kind.as_ref()).unwrap();
                return handle_named_declaration(
                    &name_node,
                    &node,
                    def_type,
                    current_scope,
                    node_fqn_map,
                );
            }
        }

        "pair" => {
            // Handle object properties like { methodName: function() {} } or { methodName() {} }
            if let Some(key_node) = node.field("key") {
                if let Some(value_node) = node.field("value") {
                    let value_kind = value_node.kind();

                    // Handle arrow functions, function expressions, and method definitions as object properties
                    if matches!(
                        value_kind.as_ref(),
                        "arrow_function" | "function_expression" | "generator_function"
                    ) {
                        let def_type =
                            TypeScriptDefinitionType::from_node_kind(value_kind.as_ref()).unwrap();
                        return handle_named_declaration(
                            &key_node,
                            &node, // Use the pair node for full range
                            def_type,
                            current_scope,
                            node_fqn_map,
                        );
                    }
                }
            }
        }

        // // Handle variable declarator for named call expressions
        // "variable_declarator" => {
        //     // Check if the value is a call_expression
        //     if let Some(value_node) = node.field("value") {
        //         if value_node.kind().as_ref() == "call_expression" {
        //             // Get the variable name
        //             if let Some(name_node) = node.field("name") {
        //                 let var_name = name_node.text();
        //                 let mut fqn_parts = current_scope.to_owned();
        //                 let new_part = TypeScriptFqnPart::new(
        //                     TypeScriptDefinitionType::NamedCallExpression,
        //                     var_name.to_string(),
        //                     node_to_range(&name_node),
        //                 );
        //                 fqn_parts.push(new_part);
        //                 let name_range = node_to_range(&name_node);
        //                 let fqn = TypeScriptFqn::new(fqn_parts);
        //                 node_fqn_map.insert(name_range, (name_node.clone(), fqn));
        //             }
        //         }
        //     }
        // }

        // // FIXME: capture scope for imports properly
        // "import_statement"
        // | "shorthand_property_identifier_pattern"
        // | "pair_pattern"
        // | "await_expression" => {
        //     let fqn_parts = current_scope.clone();
        //     let fqn = TypeScriptFqn::new(fqn_parts);
        //     node_fqn_map.insert(node_to_range(&node), (node.clone(), fqn));
        // }
        _ => {}
    }

    None
}

fn compute_metadata<'a>(
    name_node: &Node<'a, StrDoc<SupportLang>>,
    definition_type: TypeScriptDefinitionType,
) -> Option<&'a str> {
    if definition_type == TypeScriptDefinitionType::Method {
        let parent = name_node.parent().unwrap();
        if parent.text().starts_with("get ") {
            // println!("Parent text: {:?}", parent.text());
            return Some("METHOD_GETTER");
        }
        if parent.text().starts_with("set ") {
            // println!("Parent text: {:?}", parent.text());
            return Some("METHOD_SETTER");
        }
    }
    None
}

/// Helper function to create and insert FQN parts for a named node
fn handle_named_declaration<'a>(
    name_node: &Node<'a, StrDoc<SupportLang>>,
    definition_node: &Node<'a, StrDoc<SupportLang>>,
    definition_type: TypeScriptDefinitionType,
    current_scope: &mut ScopeStack,
    node_fqn_map: &mut TypeScriptNodeFqnMap<'a>,
) -> Option<TypeScriptFqnPart> {
    let name = name_node.text();
    let mut fqn_parts = current_scope.to_owned();

    // TODO: Add metadata to FQNPart
    let _metadata = compute_metadata(name_node, definition_type);
    let new_part = TypeScriptFqnPart::new(
        definition_type,
        name.to_string(),
        node_to_range(definition_node),
    );

    fqn_parts.push(new_part.clone());

    let name_range = node_to_range(name_node);
    let fqn = TypeScriptFqn::new(fqn_parts);
    node_fqn_map.insert(name_range, (name_node.clone(), fqn));

    Some(new_part)
}

/// Converts a TypeScript FQN to a string by joining node names with '::'
pub fn typescript_fqn_to_string(fqn: &TypeScriptFqn) -> String {
    if fqn.is_empty() {
        return String::new();
    }
    fqn.as_ref()
        .iter()
        .map(|part| part.node_name.as_str())
        .collect::<Vec<_>>()
        .join(TS_FQN_SEPARATOR)
}

/// Find TypeScript FQN with metadata
pub fn find_typescript_fqn_for_node<'a>(
    range: &Range,
    node_fqn_map: &TypeScriptNodeFqnMap<'a>,
) -> Option<TypeScriptFqn> {
    node_fqn_map
        .get(range)
        .map(|(_, fqn_parts)| fqn_parts.clone())
}
