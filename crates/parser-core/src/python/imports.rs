use crate::imports::{ImportedSymbolInfo, ImportTypeInfo, ImportIdentifier};
use crate::python::fqn::{find_python_fqn_for_node, PythonFqn, PythonNodeFqnMap};
use crate::python::python_ast::PythonMatchKind;
use crate::rules::MatchWithNodes;
use crate::utils::{Position, Range};
use rustc_hash::FxHashMap;

/// Type-safe constants for capture variable names used in the rule engine
pub mod meta_vars {
    pub const IMPORT_STATEMENT: &str = "IMPORT_STATEMENT";
    pub const IMPORT_PATH: &str = "IMPORT_PATH";
    pub const ALIASED_IMPORT_PATH: &str = "ALIASED_IMPORT_PATH";
    pub const FROM_IMPORT_PATH: &str = "FROM_IMPORT_PATH";
    pub const ALIASED_FROM_IMPORT_PATH: &str = "ALIASED_FROM_IMPORT_PATH";
    pub const WILDCARD_IMPORT_PATH: &str = "WILDCARD_IMPORT_PATH";
    pub const RELATIVE_IMPORT_PATH: &str = "RELATIVE_IMPORT_PATH";
    pub const ALIASED_RELATIVE_IMPORT_PATH: &str = "ALIASED_RELATIVE_IMPORT_PATH";
    pub const RELATIVE_WILDCARD_IMPORT_PATH: &str = "RELATIVE_WILDCARD_IMPORT_PATH";
    pub const FUTURE_IMPORT_PATH: &str = "FUTURE_IMPORT_PATH";
    pub const ALIASED_FUTURE_IMPORT_PATH: &str = "ALIASED_FUTURE_IMPORT_PATH";
    pub const FROM_IMPORT_SYMBOL: &str = "FROM_IMPORT_SYMBOL";
    pub const ALIASED_FROM_IMPORT_SYMBOL: &str = "ALIASED_FROM_IMPORT_SYMBOL";
    pub const RELATIVE_IMPORT_SYMBOL: &str = "RELATIVE_IMPORT_SYMBOL";
    pub const ALIASED_RELATIVE_IMPORT_SYMBOL: &str = "ALIASED_RELATIVE_IMPORT_SYMBOL";
    pub const FUTURE_IMPORT_SYMBOL: &str = "FUTURE_IMPORT_SYMBOL";
    pub const ALIASED_FUTURE_IMPORT_SYMBOL: &str = "ALIASED_FUTURE_IMPORT_SYMBOL";
    pub const ALIASED_IMPORT_ALIAS: &str = "ALIASED_IMPORT_ALIAS";
    pub const ALIASED_FROM_IMPORT_ALIAS: &str = "ALIASED_FROM_IMPORT_ALIAS";
    pub const ALIASED_RELATIVE_IMPORT_ALIAS: &str = "ALIASED_RELATIVE_IMPORT_ALIAS";
    pub const ALIASED_FUTURE_IMPORT_ALIAS: &str = "ALIASED_FUTURE_IMPORT_ALIAS";
}

/// Configuration for extracting different types of imports
#[derive(Debug)]
struct ImportedSymbolExtractor {
    import_type: PythonImportType,
    import_path: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<String>,
    identifier: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<ImportIdentifier>,
}

/// Represents a Python definition found in the code
pub type PythonImportedSymbolInfo = ImportedSymbolInfo<PythonImportType, PythonFqn>;

/// Types of imported symbols that can be found in Python code
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PythonImportType {
    Import,                // import module
    AliasedImport,         // import module as alias
    FromImport,            // from module import symbol
    AliasedFromImport,     // from module import symbol as alias
    Wildcard,              // from module import *
    RelativeWildcard,      // from . import *
    RelativeImport,        // from . import symbol
    AliasedRelativeImport, // from . import symbol as alias
    FutureImport,          // from __future__ import symbol
    AliasedFutureImport    // from __future__ import symbol as alias
}

impl ImportTypeInfo for PythonImportType {
    fn as_str(&self) -> &str {
        match self {
            PythonImportType::Import => "Import",
            PythonImportType::AliasedImport => "AliasedImport",
            PythonImportType::FromImport => "FromImport",
            PythonImportType::AliasedFromImport => "AliasedFromImport",
            PythonImportType::Wildcard => "Wildcard",
            PythonImportType::RelativeWildcard => "RelativeWildcard",
            PythonImportType::RelativeImport => "RelativeImport",
            PythonImportType::AliasedRelativeImport => "AliasedRelativeImport",
            PythonImportType::FutureImport => "FutureImport",
            PythonImportType::AliasedFutureImport => "AliasedFutureImport",
        }
    }
}

/// Unified entry point for finding imported symbols
pub fn find_imports(
    matches: &[MatchWithNodes],
    node_fqn_map: &PythonNodeFqnMap,
) -> Vec<PythonImportedSymbolInfo> {
    let mut imported_symbols = Vec::new();

    for match_item in matches {
        // Only process import matches
        if PythonMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != PythonMatchKind::ImportedSymbol
        {
            continue;
        }

        // Extract imported symbol based on the captured variables
        if let Some(imported_symbol_info) = extract_imported_symbol_info(match_item, node_fqn_map) {
            imported_symbols.push(imported_symbol_info);
        }
    }

    imported_symbols
}

