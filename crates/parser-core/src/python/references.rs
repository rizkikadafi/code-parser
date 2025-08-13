use crate::{python::types::{
    PythonReferenceInfo, PythonReferenceType, PythonTargetResolution, SymbolTable
}, references::ReferenceTarget};

// Main

/// Resolves references
pub fn find_references(
    root_symbol_table: &SymbolTable
) -> Vec<PythonReferenceInfo> {
    let mut references = Vec::new();

    for symbol_table in traverse_symbol_table_tree(root_symbol_table) {
        for (reference_chain, reference_location) in symbol_table.references {
            let targets = resolve_reference(reference_chain, reference_location, symbol_table);
            let reference = PythonReferenceInfo {
                name: reference_chain.as_str(),
                range: reference_location,
                target: if targets.len() > 1 {
                    ReferenceTarget::Ambiguous(targets)
                } else if targets.len() == 1 {
                    ReferenceTarget::Resolved(targets[0])
                } else {
                    ReferenceTarget::Unresolved()
                },
                reference_type: PythonReferenceType::Call,
                metadata: None,
                scope: symbol_table.fqn
            };
        }
    }

    references
}

// Helpers

fn traverse_symbol_table_tree() {}

fn resolve_reference() -> Vec<PythonTargetResolution> {}