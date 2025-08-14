use std::collections::HashMap;
use std::hash::{Hash, Hasher};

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

/// Symbol used in an expression
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Symbol {
    Identifier(String),   // x
    Connector(Connector), // x.y, x[], x()
    Receiver(),           // 'self'
}

/// How a symbol is connected to the next in an expression
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Connector {
    Attribute, // x.y
    Call,      // x()
    Index,     // x[0]
}

/// A chain of connected symbols (e.g. an expression)
#[derive(Debug, Clone, Eq, Hash, PartialEq)]
pub struct SymbolChain {
    pub symbols: Vec<Symbol>,
}

impl SymbolChain {
    pub fn new(symbols: Vec<Symbol>) -> Self {
        Self { symbols }
    }

    pub fn is_identifier(&self) -> bool {
        self.symbols.len() == 1 && matches!(self.symbols[0], Symbol::Identifier(_))
    }

    pub fn as_str(&self) -> String {
        self.symbols.iter().map(|s| match s {
            Symbol::Identifier(id) => id.clone(),
            Symbol::Connector(con) => match con {
                Connector::Attribute => ".".to_string(),
                Connector::Call => "()".to_string(),
                Connector::Index => "[]".to_string(),
            },
            Symbol::Receiver() => ":self:".to_string(), // Wrapped in `:` to make it unique
        }).collect::<Vec<String>>().join("")
    }
}

/// A partially resolved symbol chain (i.e. only a sub-chain is resolved)
#[derive(Debug, Clone)]
pub struct PartialResolution {
    pub symbol_chain: SymbolChain,
    pub index: usize, // Index of the tail of the resolved sub-chain
    pub target: Box<PythonTargetResolution>,
}

/// A resolved (or partially resolved) reference target
pub type PythonTargetResolution =
    TargetResolution<PythonDefinitionInfo, PythonImportedSymbolInfo, PartialResolution>;

/// Python-specific reference info
pub type PythonReferenceInfo = ReferenceInfo<PythonTargetResolution, PythonReferenceType, (), PythonFqn>;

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
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ScopeType {
    // Isolated (i.e. names defined in the scope aren't accessible by the parent)
    Module,
    Function,
    Class,
    Lambda,

    // Semi-isolated (i.e. some names leak into the parent scope, some don't)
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
    Case,
    DefaultCase,
}

/// Keeps track of the namespace in a scope
#[derive(Debug, Clone)]
pub struct SymbolTable {
    pub symbols: HashMap<SymbolChain, Vec<Binding>>,
    pub parent: Option<Box<SymbolTable>>,
    pub children: Vec<Box<SymbolTable>>,
    pub location: Range,
    pub scope_type: ScopeType,
    pub fqn: Option<PythonFqn>,
    pub references: Vec<(SymbolChain, Range)>
}

impl PartialEq for SymbolTable {
    fn eq(&self, other: &Self) -> bool {
        self.location == other.location && self.scope_type == other.scope_type
    }
}

impl Eq for SymbolTable {}

impl Hash for SymbolTable {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.location.hash(state);
        self.scope_type.hash(state);
    }
}

impl SymbolTable {
    pub fn new(
        symbols: HashMap<SymbolChain, Vec<Binding>>,
        parent: Option<Box<SymbolTable>>,
        children: Vec<Box<SymbolTable>>,
        location: Range,
        scope_type: ScopeType,
        fqn: Option<PythonFqn>,
        references: Vec<(SymbolChain, Range)>
    ) -> Self {
        Self {
            symbols,
            parent,
            children,
            location,
            scope_type,
            fqn,
            references
        }
    }

    pub fn from_parent(parent: &SymbolTable, location: Range, scope_type: ScopeType, fqn: Option<PythonFqn>) -> Self {
        Self {
            symbols: HashMap::new(),
            parent: Some(Box::new(parent.clone())),
            children: Vec::new(),
            location,
            scope_type,
            fqn,
            references: Vec::new()
        }
    }

    pub fn add_binding(&mut self, key: SymbolChain, value: Binding) {
        self.symbols.entry(key).or_default().push(value);
    }

    pub fn add_reference(&mut self, symbol_chain: SymbolChain, range: Range) {
        self.references.push((symbol_chain, range));
    }

    pub fn add_child(&mut self, child: SymbolTable) {
        self.children.push(Box::new(child));
    }
}

/// Represents a binding of an expression to a target in the namespace
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Binding {
    /// Value that an expression is being bound to
    pub value: BindingValue,
    /// Location of the binding (i.e. where the binding takes effect)
    pub location: Range, // TODO: Change to a Position
    /// Type of binding
    pub binding_type: BindingType,
}

impl Binding {
    pub fn new(
        value: BindingValue,
        range: Range,
        binding_type: BindingType,
    ) -> Self {
        Self {
            value,
            location: range,
            binding_type,
        }
    }

    /// An expression we don't care about (e.g. a literal, like `x = "Hello world") `)
    pub fn dead_end(range: Range) -> Self {
        Self {
            value: BindingValue::DeadEnd(),
            location: range,
            binding_type: BindingType::Assignment,
        }
    }

    pub fn deletion(range: Range) -> Self {
        Self {
            value: BindingValue::DeadEnd(),
            location: range,
            binding_type: BindingType::Deletion,
        }
    }
}

/// A binding either adds or removes an item from the namespace
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum BindingType {
    Assignment,
    Deletion,
}

/// Represents a binding value (e.g. y in `x = y`)
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum BindingValue {
    Definition(PythonDefinitionInfo),
    ImportedSymbol(PythonImportedSymbolInfo),
    SymbolChain(SymbolChain),
    DeadEnd()
}

/// Represents an assignment value (i.e. RHS of `var = ...`)
#[derive(Debug, Clone, PartialEq)]
pub enum ParsedExpression {
    SymbolChain(SymbolChain),
    Lambda(),
    Ignored(),
}
