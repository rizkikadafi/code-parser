use std::collections::HashMap;

use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;

use crate::definitions::{DefinitionInfo, DefinitionTypeInfo};
use crate::fqn::{FQNPart, Fqn};
use crate::imports::{ImportTypeInfo, ImportedSymbolInfo};
use crate::references::{ReferenceInfo, ReferenceTarget, TargetResolution};
use crate::utils::Range;

/// Python-specific FQN part
pub type PythonFqnPart = FQNPart<PythonDefinitionType>;

/// Python-specific FQN
pub type PythonFqn = Fqn<PythonFqnPart>;

/// Maps node ranges to their corresponding AST nodes and FQN parts
pub type PythonNodeFqnMap<'a> = FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, PythonFqn)>;

// Definition types

/// Represents a Python definition found in the code
pub type PythonDefinitionInfo = DefinitionInfo<PythonDefinitionType, PythonFqn>;

/// Types of definitions that can be found in Python code
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PythonDefinitionType {
    Class,
    DecoratedClass,
    Method,
    AsyncMethod,
    DecoratedMethod,
    DecoratedAsyncMethod,
    Function,
    AsyncFunction,
    DecoratedFunction,
    DecoratedAsyncFunction,
    Lambda,
}

impl DefinitionTypeInfo for PythonDefinitionType {
    /// Convert PythonDefinitionType to its string representation
    fn as_str(&self) -> &str {
        match self {
            PythonDefinitionType::Class => "Class",
            PythonDefinitionType::DecoratedClass => "DecoratedClass",
            PythonDefinitionType::Function => "Function",
            PythonDefinitionType::AsyncFunction => "AsyncFunction",
            PythonDefinitionType::DecoratedFunction => "DecoratedFunction",
            PythonDefinitionType::DecoratedAsyncFunction => "DecoratedAsyncFunction",
            PythonDefinitionType::Method => "Method",
            PythonDefinitionType::AsyncMethod => "AsyncMethod",
            PythonDefinitionType::DecoratedMethod => "DecoratedMethod",
            PythonDefinitionType::DecoratedAsyncMethod => "DecoratedAsyncMethod",
            PythonDefinitionType::Lambda => "Lambda",
        }
    }
}

// Import types

/// Represents a Python definition found in the code
pub type PythonImportedSymbolInfo = ImportedSymbolInfo<PythonImportType, PythonFqn>;

/// Types of imported symbols that can be found in Python code
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PythonImportType {
    Import,                 // import module
    AliasedImport,          // import module as alias
    FromImport,             // from module import symbol
    AliasedFromImport,      // from module import symbol as alias
    WildcardImport,         // from module import *
    RelativeWildcardImport, // from . import *
    RelativeImport,         // from . import symbol
    AliasedRelativeImport,  // from . import symbol as alias
    FutureImport,           // from __future__ import symbol
    AliasedFutureImport,    // from __future__ import symbol as alias
}

impl ImportTypeInfo for PythonImportType {
    fn as_str(&self) -> &str {
        match self {
            PythonImportType::Import => "Import",
            PythonImportType::AliasedImport => "AliasedImport",
            PythonImportType::FromImport => "FromImport",
            PythonImportType::AliasedFromImport => "AliasedFromImport",
            PythonImportType::WildcardImport => "WildcardImport",
            PythonImportType::RelativeWildcardImport => "RelativeWildcardImport",
            PythonImportType::RelativeImport => "RelativeImport",
            PythonImportType::AliasedRelativeImport => "AliasedRelativeImport",
            PythonImportType::FutureImport => "FutureImport",
            PythonImportType::AliasedFutureImport => "AliasedFutureImport",
        }
    }
}

// References

/// Types of references (for now, we only care about function calls)
#[derive(Debug, Clone, PartialEq)]
pub enum PythonReferenceType {
    Call, // obj()
}

/// Type of symbols/constructs in an expression
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SymbolType {
    Identifier, // obj
    Attribute,  // obj.attr
    Method,     // obj.method()
    Index,      // obj[key]
    Call,       // obj()
    Receiver,   // self (refers to instance of a class)
}

// TODO: Refactor so that a symbol is always just a string, and there is instead
// also a Connector type (attribute, index, call)

/// Symbol used in an expression
#[derive(Debug, Clone)]
pub struct AnnotatedSymbol {
    /// Identifier
    pub symbol: String,
    /// How to interpet the symbol in the expression
    pub symbol_type: SymbolType,
    /// Target resolution of the symbol (None if we don't care about resolving it)
    pub target: Option<ReferenceTarget<PythonTargetResolution>>,
}

impl AnnotatedSymbol {
    pub fn new(
        symbol: String,
        symbol_type: SymbolType,
        target: Option<ReferenceTarget<PythonTargetResolution>>,
    ) -> Self {
        Self {
            symbol,
            symbol_type,
            target,
        }
    }

