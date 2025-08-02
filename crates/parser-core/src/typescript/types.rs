use std::sync::Arc;

use ast_grep_core::Node;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_language::SupportLang;
use rust_lapper::{Interval, Lapper};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

use crate::definitions::DefinitionInfo;
use crate::fqn::FQNPart;
use crate::imports::ImportIdentifier;
use crate::imports::ImportTypeInfo;
use crate::imports::ImportedSymbolInfo;
use crate::references::{ReferenceInfo, ReferenceTarget, TargetResolution};
use crate::utils::Range;

// typescript/fqn.rs

pub type TypeScriptFqnPart = FQNPart<TypeScriptDefinitionType>;
pub type TypeScriptFqn = Arc<SmallVec<[TypeScriptFqnPart; 8]>>;

pub type TypeScriptNodeFqnMap<'a> =
    FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, TypeScriptFqn)>;

// typescript/definitions.rs
pub type TypeScriptDefinitionInfo = DefinitionInfo<TypeScriptDefinitionType, TypeScriptFqn>;

/// Types of definitions that can be found in TS/JS code
#[derive(Debug, Clone, PartialEq, Eq, Hash, Copy)]
pub enum TypeScriptDefinitionType {
    Class,
    NamedClassExpression,
    Method,
    Function,
    NamedFunctionExpression,
    NamedArrowFunction,
    NamedGeneratorFunctionExpression,
    NamedGeneratorFunctionDeclaration,
    NamedCallExpression,
    Interface,
    Namespace,
    Type,
    Enum,
}

impl TypeScriptDefinitionType {
    pub fn as_str(&self) -> &'static str {
        match self {
            TypeScriptDefinitionType::Class => "Class",
            TypeScriptDefinitionType::NamedClassExpression => "NamedClassExpression",
            TypeScriptDefinitionType::Method => "Method",
            TypeScriptDefinitionType::Function => "Function",
            TypeScriptDefinitionType::NamedArrowFunction => "NamedArrowFunction",
            TypeScriptDefinitionType::NamedFunctionExpression => "NamedFunctionExpression",
            TypeScriptDefinitionType::NamedGeneratorFunctionExpression => {
                "NamedGeneratorFunctionExpression"
            }
            TypeScriptDefinitionType::NamedGeneratorFunctionDeclaration => {
                "NamedGeneratorFunctionDeclaration"
            }
            TypeScriptDefinitionType::NamedCallExpression => "NamedCallExpression",
            TypeScriptDefinitionType::Interface => "Interface",
            TypeScriptDefinitionType::Namespace => "Namespace",
            TypeScriptDefinitionType::Type => "Type",
            TypeScriptDefinitionType::Enum => "Enum",
        }
    }

    pub fn from_node_kind(node_kind: &str) -> Option<TypeScriptDefinitionType> {
        match node_kind {
            "class" => Some(TypeScriptDefinitionType::NamedClassExpression),
            "class_declaration" => Some(TypeScriptDefinitionType::Class),
            "method_definition" => Some(TypeScriptDefinitionType::Method),
            "function_declaration" => Some(TypeScriptDefinitionType::Function),
            "arrow_function" => Some(TypeScriptDefinitionType::NamedArrowFunction),
            "function_expression" => Some(TypeScriptDefinitionType::NamedFunctionExpression),
            "generator_function" => {
                Some(TypeScriptDefinitionType::NamedGeneratorFunctionExpression)
            }
            "generator_function_declaration" => {
                Some(TypeScriptDefinitionType::NamedGeneratorFunctionDeclaration)
            }
            "call_expression" => Some(TypeScriptDefinitionType::NamedCallExpression),
            "interface_declaration" => Some(TypeScriptDefinitionType::Interface),
            "type_alias_declaration" => Some(TypeScriptDefinitionType::Type),
            "internal_module" => Some(TypeScriptDefinitionType::Namespace),
            "enum_declaration" => Some(TypeScriptDefinitionType::Enum),
            _ => None,
        }
    }

    pub fn to_node_kind(&self) -> &str {
        match self {
            TypeScriptDefinitionType::Class => "class",
            TypeScriptDefinitionType::NamedClassExpression => "class",
            TypeScriptDefinitionType::Method => "method_definition",
            TypeScriptDefinitionType::Function => "function_declaration",
            TypeScriptDefinitionType::NamedArrowFunction => "arrow_function",
            TypeScriptDefinitionType::NamedFunctionExpression => "function_expression",
            TypeScriptDefinitionType::NamedGeneratorFunctionExpression => "generator_function",
            TypeScriptDefinitionType::NamedGeneratorFunctionDeclaration => {
                "generator_function_declaration"
            }
            TypeScriptDefinitionType::NamedCallExpression => "call_expression",
            TypeScriptDefinitionType::Interface => "interface_declaration",
            TypeScriptDefinitionType::Namespace => "internal_module",
            TypeScriptDefinitionType::Type => "type_alias_declaration",
            TypeScriptDefinitionType::Enum => "enum_declaration",
        }
    }
}

