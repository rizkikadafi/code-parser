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

        // Handle arrow function: curr_node == "arrow_function" + parent in (field_definition, pair)
        if node_kind == "arrow_function" {
            if parent_kind == "field_definition" {
                // Q: Will the name node position always be the 0th child of the parent?
                if let Some(field_name_node) = parent.child(0) {
                    // Note: this is the "property_identifier" node
                    let property_identifier_name = field_name_node.text().to_string();
                    let mut fqn_parts: Vec<String> = current_scope.clone();
                    fqn_parts.push(property_identifier_name.clone()); // Add method name itself
                    node_fqn_map.insert(node_range, (node.clone(), Arc::new(fqn_parts)));
                    // println!("arrow_function -> field_definition {:?}", field_name)
                }
            } else if parent_kind == "pair" {
                // TODO: need to walk back up to variable_declarator, but this might conflict the current_scope
                if let Some(field_name_node) = parent.child(0) {
                    // Note: this is the "property_identifier" node
                    let property_identifier_name = field_name_node.text().to_string();
                    let mut fqn_parts: Vec<String> = current_scope.clone();
                    fqn_parts.push(property_identifier_name.clone()); // Add method name itself
                    node_fqn_map.insert(node_range, (node.clone(), Arc::new(fqn_parts)));
                    // println!("pair -> arrow_function -> field_definition {:?}", property_identifier_name)
                }
            }
        }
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
