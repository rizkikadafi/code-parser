//! Shared types for the Ruby parser
//!
//! This module defines the type hierarchy for Ruby language constructs that can appear
//! in Fully Qualified Names (FQNs).
//!
//! ## Type Hierarchy
//!
//! - `RubyFqnPartType`: Represents **any symbol** that can appear in an FQN path, including
//!   both definitions and contextual elements like modules, classes, and method receivers.
//!
//! - `RubyDefinitionType`: Represents **callable/definable** constructs that create new scopes
//!   or can be invoked. These are the primary targets for code analysis and indexing.

use crate::definitions::DefinitionTypeInfo;
use crate::fqn::FQNPart;
use crate::imports::ImportTypeInfo;
use crate::utils::Range;
use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::sync::Arc;

/// Macro to define the core Ruby definition types that can be called or invoked.
/// These represent the fundamental constructs that create new scopes or can be executed.
macro_rules! define_ruby_definition_types {
    ($(($variant:ident, $str_repr:literal, $doc:literal)),* $(,)?) => {
        /// Represents a **callable/definable** Ruby construct.
        ///
        /// These are the primary targets for code analysis because they:
        /// - Create new scopes (classes, modules)
        /// - Can be invoked/called (methods, lambdas, procs)
        /// - Represent reusable code units
        ///
        /// This is a **subset** of `RubyFqnPartType` - every definition type
        /// can appear in an FQN, but not every FQN part is a definition.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum RubyDefinitionType {
            $(
                #[doc = $doc]
                $variant,
            )*
        }

        impl DefinitionTypeInfo for RubyDefinitionType {
            fn as_str(&self) -> &str {
                match self {
                    $(RubyDefinitionType::$variant => $str_repr,)*
                }
            }
        }
    };
}

/// Macro to define all possible FQN part types, including both definitions and contextual elements.
macro_rules! define_ruby_fqn_part_types {
    (
        // Definition types that map directly from RubyDefinitionType
        definitions: [$(($def_variant:ident, $def_str:literal, $def_doc:literal)),* $(,)?],
        // Additional contextual types that can appear in FQNs but aren't definitions
        contextual: [$(($ctx_variant:ident, $ctx_str:literal, $ctx_doc:literal)),* $(,)?]
    ) => {
        /// Represents **any symbol** that can be part of a Ruby FQN path.
        ///
        /// This includes:
        /// - **Definition types**: Callable/definable constructs (classes, methods, etc.)
        /// - **Contextual types**: Supporting elements that provide context in FQNs
        ///   - `Constant`: Named constants that aren't callable
        ///   - `Receiver`: Objects that receive method calls (e.g., `user` in `user.method`)
        ///   - `Block`: Anonymous code blocks
        ///   - `Unknown`: Fallback for unrecognized constructs
        ///
        /// This is a **superset** of `RubyDefinitionType` - it includes all definition
        /// types plus additional contextual elements needed for complete FQN representation.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum RubyFqnPartType {
            // Definition types (these map 1:1 with RubyDefinitionType)
            $(
                #[doc = $def_doc]
                $def_variant,
            )*
            // Contextual types (these provide additional FQN context)
            $(
                #[doc = $ctx_doc]
                $ctx_variant,
            )*
        }

        impl RubyFqnPartType {
            pub fn as_str(&self) -> &'static str {
                match self {
                    $(RubyFqnPartType::$def_variant => $def_str,)*
                    $(RubyFqnPartType::$ctx_variant => $ctx_str,)*
                }
            }

            /// Check if this FQN part type represents a callable/definable construct.
            pub fn is_definition(&self) -> bool {
                matches!(self, $(RubyFqnPartType::$def_variant)|*)
            }
        }

        // Automatic conversion from definition types to FQN part types
        impl From<RubyDefinitionType> for RubyFqnPartType {
            fn from(def_type: RubyDefinitionType) -> Self {
                match def_type {
                    $(RubyDefinitionType::$def_variant => RubyFqnPartType::$def_variant,)*
                }
            }
        }

        // Fallible conversion from FQN part types to definition types
        impl TryFrom<RubyFqnPartType> for RubyDefinitionType {
            type Error = ();

            fn try_from(part_type: RubyFqnPartType) -> Result<Self, Self::Error> {
                match part_type {
                    $(RubyFqnPartType::$def_variant => Ok(RubyDefinitionType::$def_variant),)*
                    _ => Err(()), // Contextual types cannot be converted to definition types
                }
            }
        }
    };
}

/// Ruby AST node type constants from tree-sitter-ruby
pub mod node_types {
    pub const CLASS: &str = "class";
    pub const MODULE: &str = "module";
    pub const METHOD: &str = "method";
    pub const SINGLETON_METHOD: &str = "singleton_method";
    pub const ASSIGNMENT: &str = "assignment";
    pub const CALL: &str = "call";
    pub const DO_BLOCK: &str = "do_block";
    pub const BLOCK: &str = "block";
    pub const CONSTANT: &str = "constant";
    pub const IDENTIFIER: &str = "identifier";
    pub const INSTANCE_VARIABLE: &str = "instance_variable";
    pub const CLASS_VARIABLE: &str = "class_variable";
    pub const SELF: &str = "self";
    pub const RECEIVER: &str = "receiver";
    pub const HASH: &str = "hash";
    pub const ARRAY: &str = "array";
    pub const PAIR: &str = "pair";
    pub const ARGUMENT_LIST: &str = "argument_list";
}

