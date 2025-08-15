use ast_grep_core::AstGrep;
use rustc_hash::FxHashMap;
use std::collections::HashSet;
use std::sync::Arc;

use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use smallvec::SmallVec;

use crate::definitions::{DefinitionInfo, DefinitionTypeInfo};
use crate::fqn::FQNPart;
use crate::imports::{ImportTypeInfo, ImportedSymbolInfo};
use crate::kotlin::symbols::table::KotlinSymbolTable;
use crate::kotlin::symbols::types::SymbolId;
use crate::references::{ReferenceInfo, ReferenceTarget, TargetResolution};
use crate::utils::Range;

// ast types

pub(in crate::kotlin) type AstNode<'a> = Node<'a, StrDoc<SupportLang>>;
pub(in crate::kotlin) type AstRootNode = AstGrep<StrDoc<SupportLang>>;

pub(in crate::kotlin) mod node_types {
    pub const CLASS: &str = "class_declaration";
    pub const OBJECT: &str = "object_declaration";
    pub const FUNCTION: &str = "function_declaration";
    pub const PROPERTY: &str = "property_declaration";
    pub const COMPANION_OBJECT: &str = "companion_object";
    pub const PACKAGE: &str = "package_header";
    pub const ENUM_ENTRY: &str = "enum_entry";
    pub const CLASS_PARAMETER: &str = "class_parameter";
    pub const PRIMARY_CONSTRUCTOR: &str = "primary_constructor";
    pub const SECONDARY_CONSTRUCTOR: &str = "secondary_constructor";
    pub const VARIABLE_DECLARATION: &str = "variable_declaration";
    pub const SIMPLE_IDENTIFIER: &str = "simple_identifier";
    pub const TYPE_IDENTIFIER: &str = "type_identifier";
    pub const FUNCTION_TYPE: &str = "function_type";
    pub const IDENTIFIER: &str = "identifier";
    pub const LAMBDA_LITERAL: &str = "lambda_literal";
    pub const CALLABLE_REFERENCE: &str = "callable_reference";
    pub const ANONYMOUS_FUNCTION: &str = "anonymous_function";
    pub const MODIFIERS: &str = "modifiers";
    pub const CLASS_MODIFIER: &str = "class_modifier";
    pub const ENUM_CLASS_BODY: &str = "enum_class_body";
    pub const IMPORT_HEADER: &str = "import_header";
    pub const IMPORT_ALIAS: &str = "import_alias";
    pub const GETTER: &str = "getter";
    pub const SETTER: &str = "setter";
    pub const DELEGATION_SPECIFIER: &str = "delegation_specifier";
    pub const FUNCTION_VALUE_PARAMETERS: &str = "function_value_parameters";
    pub const PARAMETER: &str = "parameter";
    pub const CALL_EXPRESSION: &str = "call_expression";
    pub const NAVIGATION_EXPRESSION: &str = "navigation_expression";
    pub const PARENTHESIZED_EXPRESSION: &str = "parenthesized_expression";
    pub const INDEXING_EXPRESSION: &str = "indexing_expression";
    pub const INFIX_EXPRESSION: &str = "infix_expression";
    pub const NAVIGATION_SUFFIX: &str = "navigation_suffix";
    pub const FUNCTION_BODY: &str = "function_body";
    pub const STATEMENTS: &str = "statements";
    pub const USER_TYPE: &str = "user_type";
    pub const NULLABLE_TYPE: &str = "nullable_type";
    pub const WHEN_EXPRESSION: &str = "when_expression";
    pub const WHEN_SUBJECT: &str = "when_subject";
    pub const WHEN_ENTRY: &str = "when_entry";
    pub const FOR_STATEMENT: &str = "for_statement";
    pub const WHILE_STATEMENT: &str = "while_statement";
    pub const DO_WHILE_STATEMENT: &str = "do_while_statement";
    pub const IF_EXPRESSION: &str = "if_expression";
    pub const TRY_EXPRESSION: &str = "try_expression";
    pub const CATCH_BLOCK: &str = "catch_block";
    pub const FINALLY_BLOCK: &str = "finally_block";
    pub const CONTROL_STRUCTURE_BODY: &str = "control_structure_body";
    pub const INTERPOLATED_IDENTIFIER: &str = "interpolated_identifier";
    pub const INTERPOLATION_EXPRESSION: &str = "interpolation_expression";
    pub const DISJUNCTION_EXPRESSION: &str = "disjunction_expression";
    pub const CONJUNCTION_EXPRESSION: &str = "conjunction_expression";
    pub const ADDITIVE_EXPRESSION: &str = "additive_expression";
    pub const MULTIPLICATIVE_EXPRESSION: &str = "multiplicative_expression";
    pub const ASSIGNMENT: &str = "assignment";
    pub const EQUALITY_EXPRESSION: &str = "equality_expression";
    pub const COMPARISON_EXPRESSION: &str = "comparison_expression";
    pub const RANGE_EXPRESSION: &str = "range_expression";
    pub const ELVIS_EXPRESSION: &str = "elvis_expression";
    pub const AS_EXPRESSION: &str = "as_expression";
    pub const PREFIX_EXPRESSION: &str = "prefix_expression";
    pub const POSTFIX_EXPRESSION: &str = "postfix_expression";
    pub const INDEXING_SUFFIX: &str = "indexing_suffix";
    pub const VALUE_ARGUMENT: &str = "value_argument";
    pub const CHECK_EXPRESSION: &str = "check_expression";
    pub const INTERPOLATED_EXPRESSION: &str = "interpolated_expression";
    pub const SOURCE_FILE: &str = "source_file";
    pub const STRING_LITERAL: &str = "string_literal";
    pub const JUMP_EXPRESSION: &str = "jump_expression";
    pub const WHEN_CONDITION: &str = "when_condition";
    pub const THIS_EXPRESSION: &str = "this_expression";
}

