//! Generic structures for representing imported symbols across languages
//!
//! This module provides generic data structures for representing imports found in source code.

use std::collections::HashMap;

use crate::fqn::Fqn;
use crate::rules::MatchInfo;
use crate::utils::Range;
use crate::AnalysisResult;

/// Generic imported symbol information structure
///
/// This represents an imported symbol found in source code with its metadata.
/// It is generic over both the import type and the FQN type to allow
/// language-specific implementations while maintaing a common structure.
///
/// # Examples
///
/// ```rust
/// use parser_core::imports::ImportedSymbolInfo;
///
/// // For a language-specific import type
/// #[derive(Debug, Clone, PartialEq)]
/// enum PythonImportType {
///     Import,                    // import module
///     AliasedImport,             // import module as alias
///     FromImport,                // from module import symbol
///     AliasedFromImport,         // from module import symbol as alias
///     Wildcard,                  // from module import *
///     RelativeFromImport,        // from .. import symbol
///     AliasedRelativeFromImport, // from .. import symbol as alias
///     AliasedRelativeImport,     // import .module as alias (uncommon)
/// }
///
/// // Python-specific import with Python FQN
/// type PythonImportedSymbolInfo = ImportedSymbolInfo<PythonImportType, PythonFqn>;
/// ```
#[derive(Debug, Clone)]
pub struct ImportedSymbolInfo<ImportType, FqnType = Fqn<String>> {
    /// The type of import (regular, from, aliased, wildcard, etc.) - language-specific
    pub import_type: ImportType,
    /// The local name of the imported symbol (* if wildcard, alias if renamed, otherwise same as imported name)
    pub name: String,
    /// The fully qualified name of the imported symbol
    pub fqn: String,
    /// Location of the enclosing import statement
    pub range: Range,
    /// Scope in which the import was made - language-specific
    pub scope: Option<FqnType>,
    /// The match information from the rule engine
    pub match_info: MatchInfo,
}

impl<ImportType, FqnType> ImportedSymbolInfo<ImportType, FqnType> {
    /// Create a new imported symbol info with the specified parameters
    pub fn new(
        import_type: ImportType,
        name: String,
        fqn: String,
        range: Range,
        scope: Option<FqnType>,
        match_info: MatchInfo,
    ) -> Self {
        Self {
            import_type,
            name,
            fqn,
            range,
            scope,
            match_info,
        }
    }
}

/// Trait for import types that can be converted to string representations
pub trait ImportTypeInfo {
    /// Get the string representation of this import type
    fn as_str(&self) -> &str;
}

/// Trait for common import lookup operations
///
/// This trait provides common operations for working with collections of imported symbols,
/// allowing for easy filtering and searching of imports by type, name, or source.
pub trait ImportLookup<FqnType, DefinitionType, ImportType> {
    /// Get imports of a specific type
    fn imports_of_type(
        &self,
        import_type: &ImportType,
    ) -> Vec<&ImportedSymbolInfo<ImportType, FqnType>>;

    /// Get imports by local name (case-sensitive)
    fn imports_by_name(&self, name: &str) -> Vec<&ImportedSymbolInfo<ImportType, FqnType>>;

    /// Get imports by FQN (case-sensitive)
    fn imports_by_fqn(&self, fqn: &str) -> Vec<&ImportedSymbolInfo<ImportType, FqnType>>;

    /// Count imports by type
    fn count_imports_by_type(&self) -> HashMap<ImportType, usize>
    where
        ImportType: Clone + std::hash::Hash + Eq;

    /// Get all imported symbol names (local names)
    fn imported_names(&self) -> Vec<&str>;
}

impl<FqnType, DefinitionType, ImportType> ImportLookup<FqnType, DefinitionType, ImportType>
    for AnalysisResult<FqnType, DefinitionType, ImportType>
where
    ImportType: PartialEq + Clone + std::hash::Hash + Eq,
{
    fn imports_of_type(
        &self,
        import_type: &ImportType,
    ) -> Vec<&ImportedSymbolInfo<ImportType, FqnType>> {
        self.imports
            .iter()
            .filter(|import| &import.import_type == import_type)
            .collect()
    }

    fn imports_by_name(&self, name: &str) -> Vec<&ImportedSymbolInfo<ImportType, FqnType>> {
        self.imports
            .iter()
            .filter(|import| import.name == name)
            .collect()
    }

    fn imports_by_fqn(&self, fqn: &str) -> Vec<&ImportedSymbolInfo<ImportType, FqnType>> {
        self.imports
            .iter()
            .filter(|import| import.fqn == fqn)
            .collect()
    }

    fn count_imports_by_type(&self) -> HashMap<ImportType, usize> {
        let mut counts = HashMap::new();
        for import in &self.imports {
            *counts.entry(import.import_type.clone()).or_insert(0) += 1;
        }
        counts
    }

    fn imported_names(&self) -> Vec<&str> {
        self.imports
            .iter()
            .map(|import| import.name.as_str())
            .collect()
    }
}
