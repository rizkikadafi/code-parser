use crate::fqn::{FQNPart, Fqn};
use crate::utils::{Range, node_to_range};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use std::collections::HashMap;
use std::sync::Arc;

/// Python-specific metadata for FQN parts
/// Contains information about the AST node that created this FQN part
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PythonFqnMetadata {
    /// The AST node kind (e.g., "class_definition", "function_definition", etc.)
    pub ast_node_kind: String,
    /// The byte range of the original node (line/column and byte offsets)
    pub range: Range,
}

impl PythonFqnMetadata {
    pub fn new(ast_node_kind: String, range: Range) -> Self {
        Self {
            ast_node_kind,
            range,
        }
    }
}

pub type PythonFqnPart = FQNPart<String, PythonFqnMetadata>;
pub type PythonFqn = Fqn<PythonFqnPart>;

/// Returns the FQN with metadata as a string, joined by '.'
pub fn python_fqn_to_string(fqn: &PythonFqn) -> String {
    fqn.parts
        .iter()
        .map(|part| &part.node_name)
        .cloned()
        .collect::<Vec<_>>()
        .join(".")
} // TODO: Handle attributes (self.var = lambda x: x); replace '.' with ':'

pub type NodeIndexMap<'a> = HashMap<Range, Node<'a, StrDoc<SupportLang>>>;
pub type PythonNodeFqnMap<'a> =
    HashMap<Range, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<PythonFqnPart>>)>;

/// Builds two maps by traversing the AST:
/// - node_fqn_map: Maps byte ranges to (Node, FQN parts with metadata)
/// - node_index_map: Maps byte ranges to Nodes for efficient lookup
pub fn build_fqn_and_node_indices<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> (
    PythonNodeFqnMap<'a>,
    NodeIndexMap<'a>,
) {
    let mut node_fqn_map = HashMap::new();
    let mut node_index_map = HashMap::new();
    let mut initial_scope: Vec<PythonFqnPart> = Vec::new(); // Scope stack

    compute_fqns_and_index_recursive(
        ast.root(),
        &mut initial_scope,
        &mut node_fqn_map,
        &mut node_index_map,
    );

    (node_fqn_map, node_index_map)
}

/// Helper function that recursively traverses the AST to compute FQNs and build
/// the node index 
fn compute_fqns_and_index_recursive<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut Vec<PythonFqnPart>, 
    node_fqn_map: &mut PythonNodeFqnMap<'a>,
    node_index_map: &mut NodeIndexMap<'a>,
) {
    // Index all nodes by byte range
    let node_range = node_to_range(&node);
    node_index_map.insert(node_range, node.clone());

    let node_kind = node.kind();
    let mut new_scope_part: Option<PythonFqnPart> = None;
    if ["class_definition", "function_definition"].contains(&&*node_kind) {
        if let Some(name_node) = node.field("name") {
            let name = name_node.text().to_string();
            let mut fqn_parts = current_scope.clone();
            
            // Make the FQN part
            let metadata = PythonFqnMetadata::new(
                node_kind.to_string(),
                node_to_range(&name_node)
            );
            let definition_type = match node_kind.as_ref() {
                "class_definition" => "Class",
                "function_definition" => "Function",
                _ => "Unknown"
            };
            new_scope_part = Some(PythonFqnPart::with_metadata(
                definition_type.to_string(),
                name.clone(),
                node_to_range(&name_node),
                metadata.clone()
            ));

            // Push FQN part to scope stack, then store in the map
            fqn_parts.push(PythonFqnPart::with_metadata(
                definition_type.to_string(),
                name,
                node_to_range(&name_node),
                metadata
            ));
            node_fqn_map.insert(node_to_range(&name_node), (name_node.clone(), Arc::new(fqn_parts)));
        }
    } else if node_kind == "assignment" {
        if let (Some(left_node), Some(right_node)) = (node.field("left"), node.field("right")) {
            let left_kind = left_node.kind();
            if ["identifier", "attribute"].contains(&&*left_kind) {
                if is_lambda_assignment(&right_node) {
                    let name = if left_kind == "attribute" {
                        extract_attribute_path(&left_node)
                    } else {
                        left_node.text().to_string()
                    };
                    let mut fqn_parts = current_scope.clone();

                    // Make the FQN part
                    let definition_type = "Lambda";
                    let metadata = PythonFqnMetadata::new(
                        left_kind.to_string(),
                        node_to_range(&left_node)
                    );
                    new_scope_part = Some(PythonFqnPart::with_metadata(
                        definition_type.to_string(),
                        name.clone(),
                        node_to_range(&left_node),
                        metadata.clone()
                    ));

                    // Push FQN part to scope stack, then store in the map
                    fqn_parts.push(PythonFqnPart::with_metadata(
                        definition_type.to_string(),
                        name,
                        node_to_range(&left_node),
                        metadata
                    ));
                    node_fqn_map.insert(node_to_range(&left_node), (left_node.clone(), Arc::new(fqn_parts)));
                }
            }
        }
    }

    // If new scope is created, push to stack
    let mut did_add_scope = false;
    if let Some(scope_part) = new_scope_part {
        current_scope.push(scope_part);
        did_add_scope = true;
    }

    // Recurse into children
    for child in node.children() {
        compute_fqns_and_index_recursive(child, current_scope, node_fqn_map, node_index_map);
    }

    // Pop scope part AFTER recursing children
    if did_add_scope {
        current_scope.pop();
    }
}

/// Find Python FQN with metadata
pub fn find_python_fqn_for_node<'a>(
    range: Range,
    node_fqn_map: &PythonNodeFqnMap<'a>,
) -> Option<PythonFqn> {
    node_fqn_map
        .get(&range)
        .map(|(_name_node, fqn_parts_arc)| PythonFqn {
            parts: Arc::clone(fqn_parts_arc),
        })
}

/// Check if a node represents a lambda function assignment
fn is_lambda_assignment(node: &Node<StrDoc<SupportLang>>) -> bool {
    let node_kind = node.kind();
    if node_kind == "lambda" {
        return true;
    } else if node_kind == "parenthesized_expression" {
        // Handle cases like (lambda x: x)
        // TODO: Confirm we ignore calls, like my_var = (lambda x: x)(1)
        if let Some(inner) = node.child(1) {
            return is_lambda_assignment(&inner);
        } else {
            return false;
        }
    }

    return false;
}

/// Extract attribute path (used for attributes in lambda assignments)
fn extract_attribute_path(node: &Node<StrDoc<SupportLang>>) -> String {
    let node_kind = node.kind();
    if node_kind == "attribute" {
        let mut parts = Vec::new();
        
        // Get the object part (left side of the dot)
        if let Some(object) = node.field("object") {
            parts.push(extract_attribute_path(&object));
        }
        
        // Get the attribute part (right side of the dot)
        if let Some(attribute) = node.field("attribute") {
            parts.push(attribute.text().to_string());
        }
        
        return parts.join(".");
    } else if node_kind == "identifier" {
        return node.text().to_string();
    }

    return node.text().to_string();
}
