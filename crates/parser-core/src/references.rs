//! Generic structures for representing references across languages

use crate::definitions::DefinitionInfo;
use crate::fqn::Fqn;
use crate::imports::ImportedSymbolInfo;
use crate::utils::Range;

#[derive(Debug, Clone)]
pub enum ReferenceTarget<D, I, F = Fqn<String>> {
    // Reference to a definition in the same file
    Definition(DefinitionInfo<D, F>),
    // Reference to an imported symbol
    Import(ImportedSymbolInfo<I, F>),
    // Partially resolved cross-file reference
    PartialResolution(Vec<PathSegment<D, I, F>>),
    // Unresolved reference, e.g. to a global, namespace-defined, or built-in symbol
    Unresolved(),
}

#[derive(Debug, Clone)]
pub struct PathSegment<D, I, F = Fqn<String>> {
    pub name: String,
    pub segment_type: SegmentType,
    pub target: Option<ReferenceTarget<D, I, F>>,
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
/// Note that D = DefinitionType, I = ImportType, R = ReferenceType, F = Fqn, and M = Metadata are all generic
/// type parameters.
#[derive(Debug, Clone)]
pub struct ReferenceInfo<D, I, R, F = Fqn<String>, M = ()> {
    // Name of the reference
    pub alias: String,
    // Location of the reference
    pub range: Range,
    // What's being referenced
    pub target: ReferenceTarget<D, I, F>,
    // Language-specific reference type
    pub reference_type: R,
    // Language-specific metadata (e.g. argument types)
    pub metadata: Option<M>,
}

impl<D, I, R, F, M> ReferenceInfo<D, I, R, F, M> {
    pub fn new(
        alias: String,
        range: Range,
        target: ReferenceTarget<D, I, F>,
        reference_type: R,
        metadata: Option<M>,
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
