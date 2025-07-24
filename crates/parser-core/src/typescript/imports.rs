use crate::imports::ImportIdentifier;
use crate::rules::MatchWithNodes;
use crate::typescript::fqn::find_typescript_fqn_for_node;
use crate::typescript::types::{
    TypeScriptImportType, TypeScriptImportedSymbolInfo, TypeScriptNodeFqnMap,
};
use crate::typescript::typescript_ast::TypeScriptMatchKind;
use crate::utils::{Position, Range, node_to_range};
use rustc_hash::FxHashMap;

pub fn find_imports(
    matches: &[MatchWithNodes],
    node_fqn_map: &TypeScriptNodeFqnMap,
) -> Vec<TypeScriptImportedSymbolInfo> {
    todo!("Implement this");
}
