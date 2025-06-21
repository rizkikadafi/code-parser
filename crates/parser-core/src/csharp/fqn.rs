use crate::fqn::FQNPart;
use crate::utils::{node_to_range, Range};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;
use smallvec::{smallvec, SmallVec};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CSharpFqnPartType {
    Namespace,
    Class,
    InstanceMethod,
    StaticMethod,
    Property,
    Constructor,
    Finalizer,
    Delegate,
    Interface,
    Enum,
    Struct,
    Record,
    Lambda,
}

pub type CSharpFqnPart = FQNPart<CSharpFqnPartType>;

pub type CSharpFqn = Arc<SmallVec<[CSharpFqnPart; 8]>>;

pub type CSharpNodeFqnMap<'a> = FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, CSharpFqn)>;

type ScopeStack = SmallVec<[CSharpFqnPart; 8]>;

/// Helper function to add children to stack in reverse order
fn push_children_reverse<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    stack: &mut Vec<Option<Node<'a, StrDoc<SupportLang>>>>,
) {
    let children: Vec<_> = node.children().collect();
    stack.reserve(children.len());
    for child in children.into_iter().rev() {
        stack.push(Some(child));
    }
}

// get the range of node identifier and build the fqn part
fn node_to_fqn_part(
    node: &Node<StrDoc<SupportLang>>,
    kind: &str,
) -> Option<(Range, CSharpFqnPart)> {
    match kind {
        "namespace_declaration" | "file_scoped_namespace_declaration" => {
            process_simple_node(node, CSharpFqnPartType::Namespace)
        }
        "class_declaration" => process_simple_node(node, CSharpFqnPartType::Class),
        "interface_declaration" => process_simple_node(node, CSharpFqnPartType::Interface),
        "enum_declaration" => process_simple_node(node, CSharpFqnPartType::Enum),
        "struct_declaration" => process_simple_node(node, CSharpFqnPartType::Struct),
        "record_declaration" => process_simple_node(node, CSharpFqnPartType::Record),
        "constructor_declaration" => process_simple_node(node, CSharpFqnPartType::Constructor),
        "destructor_declaration" => process_simple_node(node, CSharpFqnPartType::Finalizer),
        "delegate_declaration" => process_simple_node(node, CSharpFqnPartType::Delegate),
        "property_declaration" => process_simple_node(node, CSharpFqnPartType::Property),
        "method_declaration" => process_method_node(node),
        "variable_declarator" => process_variable_declarator_node(node),
        _ => None,
    }
}

fn process_simple_node(
    node: &Node<StrDoc<SupportLang>>,
    node_type: CSharpFqnPartType,
) -> Option<(Range, CSharpFqnPart)> {
    let identifier_node = node.field("name")?;
    let name = identifier_node.text().into_owned();
    Some((
        node_to_range(&identifier_node),
        CSharpFqnPart {
            node_type,
            node_name: name,
            range: node_to_range(node),
            metadata: None,
        },
    ))
}

fn process_variable_declarator_node(
    node: &Node<StrDoc<SupportLang>>,
) -> Option<(Range, CSharpFqnPart)> {
    // Check if this variable declarator contains a lambda_expression
    let has_lambda = node
        .children()
        .any(|child| child.kind() == "lambda_expression");

    if !has_lambda {
        return None; // Only interested in lambdas for now
    }

    let identifier_node = node.field("name")?;
    let name = identifier_node.text().into_owned();

    Some((
        node_to_range(&identifier_node),
        CSharpFqnPart {
            node_type: CSharpFqnPartType::Lambda,
            node_name: name,
            range: node_to_range(node),
            metadata: None,
        },
    ))
}

fn process_method_node(node: &Node<StrDoc<SupportLang>>) -> Option<(Range, CSharpFqnPart)> {
    // Check if method has static modifier
    let has_static_modifier = node
        .children()
        .any(|child| child.kind() == "modifier" && child.text().as_ref() == "static");

    let identifier_node = node.field("name")?;

    let name = identifier_node.text().into_owned();

    Some((
        node_to_range(&identifier_node),
        CSharpFqnPart {
            node_type: if has_static_modifier {
                CSharpFqnPartType::StaticMethod
            } else {
                CSharpFqnPartType::InstanceMethod
            },
            node_name: name,
            range: node_to_range(node),
            metadata: None,
        },
    ))
}

fn process_node(node: &Node<StrDoc<SupportLang>>) -> Option<(Range, CSharpFqnPart)> {
    let node_kind = node.kind();
    let kind_str = node_kind.as_ref();
    node_to_fqn_part(node, kind_str)
}

pub fn build_fqn_index(ast: &AstGrep<StrDoc<SupportLang>>) -> CSharpNodeFqnMap {
    // a map of ranges to nodes with their fqns
    let mut node_fqn_map = FxHashMap::with_capacity_and_hasher(128, Default::default());

    // a stack of fqn parts for the current scope
    let mut current_scope: ScopeStack = smallvec![];

    // a stack of nodes to process and their known fqn parts
    let mut stack: Vec<Option<Node<StrDoc<SupportLang>>>> = Vec::with_capacity(128);

    stack.push(Some(ast.root()));

    while let Some(node_option) = stack.pop() {
        if let Some(node) = node_option {
            if let Some((range, fqn_part)) = process_node(&node) {
                current_scope.push(fqn_part);

                // add a None to the stack to indicate the end of the scope
                stack.push(None);

                // add all children to the stack in reverse order
                push_children_reverse(&node, &mut stack);

                // add the fqn to the map
                node_fqn_map.insert(range, (node, Arc::new(current_scope.clone())));
            } else {
                // this node kind does not create a scope just add children to the stack in reverse order
                push_children_reverse(&node, &mut stack);
            }
        } else {
            // None indicates the end of a scope
            current_scope.pop();
        }
    }
    node_fqn_map
}
