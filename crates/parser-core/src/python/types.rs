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

/// Symbol used in an expression
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Symbol {
    Identifier(Identifier), // x
    Connector(Connector),   // x.y, x[], x()
    Receiver(),             // 'self'
}

/// How a symbol is connected to the next in an expression
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Connector {
    Attribute, // x.y
    Call,      // x()
    Index,     // x[0]
}

/// Symbol used in an expression
#[derive(Debug, Clone)]
pub struct Identifier {
    pub identifier: String,
    /// Target resolution of the symbol (None if we don't care about resolving it)
    pub target: Option<ReferenceTarget<PythonTargetResolution>>,
}

impl Identifier {
    pub fn new(
        identifier: String,
        target: Option<ReferenceTarget<PythonTargetResolution>>,
    ) -> Self {
        Self { identifier, target }
    }

    pub fn unresolved(identifier: String) -> Self {
        Self {
            identifier,
            target: None,
        }
    }
}

/// Excluding `target` from hashing since we only care about the symbol and symbol type during lookup
impl PartialEq for Identifier {
    fn eq(&self, other: &Self) -> bool {
        self.identifier == other.identifier
    }
}
impl Eq for Identifier {}
impl std::hash::Hash for Identifier {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.identifier.hash(state);
    }
}

/// A partial resolution (chain of connected symbols, i.e. an expression)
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
}

/// A resolved (or partially resolved) reference target
pub type PythonTargetResolution =
    TargetResolution<PythonDefinitionInfo, PythonImportedSymbolInfo, SymbolChain>;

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

    // Semi-isolated (i.e. some names leak into the parent scope, some don't)
    Comprehension, // Includes generators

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

/// A binding either adds or removes an item from the namespace
#[derive(Debug, Clone, PartialEq)]
pub enum BindingType {
    Assignment,
    Deletion,
}

/// Index type for referring to symbol tables
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SymbolTableId(pub usize);

/// Container for all the symbol tables in the scope hierarchy
#[derive(Debug, Clone)]
pub struct SymbolTableTree {
    tables: Vec<SymbolTable>,
    root: SymbolTableId
}

impl SymbolTableTree {
    pub fn new(location: Range, scope_type: ScopeType) -> Self {
        let root_node = SymbolTable {
            symbols: HashMap::new(),
            parent: None,
            children: Vec::new(),
            location,
            scope_type
        };
        Self {
            tables: vec![root_node],
            root: SymbolTableId(0)
        }
    }

    /// Add a new symbol table as a child of the given parent
    pub fn add_child(
        &mut self,
        parent_id: SymbolTableId,
        location: Range,
        scope_type: ScopeType,
    ) -> SymbolTableId {
        let child_id = SymbolTableId(self.tables.len());
        
        let child_node = SymbolTable {
            symbols: HashMap::new(),
            parent: Some(parent_id),
            children: Vec::new(),
            location,
            scope_type,
        };
        
        self.tables.push(child_node);
        
        // Add child to parent's children list
        if let Some(parent) = self.tables.get_mut(parent_id.0) {
            parent.children.push(child_id);
        }
        
        child_id
    }

    /// Get a reference to a symbol table node
    pub fn get(&self, id: SymbolTableId) -> Option<&SymbolTable> {
        self.tables.get(id.0)
    }

    /// Get a mutable reference to a symbol table node
    pub fn get_mut(&mut self, id: SymbolTableId) -> Option<&mut SymbolTable> {
        self.tables.get_mut(id.0)
    }

    /// Add a binding to a specific symbol table
    pub fn add_binding(&mut self, table_id: SymbolTableId, key: SymbolChain, binding: Binding) {
        if let Some(table) = self.tables.get_mut(table_id.0) {
            table.symbols.entry(key).or_default().push(binding);
        }
    }

    /// Get the root table ID
    pub fn root(&self) -> SymbolTableId {
        self.root
    }

    /// Iterate over all tables in the tree
    pub fn iter(&self) -> impl Iterator<Item = (SymbolTableId, &SymbolTable)> {
        self.tables
            .iter()
            .enumerate()
            .map(|(i, node)| (SymbolTableId(i), node))
    }

    /// Walk up the parent chain from a given table
    pub fn ancestors(&self, mut id: SymbolTableId) -> Vec<SymbolTableId> {
        let mut result = vec![];
        while let Some(table) = self.get(id) {
            if let Some(parent_id) = table.parent {
                result.push(parent_id);
                id = parent_id;
            } else {
                break;
            }
        }
        result
    }

    /// Get all descendants of a table (depth-first)
    pub fn descendants(&self, id: SymbolTableId) -> Vec<SymbolTableId> {
        let mut result = vec![];
        let mut stack = vec![id];
        
        while let Some(current_id) = stack.pop() {
            if let Some(table) = self.get(current_id) {
                for &child_id in table.children.iter().rev() {
                    result.push(child_id);
                    stack.push(child_id);
                }
            }
        }
        
        result
    }
}

/// Keeps track of the namespace in a scope
#[derive(Debug, Clone)]
pub struct SymbolTable {
    pub symbols: HashMap<SymbolChain, Vec<Binding>>,
    pub parent: Option<SymbolTableId>,
    pub children: Vec<SymbolTableId>,
    pub location: Range,
    pub scope_type: ScopeType,
}

impl SymbolTable {
    pub fn new(
        symbols: HashMap<SymbolChain, Vec<Binding>>,
        parent: Option<SymbolTableId>,
        children: Vec<SymbolTableId>,
        location: Range,
        scope_type: ScopeType,
    ) -> Self {
        Self {
            symbols,
            parent,
            children,
            location,
            scope_type,
        }
    }

    pub fn add_binding(&mut self, key: SymbolChain, value: Binding) {
        self.symbols.entry(key).or_default().push(value);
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
            value,
            location: range,
            binding_type,
        }
    }

    /// An expression we don't care about (e.g. a literal, like `x = "Hello world") `)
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

/// Represents an assignment value (i.e. RHS of `var = ...`)
#[derive(Debug, Clone, PartialEq)]
pub enum ParsedExpression {
    SymbolChain(SymbolChain),
    Lambda(),
    Ignored(),
}
