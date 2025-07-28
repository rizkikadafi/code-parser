//! Generic structures for representing references across languages

use crate::definitions::DefinitionInfo;
use crate::fqn::Fqn;
use crate::imports::ImportedSymbolInfo;
use crate::utils::Range;

#[derive(Debug, Clone)]
pub enum ReferenceTarget<DefinitionType, ImportType, FqnType = Fqn<String>> {
    // Single, definitively resolved reference
    Resolved(TargetResolution<DefinitionType, ImportType, FqnType>),
    // Multiple possible targets (ambiguous reference)
    Ambiguous(Vec<TargetResolution<DefinitionType, ImportType, FqnType>>),
    // Could not be resolved at all (e.g. a global, namespace-defined, or built-in symbol)
    Unresolved()
}

#[derive(Debug, Clone)]
pub enum TargetResolution<DefinitionType, ImportType, FqnType = Fqn<String>> {
    // Reference to a definition in the same file
    Definition(DefinitionInfo<DefinitionType, FqnType>),
    // Reference to an imported symbol
    Import(ImportedSymbolInfo<ImportType, FqnType>),
    // Partial resolution (for cross-file references)
    PartialResolution(Vec<PathSegment<DefinitionType, ImportType, FqnType>>)
}

#[derive(Debug, Clone)]
pub struct PathSegment<DefinitionType, ImportType, FqnType = Fqn<String>> {
    pub name: String,
    pub segment_type: SegmentType,
    pub target: Option<ReferenceTarget<DefinitionType, ImportType, FqnType>>,
}

#[derive(Debug, Clone)]
pub enum SegmentType {
    Identifier, // obj
    Attribute,  // obj.attr
    Method,     // obj.method()
    Index,      // obj[key]
    Call,       // obj()
}

/// Generic reference data structure
///
/// This represents a reference found in source code with its metadata.
///
/// # Examples
///
/// ```rust
/// use parser_core::references::ReferenceInfo;
/// use parser_core::python::types::{PythonFqn, PythonDefinitionType, PythonImportType};
///
/// // For a language-specific reference type
/// #[derive(Debug, Clone, PartialEq)]
/// enum PythonReferenceType {
///     MethodCall,
///     VariableReference,
///     SuperTypeReference,
/// }
///
/// // Python-specific reference
/// type PythonReferenceInfo = ReferenceInfo<PythonDefinitionType, PythonImportType, PythonReferenceType, PythonFqn, ()>;
/// ```
///
/// Note that DefinitionType, ImportType, ReferenceType, FqnType, and Metadata are all generic
/// type parameters.
#[derive(Debug, Clone)]
pub struct ReferenceInfo<
    DefinitionType,
    ImportType,
    ReferenceType,
    FqnType = Fqn<String>,
    Metadata = (),
> {
    // Name of the reference
    pub alias: String,
    // Location of the reference
    pub range: Range,
    // What's being referenced
    pub target: ReferenceTarget<DefinitionType, ImportType, FqnType>,
    // Language-specific reference type
    pub reference_type: ReferenceType,
    // Language-specific metadata (e.g. argument types)
    pub metadata: Option<Metadata>,
}

impl<DefinitionType, ImportType, ReferenceType, FqnType, Metadata>
    ReferenceInfo<DefinitionType, ImportType, ReferenceType, FqnType, Metadata>
{
    pub fn new(
        alias: String,
        range: Range,
        target: ReferenceTarget<DefinitionType, ImportType, FqnType>,
        reference_type: ReferenceType,
        metadata: Option<Metadata>,
    ) -> Self {
        Self {
            alias,
            range,
            target,
            reference_type,
            metadata,
        }
    }
}
