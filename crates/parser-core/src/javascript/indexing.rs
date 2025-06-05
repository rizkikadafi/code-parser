use crate::utils::{Position, Range};
use ast_grep_core::{AstGrep, Node, StrDoc};
use ast_grep_language::SupportLang;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

// Import ByteRange type alias

/// Helper function to compare two Positions.
/// Copied from assignment_tracer.rs - consider centralizing or re-exporting.
pub fn compare_positions(p1: &Position, p2: &Position) -> Ordering {
    p1.line
        .cmp(&p2.line)
        .then_with(|| p1.column.cmp(&p2.column))
}

/// Checks if a Position is within a Range.
/// Copied from assignment_tracer.rs - consider centralizing.
pub fn is_pos_in_range(pos: &Position, range: &Range) -> bool {
    let starts_before_or_eq = compare_positions(&range.start, pos) != Ordering::Greater;
    let ends_after_or_eq = compare_positions(&range.end, pos) != Ordering::Less;
    starts_before_or_eq && ends_after_or_eq
}

// --- AST Node Index --- ///

pub type ByteRange = (usize, usize);

/// Provides fast O(1) lookup of AST nodes by their byte range.
/// Constructed from a reference to a pre-built HashMap.
#[derive(Clone, Copy)]
pub struct NodeIndex<'a>(pub &'a HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>);

impl<'a> NodeIndex<'a> {
    /// Creates a new NodeIndex view over a pre-populated map reference.
    pub fn new_ref(map: &'a HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>) -> Self {
        Self(map)
    }

    /// Gets a node by its exact byte range.
    #[inline]
    pub fn get(&self, range: ByteRange) -> Option<Node<'a, StrDoc<SupportLang>>> {
        // Access map via self.0
        self.0.get(&range).cloned()
    }
}


// UTILS
//Clean up source path by removing quotes
pub fn clean_source_path(raw_source: &str) -> String {
    raw_source.trim_matches(|c| c == '"' || c == '\'' || c == '`').to_string()
}

/// Builds the NodeIndex map and the FQN map by traversing the AST.
pub fn build_fqn_and_node_indices<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> (
    HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>, // node_fqn_map
    HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>, // node_index_map (raw map)
) {
    let mut node_fqn_map: HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)> =
        HashMap::new();
    let mut node_index_map: HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>> = HashMap::new();
    let mut initial_scope: Vec<String> = Vec::new(); // Start with an empty mutable scope

    // Perform the combined DFS pass using the helper
    compute_fqns_and_index_recursive(
        ast.root(),
        &mut initial_scope,
        &mut node_fqn_map,
        &mut node_index_map,
    );

    (node_fqn_map, node_index_map)
}

/// Helper function for recursive DFS to compute FQNs and populate NodeIndex map.
/// Correctly handles scope push/pop and uses Arc for FQN parts.
fn compute_fqns_and_index_recursive<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut Vec<String>, // Mutable scope stack
    // Map: (start_byte, end_byte) -> (Cloned Node, Arc<Vec<String>>) for FQNs
    node_fqn_map: &mut HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    // Map: (start_byte, end_byte) -> Cloned Node for NodeIndex
    node_index_map: &mut HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    let node_range = (node.range().start, node.range().end);
    node_index_map.insert(node_range, node.clone());

    let node_kind = node.kind();
    let mut is_new_scope = false;
    let mut name_for_scope: Option<String> = None;

    // --- Handle Import Statements ---
    handle_import_fqns(node.clone(), node_fqn_map, node_index_map);

    // --- 1. Check if this node defines a new scope (class or module) ---
    // node_kind == "class" || node_kind == "module"
    if node_kind == "class_declaration" {
        if let Some(name_node) = node.field("name") {
            let name = name_node.text().to_string();
            name_for_scope = Some(name.clone());
            is_new_scope = true;

            let mut fqn_parts = current_scope.clone();
            fqn_parts.push(name.clone());
            let name_range = (name_node.range().start, name_node.range().end);
            // Log class/module name node range specifically
            node_index_map
                .entry(name_range)
                .or_insert_with(|| name_node.clone());
            node_fqn_map.insert(name_range, (name_node.clone(), Arc::new(fqn_parts)));
        }
    }

    // --- 2. Check if this node is a method definition name ---
    let parent_opt = node.parent();
    if let Some(parent) = parent_opt {
        let parent_kind = parent.kind();
        
        // Handle standard functions or methods
        if (parent_kind == "function_declaration" || parent_kind == "method_definition")
            && parent
                .field("name")
                .is_some_and(|n| n.node_id() == node.node_id())
        {
            let method_name = node.text().to_string();
            // Log func/method name node range specifically
            let mut fqn_parts: Vec<String> = current_scope.clone();
            fqn_parts.push(method_name.clone()); // Add method name itself
            node_fqn_map.insert(node_range, (node.clone(), Arc::new(fqn_parts)));
        }
        
        // Note: Arrow functions will not be handled in phase one. 
        // Handle arrow function: curr_node == "arrow_function" + parent in (field_definition, pair)
        // if node_kind == "arrow_function" {
        //     if parent_kind == "field_definition" {
        //         // Q: Will the name node position always be the 0th child of the parent?
        //         if let Some(field_name_node) = parent.child(0) {
        //             // Note: this is the "property_identifier" node
        //             let property_identifier_name = field_name_node.text().to_string();
        //             let mut fqn_parts: Vec<String> = current_scope.clone();
        //             fqn_parts.push(property_identifier_name.clone()); // Add method name itself
        //             node_fqn_map.insert(node_range, (node.clone(), Arc::new(fqn_parts)));
        //             // println!("arrow_function -> field_definition {:?}", field_name)
        //         }
        //     } else if parent_kind == "pair" {
        //         // TODO: need to walk back up to variable_declarator, but this might conflict the current_scope
        //         if let Some(field_name_node) = parent.child(0) {
        //             // Note: this is the "property_identifier" node
        //             let property_identifier_name = field_name_node.text().to_string();
        //             let mut fqn_parts: Vec<String> = current_scope.clone();
        //             fqn_parts.push(property_identifier_name.clone()); // Add method name itself
        //             node_fqn_map.insert(node_range, (node.clone(), Arc::new(fqn_parts)));
        //             // println!("pair -> arrow_function -> field_definition {:?}", property_identifier_name)
        //         }
        //     }
        // }
    }

    // --- 3. Push scope name *before* recursing children if this node is a class/module ---
    if is_new_scope {
        if let Some(name) = name_for_scope {
            current_scope.push(name);
        }
    }

    // --- 4. Recurse ---
    for child in node.children() {
        // Pass both maps down
        compute_fqns_and_index_recursive(child, current_scope, node_fqn_map, node_index_map);
    }

    // --- 5. Pop scope name *after* recursing children if this node defined a new scope ---
    if is_new_scope {
        current_scope.pop();
    }
}


