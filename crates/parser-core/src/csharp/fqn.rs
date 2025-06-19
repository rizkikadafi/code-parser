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

// node to fqn part
fn node_to_fqn_part(node: &Node<StrDoc<SupportLang>>, kind: &str) -> Option<CSharpFqnPart> {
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
        "variable_declaration" => process_variable_declaration_node(node),
        _ => None,
    }
}

fn process_simple_node(
    node: &Node<StrDoc<SupportLang>>,
    node_type: CSharpFqnPartType,
) -> Option<CSharpFqnPart> {
    let identifier_node = get_identifier_node(node)?;
    let name = get_node_name(&identifier_node);
    Some(CSharpFqnPart {
        node_type,
        node_name: name,
        range: node_to_range(&identifier_node),
        metadata: None,
    })
}

fn process_variable_declaration_node(node: &Node<StrDoc<SupportLang>>) -> Option<CSharpFqnPart> {
    // Look for variable_declarator child that contains a lambda_expression
    let variable_declarator = node
        .children()
        .find(|child| child.kind() == "variable_declarator")?;

    // Check if this variable declarator contains a lambda_expression
    let has_lambda = variable_declarator
        .children()
        .any(|child| child.kind() == "lambda_expression");

    if !has_lambda {
        return None; // Only interested in lambdas for now
    }

    let identifier_node = get_identifier_node(&variable_declarator)?;
    let name = get_node_name(&identifier_node);

    Some(CSharpFqnPart {
        node_type: CSharpFqnPartType::Lambda,
        node_name: name,
        range: node_to_range(&identifier_node),
        metadata: None,
    })
}

fn process_method_node(node: &Node<StrDoc<SupportLang>>) -> Option<CSharpFqnPart> {
    // Check if method has static modifier
    let has_static_modifier = node
        .children()
        .any(|child| child.kind() == "modifier" && child.text().as_ref() == "static");

    let identifier_node = get_identifier_node(node)?;

    let name = get_node_name(&identifier_node);

    Some(CSharpFqnPart {
        node_type: if has_static_modifier {
            CSharpFqnPartType::StaticMethod
        } else {
            CSharpFqnPartType::InstanceMethod
        },
        node_name: name,
        range: node_to_range(&identifier_node),
        metadata: None,
    })
}

fn get_identifier_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
) -> Option<Node<'a, StrDoc<SupportLang>>> {
    node.children().find(|child| child.kind() == "identifier")
}

fn get_node_name<'a>(node: &Node<'a, StrDoc<SupportLang>>) -> String {
    node.text().into_owned()
}

fn process_node(node: &Node<StrDoc<SupportLang>>) -> Option<CSharpFqnPart> {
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
    let mut stack: Vec<Option<Node<StrDoc<SupportLang>>>> = Vec::new();

    stack.push(Some(ast.root()));

    while let Some(node_option) = stack.pop() {
        if let Some(node) = node_option {
            if let Some(fqn_part) = process_node(&node) {
                let range = fqn_part.range.clone();

                current_scope.push(fqn_part);

                // add a None to the stack to indicate the end of the scope
                stack.push(None);

                // add all children to the stack
                for child in node.children() {
                    stack.push(Some(child));
                }

                // add the fqn to the map
                node_fqn_map.insert(range, (node.to_owned(), Arc::new(current_scope.clone())));
            } else {
                // this node kind does not create a scope just add children to the stack
                for child in node.children() {
                    stack.push(Some(child));
                }
            }
        } else {
            // None indicates the end of a scope
            current_scope.pop();
        }
    }
    node_fqn_map
}
