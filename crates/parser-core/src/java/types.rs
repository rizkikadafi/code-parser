use std::sync::Arc;

use ast_grep_core::{AstGrep, Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use smallvec::SmallVec;

use crate::definitions::{DefinitionInfo, DefinitionTypeInfo};
use crate::imports::{ImportTypeInfo, ImportedSymbolInfo};

use crate::fqn::FQNPart;

// ast types

pub(in crate::java) type AstNode<'a> = Node<'a, StrDoc<SupportLang>>;
pub(in crate::java) type AstRootNode = AstGrep<StrDoc<SupportLang>>;

// FQN types

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum JavaFqnPartType {
    Class,
    Interface,
    Enum,
    EnumConstant,
    Record,
    Annotation,
    AnnotationDeclaration,
    Method,
    Constructor,
    Lambda,
    Package,
}

/// Java-specific metadata for FQN parts (currently empty, placeholder for future use)
#[derive(Clone, Default, Debug, PartialEq, Eq, Hash)]
pub struct JavaFqnMetadata;

/// Java-specific FQN part with metadata
pub type JavaFqnPart = FQNPart<JavaFqnPartType, JavaFqnMetadata>;

/// Java-specific FQN with rich metadata
pub type JavaFqn = Arc<SmallVec<[JavaFqnPart; 8]>>;

// Definition types

/// Represents a Java definition found in the code
/// This is now a type alias using the generic DefinitionInfo with Java-specific types
pub type JavaDefinitionInfo = DefinitionInfo<JavaDefinitionType, JavaFqn>;
pub type JavaDefinitions = Vec<JavaDefinitionInfo>;

/// Types of definitions that can be found in Java code
/// Limited to what is actually supported in the Java FQN implementation
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum JavaDefinitionType {
    Class,
    Interface,
    Enum,
    EnumConstant,
    Record,
    Annotation,
    AnnotationDeclaration,
    Method,
    Constructor,
    Lambda,
}

impl JavaDefinitionType {
    pub fn from_fqn_part_type(fqn_part_type: &JavaFqnPartType) -> Option<Self> {
        match fqn_part_type {
            JavaFqnPartType::Class => Some(Self::Class),
            JavaFqnPartType::Interface => Some(Self::Interface),
            JavaFqnPartType::Enum => Some(Self::Enum),
            JavaFqnPartType::Record => Some(Self::Record),
            JavaFqnPartType::Annotation => Some(Self::Annotation),
            JavaFqnPartType::Method => Some(Self::Method),
            JavaFqnPartType::Constructor => Some(Self::Constructor),
            JavaFqnPartType::Lambda => Some(Self::Lambda),
            JavaFqnPartType::EnumConstant => Some(Self::EnumConstant),
            JavaFqnPartType::AnnotationDeclaration => Some(Self::AnnotationDeclaration),
            JavaFqnPartType::Package => None,
        }
    }
}

impl DefinitionTypeInfo for JavaDefinitionType {
    /// Convert JavaDefinitionType to its string representation
    fn as_str(&self) -> &str {
        match self {
            JavaDefinitionType::Class => "Class",
            JavaDefinitionType::Interface => "Interface",
            JavaDefinitionType::Enum => "Enum",
            JavaDefinitionType::EnumConstant => "EnumConstant",
            JavaDefinitionType::Record => "Record",
            JavaDefinitionType::Annotation => "Annotation",
            JavaDefinitionType::AnnotationDeclaration => "AnnotationDeclaration",
            JavaDefinitionType::Method => "Method",
            JavaDefinitionType::Constructor => "Constructor",
            JavaDefinitionType::Lambda => "Lambda",
        }
    }
}

// Import types

pub type JavaImportedSymbolInfo = ImportedSymbolInfo<JavaImportType, JavaFqn>;
pub type JavaImports = Vec<JavaImportedSymbolInfo>;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum JavaImportType {
    Import,
    WildcardImport,
    StaticImport,
}

impl ImportTypeInfo for JavaImportType {
    fn as_str(&self) -> &str {
        match self {
            JavaImportType::Import => "Import",
            JavaImportType::WildcardImport => "WildcardImport",
            JavaImportType::StaticImport => "StaticImport",
        }
    }
}