/// Handle various import patterns and build FQNs for imported identifiers
pub fn handle_import_fqns<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    node_fqn_map: &mut HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    node_index_map: &mut HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    let node_kind = node.kind();

    match node_kind.as_ref() {
        // Handle import statements
        "import_statement" => {
            if let Some(source_node) = node.field("source") {
                let source_path = clean_source_path(source_node.text().into_owned().as_str());
                
                // Handle different import clause types
                if let Some(import_clause) = node.children().find(|n| n.kind() == "import_clause") {
                    handle_import_clause(import_clause, &source_path, node_fqn_map, node_index_map);
                } else {
                    // Side effect import: import 'module'
                    let fqn_parts = vec!["@import".to_string(), source_path.clone()];
                    let source_range = (source_node.range().start, source_node.range().end);
                    node_fqn_map.insert(source_range, (source_node.clone(), Arc::new(fqn_parts)));
                }
            }
        },
        
        // Handle require() calls in variable declarations
        "variable_declarator" => {
            handle_require_declarator(node, node_fqn_map, node_index_map);
        },
        
        // Handle standalone require() calls
        "call_expression" => {
            if let Some(function_node) = node.field("function") {
                if function_node.text() == "require" {
                    if let Some(args_node) = node.field("arguments") {
                        if let Some(source_node) = args_node.children().find(|n| n.kind() == "string") {
                            let source_path = clean_source_path(source_node.text().into_owned().as_str());
                            let fqn_parts = vec!["@require".to_string(), source_path];
                            let source_range = (source_node.range().start, source_node.range().end);
                            node_fqn_map.insert(source_range, (source_node.clone(), Arc::new(fqn_parts)));
                        }
                    }
                }
            }
        },
        
        _ => {}
    }
}

/// Handle import clause (named imports, default imports, namespace imports)
pub fn handle_import_clause<'a>(
    import_clause: Node<'a, StrDoc<SupportLang>>,
    source_path: &str,
    node_fqn_map: &mut HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    node_index_map: &mut HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    for child in import_clause.children() {
        match child.kind().as_ref() {
            // Default import: import DEFAULT from 'source'
            "identifier" => {
                let import_name = child.text().to_string();
                let fqn_parts = vec!["@import".to_string(), source_path.to_string(), "@default".to_string(), import_name];
                let name_range = (child.range().start, child.range().end);
                node_fqn_map.insert(name_range, (child.clone(), Arc::new(fqn_parts)));
            },
            
            // Named imports: import { name1, name2 as alias } from 'source'
            "named_imports" => {
                handle_named_imports(child, source_path, node_fqn_map, node_index_map);
            },
            
            // Namespace import: import * as ns from 'source'
            "namespace_import" => {
                if let Some(identifier) = child.children().find(|n| n.kind() == "identifier") {
                    let namespace_name = identifier.text().to_string();
                    let fqn_parts = vec!["@import".to_string(), source_path.to_string(), "@namespace".to_string(), namespace_name];
                    let name_range = (identifier.range().start, identifier.range().end);
                    node_fqn_map.insert(name_range, (identifier.clone(), Arc::new(fqn_parts)));
                }
            },
            
            _ => {}
        }
    }
}