/// Create the imported symbol extractors configuration with enhanced env_var tracking
fn create_imported_symbol_extractors() -> Vec<ImportedSymbolExtractor> {
    use meta_vars::*;

    vec![
        ImportedSymbolExtractor {
            import_type: PythonImportType::Import,
            import_path: |env| env.get(IMPORT_PATH).map(|node| node.text.clone()),
            identifier: |env| {
                if let Some(name) = env.get(IMPORT_PATH).map(|node| node.text.clone()) {
                    Some(ImportIdentifier {
                        name,
                        alias: None
                    })
                } else {
                    None
                }
            }
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::AliasedImport,
            import_path: |env| env.get(ALIASED_IMPORT_PATH).map(|node| node.text.clone()),
            identifier: |env| {
                if let Some(name) = env.get(ALIASED_IMPORT_PATH).map(|node| node.text.clone()) {
                    Some(ImportIdentifier {
                        name,
                        alias: env.get(ALIASED_IMPORT_ALIAS).map(|node| node.text.clone())
                    })
                } else {
                    None
                }
            }
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::FromImport,
            import_path: |env| env.get(FROM_IMPORT_PATH).map(|node| node.text.clone()),
            identifier: |env| {
                if let Some(name) = env.get(FROM_IMPORT_SYMBOL).map(|node| node.text.clone()) {
                    Some(ImportIdentifier {
                        name,
                        alias: None
                    })
                } else {
                    None
                }
            }
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::AliasedFromImport,
            import_path: |env| env.get(ALIASED_FROM_IMPORT_PATH).map(|node| node.text.clone()),
            identifier: |env| {
                if let Some(name) = env.get(ALIASED_FROM_IMPORT_SYMBOL).map(|node| node.text.clone()) {
                    Some(ImportIdentifier {
                        name,
                        alias: env.get(ALIASED_FROM_IMPORT_ALIAS).map(|node| node.text.clone())
                    })
                } else {
                    None
                }
            }
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::Wildcard,
            import_path: |env| env.get(WILDCARD_IMPORT_PATH).map(|node| node.text.clone()),
            identifier: |env| {
                if let Some(_import_path) = env.get(WILDCARD_IMPORT_PATH).map(|node| node.text.clone()) {
                    Some(ImportIdentifier {
                        name: "*".to_string(),
                        alias: None
                    })
                } else {
                    None
                }
            }
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::RelativeWildcard,
            import_path: |env| env.get(RELATIVE_WILDCARD_IMPORT_PATH).map(|node| node.text.clone()),
            identifier: |env| {
                if let Some(_import_path) = env.get(RELATIVE_WILDCARD_IMPORT_PATH).map(|node| node.text.clone()) {
                    Some(ImportIdentifier {
                        name: "*".to_string(),
                        alias: None
                    })
                } else {
                    None
                }
            }
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::RelativeImport,
            import_path: |env| env.get(RELATIVE_IMPORT_PATH).map(|node| node.text.clone()),
            identifier: |env| {
                if let Some(name) = env.get(RELATIVE_IMPORT_SYMBOL).map(|node| node.text.clone()) {
                    Some(ImportIdentifier {
                        name,
                        alias: None
                    })
                } else {
                    None
                }
            }
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::AliasedRelativeImport,
            import_path: |env| env.get(ALIASED_RELATIVE_IMPORT_PATH).map(|node| node.text.clone()),
            identifier: |env| {
                if let Some(name) = env.get(ALIASED_RELATIVE_IMPORT_SYMBOL).map(|node| node.text.clone()) {
                    Some(ImportIdentifier {
                        name,
                        alias: env.get(ALIASED_RELATIVE_IMPORT_ALIAS).map(|node| node.text.clone())
                    })
                } else {
                    None
                }
            }
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::FutureImport,
            import_path: |env| {
                if env.get(FUTURE_IMPORT_SYMBOL).is_some() {
                    Some("__future__".to_string())
                } else {
                    None
                }
            },
            identifier: |env| {
                if let Some(name) = env.get(FUTURE_IMPORT_SYMBOL).map(|node| node.text.clone()) {
                    Some(ImportIdentifier {
                        name,
                        alias: None
                    })
                } else {
                    None
                }
            }
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::AliasedFutureImport,
            import_path: |env| {
                if env.get(ALIASED_FUTURE_IMPORT_SYMBOL).is_some() {
                    Some("__future__".to_string())
                } else {
                    None
                }
            },
            identifier: |env| {
                if let Some(name) = env.get(ALIASED_FUTURE_IMPORT_SYMBOL).map(|node| node.text.clone()) {
                    Some(ImportIdentifier {
                        name,
                        alias: env.get(ALIASED_FUTURE_IMPORT_ALIAS).map(|node| node.text.clone())
                    })
                } else {
                    None
                }
        }
        },
    ]
}

fn extract_imported_symbol_info(
    match_item: &MatchWithNodes,
    node_fqn_map: &PythonNodeFqnMap,
) -> Option<PythonImportedSymbolInfo> {
    let env = &match_item.match_info.meta_var_map;

    // Try each extractor until we find one that matches
    for extractor in create_imported_symbol_extractors() {
        if let Some(import_path) = (extractor.import_path)(env) {
            if let Some(env_node) = env.get(meta_vars::IMPORT_STATEMENT) {
                let range = Range::new(
                    Position::new(env_node.range.0, env_node.range.1),
                    Position::new(env_node.range.2, env_node.range.3),
                    env_node.byte_offset,
                );
                let scope = find_python_fqn_for_node(range, node_fqn_map);

                return Some(PythonImportedSymbolInfo {
                    import_type: extractor.import_type,
                    import_path,
                    identifier: (extractor.identifier)(env),
                    range,
                    scope
                });
            }
        }
    }

    None
}
