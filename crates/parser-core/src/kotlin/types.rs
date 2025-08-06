use ast_grep_core::AstGrep;
use rustc_hash::FxHashMap;
use std::sync::Arc;

use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use smallvec::SmallVec;

use crate::definitions::{DefinitionInfo, DefinitionTypeInfo};
use crate::fqn::FQNPart;
use crate::imports::{ImportTypeInfo, ImportedSymbolInfo};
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
    pub const IDENTIFIER: &str = "identifier";
    pub const LAMBDA_LITERAL: &str = "lambda_literal";
    pub const CALLABLE_REFERENCE: &str = "callable_reference";
    pub const ANONYMOUS_FUNCTION: &str = "anonymous_function";
    pub const MODIFIERS: &str = "modifiers";
    pub const CLASS_MODIFIER: &str = "class_modifier";
    pub const ENUM_CLASS_BODY: &str = "enum_class_body";
    pub const IMPORT_HEADER: &str = "import_header";
    pub const IMPORT_ALIAS: &str = "import_alias";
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