    pub fn unresolved(symbol: String, symbol_type: SymbolType) -> Self {
        Self {
            symbol,
            symbol_type,
            target: None,
        }
    }

    pub fn receiver() -> Self {
        Self {
            symbol: "".to_string(),
            symbol_type: SymbolType::Receiver,
            target: None,
        }
    }
}

/// Excluding `target` from hashing since we only care about the symbol and symbol type during lookup
impl PartialEq for AnnotatedSymbol {
    fn eq(&self, other: &Self) -> bool {
        self.symbol == other.symbol && self.symbol_type == other.symbol_type
    }
}
impl Eq for AnnotatedSymbol {}
impl std::hash::Hash for AnnotatedSymbol {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.symbol.hash(state);
        self.symbol_type.hash(state);
    }
}

/// A partial resolution (chain of connected symbols, i.e. an expression)
#[derive(Debug, Clone, Eq, Hash, PartialEq)]
pub struct AccessExpression {
    pub symbols: Vec<AnnotatedSymbol>,
}

impl AccessExpression {
    pub fn new(symbols: Vec<AnnotatedSymbol>) -> Self {
        Self { symbols: symbols }
    }
}

/// A resolved (or partially resolved) reference target
pub type PythonTargetResolution =
    TargetResolution<PythonDefinitionInfo, PythonImportedSymbolInfo, AccessExpression>;

/// Python-specific reference info
pub type PythonReferenceInfo = ReferenceInfo<PythonTargetResolution, PythonReferenceType>;

// Resolution

/// Types of methods in a class
#[derive(Debug, Clone, PartialEq)]
pub enum MethodType {
    Instance, // No decorator
    Class,    // @classmethod
    Static,   // @staticmethod
    Property, // @property
}

/// Scope-creating constructs
#[derive(Debug, Clone, PartialEq)]
pub enum ScopeType {
    // Isolated (i.e. names defined in the scope aren't accessible by the parent)
    Module,
    Function,
    Class,
    Lambda,

    // Partially isolated (i.e. some names leak into the parent scope, some don't)
    Comprehension,
    Generator,

    // Non-isolated (i.e. names defined in the scope are accessible by the parent)
    If,
    Elif,
    Else,
    Try,
    Except,
    For,
    While,
    MatchCase, // TODO: Look into this
}

/// A binding either adds or removes an item from the namespace
#[derive(Debug, Clone, PartialEq)]
pub enum BindingType {
    Assignment,
    Deletion,
}

/// Keeps track of the namespace in a scope
#[derive(Debug, Clone)]
pub struct SymbolTable {
    pub symbols: HashMap<AccessExpression, Vec<Binding>>,
    pub parent: Option<Box<SymbolTable>>,
    pub children: Vec<Box<SymbolTable>>,
    pub location: Range,
    pub scope_type: ScopeType,
}

impl SymbolTable {
    pub fn new(symbols: HashMap<AccessExpression, Vec<Binding>>, parent: Option<Box<SymbolTable>>, children: Vec<Box<SymbolTable>>, location: Range, scope_type: ScopeType) -> Self {
        Self {
            symbols,
            parent,
            children,
            location,
            scope_type
        }
    }

    pub fn from_parent(parent: &SymbolTable, location: Range, scope_type: ScopeType) -> Self {
        Self {
            symbols: HashMap::new(),
            parent: Some(Box::new(parent.clone())),
            children: Vec::new(),
            location,
            scope_type
        }
    }

    pub fn add_binding(&mut self, key: AccessExpression, value: Binding) {
        self.symbols.entry(key).or_insert_with(Vec::new).push(value);
    }

    pub fn add_child(&mut self, child: SymbolTable) {
        self.children.push(Box::new(child));
    }
}

/// Represents a binding of an expression to a target in the namespace
#[derive(Debug, Clone)]
pub struct Binding {
    /// Value that an expression is being bound to
    pub value: Option<PythonTargetResolution>,
    /// Location of the binding (i.e. where the binding takes effect)
    pub location: Range, // TODO: Change to a Position
    /// Type of binding
    pub binding_type: BindingType,
}

impl Binding {
    pub fn new(
        value: Option<PythonTargetResolution>,
        range: Range,
        binding_type: BindingType,
    ) -> Self {
        Self {
            value: value,
            location: range,
            binding_type: binding_type,
        }
    }

    /// Not a definition, symbol, or expression (e.g. a literal, like `x = 0`)
    pub fn dead_end(range: Range) -> Self {
        Self {
            value: None,
            location: range,
            binding_type: BindingType::Assignment,
        }
    }

    pub fn deletion(range: Range) -> Self {
        Self {
            value: None,
            location: range,
            binding_type: BindingType::Deletion,
        }
    }
}