// Import types

/// Represents a TypeScript/JS import found in the code
pub type TypeScriptImportedSymbolInfo = ImportedSymbolInfo<TypeScriptImportType, TypeScriptFqn>;

/// Types of imported symbols that can be found in TypeScript/JavaScript code
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum TypeScriptImportType {
    DefaultImport,               // import React from 'react'
    NamedImport,                 // import { useState } from 'react'
    AliasedImport,               // import { Component as ReactComponent } from 'react'
    SvaRequireOrImport, // const VAR_NAME = opt<await> either(require('SOURCE'), import('SOURCE'))
    DestructuredImportOrRequire, // const { readFile } = opt<await> either(require('fs'), import('fs'))
    AliasedImportOrRequire, // const { readFile: fsRead } = opt<await> either(require('fs'), import('fs'))
    SideEffectImport,       // import 'reflect-metadata'
    SideEffectImportOrRequire, // import('reflect-metadata') or require('reflect-metadata')
    ImportAndRequire,       // import express = require('express')
    NamespaceImport,        // import * as React from 'react'
    // TODO: Capture type-information too
    TypeOnlyImport, // import type { FC } from 'react'
                    // ReExport,            // export { Component } from 'react'
}

impl ImportTypeInfo for TypeScriptImportType {
    fn as_str(&self) -> &str {
        match self {
            TypeScriptImportType::DefaultImport => "DefaultImport",
            TypeScriptImportType::NamedImport => "NamedImport",
            TypeScriptImportType::AliasedImport => "AliasedImport",
            TypeScriptImportType::ImportAndRequire => "ImportAndRequire",
            TypeScriptImportType::NamespaceImport => "NamespaceImport",
            TypeScriptImportType::SideEffectImport => "SideEffectImport",
            TypeScriptImportType::TypeOnlyImport => "TypeOnlyImport",
            TypeScriptImportType::SvaRequireOrImport => "SvaRequireOrImport",
            TypeScriptImportType::SideEffectImportOrRequire => "SideEffectImportOrRequire",
            TypeScriptImportType::DestructuredImportOrRequire => "DestructuredImportOrRequire",
            TypeScriptImportType::AliasedImportOrRequire => "AliasedImportOrRequire",
            // TypeScriptImportType::ReExport => "ReExport",
        }
    }
}

/// Type-safe constants for capture variable names used in the TypeScript import rules
pub mod ts_import_meta_vars {
    // Default imports: import React from 'react'
    pub const DEFAULT_IMPORT_NAME: &str = "DEFAULT_IMPORT_NAME";
    pub const DEFAULT_IMPORT_SOURCE: &str = "DEFAULT_IMPORT_SOURCE";

    // Named imports: import { useState } from 'react'
    pub const NAMED_IMPORT_NAME: &str = "NAMED_IMPORT_NAME";
    pub const NAMED_IMPORT_SOURCE: &str = "NAMED_IMPORT_SOURCE";

    // Aliased imports: import { Component as ReactComponent } from 'react'
    pub const ALIASED_IMPORT_ORIGINAL: &str = "ALIASED_IMPORT_ORIGINAL";
    pub const ALIASED_IMPORT_ALIAS: &str = "ALIASED_IMPORT_ALIAS";
    pub const ALIASED_IMPORT_SOURCE: &str = "ALIASED_IMPORT_SOURCE";

