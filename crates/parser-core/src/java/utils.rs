use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;

pub(in crate::java) mod node_types {
    pub const CLASS: &str = "class_declaration";
    pub const INTERFACE: &str = "interface_declaration";
    pub const ENUM: &str = "enum_declaration";
    pub const ENUM_CONSTANT: &str = "enum_constant";
    pub const RECORD: &str = "record_declaration";
    pub const ANNOTATION: &str = "annotation_type_declaration";
    pub const ANNOTATION_DECLARATION: &str = "annotation_type_element_declaration";
    pub const METHOD: &str = "method_declaration";
    pub const CONSTRUCTOR: &str = "constructor_declaration";
    pub const FORMAL_PARAMETER_LIST: &str = "formal_parameters";
    pub const PACKAGE: &str = "package_declaration";
    pub const SCOPED_IDENTIFIER: &str = "scoped_identifier";
    pub const FIELD_DECLARATION: &str = "field_declaration";
    pub const LOCAL_VARIABLE_DECLARATION: &str = "local_variable_declaration";
    pub const IMPORT_DECLARATION: &str = "import_declaration";
    pub const IDENTIFIER: &str = "identifier";
}

// Helper function to get a child node by kind
pub(in crate::java) fn get_child_by_kind<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    kind_name: &str,
) -> Option<Node<'a, StrDoc<SupportLang>>> {
    node.children()
        .find(|child| child.kind().as_ref() == kind_name)
}
