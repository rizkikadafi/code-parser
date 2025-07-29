//! Generic structures for representing references across languages

use crate::utils::Range;

#[derive(Debug, Clone)]
pub enum ReferenceTarget<TargetResolutionType> {
    // Single, unambiguous target
    Resolved(TargetResolutionType),
    // Multiple possible targets (ambiguous reference)
    Ambiguous(Vec<TargetResolutionType>),
    // No target found
    Unresolved(),
}

#[derive(Debug, Clone)]
pub enum TargetResolution<DefinitionInfoType, ImportedSymbolInfoType, SymbolWithConnectorType> {
    // A definition (from the same file)
    Definition(DefinitionInfoType),
    // An imported symbol
    ImportedSymbol(ImportedSymbolInfoType),
    // An expression to be resolved later (e.g. in the indexer)
    Expression(Vec<SymbolWithConnectorType>),
}

#[derive(Debug, Clone)]
pub struct SymbolWithConnector<ConnectorType, ReferenceTargetType, Metadata = ()> {
    pub symbol: String,
    pub connector: ConnectorType,
    pub target: Option<ReferenceTargetType>,
    pub metadata: Option<Metadata>,
}

/// Generic reference data structure
///
/// Here is an example of how you'd implement this for Python:
///
/// ```rust
/// use parser_core::references::ReferenceInfo;
/// use parser_core::python::types::{PythonFqn, PythonDefinitionType, PythonImportType};
///
/// // Type of reference. For now we only consider function calls.
/// #[derive(Debug, Clone, PartialEq)]
/// enum PythonReferenceType {
///     Call // func()
/// }
///
/// // Type of connectors between symbols (e.g. `foo.bar[0]` -> [Identifier, Attribute, Index])
/// #[derive(Debug, Clone, PartialEq)]
/// enum PythonConnectorType {
///     Identifier, // obj
///     Attribute,  // obj.attr
///     Method,     // obj.method()
///     Index,      // obj[key]
///     Call        // obj()
/// }
///
/// // A symbol that connects to a prior symbol in an expression
/// type PythonSymbolWithConnector = SymbolWithConnector<PythonConnectorType, PythonReferenceTarget>;
///
/// // Resolved (or partially resolved) reference target
/// type PythonTargetResolution = TargetResolution<PythonDefinitionInfo, PythonImportedSymbolInfo, PythonSymbolWithConnector>;
///
/// // Finally, the Python-specific reference
/// type PythonReferenceInfo = ReferenceInfo<PythonTargetResolution, PythonReferenceType>;
/// ```
#[derive(Debug, Clone)]
pub struct ReferenceInfo<TargetResolutionType, ReferenceType, Metadata = ()> {
    // Name of the reference (e.g. "foo.bar" in `foo.bar()`)
    pub name: String,
    // Location of the reference
    pub range: Range,
    // What's being referenced (language-specific resolution info)
    pub target: ReferenceTarget<TargetResolutionType>,
    // Language-specific reference type
    pub reference_type: ReferenceType,
    // Language-specific metadata (e.g. argument types)
    pub metadata: Option<Metadata>,
}

impl<TargetResolutionType, ReferenceType, Metadata>
    ReferenceInfo<TargetResolutionType, ReferenceType, Metadata>
{
    pub fn new(
        name: String,
        range: Range,
        target: ReferenceTarget<TargetResolutionType>,
        reference_type: ReferenceType,
        metadata: Option<Metadata>,
    ) -> Self {
        Self {
            name,
            range,
            target,
            reference_type,
            metadata,
        }
    }
}