    // Require Or Import imports: const VAR_NAME = opt<await> either(require('SOURCE'), import('SOURCE'))
    pub const SVA_REQUIRE_OR_IMPORT_NAME: &str = "SVA_REQUIRE_OR_IMPORT_NAME";
    pub const SVA_REQUIRE_OR_IMPORT_SOURCE: &str = "SVA_REQUIRE_OR_IMPORT_SOURCE";

    // Destructured require: const { readFile } = opt<await> either(require('fs'), import('fs'))
    pub const DESTRUCTURED_REQUIRE_OR_IMPORT_NAME: &str = "DESTRUCTURED_REQUIRE_OR_IMPORT_NAME";
    pub const DESTRUCTURED_REQUIRE_OR_IMPORT_SOURCE: &str = "DESTRUCTURED_REQUIRE_OR_IMPORT_SOURCE";

    // Aliased require: const { readFile: fsRead } = opt<await> either(require('fs'), import('fs'))
    pub const ALIASED_REQUIRE_OR_IMPORT_NAME: &str = "ALIASED_REQUIRE_OR_IMPORT_NAME";
    pub const ALIASED_REQUIRE_OR_IMPORT_ALIAS: &str = "ALIASED_REQUIRE_OR_IMPORT_ALIAS";
    pub const ALIASED_REQUIRE_OR_IMPORT_SOURCE: &str = "ALIASED_REQUIRE_OR_IMPORT_SOURCE";

    // Namespace imports: import * as React from 'react'
    pub const NAMESPACE_IMPORT_NAME: &str = "NAMESPACE_IMPORT_NAME";
    pub const NAMESPACE_IMPORT_SOURCE: &str = "NAMESPACE_IMPORT_SOURCE";

    // Import-require: import express = require('express')
    pub const IMPORT_AND_REQUIRE_NAME: &str = "IMPORT_AND_REQUIRE_NAME";
    pub const IMPORT_AND_REQUIRE_SOURCE: &str = "IMPORT_AND_REQUIRE_SOURCE";

    // Side effect imports: import 'reflect-metadata'
    pub const SIDE_EFFECT_IMPORT_SOURCE: &str = "SIDE_EFFECT_IMPORT_SOURCE";

    // Side effect requires: opt<await> either(require('SOURCE'), import('SOURCE'))
    pub const SIDE_EFFECT_IMPORT_OR_REQUIRE_SOURCE: &str = "SIDE_EFFECT_IMPORT_OR_REQUIRE_SOURCE";

    // Type-only imports: import type { FC } from 'react'
    pub const TYPE_ONLY_IMPORT_NAME: &str = "TYPE_ONLY_IMPORT_NAME";
    pub const TYPE_ONLY_IMPORT_SOURCE: &str = "TYPE_ONLY_IMPORT_SOURCE";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeScriptReferenceType {
    FunctionCall,
    MethodCall,
    PropertyAccess,
    ConstructorCall,
    VariableReference,
}

// New comprehensive reference system based on generic structures

/// Types of symbols in TypeScript expressions
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TypeScriptSymbolType {
    /// Simple identifier: `variable`
    Identifier,
    /// Property access: `obj.property`
    Property,
    /// Method call object: `obj`
    MethodCallObject,
    /// Method call: `obj.method(arg)`
    MethodCall,
    /// Array/object index: `obj[key]`
    Index,
    /// Function call: `func()`
    Call,
    /// Constructor call: `new Class()`
    Constructor,
    /// Type reference: `MyType`
    Type,
    /// Namespace reference: `Namespace.member`
    Namespace,
    /// Argument: `func(arg)`
    Argument,
    /// Definition: `class MyClass`
    Definition,
    /// Import: `import { MyClass } from 'my-module'`
    Import,
    /// Reference: `MyClass`
    Reference,
}

/// Metadata for different types of references
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeScriptReferenceMetadata {
    /// Function or method call with argument information
    Call {
        /// Number of arguments passed
        arg_count: usize,
        /// Whether this is an async call (await expression)
        is_async: bool,
    },
    /// Property access metadata
    Property {
        /// Whether this is optional chaining (?.)
        is_optional: bool,
        /// Whether this is computed access ([])
        is_computed: bool,
    },
    /// Constructor call metadata
    Constructor {
        /// Number of arguments passed to constructor
        arg_count: usize,
    },
    /// Type reference metadata
    Type {
        /// Whether this is a type-only reference
        is_type_only: bool,
    },
    /// No additional metadata
    None,
}

/// An annotated symbol representing part of a TypeScript expression
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeScriptAnnotatedSymbol {
    /// The symbol text (e.g., "method" in "obj.method()")
    pub symbol: String,
    /// The range of this symbol in the source code
    pub range: Range,
    /// What type of symbol this is
    pub symbol_type: TypeScriptSymbolType,
    /// The resolved target of this symbol (if any)
    pub target: Option<TypeScriptReferenceTarget>,
    /// Additional metadata about this symbol
    pub metadata: Option<TypeScriptReferenceMetadata>,
}

impl TypeScriptAnnotatedSymbol {
    pub fn new(
        symbol: String,
        range: Range,
        symbol_type: TypeScriptSymbolType,
        target: Option<TypeScriptReferenceTarget>,
        metadata: Option<TypeScriptReferenceMetadata>,
    ) -> Self {
        Self {
            symbol,
            range,
            symbol_type,
            target,
            metadata,
        }
    }