/// Handle named imports within import statement
fn handle_named_imports<'a>(
    named_imports: Node<'a, StrDoc<SupportLang>>,
    source_path: &str,
    node_fqn_map: &mut HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    node_index_map: &mut HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    for child in named_imports.children() {
        if child.kind() == "import_specifier" {
            // Check if it has an alias
            if let Some(alias_node) = child.field("alias") {
                // Aliased import: import { original as alias } from 'source'
                if let Some(name_node) = child.field("name") {
                    let original_name = name_node.text().to_string();
                    let alias_name = alias_node.text().to_string();
                    let fqn_parts = vec!["@import".to_string(), source_path.to_string(), original_name, "@as".to_string(), alias_name];
                    let alias_range = (alias_node.range().start, alias_node.range().end);
                    node_fqn_map.insert(alias_range, (alias_node.clone(), Arc::new(fqn_parts)));
                }
            } else if let Some(name_node) = child.field("name") {
                // Regular named import: import { name } from 'source'
                let import_name = name_node.text().to_string();
                let fqn_parts = vec!["@import".to_string(), source_path.to_string(), import_name];
                let name_range = (name_node.range().start, name_node.range().end);
                node_fqn_map.insert(name_range, (name_node.clone(), Arc::new(fqn_parts)));
            }
        }
    }
}

/// Handle destructured require patterns
pub fn handle_destructured_require<'a>(
    object_pattern: Node<'a, StrDoc<SupportLang>>,
    source_path: &str,
    node_fqn_map: &mut HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    node_index_map: &mut HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    for child in object_pattern.children() {
        match child.kind().as_ref() {
            // Shorthand: { name }
            "shorthand_property_identifier_pattern" => {
                let name = child.text().to_string();
                let fqn_parts = vec!["@require".to_string(), source_path.to_string(), name];
                let name_range = (child.range().start, child.range().end);
                node_fqn_map.insert(name_range, (child.clone(), Arc::new(fqn_parts)));
            },
            
            // Aliased: { original: alias }
            "pair_pattern" => {
                if let Some(key_node) = child.field("key") {
                    if let Some(value_node) = child.field("value") {
                        let original_name = key_node.text().to_string();
                        let alias_name = value_node.text().to_string();
                        let fqn_parts = vec!["@require".to_string(), source_path.to_string(), original_name, "@as".to_string(), alias_name];
                        let value_range = (value_node.range().start, value_node.range().end);
                        node_fqn_map.insert(value_range, (value_node.clone(), Arc::new(fqn_parts)));
                    }
                }
            },
            
            _ => {}
        }
    }
}

/// Extract source string from require/import call
pub fn get_require_source<'a>(call_node: Node<'a, StrDoc<SupportLang>>) -> Option<Node<'a, StrDoc<SupportLang>>> {
    if let Some(args_node) = call_node.field("arguments") {
        args_node.children().find(|n| n.kind() == "string")
    } else {
        None
    }
}

/// Handle require() calls in variable declarations
pub fn handle_require_declarator<'a>(
    declarator: Node<'a, StrDoc<SupportLang>>,
    node_fqn_map: &mut HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    node_index_map: &mut HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    if let Some(value_node) = declarator.field("value") {
        // Handle await require() or direct require()
        let call_node = if value_node.kind() == "await_expression" {
            value_node.children().find(|n| n.kind() == "call_expression")
        } else if value_node.kind() == "call_expression" {
            Some(value_node)
        } else {
            None
        };

        if let Some(call) = call_node {
            if let Some(function_node) = call.field("function") {
                if function_node.text() == "require" || function_node.text() == "import" {
                    if let Some(source_node) = get_require_source(call) {
                        let source_path = clean_source_path(source_node.text().into_owned().as_str());
                        
                        if let Some(name_node) = declarator.field("name") {
                            match name_node.kind().as_ref() {
                                // Single variable: const var = require('source')
                                "identifier" => {
                                    let var_name = name_node.text().to_string();
                                    let fqn_parts = vec!["@require".to_string(), source_path, var_name];
                                    let name_range = (name_node.range().start, name_node.range().end);
                                    node_fqn_map.insert(name_range, (name_node.clone(), Arc::new(fqn_parts)));
                                },
                                
                                // Destructured: const { a, b: alias } = require('source')
                                "object_pattern" => {
                                    handle_destructured_require(name_node, &source_path, node_fqn_map, node_index_map);
                                },
                                
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }
}