// Define the core definition types with their string representations and documentation
define_ruby_definition_types! {
    (Class, "Class", "A Ruby class definition (`class MyClass`)"),
    (Module, "Module", "A Ruby module definition (`module MyModule`)"),
    (Method, "Method", "A Ruby method definition (`def my_method`)"),
    (SingletonMethod, "SingletonMethod", "A Ruby singleton method definition (`def self.my_method` or `def obj.my_method`)"),
    (Lambda, "Lambda", "A Ruby lambda expression (`lambda { |x| x + 1 }` or `-> { |x| x + 1 }`)"),
    (Proc, "Proc", "A Ruby proc expression (`Proc.new { |x| x + 1 }`)"),
}

// Define all FQN part types with comprehensive documentation
define_ruby_fqn_part_types! {
    definitions: [
        (Class, "Class", "A Ruby class (`class MyClass`) that can be part of an FQN path"),
        (Module, "Module", "A Ruby module (`module MyModule`) that can be part of an FQN path"),
        (Method, "Method", "A Ruby method (`def my_method`) that can be part of an FQN path"),
        (SingletonMethod, "SingletonMethod", "A Ruby singleton method (`def self.my_method`) that can be part of an FQN path"),
        (Lambda, "Lambda", "A Ruby lambda expression (`lambda { |x| x + 1 }`) that can be part of an FQN path"),
        (Proc, "Proc", "A Ruby proc expression (`Proc.new { |x| x + 1 }`) that can be part of an FQN path"),
    ],
    contextual: [
        (Constant, "Constant", "A Ruby constant (`MY_CONSTANT = 'value'`) that can be part of an FQN path"),
        (Receiver, "Receiver", "A Ruby method call receiver (`user` in `user.method`) that can be part of an FQN path"),
        (Block, "Block", "A Ruby anonymous block (`{ |x| x + 1 }`) that can be part of an FQN path"),
        (Unknown, "Unknown", "A fallback type for unrecognized constructs that appear in FQN paths"),
    ]
}

/// Ruby-specific FQN part with metadata
pub type RubyFqnPart = FQNPart<RubyFqnPartType>;

/// Ruby-specific FQN with rich metadata
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RubyFqn {
    /// Note: we use a SmallVec here because FQN parts shouldn't be too deep
    /// SmallVec will automatically spill over to the heap if it exceeds 8 elements
    /// https://crates.io/crates/smallvec
    pub parts: Arc<SmallVec<[RubyFqnPart; 8]>>,
}

impl RubyFqn {
    pub fn new(parts: SmallVec<[RubyFqnPart; 8]>) -> Self {
        Self {
            parts: Arc::new(parts),
        }
    }

    pub fn len(&self) -> usize {
        self.parts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }
}

/// Maps node ranges to their corresponding AST nodes and FQN parts
pub type RubyNodeFqnMap<'a> = FxHashMap<
    Range,
    (
        Node<'a, StrDoc<SupportLang>>,
        Arc<SmallVec<[RubyFqnPart; 8]>>,
    ),
>;

/// Represents a Ruby definition found in the code
/// This is now a type alias using the generic DefinitionInfo with Ruby-specific types
pub type RubyDefinitionInfo = crate::definitions::DefinitionInfo<RubyDefinitionType, RubyFqn>;

/// Macro to define Ruby import types covering all import mechanisms in Ruby
macro_rules! define_ruby_import_types {
    ($(($variant:ident, $str_repr:literal, $doc:literal)),* $(,)?) => {
        /// Comprehensive Ruby import types covering all import mechanisms in Ruby
        #[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
        pub enum RubyImportType {
            $(
                #[doc = $doc]
                $variant,
            )*
        }

        impl ImportTypeInfo for RubyImportType {
            fn as_str(&self) -> &str {
                match self {
                    $(RubyImportType::$variant => $str_repr,)*
                }
            }
        }
    };
}

// Define the comprehensive Ruby import types
define_ruby_import_types! {
    (Require, "Require", "Basic require statement: `require 'json'`"),
    (RequireRelative, "RequireRelative", "Relative require: `require_relative './helper'`"),
    (Load, "Load", "Load statement: `load 'script.rb'`"),
    (AutoLoad, "AutoLoad", "Autoload declaration: `autoload :Module, 'path/to/module'`"),
    (Include, "Include", "Module inclusion: `include MyModule`"),
    (Extend, "Extend", "Module extension: `extend MyModule`"),
    (Prepend, "Prepend", "Module prepending: `prepend MyModule`"),
}