    /// Create a simple identifier symbol
    pub fn identifier(symbol: String, range: Range) -> Self {
        Self::new(symbol, range, TypeScriptSymbolType::Identifier, None, None)
    }

    /// Create a property access symbol
    pub fn property(symbol: String, range: Range, is_optional: bool, is_computed: bool) -> Self {
        Self::new(
            symbol,
            range,
            TypeScriptSymbolType::Property,
            None,
            Some(TypeScriptReferenceMetadata::Property {
                is_optional,
                is_computed,
            }),
        )
    }

    /// Create a method call symbol
    pub fn method_call(symbol: String, range: Range, arg_count: usize, is_async: bool) -> Self {
        Self::new(
            symbol,
            range,
            TypeScriptSymbolType::MethodCall,
            None,
            Some(TypeScriptReferenceMetadata::Call {
                arg_count,
                is_async,
            }),
        )
    }

    /// Create a function call symbol
    pub fn function_call(symbol: String, range: Range, arg_count: usize, is_async: bool) -> Self {
        Self::new(
            symbol,
            range,
            TypeScriptSymbolType::Call,
            None,
            Some(TypeScriptReferenceMetadata::Call {
                arg_count,
                is_async,
            }),
        )
    }

    /// Create a constructor call symbol
    pub fn constructor_call(symbol: String, range: Range, arg_count: usize) -> Self {
        Self::new(
            symbol,
            range,
            TypeScriptSymbolType::Constructor,
            None,
            Some(TypeScriptReferenceMetadata::Constructor { arg_count }),
        )
    }
}

/// A TypeScript expression as a chain of connected symbols
/// This represents partial resolution - an expression that may need further resolution
/// in the indexer to determine the final target.
///
/// Examples:
/// - `obj.method()` -> [identifier("obj"), method("method")]
/// - `this.service.process()` -> [identifier("this"), property("service"), method("process")]
/// - `new MyClass().getInstance()` -> [constructor("MyClass"), method("getInstance")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeScriptExpression {
    /// The chain of symbols that make up this expression
    pub symbols: Vec<TypeScriptAnnotatedSymbol>,
    /// The full text of the expression
    pub full_text: String,
    /// The range covering the entire expression
    pub range: Range,
}

impl TypeScriptExpression {
    pub fn new(symbols: Vec<TypeScriptAnnotatedSymbol>, full_text: String, range: Range) -> Self {
        Self {
            symbols,
            full_text,
            range,
        }
    }

    /// Create a simple expression with a single symbol
    pub fn simple(symbol: TypeScriptAnnotatedSymbol) -> Self {
        let full_text = symbol.symbol.clone();
        let range = symbol.range;
        Self::new(vec![symbol], full_text, range)
    }

    /// Get the root symbol of the expression (the first one)
    pub fn root_symbol(&self) -> Option<&TypeScriptAnnotatedSymbol> {
        self.symbols.first()
    }

    /// Get the final symbol of the expression (the last one)
    pub fn final_symbol(&self) -> Option<&TypeScriptAnnotatedSymbol> {
        self.symbols.last()
    }

