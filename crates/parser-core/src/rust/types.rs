use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;

use crate::definitions::{DefinitionInfo, DefinitionTypeInfo};
use crate::fqn::{FQNPart, Fqn};
use crate::utils::Range;

/// Rust-specific FQN part
pub type RustFqnPart = FQNPart<RustDefinitionType>;

/// Rust-specific FQN
pub type RustFqn = Fqn<RustFqnPart>;

/// Maps node ranges to their corresponding AST nodes and FQN parts
pub type RustNodeFqnMap<'a> = FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, RustFqn)>;

// Definition types

/// Represents a Rust definition found in the code
pub type RustDefinitionInfo = DefinitionInfo<RustDefinitionType, RustFqn>;

/// Types of definitions that can be found in Rust code
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum RustDefinitionType {
    Struct,
    Enum,
    Union,
    Trait,
    Function,
    ConstFunction,
    AsyncFunction,
    Method,
    AsyncMethod,
    Constant,
    Static,
    TypeAlias,
    Module,
    Macro,
    DeriveAttribute,
}

impl DefinitionTypeInfo for RustDefinitionType {
    /// Convert RustDefinitionType to its string representation
    fn as_str(&self) -> &str {
        match self {
            RustDefinitionType::Struct => "Struct",
            RustDefinitionType::Enum => "Enum",
            RustDefinitionType::Union => "Union",
            RustDefinitionType::Trait => "Trait",
            RustDefinitionType::Function => "Function",
            RustDefinitionType::ConstFunction => "ConstFunction",
            RustDefinitionType::AsyncFunction => "AsyncFunction",
            RustDefinitionType::Method => "Method",
            RustDefinitionType::AsyncMethod => "AsyncMethod",
            RustDefinitionType::Constant => "Constant",
            RustDefinitionType::Static => "Static",
            RustDefinitionType::TypeAlias => "TypeAlias",
            RustDefinitionType::Module => "Module",
            RustDefinitionType::Macro => "Macro",
            RustDefinitionType::DeriveAttribute => "DeriveAttribute",
        }
    }
}