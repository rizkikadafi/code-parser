//! Generic definition structures for representing code definitions across languages
//!
//! This module provides generic data structures for representing definitions found in source code.
//! It is designed to be language-agnostic while allowing for language-specific extensions through
//! generics and trait implementations.

use std::collections::HashMap;

use crate::fqn::Fqn;
use crate::rules::MatchInfo;
use crate::AnalysisResult;

/// Generic Definition Information structure
///
/// This represents a definition found in source code with its metadata.
/// It is generic over both the definition type (`T`) and the FQN type (`F`)
/// to allow language-specific implementations while maintaining a common structure.
///
/// # Type Parameters
/// - `T`: The definition type enum (language-specific)
/// - `F`: The FQN type (defaults to `Fqn<String>` but can be language-specific)
///
/// # Examples
///
/// ```rust
/// use parser_core::definitions::DefinitionInfo;
/// use parser_core::fqn::Fqn;
///
/// // For a language-specific definition type
/// #[derive(Debug, Clone, PartialEq)]
/// enum RubyDefinitionType {
///     Class,
///     Module,
///     Method,
/// }
///
/// // Ruby-specific FQN type
/// type RubyFqn = Fqn<String>;
///
/// // Ruby-specific definition with Ruby FQN
/// type RubyDefinitionInfo = DefinitionInfo<RubyDefinitionType, RubyFqn>;
/// ```
#[derive(Debug, Clone)]
pub struct DefinitionInfo<T, F = Fqn<String>> {
    /// The type of definition (class, method, etc.) - language-specific
    pub definition_type: T,
    /// The name of the definition
    pub name: String,
    /// The fully qualified name of the definition (language-specific)
    pub fqn: Option<F>,
    /// The match information from the rule engine
    pub match_info: MatchInfo,
}

impl<T, F> DefinitionInfo<T, F> {
    /// Create a new definition info with the specified parameters
    pub fn new(definition_type: T, name: String, fqn: Option<F>, match_info: MatchInfo) -> Self {
        Self {
            definition_type,
            name,
            fqn,
            match_info,
        }
    }
}

/// Trait for definition types that can be converted to string representations
/// This enables generic processing of definitions across different languages
pub trait DefinitionTypeInfo {
    /// Get the string representation of this definition type
    fn as_str(&self) -> &str;
}

/// Trait for common definition lookup operations
///
/// This trait provides common operations for working with collections of definitions,
/// allowing for easy filtering and searching of definitions by type or name.
pub trait DefinitionLookup<T, F> {
    /// Get definitions of a specific type
    fn definitions_of_type(&self, def_type: &T) -> Vec<&DefinitionInfo<T, F>>;

    /// Get definitions by name (case-sensitive)
    fn definitions_by_name(&self, name: &str) -> Vec<&DefinitionInfo<T, F>>;

    /// Count definitions by type
    fn count_definitions_by_type(&self) -> HashMap<T, usize>
    where
        T: Clone + std::hash::Hash + Eq;

    /// Get all definition names
    fn definition_names(&self) -> Vec<&str>;

    /// Get all definitions with FQNs
    fn definitions_with_fqn(&self) -> Vec<&DefinitionInfo<T, F>>;
}

impl<T, F> DefinitionLookup<T, F> for AnalysisResult<T, F>
where
    T: PartialEq + Clone + std::hash::Hash + Eq,
{
    fn definitions_of_type(&self, def_type: &T) -> Vec<&DefinitionInfo<T, F>> {
        self.definitions
            .iter()
            .filter(|def| &def.definition_type == def_type)
            .collect()
    }

    fn definitions_by_name(&self, name: &str) -> Vec<&DefinitionInfo<T, F>> {
        self.definitions
            .iter()
            .filter(|def| def.name == name)
            .collect()
    }

    fn count_definitions_by_type(&self) -> HashMap<T, usize> {
        let mut counts = HashMap::new();
        for def in &self.definitions {
            *counts.entry(def.definition_type.clone()).or_insert(0) += 1;
        }
        counts
    }

    fn definition_names(&self) -> Vec<&str> {
        self.definitions
            .iter()
            .map(|def| def.name.as_str())
            .collect()
    }

    fn definitions_with_fqn(&self) -> Vec<&DefinitionInfo<T, F>> {
        self.definitions
            .iter()
            .filter(|def| def.fqn.is_some())
            .collect()
    }
}
