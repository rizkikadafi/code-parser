//! Generic analyzer structures for representing code analysis results across languages
//!
//! This module provides generic data structures for analyzing source code and returning
//! results with definitions. It is designed to be language-agnostic while allowing for
//! language-specific extensions through generics.

use crate::definitions::DefinitionInfo;

/// Generic analyzer for extracting definitions from source code
///
/// This analyzer is generic over the definition type and FQN type to allow
/// language-specific implementations while maintaining a common interface.
///
/// # Type Parameters
/// - `T`: The definition type enum (language-specific)
/// - `F`: The FQN type (language-specific)
pub struct Analyzer<T, F> {
    _phantom: std::marker::PhantomData<(T, F)>,
}

/// Generic result of analyzing source code
///
/// Contains all definitions found during analysis with methods for filtering
/// and accessing the results.
///
/// # Type Parameters
/// - `T`: The definition type enum (language-specific)
/// - `F`: The FQN type (language-specific)
pub struct AnalysisResult<T, F> {
    /// All definitions found in the code
    pub definitions: Vec<DefinitionInfo<T, F>>,
}

impl<T, F> Analyzer<T, F> {
    /// Create a new analyzer
    pub fn new() -> Self {
        Self {
            _phantom: std::marker::PhantomData,
        }
    }
}

impl<T, F> Default for Analyzer<T, F> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, F> AnalysisResult<T, F>
where
    T: Clone + PartialEq + Eq + std::hash::Hash,
{
    /// Create a new analysis result with the given definitions
    pub fn new(definitions: Vec<DefinitionInfo<T, F>>) -> Self {
        Self { definitions }
    }

    /// Get FQN strings for all definitions that have them
    /// Takes a function to convert FQN to string representation
    pub fn fqn_strings<ToString>(&self, fqn_to_string: ToString) -> Vec<String>
    where
        ToString: Fn(&F) -> String,
    {
        self.definitions
            .iter()
            .filter_map(|def| def.fqn.as_ref().map(&fqn_to_string))
            .collect()
    }
}