    /// Check if this is a simple identifier expression
    pub fn is_simple_identifier(&self) -> bool {
        self.symbols.len() == 1 && self.symbols[0].symbol_type == TypeScriptSymbolType::Identifier
    }

    /// Check if this expression represents a method call
    pub fn is_method_call(&self) -> bool {
        self.symbols.len() >= 2
            && matches!(
                self.symbols.last().map(|s| &s.symbol_type),
                Some(TypeScriptSymbolType::MethodCall)
            )
    }

    /// Check if this expression represents a property access chain
    pub fn is_property_chain(&self) -> bool {
        self.symbols.len() >= 2
            && self
                .symbols
                .iter()
                .skip(1)
                .all(|s| matches!(s.symbol_type, TypeScriptSymbolType::Property))
    }
}

// Update the existing type aliases to use the new generic structures
pub type TypeScriptTargetResolution =
    TargetResolution<TypeScriptDefinitionInfo, TypeScriptImportedSymbolInfo, TypeScriptExpression>;
pub type TypeScriptReferenceTarget = ReferenceTarget<TypeScriptTargetResolution>;
pub type TypeScriptReferenceInfo =
    ReferenceInfo<TypeScriptTargetResolution, TypeScriptReferenceType, TypeScriptReferenceMetadata>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeScriptSymbol {
    Definition(TypeScriptDefinitionInfo),
    Import(TypeScriptImportedSymbolInfo),
    Reference(TypeScriptReferenceInfo),
}

impl TypeScriptSymbol {
    pub fn name(&self) -> Option<String> {
        match self {
            TypeScriptSymbol::Definition(def) => Some(def.name.clone()),
            TypeScriptSymbol::Import(imp) => {
                if let Some(ImportIdentifier { name, alias }) = &imp.identifier {
                    match alias {
                        Some(alias) => Some(format!("{} as {}", name, alias)),
                        None => Some(name.clone()),
                    }
                } else {
                    None
                }
            }
            TypeScriptSymbol::Reference(r) => Some(r.name.clone()),
        }
    }

    pub fn symbol_type(&self) -> TypeScriptSymbolType {
        match self {
            TypeScriptSymbol::Definition(_) => TypeScriptSymbolType::Definition,
            TypeScriptSymbol::Import(_) => TypeScriptSymbolType::Import,
            TypeScriptSymbol::Reference(_) => TypeScriptSymbolType::Reference,
        }
    }

    pub fn range(&self) -> Range {
        match self {
            TypeScriptSymbol::Definition(def) => def.range,
            TypeScriptSymbol::Import(imp) => imp.range,
            TypeScriptSymbol::Reference(r) => r.range,
        }
    }
}

pub struct ByteRangeSpatialIndex {
    lapper: Lapper<u64, TypeScriptSymbol>,
}

impl ByteRangeSpatialIndex {
    pub fn new(symbols: Vec<(Range, TypeScriptSymbol)>) -> Self {
        let intervals: Vec<Interval<u64, TypeScriptSymbol>> = symbols
            .into_iter()
            .map(|(range, symbol)| Interval {
                start: range.byte_offset.0 as u64,
                stop: range.byte_offset.1 as u64,
                val: symbol,
            })
            .collect();

        Self {
            lapper: Lapper::new(intervals),
        }
    }

    // Find the nearest symbol that contains the given range
    pub fn find_containing(&self, start: u64, end: u64) -> Option<&TypeScriptSymbol> {
        self.lapper
            .find(start, end)
            .map(|interval| &interval.val)
            .filter(|symbol| {
                !(symbol.range().byte_offset.0 == start as usize
                    && symbol.range().byte_offset.1 == end as usize)
            })
            .next()
    }

    // Find all symbols contained within a given range
    pub fn find_contained(&self, start: u64, end: u64) -> Vec<&TypeScriptSymbol> {
        self.lapper
            .find(start, end)
            // .filter(|interval| interval.start >= start && interval.stop <= end)
            .map(|interval| &interval.val)
            .collect()
    }
}

// Your main spatial data structure
// pub type SpatialIndex = HashMap<String, ByteRangeSpatialIndex>; // path -> spatial index
