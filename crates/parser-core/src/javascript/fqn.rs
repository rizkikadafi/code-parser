use crate::fqn::{ByteRange, FQNPart, Fqn};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use std::collections::HashMap;
use std::sync::Arc;

/// Javascript-specific metadata for FQN parts
/// Contains information about the AST node that created this FQN part
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct JavascriptFqnMetadata {
    /// The AST node kind (e.g., "class", "module", "method", "singleton_method")
    pub ast_node_kind: String,
    /// The byte range of the original node
    pub byte_range: ByteRange,
    /// Whether this is a scope-creating definition (class, module)
    pub creates_scope: bool,
}

impl JavascriptFqnMetadata {
    pub fn new(ast_node_kind: String, byte_range: ByteRange) -> Self {
        let creates_scope = matches!(ast_node_kind.as_str(), "class" | "module");
        Self {
            ast_node_kind,
            byte_range,
            creates_scope,
        }
    }
}

/// Javascript-specific FQN part with metadata
pub type JavascriptFqnPart = FQNPart<String, JavascriptFqnMetadata>;

/// Javascript-specific FQN with rich metadata
pub type JavascriptFqn = Fqn<JavascriptFqnPart>;

/// Javascript-specific helper functions for FQN operations
/// Since we can't implement methods on the generic Fqn type from another module,
/// we provide helper functions for Javascript-specific operations
/// Returns the FQN as a string, joined by '::' (Javascript-specific)
pub fn fqn_to_js_string(fqn: &Fqn<String>) -> String {
    fqn.parts.join("::")
}

/// Returns the Javascript FQN with metadata as a string, joined by '::'
pub fn js_fqn_to_string(fqn: &JavascriptFqn) -> String {
    fqn.parts
        .iter()
        .map(|part| &part.node_name)
        .cloned()
        .collect::<Vec<_>>()
        .join("::")
}

pub type NodeIndexMap<'a> = HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>;
pub type JavascriptNodeFqnMap<'a> =
    HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<JavascriptFqnPart>>)>;

/// FQN indexing and computation functionality for Javascript
/// This handles the core logic for building FQN maps from AST traversal
/// Returns a tuple of (js_node_fqn_map, node_index_map) where:
/// - js_node_fqn_map: Maps byte ranges to (Node, FQN parts with metadata)
/// - node_index_map: Maps byte ranges to Nodes for efficient lookup
pub fn build_fqn_and_node_indices<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> (
    JavascriptNodeFqnMap<'a>,
    NodeIndexMap<'a>,
) {
    let mut node_fqn_map = HashMap::new();
    let mut node_index_map = HashMap::new();
    let mut initial_scope: Vec<JavascriptFqnPart> = Vec::new(); // Start with empty scope

    compute_fqns_and_index_recursive(
        ast.root(),
        &mut initial_scope,
        &mut node_fqn_map,
        &mut node_index_map,
    );

    (node_fqn_map, node_index_map)
}

/// Recursive function to compute FQNs with metadata and build node index
/// This is the core traversal algorithm that builds the FQN map by walking the AST
fn compute_fqns_and_index_recursive<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut Vec<JavascriptFqnPart>,
    node_fqn_map: &mut JavascriptNodeFqnMap<'a>,
    node_index_map: &mut NodeIndexMap<'a>,
) {
    // 1. Index all nodes by byte range
    let node_range = (node.range().start, node.range().end);
    node_index_map.insert(node_range, node.clone());

    let node_kind = node.kind();
    let mut is_new_scope = false;
    let mut new_scope_part: Option<JavascriptFqnPart> = None;

    // 2. Check if node is a definition and compute its FQN with metadata
    match node_kind.as_ref() {
        // Handle class declarations
        "class_declaration" => {
            if let Some(name_node) = node.field("name") {
                let name = name_node.text().to_string();
                let mut fqn_parts = current_scope.clone();

                let metadata = JavascriptFqnMetadata::new(
                    "class".to_string(),
                    (name_node.range().start, name_node.range().end),
                );

                is_new_scope = true;
                new_scope_part = Some(JavascriptFqnPart::with_metadata(
                    "Class".to_string(),
                    name.clone(),
                    metadata.clone(),
                ));

                // Add the class name to FQN parts
                fqn_parts.push(JavascriptFqnPart::with_metadata(
                    "Class".to_string(),
                    name,
                    metadata,
                ));

                let name_range = (name_node.range().start, name_node.range().end);
                node_fqn_map.insert(name_range, (name_node.clone(), Arc::new(fqn_parts)));
            }
        }

        // Handle function declarations and method definitions
        "function_declaration" | "method_definition" => {
            if let Some(name_node) = node.field("name") {
                let name = name_node.text().to_string();
                let mut fqn_parts = current_scope.clone();

                let metadata = JavascriptFqnMetadata::new(
                    "method".to_string(),
                    (name_node.range().start, name_node.range().end),
                );

                // Methods create their own scope
                is_new_scope = true;
                new_scope_part = Some(JavascriptFqnPart::with_metadata(
                    "Method".to_string(),
                    name.clone(),
                    metadata.clone(),
                ));

                fqn_parts.push(JavascriptFqnPart::with_metadata(
                    "Method".to_string(),
                    name,
                    metadata,
                ));

                let name_range = (name_node.range().start, name_node.range().end);
                node_fqn_map.insert(name_range, (name_node.clone(), Arc::new(fqn_parts)));
            }
        }

        // Note: Arrow functions could be handled here in the future
        _ => {}
    }

    // 3. Push new scope part BEFORE recursing children
    if is_new_scope {
        if let Some(scope_part) = new_scope_part {
            current_scope.push(scope_part);
        }
    }

    // 4. Recurse into children
    for child in node.children() {
        compute_fqns_and_index_recursive(child, current_scope, node_fqn_map, node_index_map);
    }

    // 5. Pop scope part AFTER recursing children
    if is_new_scope {
        current_scope.pop();
    }
}

/// Utility function to find FQN for a definition by looking up its name node in the FQN map
pub fn find_fqn_for_node<'a>(
    byte_range: ByteRange,
    node_fqn_map: &JavascriptNodeFqnMap<'a>,
) -> Option<JavascriptFqn> {
    node_fqn_map.get(&byte_range).map(|(_name_node, fqn_parts_arc)| {
        JavascriptFqn {
            parts: Arc::new((*fqn_parts_arc).iter().cloned().collect()),
        }
    })
}

/// Enhanced utility function to find Javascript FQN with metadata
pub fn find_js_fqn_for_node<'a>(
    byte_range: ByteRange,
    js_node_fqn_map: &JavascriptNodeFqnMap<'a>,
) -> Option<JavascriptFqn> {
    js_node_fqn_map.get(&byte_range).map(|(_name_node, fqn_parts_arc)| {
        JavascriptFqn {
            parts: Arc::new((*fqn_parts_arc).iter().cloned().collect()),
        }
    })
}