pub(in crate::kotlin) struct AstParseResult {
    pub definitions: KotlinDefinitions,
    pub imports: KotlinImports,
    pub symbol_table: KotlinSymbolTable,
    pub references: Vec<SymbolId>, // The ids of each reference symbol in the code.
    pub visited_nodes: HashSet<usize>,
}

// FQN types

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum KotlinFqnPartType {
    Package,
    Class,
    DataClass,
    ValueClass,
    Interface,
    Enum,
    EnumEntry,
    AnnotationClass,
    Function,
    Property,
    CompanionObject,
    Constructor,
    Object,
    Lambda,
}

/// Kotlin-specific FQN part with metadata
pub type KotlinFqnPart = FQNPart<KotlinFqnPartType>;

/// Kotlin-specific FQN with rich metadata
pub type KotlinFqn = Arc<SmallVec<[KotlinFqnPart; 8]>>;

/// Maps node ranges to their corresponding AST nodes and FQN parts
pub type KotlinNodeFqnMap<'a> = FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, KotlinFqn)>;

// Definition types

/// Represents a Kotlin definition found in the code
/// This is now a type alias using the generic DefinitionInfo with Kotlin-specific types
pub type KotlinDefinitionInfo = DefinitionInfo<KotlinDefinitionType, KotlinFqn>;
pub type KotlinDefinitions = Vec<KotlinDefinitionInfo>;

/// Types of definitions that can be found in Kotlin code
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum KotlinDefinitionType {
    Class,
    DataClass,
    ValueClass,
    Interface,
    Enum,
    EnumEntry,
    AnnotationClass,
    Function,
    Property,
    CompanionObject,
    Constructor,
    Object,
    Lambda,
}

impl KotlinDefinitionType {
    pub fn from_fqn_part_type(fqn_part_type: &KotlinFqnPartType) -> Option<Self> {
        match fqn_part_type {
            KotlinFqnPartType::Class => Some(Self::Class),
            KotlinFqnPartType::DataClass => Some(Self::DataClass),
            KotlinFqnPartType::ValueClass => Some(Self::ValueClass),
            KotlinFqnPartType::Interface => Some(Self::Interface),
            KotlinFqnPartType::Enum => Some(Self::Enum),
            KotlinFqnPartType::Object => Some(Self::Object),
            KotlinFqnPartType::Function => Some(Self::Function),
            KotlinFqnPartType::Constructor => Some(Self::Constructor),
            KotlinFqnPartType::Property => Some(Self::Property),
            KotlinFqnPartType::Lambda => Some(Self::Lambda),
            KotlinFqnPartType::EnumEntry => Some(Self::EnumEntry),
            KotlinFqnPartType::CompanionObject => Some(Self::CompanionObject),
            KotlinFqnPartType::AnnotationClass => Some(Self::AnnotationClass),
            KotlinFqnPartType::Package => None,
        }
    }
}

impl DefinitionTypeInfo for KotlinDefinitionType {
    /// Convert KotlinDefinitionType to its string representation
    fn as_str(&self) -> &str {
        match self {
            KotlinDefinitionType::Class => "Class",
            KotlinDefinitionType::DataClass => "DataClass",
            KotlinDefinitionType::ValueClass => "ValueClass",
            KotlinDefinitionType::Interface => "Interface",
            KotlinDefinitionType::Enum => "Enum",
            KotlinDefinitionType::EnumEntry => "EnumEntry",
            KotlinDefinitionType::AnnotationClass => "AnnotationClass",
            KotlinDefinitionType::Function => "Function",
            KotlinDefinitionType::Property => "Property",
            KotlinDefinitionType::CompanionObject => "CompanionObject",
            KotlinDefinitionType::Constructor => "Constructor",
            KotlinDefinitionType::Object => "Object",
            KotlinDefinitionType::Lambda => "Lambda",
        }
    }
}

// Import types

pub type KotlinImportedSymbolInfo = ImportedSymbolInfo<KotlinImportType, KotlinFqn>;
pub type KotlinImports = Vec<KotlinImportedSymbolInfo>;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum KotlinImportType {
    Import,
    WildcardImport,
    AliasedImport,
}

impl ImportTypeInfo for KotlinImportType {
    fn as_str(&self) -> &str {
        match self {
            KotlinImportType::Import => "Import",
            KotlinImportType::WildcardImport => "WildcardImport",
            KotlinImportType::AliasedImport => "AliasedImport",
        }
    }
}

// Reference types

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum KotlinReferenceType {
    MethodCall,
    PropertyReference,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum KotlinExpressionPartType {
    This,
    Identifier,
    Call,
    Index,
}

#[derive(Debug, Clone)]
pub struct KotlinExpressionPart {
    pub name: String,
    pub part_type: KotlinExpressionPartType,
    pub target: Option<KotlinReferenceTarget>,
}

#[derive(Debug, Clone)]
pub struct KotlinExpression {
    pub parts: Vec<KotlinExpressionPart>,
}

// The type of a resolved target. Either a definition, an imported symbol, or a partially resolved expression.
pub type KotlinTargetResolution =
    TargetResolution<KotlinDefinitionInfo, KotlinImportedSymbolInfo, KotlinExpression>;
// The type of a reference target. Either a resolved target, an ambiguous target, or an unresolved target.
pub type KotlinReferenceTarget = ReferenceTarget<KotlinTargetResolution>;
// The type of a reference.
pub type KotlinReferenceInfo =
    ReferenceInfo<KotlinTargetResolution, KotlinReferenceType, (), KotlinFqn>;
pub type KotlinReferences = Vec<KotlinReferenceInfo>;
