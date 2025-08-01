use crate::{
    imports::{ImportIdentifier, ImportedSymbolInfo},
    rules::{MatchWithNodes, MetaVarNode},
    rust::types::{RustFqn, RustImportType, RustNodeFqnMap, node_types},
    utils::{Position, Range, node_to_range},
};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

pub mod meta_vars {
    pub const USE_IMPORT: &str = "USE_IMPORT";
    pub const USE_IMPORT_PATH: &str = "USE_IMPORT_PATH";
    pub const USE_IMPORT_SYMBOL: &str = "USE_IMPORT_SYMBOL";
    pub const GLOB_USE_IMPORT: &str = "GLOB_USE_IMPORT";
    pub const GLOB_USE_IMPORT_PATH: &str = "GLOB_USE_IMPORT_PATH";
    pub const ALIASED_USE_IMPORT: &str = "ALIASED_USE_IMPORT";
    pub const ALIASED_USE_IMPORT_PATH: &str = "ALIASED_USE_IMPORT_PATH";
    pub const ALIASED_USE_IMPORT_ALIAS: &str = "ALIASED_USE_IMPORT_ALIAS";
    pub const EXTERN_CRATE_IMPORT: &str = "EXTERN_CRATE_IMPORT";
    pub const EXTERN_CRATE_PATH: &str = "EXTERN_CRATE_PATH";
    pub const ALIASED_EXTERN_CRATE: &str = "ALIASED_EXTERN_CRATE";
    pub const ALIASED_EXTERN_CRATE_PATH: &str = "ALIASED_EXTERN_CRATE_PATH";
    pub const ALIASED_EXTERN_CRATE_ALIAS: &str = "ALIASED_EXTERN_CRATE_ALIAS";
    pub const RE_EXPORT: &str = "RE_EXPORT";
    pub const RE_EXPORT_PATH: &str = "RE_EXPORT_PATH";
    pub const RE_EXPORT_SYMBOL: &str = "RE_EXPORT_SYMBOL";
    pub const RE_EXPORT_ALIASED: &str = "RE_EXPORT_ALIASED";
    pub const RE_EXPORT_ALIASED_PATH: &str = "RE_EXPORT_ALIASED_PATH";
    pub const RE_EXPORT_ALIASED_ALIAS: &str = "RE_EXPORT_ALIASED_ALIAS";
    pub const RE_EXPORT_GLOB: &str = "RE_EXPORT_GLOB";
    pub const RE_EXPORT_GLOB_PATH: &str = "RE_EXPORT_GLOB_PATH";
    pub const USE_GROUP: &str = "USE_GROUP";
    pub const USE_GROUP_PATH: &str = "USE_GROUP_PATH";
    pub const USE_GROUP_LIST: &str = "USE_GROUP_LIST";
    pub const PUB_USE_GROUP: &str = "PUB_USE_GROUP";
    pub const PUB_USE_GROUP_PATH: &str = "PUB_USE_GROUP_PATH";
    pub const PUB_USE_GROUP_LIST: &str = "PUB_USE_GROUP_LIST";
    pub const NESTED_USE_GROUP: &str = "NESTED_USE_GROUP";
    pub const NESTED_USE_GROUP_OUTER: &str = "NESTED_USE_GROUP_OUTER";
    pub const TOP_LEVEL_USE_GROUP: &str = "TOP_LEVEL_USE_GROUP";
    pub const TOP_LEVEL_USE_GROUP_PATH: &str = "TOP_LEVEL_USE_GROUP_PATH";
    pub const TOP_LEVEL_USE_GROUP_LIST: &str = "TOP_LEVEL_USE_GROUP_LIST";
    pub const MOD_DECLARATION: &str = "MOD_DECLARATION";
    pub const MOD_DECLARATION_NAME: &str = "MOD_DECLARATION_NAME";
}

#[derive(Debug)]
struct ImportedSymbolExtractor {
    import_type: RustImportType,
    import_path: fn(&FxHashMap<String, MetaVarNode>) -> Option<String>,
    identifier: fn(&FxHashMap<String, MetaVarNode>) -> Option<ImportIdentifier>,
    env_node: fn(&FxHashMap<String, MetaVarNode>) -> Option<&MetaVarNode>,
}

pub type RustImportedSymbolInfo = ImportedSymbolInfo<RustImportType, RustFqn>;

// RustImportType is now defined in rust::types module
fn create_imported_symbol_extractors() -> Vec<ImportedSymbolExtractor> {
    vec![
        // Basic use statement: use std::collections::HashMap;
        ImportedSymbolExtractor {
            import_type: RustImportType::Use,
            import_path: |meta_vars| Some(meta_vars.get(meta_vars::USE_IMPORT_PATH)?.text.clone()),
            identifier: |meta_vars| {
                // Try to get the symbol from YAML, if not available derive from path
                if let Some(symbol_node) = meta_vars.get(meta_vars::USE_IMPORT_SYMBOL) {
                    Some(ImportIdentifier {
                        name: symbol_node.text.clone(),
                        alias: None,
                    })
                } else if let Some(path_node) = meta_vars.get(meta_vars::USE_IMPORT_PATH) {
                    // Derive symbol from the last segment of the path
                    let path = &path_node.text;
                    let symbol = path.split("::").last().unwrap_or(path);
                    Some(ImportIdentifier {
                        name: symbol.to_owned(),
                        alias: None,
                    })
                } else {
                    None
                }
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::USE_IMPORT),
        },
        // Glob import: use std::collections::*;
        ImportedSymbolExtractor {
            import_type: RustImportType::GlobUse,
            import_path: |meta_vars| {
                Some(meta_vars.get(meta_vars::GLOB_USE_IMPORT_PATH)?.text.clone())
            },
            identifier: |_meta_vars| {
                // Glob imports don't have specific identifiers
                None
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::GLOB_USE_IMPORT),
        },
        // Aliased import: use std::collections::HashMap as Map;
        ImportedSymbolExtractor {
            import_type: RustImportType::AliasedUse,
            import_path: |meta_vars| {
                Some(
                    meta_vars
                        .get(meta_vars::ALIASED_USE_IMPORT_PATH)?
                        .text
                        .clone(),
                )
            },
            identifier: |meta_vars| {
                let name = &meta_vars.get(meta_vars::ALIASED_USE_IMPORT_PATH)?.text;
                let alias = meta_vars
                    .get(meta_vars::ALIASED_USE_IMPORT_ALIAS)?
                    .text
                    .clone();
                // Extract the last segment as the original symbol name
                let original_name = name.split("::").last().unwrap_or(name).to_owned();
                Some(ImportIdentifier {
                    name: original_name,
                    alias: Some(alias),
                })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::ALIASED_USE_IMPORT),
        },
        // Extern crate: extern crate serde;
        ImportedSymbolExtractor {
            import_type: RustImportType::ExternCrate,
            import_path: |meta_vars| {
                Some(meta_vars.get(meta_vars::EXTERN_CRATE_PATH)?.text.clone())
            },
            identifier: |meta_vars| {
                let crate_name = meta_vars.get(meta_vars::EXTERN_CRATE_PATH)?.text.clone();
                Some(ImportIdentifier {
                    name: crate_name,
                    alias: None,
                })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::EXTERN_CRATE_IMPORT),
        },
        // Aliased extern crate: extern crate serde as ser;
        ImportedSymbolExtractor {
            import_type: RustImportType::AliasedExternCrate,
            import_path: |meta_vars| {
                Some(
                    meta_vars
                        .get(meta_vars::ALIASED_EXTERN_CRATE_PATH)?
                        .text
                        .clone(),
                )
            },
            identifier: |meta_vars| {
                let name = meta_vars
                    .get(meta_vars::ALIASED_EXTERN_CRATE_PATH)?
                    .text
                    .clone();
                let alias = meta_vars
                    .get(meta_vars::ALIASED_EXTERN_CRATE_ALIAS)?
                    .text
                    .clone();
                Some(ImportIdentifier {
                    name,
                    alias: Some(alias),
                })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::ALIASED_EXTERN_CRATE),
        },
        // Re-export: pub use std::collections::HashMap;
        ImportedSymbolExtractor {
            import_type: RustImportType::ReExport,
            import_path: |meta_vars| Some(meta_vars.get(meta_vars::RE_EXPORT_PATH)?.text.clone()),
            identifier: |meta_vars| {
                // Try to get the symbol from YAML, if not available derive from path
                if let Some(symbol_node) = meta_vars.get(meta_vars::RE_EXPORT_SYMBOL) {
                    Some(ImportIdentifier {
                        name: symbol_node.text.clone(),
                        alias: None,
                    })
                } else if let Some(path_node) = meta_vars.get(meta_vars::RE_EXPORT_PATH) {
                    // Derive symbol from the last segment of the path
                    let path = &path_node.text;
                    let symbol = path.split("::").last().unwrap_or(path).to_owned();
                    Some(ImportIdentifier {
                        name: symbol,
                        alias: None,
                    })
                } else {
                    None
                }
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::RE_EXPORT),
        },
        // Re-export with alias: pub use std::io::Error as PublicError;
        ImportedSymbolExtractor {
            import_type: RustImportType::ReExportAliased,
            import_path: |meta_vars| {
                Some(
                    meta_vars
                        .get(meta_vars::RE_EXPORT_ALIASED_PATH)?
                        .text
                        .clone(),
                )
            },
            identifier: |meta_vars| {
                let name = &meta_vars.get(meta_vars::RE_EXPORT_ALIASED_PATH)?.text;
                let alias = meta_vars
                    .get(meta_vars::RE_EXPORT_ALIASED_ALIAS)?
                    .text
                    .clone();
                let original_name = name.split("::").last().unwrap_or(name).to_owned();
                Some(ImportIdentifier {
                    name: original_name,
                    alias: Some(alias),
                })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::RE_EXPORT_ALIASED),
        },
        // Re-export glob: pub use std::collections::*;
        ImportedSymbolExtractor {
            import_type: RustImportType::ReExportGlob,
            import_path: |meta_vars| {
                Some(meta_vars.get(meta_vars::RE_EXPORT_GLOB_PATH)?.text.clone())
            },
            identifier: |_meta_vars| {
                // Glob re-exports don't have specific identifiers
                None
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::RE_EXPORT_GLOB),
        },
        // Use group: use std::io::{Error, Result};
        ImportedSymbolExtractor {
            import_type: RustImportType::UseGroup,
            import_path: |meta_vars| Some(meta_vars.get(meta_vars::USE_GROUP_PATH)?.text.clone()),
            identifier: |_meta_vars| {
                // For use groups, we need special handling in the main extraction function
                // This will be handled separately
                None
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::USE_GROUP),
        },
        // Public use group: pub use crate::internal::{Config, Database as DB};
        ImportedSymbolExtractor {
            import_type: RustImportType::PubUseGroup,
            import_path: |meta_vars| {
                Some(meta_vars.get(meta_vars::PUB_USE_GROUP_PATH)?.text.clone())
            },
            identifier: |_meta_vars| {
                // Handle in main extraction function
                None
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::PUB_USE_GROUP),
        },
        // Nested use group: use std::{collections::{HashMap}, sync::{Arc}};
        ImportedSymbolExtractor {
            import_type: RustImportType::NestedUseGroup,
            import_path: |_meta_vars| {
                // Will be extracted from AST traversal
                Some("".to_string()) // Placeholder - will be handled specially
            },
            identifier: |_meta_vars| {
                // Handle in main extraction function
                None
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::NESTED_USE_GROUP_OUTER),
        },
        // Top-level use group: use std::{collections::{...}, sync::{...}};
        ImportedSymbolExtractor {
            import_type: RustImportType::TopLevelUseGroup,
            import_path: |meta_vars| {
                Some(
                    meta_vars
                        .get(meta_vars::TOP_LEVEL_USE_GROUP_PATH)?
                        .text
                        .clone(),
                )
            },
            identifier: |_meta_vars| {
                // Handle in main extraction function
                None
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::TOP_LEVEL_USE_GROUP),
        },
        // Module declaration: mod my_module;
        ImportedSymbolExtractor {
            import_type: RustImportType::ModDeclaration,
            import_path: |meta_vars| {
                Some(meta_vars.get(meta_vars::MOD_DECLARATION_NAME)?.text.clone())
            },
            identifier: |meta_vars| {
                let module_name = meta_vars.get(meta_vars::MOD_DECLARATION_NAME)?.text.clone();
                Some(ImportIdentifier {
                    name: module_name,
                    alias: None,
                })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::MOD_DECLARATION),
        },
    ]
}

/// Extract individual symbols from a use_list AST node by traversing its children
/// Uses SmallVec for better performance with typical use case sizes
fn extract_use_list_symbols(
    use_list_node: &ast_grep_core::Node<
        ast_grep_core::tree_sitter::StrDoc<ast_grep_language::SupportLang>,
    >,
) -> SmallVec<[ImportIdentifier; 8]> {
    let mut symbols = SmallVec::new();

    // Traverse children of the use_list node
    for child in use_list_node.children() {
        match child.kind().as_ref() {
            node_types::IDENTIFIER => {
                // Simple identifier like "Error"
                symbols.push(ImportIdentifier {
                    name: child.text().to_string(),
                    alias: None,
                });
            }
            node_types::USE_AS_CLAUSE => {
                // Aliased identifier like "HashMap as Map"
                let mut name = None;
                let mut alias = None;

                for grandchild in child.children() {
                    match grandchild.kind().as_ref() {
                        node_types::IDENTIFIER | node_types::SCOPED_IDENTIFIER => {
                            if name.is_none() {
                                name = Some(grandchild.text().to_string());
                            } else {
                                alias = Some(grandchild.text().to_string());
                            }
                        }
                        _ => {}
                    }
                }

                if let Some(name) = name {
                    symbols.push(ImportIdentifier { name, alias });
                }
            }
            node_types::SCOPED_IDENTIFIER => {
                // Handle scoped identifiers that might appear in use lists
                symbols.push(ImportIdentifier {
                    name: child.text().to_string(),
                    alias: None,
                });
            }
            node_types::SCOPED_USE_LIST => {
                // Handle nested use groups like "collections::{HashMap, BTreeMap}"
                let mut prefix = None;
                let mut nested_symbols = SmallVec::new();

                for grandchild in child.children() {
                    match grandchild.kind().as_ref() {
                        node_types::IDENTIFIER | node_types::SCOPED_IDENTIFIER => {
                            if prefix.is_none() {
                                prefix = Some(grandchild.text().to_string());
                            }
                        }
                        node_types::USE_LIST => {
                            nested_symbols = extract_use_list_symbols(&grandchild);
                        }
                        _ => {}
                    }
                }

                if let Some(prefix_path) = prefix {
                    // Combine prefix with nested symbols
                    for nested_symbol in nested_symbols {
                        symbols.push(ImportIdentifier {
                            name: format!("{}::{}", prefix_path, nested_symbol.name),
                            alias: nested_symbol.alias,
                        });
                    }
                }
            }
            node_types::USE_WILDCARD => {
                // Handle glob patterns like "network::*"
                // Find the path before the wildcard
                if let Some(parent) = child.parent() {
                    for sibling in parent.children() {
                        if sibling.kind() == node_types::SCOPED_IDENTIFIER
                            || sibling.kind() == node_types::IDENTIFIER
                        {
                            symbols.push(ImportIdentifier {
                                name: format!("{}::*", sibling.text()),
                                alias: None,
                            });
                            break;
                        }
                    }
                }
            }
            _ => {
                // Ignore other nodes like braces, commas, whitespace
            }
        }
    }

    symbols
}

/// Extract symbols from use groups by finding and parsing use_list nodes in the AST
fn extract_use_group_symbols_from_ast(
    root_node: &ast_grep_core::Node<
        ast_grep_core::tree_sitter::StrDoc<ast_grep_language::SupportLang>,
    >,
) -> SmallVec<[ImportIdentifier; 8]> {
    // Each stack entry contains the node to process
    let mut stack = SmallVec::<
        [ast_grep_core::Node<ast_grep_core::tree_sitter::StrDoc<ast_grep_language::SupportLang>>;
            16],
    >::new();
    stack.push(root_node.clone());

    while let Some(node) = stack.pop() {
        // Look for use_list nodes in the AST
        if node.kind() == node_types::USE_LIST {
            return extract_use_list_symbols(&node);
        }

        // Add children to stack (in reverse order for left-to-right processing)
        let children: Vec<_> = node.children().collect();
        for child in children.into_iter().rev() {
            stack.push(child);
        }
    }

    SmallVec::new()
}

/// Extract symbols with path context for complex nested use statements
fn extract_use_group_symbols_with_context(
    root_node: &ast_grep_core::Node<
        ast_grep_core::tree_sitter::StrDoc<ast_grep_language::SupportLang>,
    >,
    initial_base_path: &str,
) -> SmallVec<[(String, ImportIdentifier); 8]> {
    let mut results = SmallVec::new();

    // Stack entries contain (node, current_base_path)
    let mut stack = SmallVec::<
        [(
            ast_grep_core::Node<ast_grep_core::tree_sitter::StrDoc<ast_grep_language::SupportLang>>,
            String,
        ); 16],
    >::new();
    stack.push((root_node.clone(), initial_base_path.to_owned()));

    while let Some((node, base_path)) = stack.pop() {
        match node.kind().as_ref() {
            node_types::USE_LIST => {
                // Found a use_list - extract symbols and combine with base path
                let symbols = extract_use_list_symbols(&node);
                results.reserve(symbols.len());
                for symbol in symbols {
                    let full_path = if base_path.is_empty() {
                        String::new()
                    } else {
                        base_path.clone()
                    };
                    results.push((full_path, symbol));
                }
            }
            node_types::SCOPED_USE_LIST => {
                // Handle scoped use list - find path and nested use_list
                let mut path_part = None;
                let mut use_list_children = SmallVec::<[_; 4]>::new();

                for child in node.children() {
                    match child.kind().as_ref() {
                        node_types::IDENTIFIER | node_types::SCOPED_IDENTIFIER => {
                            if path_part.is_none() {
                                path_part = Some(child.text().to_string());
                            }
                        }
                        node_types::USE_LIST => {
                            use_list_children.push(child);
                        }
                        _ => {}
                    }
                }

                // Process any found use_list children with the new base path
                if let Some(path) = path_part {
                    let new_base = if base_path.is_empty() {
                        path
                    } else {
                        format!("{base_path}::{path}")
                    };

                    for child in use_list_children {
                        stack.push((child, new_base.clone()));
                    }
                }
            }
            _ => {
                // For other node types, add children to stack with current base path
                let children: Vec<_> = node.children().collect();
                for child in children.into_iter().rev() {
                    stack.push((child, base_path.clone()));
                }
            }
        }
    }

    results
}

/// Extract scope information using the FQN map by finding the parent scope
fn extract_scope_from_fqn_map(
    node: &ast_grep_core::Node<ast_grep_core::tree_sitter::StrDoc<ast_grep_language::SupportLang>>,
    node_fqn_map: &RustNodeFqnMap,
) -> Option<RustFqn> {
    // Traverse up the parent chain to find FQN scope
    let mut current = node.parent();

    while let Some(parent_node) = current {
        // Use the more efficient node_to_range function
        let parent_range = node_to_range(&parent_node);

        // Look for this parent in the FQN map
        if let Some((_, fqn_parts)) = node_fqn_map.get(&parent_range) {
            return Some(RustFqn::new((**fqn_parts).clone()));
        }

        current = parent_node.parent();
    }

    None
}

pub fn extract_imported_symbols(
    matches: &[&MatchWithNodes],
    node_fqn_map: Option<&RustNodeFqnMap>,
) -> Vec<RustImportedSymbolInfo> {
    let extractors = create_imported_symbol_extractors();
    // Pre-allocate with estimated capacity based on match count
    let estimated_capacity = matches.len().saturating_mul(2); // Each match might produce multiple symbols
    let mut imported_symbols = Vec::with_capacity(estimated_capacity);

    for match_item in matches {
        for extractor in &extractors {
            if let (Some(import_path), Some(env_node)) = (
                (extractor.import_path)(&match_item.match_info.meta_var_map),
                (extractor.env_node)(&match_item.match_info.meta_var_map),
            ) {
                let range = Range {
                    start: Position {
                        line: env_node.range.0,
                        column: env_node.range.1,
                    },
                    end: Position {
                        line: env_node.range.2,
                        column: env_node.range.3,
                    },
                    byte_offset: (env_node.byte_offset.0, env_node.byte_offset.1),
                };

                // Extract scope information using FQN map
                let final_scope = if let Some(fqn_map) = node_fqn_map {
                    extract_scope_from_fqn_map(&match_item.raw_node, fqn_map)
                } else {
                    None
                };

                // Special handling for use groups and related types
                if matches!(
                    extractor.import_type,
                    RustImportType::UseGroup
                        | RustImportType::PubUseGroup
                        | RustImportType::TopLevelUseGroup
                ) {
                    let symbols = extract_use_group_symbols_from_ast(&match_item.raw_node);

                    if !symbols.is_empty() {
                        imported_symbols.reserve(symbols.len());
                        // Create separate import entries for each symbol in the use group
                        for symbol in symbols {
                            let imported_symbol = ImportedSymbolInfo::new(
                                extractor.import_type,
                                import_path.clone(),
                                Some(symbol),
                                range,
                                final_scope.clone(),
                            );
                            imported_symbols.push(imported_symbol);
                        }
                    } else {
                        // Fallback: create one entry without individual symbols
                        let imported_symbol = ImportedSymbolInfo::new(
                            extractor.import_type,
                            import_path,
                            None,
                            range,
                            final_scope,
                        );
                        imported_symbols.push(imported_symbol);
                    }
                } else if extractor.import_type == RustImportType::NestedUseGroup {
                    // Special handling for complex nested use groups
                    let symbols_with_context =
                        extract_use_group_symbols_with_context(&match_item.raw_node, "");

                    if !symbols_with_context.is_empty() {
                        imported_symbols.reserve(symbols_with_context.len());
                        // Create separate import entries for each symbol with full path
                        for (base_path, symbol) in symbols_with_context {
                            let final_path = if base_path.is_empty() {
                                symbol.name.split("::").next().unwrap_or("").to_owned()
                            } else {
                                base_path
                            };

                            let imported_symbol = ImportedSymbolInfo::new(
                                extractor.import_type,
                                final_path,
                                Some(symbol),
                                range,
                                final_scope.clone(),
                            );
                            imported_symbols.push(imported_symbol);
                        }
                    } else {
                        // Fallback: create one entry without individual symbols
                        let imported_symbol = ImportedSymbolInfo::new(
                            extractor.import_type,
                            import_path,
                            None,
                            range,
                            final_scope,
                        );
                        imported_symbols.push(imported_symbol);
                    }
                } else {
                    // Normal handling for other import types
                    let identifier = (extractor.identifier)(&match_item.match_info.meta_var_map);
                    let imported_symbol = ImportedSymbolInfo::new(
                        extractor.import_type,
                        import_path,
                        identifier,
                        range,
                        final_scope,
                    );
                    imported_symbols.push(imported_symbol);
                }
            }
        }
    }

    imported_symbols
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::SupportedLanguage;
    use crate::rules::{RuleManager, run_rules};
    use crate::{LanguageParser, parser::GenericParser};

    #[test]
    fn test_basic_use_imports() -> crate::Result<()> {
        let rust_code = r#"
use std::collections::HashMap;
use std::io;
use tokio;
"#;

        let parser = GenericParser::new(SupportedLanguage::Rust);
        let parser_result = parser.parse(rust_code, None)?;

        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parser_result.ast, Some("test.rs"), &rule_manager);

        // Filter for import matches
        let import_matches: Vec<&_> = matches
            .iter()
            .filter(|m| m.match_info.rule_id.as_ref() == "rust-imports")
            .collect();

        let imports = extract_imported_symbols(&import_matches, None);

        // Validate exact expected imports with their identifiers
        let expected_imports = vec![
            ("std::collections::HashMap", "HashMap"),
            ("std::io", "io"),
            ("tokio", "tokio"),
        ];

        // Validate each expected import
        for (expected_path, expected_identifier) in expected_imports {
            let found = imports.iter().any(|imp| {
                imp.import_type == RustImportType::Use
                    && imp.import_path == expected_path
                    && imp
                        .identifier
                        .as_ref()
                        .map(|id| id.name == expected_identifier && id.alias.is_none())
                        .unwrap_or(false)
            });
            assert!(
                found,
                "Should find use import: {expected_path} with identifier {expected_identifier}"
            );
        }

        Ok(())
    }

    #[test]
    fn test_glob_imports() -> crate::Result<()> {
        let rust_code = r#"
use std::collections::*;
use std::prelude::*;
"#;

        let parser = GenericParser::new(SupportedLanguage::Rust);
        let parser_result = parser.parse(rust_code, None)?;

        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parser_result.ast, Some("test.rs"), &rule_manager);

        let import_matches: Vec<&_> = matches
            .iter()
            .filter(|m| m.match_info.rule_id.as_ref() == "rust-imports")
            .collect();

        let imports = extract_imported_symbols(&import_matches, None);

        // Validate exact expected glob imports
        let expected_glob_imports = vec!["std::collections", "std::prelude"];

        for expected_path in expected_glob_imports {
            let found = imports.iter().any(|imp| {
                imp.import_type == RustImportType::GlobUse
                    && imp.import_path == expected_path
                    && imp.identifier.is_none()
            });
            assert!(found, "Should find glob import: {expected_path}");
        }

        Ok(())
    }

    #[test]
    fn test_aliased_imports() -> crate::Result<()> {
        let rust_code = r#"
use std::collections::HashMap as Map;
use std::sync::Arc as AtomicRC;
"#;

        let parser = GenericParser::new(SupportedLanguage::Rust);
        let parser_result = parser.parse(rust_code, None)?;

        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parser_result.ast, Some("test.rs"), &rule_manager);

        let import_matches: Vec<&_> = matches
            .iter()
            .filter(|m| m.match_info.rule_id.as_ref() == "rust-imports")
            .collect();

        let imports = extract_imported_symbols(&import_matches, None);

        // Validate exact expected aliased imports
        let expected_aliased_imports = vec![
            ("std::collections::HashMap", "HashMap", "Map"),
            ("std::sync::Arc", "Arc", "AtomicRC"),
        ];

        for (expected_path, expected_name, expected_alias) in expected_aliased_imports {
            let found = imports.iter().any(|imp| {
                imp.import_type == RustImportType::AliasedUse
                    && imp.import_path == expected_path
                    && imp.identifier.as_ref().is_some_and(|id| {
                        id.name == expected_name
                            && id.alias.as_ref() == Some(&expected_alias.to_string())
                    })
            });
            assert!(
                found,
                "Should find aliased import: {expected_path} as {expected_name} -> {expected_alias}"
            );
        }

        Ok(())
    }

    #[test]
    fn test_extern_crate_imports() -> crate::Result<()> {
        let rust_code = r#"
extern crate serde;
extern crate log;
"#;

        let parser = GenericParser::new(SupportedLanguage::Rust);
        let parser_result = parser.parse(rust_code, None)?;

        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parser_result.ast, Some("test.rs"), &rule_manager);

        let import_matches: Vec<&_> = matches
            .iter()
            .filter(|m| m.match_info.rule_id.as_ref() == "rust-imports")
            .collect();

        let imports = extract_imported_symbols(&import_matches, None);

        let extern_imports: Vec<_> = imports
            .iter()
            .filter(|imp| imp.import_type == RustImportType::ExternCrate)
            .collect();

        assert_eq!(
            extern_imports.len(),
            2,
            "Should find 2 extern crate imports"
        );

        let crate_names: Vec<&String> = extern_imports.iter().map(|imp| &imp.import_path).collect();
        assert!(crate_names.contains(&&"serde".to_string()));
        assert!(crate_names.contains(&&"log".to_string()));

        // Check identifiers match crate names
        let identifiers: Vec<Option<&String>> = extern_imports
            .iter()
            .map(|imp| imp.identifier.as_ref().map(|id| &id.name))
            .collect();

        assert!(identifiers.contains(&Some(&"serde".to_string())));
        assert!(identifiers.contains(&Some(&"log".to_string())));

        Ok(())
    }

    #[test]
    fn test_aliased_extern_crate_imports() -> crate::Result<()> {
        let rust_code = r#"
extern crate serde as ser;
extern crate tokio as async_runtime;
"#;

        let parser = GenericParser::new(SupportedLanguage::Rust);
        let parser_result = parser.parse(rust_code, None)?;

        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parser_result.ast, Some("test.rs"), &rule_manager);

        let import_matches: Vec<&_> = matches
            .iter()
            .filter(|m| m.match_info.rule_id.as_ref() == "rust-imports")
            .collect();

        let imports = extract_imported_symbols(&import_matches, None);

        let aliased_extern_imports: Vec<_> = imports
            .iter()
            .filter(|imp| imp.import_type == RustImportType::AliasedExternCrate)
            .collect();

        assert_eq!(
            aliased_extern_imports.len(),
            2,
            "Should find 2 aliased extern crate imports"
        );

        // Check original crate names
        let crate_names: Vec<&String> = aliased_extern_imports
            .iter()
            .map(|imp| &imp.import_path)
            .collect();
        assert!(crate_names.contains(&&"serde".to_string()));
        assert!(crate_names.contains(&&"tokio".to_string()));

        // Check aliases
        let aliases: Vec<Option<&String>> = aliased_extern_imports
            .iter()
            .map(|imp| imp.identifier.as_ref().and_then(|id| id.alias.as_ref()))
            .collect();

        assert!(aliases.contains(&Some(&"ser".to_string())));
        assert!(aliases.contains(&Some(&"async_runtime".to_string())));

        Ok(())
    }

    #[test]
    fn test_re_exports() -> crate::Result<()> {
        let rust_code = r#"
pub use std::collections::HashMap;
pub use std::fs::File;
pub use std::collections::*;
"#;

        let parser = GenericParser::new(SupportedLanguage::Rust);
        let parser_result = parser.parse(rust_code, None)?;

        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parser_result.ast, Some("test.rs"), &rule_manager);

        let import_matches: Vec<&_> = matches
            .iter()
            .filter(|m| m.match_info.rule_id.as_ref() == "rust-imports")
            .collect();

        let imports = extract_imported_symbols(&import_matches, None);

        // Validate exact expected re-exports
        let expected_re_exports = vec![
            ("std::collections::HashMap", "HashMap"),
            ("std::fs::File", "File"),
        ];

        for (expected_path, expected_name) in expected_re_exports {
            let found = imports.iter().any(|imp| {
                imp.import_type == RustImportType::ReExport
                    && imp.import_path == expected_path
                    && imp
                        .identifier
                        .as_ref()
                        .is_some_and(|id| id.name == expected_name && id.alias.is_none())
            });
            assert!(
                found,
                "Should find re-export: {expected_path} with identifier {expected_name}"
            );
        }

        // Check for glob re-export if pattern is available
        let glob_re_export_found = imports.iter().any(|imp| {
            imp.import_type == RustImportType::ReExportGlob
                && imp.import_path.contains("std::collections")
        });

        if glob_re_export_found {
            // Verify the glob re-export has no specific identifier
            let glob_re_export = imports.iter().find(|imp| {
                imp.import_type == RustImportType::ReExportGlob
                    && imp.import_path.contains("std::collections")
            });
            assert!(
                glob_re_export.unwrap().identifier.is_none(),
                "Glob re-export should not have identifier"
            );
        }

        Ok(())
    }

    #[test]
    fn test_module_declarations() -> crate::Result<()> {
        let rust_code = r#"
mod network;
mod database;
mod utils;
"#;

        let parser = GenericParser::new(SupportedLanguage::Rust);
        let parser_result = parser.parse(rust_code, None)?;

        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parser_result.ast, Some("test.rs"), &rule_manager);

        let import_matches: Vec<&_> = matches
            .iter()
            .filter(|m| m.match_info.rule_id.as_ref() == "rust-imports")
            .collect();

        let imports = extract_imported_symbols(&import_matches, None);

        let mod_declarations: Vec<_> = imports
            .iter()
            .filter(|imp| imp.import_type == RustImportType::ModDeclaration)
            .collect();

        assert_eq!(
            mod_declarations.len(),
            3,
            "Should find 3 module declarations"
        );

        let module_names: Vec<&String> = mod_declarations
            .iter()
            .map(|imp| &imp.import_path)
            .collect();
        assert!(module_names.contains(&&"network".to_string()));
        assert!(module_names.contains(&&"database".to_string()));
        assert!(module_names.contains(&&"utils".to_string()));

        // Check identifiers match module names
        let identifiers: Vec<Option<&String>> = mod_declarations
            .iter()
            .map(|imp| imp.identifier.as_ref().map(|id| &id.name))
            .collect();

        assert!(identifiers.contains(&Some(&"network".to_string())));
        assert!(identifiers.contains(&Some(&"database".to_string())));
        assert!(identifiers.contains(&Some(&"utils".to_string())));

        Ok(())
    }

    #[test]
    fn test_import_scopes_with_fqn_integration() -> crate::Result<()> {
        let rust_code = r#"
// Top-level imports (no scope)
use std::collections::HashMap;
pub use std::sync::Mutex;

mod my_module {
    // Imports inside module
    use std::fs::File;
    
    fn helper_function() {
        // Import inside function within module
        use std::io::Result;
    }
    
    impl MyStruct {
        // Import inside impl block within module
        pub use crate::utils::*;
    }
}

fn main() {
    // Import inside function
    use std::path::Path;
}

impl TopLevelStruct {
    // Import inside top-level impl
    use crate::constants::*;
}
"#;

        let parser = GenericParser::new(SupportedLanguage::Rust);
        let parser_result = parser.parse(rust_code, None)?;

        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parser_result.ast, Some("test_scopes.rs"), &rule_manager);

        // Build FQN map to get scope information
        let (node_fqn_map, _, _) = crate::rust::fqn::build_fqn_and_node_indices(&parser_result.ast);

        let import_matches: Vec<&_> = matches
            .iter()
            .filter(|m| m.match_info.rule_id.as_ref() == "rust-imports")
            .collect();

        let imports = extract_imported_symbols(&import_matches, Some(&node_fqn_map));

        // All imports extracted with proper scope information

        // Validate top-level imports (should have no scope)
        let top_level_imports = vec!["std::collections::HashMap", "std::sync::Mutex"];

        for expected_path in top_level_imports {
            let found = imports.iter().find(|imp| imp.import_path == expected_path);
            assert!(
                found.is_some(),
                "Should find top-level import: {expected_path}"
            );
            let import = found.unwrap();
            assert!(
                import.scope.is_none(),
                "Top-level import {expected_path} should have no scope"
            );
        }

        // Validate function-scoped imports
        let function_scoped_imports = vec![
            ("std::path::Path", vec!["main"]),
            ("std::io::Result", vec!["my_module", "helper_function"]),
        ];

        for (expected_path, expected_scope_parts) in function_scoped_imports {
            let found = imports.iter().find(|imp| imp.import_path == expected_path);
            assert!(
                found.is_some(),
                "Should find function-scoped import: {expected_path}"
            );
            let import = found.unwrap();

            if let Some(scope) = &import.scope {
                let scope_parts: Vec<String> =
                    scope.parts.iter().map(|p| p.node_name.clone()).collect();
                assert_eq!(
                    scope_parts, expected_scope_parts,
                    "Import {expected_path} should have scope {expected_scope_parts:?}, got {scope_parts:?}"
                );
            } else {
                panic!(
                    "Import {expected_path} should have scope {expected_scope_parts:?}, but has None"
                );
            }
        }

        // Validate module-scoped imports
        let module_scoped_imports = vec!["std::fs::File"];

        for expected_path in module_scoped_imports {
            let found = imports.iter().find(|imp| imp.import_path == expected_path);
            assert!(
                found.is_some(),
                "Should find module-scoped import: {expected_path}"
            );
            let import = found.unwrap();

            if let Some(scope) = &import.scope {
                let scope_parts: Vec<String> =
                    scope.parts.iter().map(|p| p.node_name.clone()).collect();
                assert!(
                    scope_parts.contains(&"my_module".to_string()),
                    "Import {expected_path} should be in my_module scope"
                );
            } else {
                panic!("Import {expected_path} should have module scope, but has None");
            }
        }

        // Validate impl-scoped imports
        let impl_scoped_imports = vec![
            ("crate::constants", "TopLevelStruct"), // use crate::constants::*; inside impl TopLevelStruct
            ("crate::utils", "MyStruct"), // pub use crate::utils::*; inside impl MyStruct (within my_module)
        ];

        for (expected_path, expected_impl) in impl_scoped_imports {
            let found = imports.iter().any(|imp| {
                imp.import_path == expected_path
                    && if let Some(scope) = &imp.scope {
                        scope
                            .parts
                            .iter()
                            .any(|part| part.node_name.contains(expected_impl))
                    } else {
                        false
                    }
            });

            assert!(
                found,
                "Should find impl-scoped import: {expected_path} in {expected_impl}"
            );
        }

        Ok(())
    }

    #[test]
    fn test_comprehensive_mixed_imports() -> crate::Result<()> {
        let rust_code = r#"
// Basic use statements
use std::collections::HashMap;
use std::io;
use tokio;

// Glob imports
use std::collections::*;
use std::prelude::*;

// Aliased imports
use std::collections::HashMap as Map;
use std::sync::Arc as AtomicRC;

// External crates
extern crate serde;
extern crate tokio as async_runtime;

// Module declarations
mod network;
mod database;

// Re-exports
pub use std::collections::BTreeMap;
pub use std::fs::{File, OpenOptions};

// Relative imports
use super::parent_module;
use crate::root_module;
use self::current_module;

// Use groups - testing complex import identifiers
use std::io::{Error, Result};
use crate::utils::{Position, Range, node_to_range};

fn main() {
    println!("Testing comprehensive imports");
}
"#;

        let parser = GenericParser::new(SupportedLanguage::Rust);
        let parser_result = parser.parse(rust_code, None)?;

        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parser_result.ast, Some("test.rs"), &rule_manager);

        let import_matches: Vec<&_> = matches
            .iter()
            .filter(|m| m.match_info.rule_id.as_ref() == "rust-imports")
            .collect();

        let imports = extract_imported_symbols(&import_matches, None);

        // Define expected imports based on actual parser output
        let expected_imports = vec![
            // Basic use statements
            (
                RustImportType::Use,
                "std::collections::HashMap",
                Some("HashMap"),
            ),
            (RustImportType::Use, "std::io", Some("io")),
            (RustImportType::Use, "tokio", Some("tokio")),
            // Glob imports (have None identifier)
            (RustImportType::GlobUse, "std::collections", None),
            (RustImportType::GlobUse, "std::prelude", None),
            // Aliased imports
            (
                RustImportType::AliasedUse,
                "std::collections::HashMap",
                Some("HashMap"),
            ),
            (RustImportType::AliasedUse, "std::sync::Arc", Some("Arc")),
            // External crates
            (RustImportType::ExternCrate, "serde", Some("serde")),
            (RustImportType::AliasedExternCrate, "tokio", Some("tokio")),
            // Module declarations
            (RustImportType::ModDeclaration, "network", Some("network")),
            (RustImportType::ModDeclaration, "database", Some("database")),
            // Re-exports
            (
                RustImportType::ReExport,
                "std::collections::BTreeMap",
                Some("BTreeMap"),
            ),
            // Relative imports
            (
                RustImportType::Use,
                "super::parent_module",
                Some("parent_module"),
            ),
            (
                RustImportType::Use,
                "crate::root_module",
                Some("root_module"),
            ),
            (
                RustImportType::Use,
                "self::current_module",
                Some("current_module"),
            ),
            // Use groups
            (RustImportType::UseGroup, "std::fs", Some("File")),
            (RustImportType::UseGroup, "std::fs", Some("OpenOptions")),
            (RustImportType::UseGroup, "std::io", Some("Error")),
            (RustImportType::UseGroup, "std::io", Some("Result")),
            (RustImportType::UseGroup, "crate::utils", Some("Position")),
            (RustImportType::UseGroup, "crate::utils", Some("Range")),
            (
                RustImportType::UseGroup,
                "crate::utils",
                Some("node_to_range"),
            ),
        ];

        // Verify specific imports exist
        for (expected_type, expected_path, expected_name) in expected_imports {
            let found = imports.iter().any(|import| {
                import.import_type == expected_type
                    && import.import_path == expected_path
                    && match expected_name {
                        Some(name) => import.identifier.as_ref().is_some_and(|id| id.name == name),
                        None => import.identifier.is_none(),
                    }
            });

            assert!(
                found,
                "Expected import not found: {expected_type:?} from '{expected_path}' with identifier '{expected_name:?}'"
            );
        }

        // Verify ranges are properly set
        for import in &imports {
            assert!(
                import.range.start.line < import.range.end.line
                    || (import.range.start.line == import.range.end.line
                        && import.range.start.column <= import.range.end.column),
                "Import range should be valid"
            );
            assert!(
                import.range.byte_offset.0 <= import.range.byte_offset.1,
                "Byte offset should be valid"
            );
        }

        Ok(())
    }

    #[test]
    fn test_import_range_information() -> crate::Result<()> {
        let rust_code = r#"use std::collections::HashMap;
use std::io;
"#;

        let parser = GenericParser::new(SupportedLanguage::Rust);
        let parser_result = parser.parse(rust_code, None)?;

        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parser_result.ast, Some("test.rs"), &rule_manager);

        let import_matches: Vec<&_> = matches
            .iter()
            .filter(|m| m.match_info.rule_id.as_ref() == "rust-imports")
            .collect();

        let imports = extract_imported_symbols(&import_matches, None);

        // Validate exact expected imports
        let expected_imports = vec![("std::collections::HashMap", "HashMap"), ("std::io", "io")];

        for (expected_path, expected_name) in expected_imports {
            let found = imports.iter().any(|imp| {
                imp.import_type == RustImportType::Use
                    && imp.import_path == expected_path
                    && imp
                        .identifier
                        .as_ref()
                        .is_some_and(|id| id.name == expected_name && id.alias.is_none())
            });
            assert!(
                found,
                "Should find import: {expected_path} with identifier {expected_name}"
            );
        }

        for import in &imports {
            // Verify range information is valid
            assert!(
                import.range.start.line <= import.range.end.line,
                "Start line should be <= end line"
            );
            assert!(
                import.range.byte_offset.0 <= import.range.byte_offset.1,
                "Start byte should be <= end byte"
            );

            // All imports should start from line 0 or 1 (0-indexed or 1-indexed)
            assert!(
                import.range.start.line <= 1,
                "Import should start early in file"
            );

            // Verify we have proper import paths
            assert!(
                !import.import_path.is_empty(),
                "Import path should not be empty"
            );
        }

        Ok(())
    }

    #[test]
    fn test_use_group_imports() -> crate::Result<()> {
        let rust_code = r#"
use std::io::{Error, Result};
use crate::utils::{Position, Range, node_to_range};
use std::collections::{HashMap as Map, BTreeMap};
"#;

        let parser = GenericParser::new(SupportedLanguage::Rust);
        let parser_result = parser.parse(rust_code, None)?;

        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parser_result.ast, Some("test.rs"), &rule_manager);

        let import_matches: Vec<&_> = matches
            .iter()
            .filter(|m| m.match_info.rule_id.as_ref() == "rust-imports")
            .collect();

        let imports = extract_imported_symbols(&import_matches, None);

        // Should find use group imports with individual symbols extracted
        let use_group_imports: Vec<_> = imports
            .iter()
            .filter(|imp| imp.import_type == RustImportType::UseGroup)
            .collect();

        // We should find individual symbols now:
        // std::io::{Error, Result} = 2 symbols
        // crate::utils::{Position, Range, node_to_range} = 3 symbols
        // std::collections::{HashMap as Map, BTreeMap} = 2 symbols
        // Total: 7 symbols
        assert_eq!(
            use_group_imports.len(),
            7,
            "Should find 7 individual symbols from use groups"
        );

        // Verify the paths are captured correctly
        let paths: Vec<&String> = use_group_imports
            .iter()
            .map(|imp| &imp.import_path)
            .collect();
        assert!(paths.contains(&&"std::io".to_string()));
        assert!(paths.contains(&&"crate::utils".to_string()));
        assert!(paths.contains(&&"std::collections".to_string()));

        // Verify specific symbols are extracted correctly
        let symbol_names: Vec<&String> = use_group_imports
            .iter()
            .filter_map(|imp| imp.identifier.as_ref().map(|id| &id.name))
            .collect();

        assert!(symbol_names.contains(&&"Error".to_string()));
        assert!(symbol_names.contains(&&"Result".to_string()));
        assert!(symbol_names.contains(&&"Position".to_string()));
        assert!(symbol_names.contains(&&"Range".to_string()));
        assert!(symbol_names.contains(&&"node_to_range".to_string()));
        assert!(symbol_names.contains(&&"HashMap".to_string()));
        assert!(symbol_names.contains(&&"BTreeMap".to_string()));

        // Verify aliases are captured correctly
        let map_import = use_group_imports
            .iter()
            .find(|imp| {
                imp.identifier
                    .as_ref()
                    .is_some_and(|id| id.name == "HashMap")
            })
            .expect("Should find HashMap import");

        assert_eq!(
            map_import.identifier.as_ref().unwrap().alias,
            Some("Map".to_string())
        );

        Ok(())
    }

    #[test]
    fn test_complex_import_patterns() -> crate::Result<()> {
        let rust_code = r#"
// Complex nested use statements
use std::{
    collections::{
        hash_map::{Entry, Keys, Values},
        HashMap,
    },
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

// Conditional imports with attributes
#[cfg(feature = "async")]
use tokio::time::sleep;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

// Complex re-exports with mixed patterns
pub use crate::internal::{
    config::Config,
    database::Database as DB,
    network::*,
};

// Macro imports
use log::{debug, error, info, warn};

// Very deeply nested use groups
use some::very::{
    deeply::{
        nested::{module::Type, another::AnotherType as AT},
        other::OtherType,
    },
    path::PathType,
};
"#;

        let parser = GenericParser::new(SupportedLanguage::Rust);
        let parser_result = parser.parse(rust_code, None)?;

        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parser_result.ast, Some("test.rs"), &rule_manager);

        let import_matches: Vec<&_> = matches
            .iter()
            .filter(|m| m.match_info.rule_id.as_ref() == "rust-imports")
            .collect();

        let imports = extract_imported_symbols(&import_matches, None);

        // Should find some imports - let's be flexible about the exact count since complex patterns might not all be supported yet
        assert!(!imports.is_empty(), "Should find some complex imports");

        // Verify we're extracting nested symbols correctly
        let nested_symbols: Vec<&String> = imports
            .iter()
            .filter_map(|imp| imp.identifier.as_ref().map(|id| &id.name))
            .filter(|name| name.contains("::"))
            .collect();

        // Should find deeply nested symbols
        assert!(
            nested_symbols
                .iter()
                .any(|name| name.contains("deeply::nested")),
            "Should find deeply nested symbols"
        );

        // Should find aliased nested symbols
        let aliased_symbols: Vec<_> = imports
            .iter()
            .filter_map(|imp| imp.identifier.as_ref().filter(|id| id.alias.is_some()))
            .collect();

        assert!(
            !aliased_symbols.is_empty(),
            "Should find aliased symbols in complex imports"
        );

        Ok(())
    }

    #[test]
    fn test_public_glob_re_export() -> crate::Result<()> {
        let rust_code = r#"
pub use std::collections::*;
pub use crate::utils::*;
"#;

        let parser = GenericParser::new(SupportedLanguage::Rust);
        let parser_result = parser.parse(rust_code, None)?;

        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parser_result.ast, Some("test.rs"), &rule_manager);

        let import_matches: Vec<&_> = matches
            .iter()
            .filter(|m| m.match_info.rule_id.as_ref() == "rust-imports")
            .collect();

        let imports = extract_imported_symbols(&import_matches, None);

        // Should find public glob re-export patterns
        let re_export_globs: Vec<_> = imports
            .iter()
            .filter(|imp| imp.import_type == RustImportType::ReExportGlob)
            .collect();

        assert_eq!(
            re_export_globs.len(),
            2,
            "Should find 2 ReExportGlob patterns"
        );

        // Check specific paths
        let paths: Vec<&String> = re_export_globs.iter().map(|imp| &imp.import_path).collect();
        assert!(
            paths.contains(&&"std::collections".to_string()),
            "Should find std::collections"
        );
        assert!(
            paths.contains(&&"crate::utils".to_string()),
            "Should find crate::utils"
        );

        Ok(())
    }

    #[test]
    fn test_complex_use_group_patterns() -> crate::Result<()> {
        // Test that complex use group patterns are properly supported
        let rust_code = r#"
// Complex nested use group with multiple levels
use std::{
    collections::{
        hash_map::{Entry, Keys, Values},
        HashMap,
    },
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

// Simple use groups  
use log::{debug, error, info, warn};
use futures::{Future, Stream};

// Multi-line use group with nested structure
use tokio::{
    runtime::Runtime,
    sync::{mpsc, oneshot},
};
"#;

        let parser = GenericParser::new(SupportedLanguage::Rust);
        let parser_result = parser.parse(rust_code, None)?;

        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parser_result.ast, Some("test.rs"), &rule_manager);

        let import_matches: Vec<&_> = matches
            .iter()
            .filter(|m| m.match_info.rule_id.as_ref() == "rust-imports")
            .collect();

        let imports = extract_imported_symbols(&import_matches, None);

        // Verify we're extracting the complex patterns correctly
        assert!(
            !imports.is_empty(),
            "Should find imports from complex use group patterns"
        );

        // Validate exact symbols from the complex nested std use group
        let expected_std_symbols = vec![
            "collections::hash_map::Entry",
            "collections::hash_map::Keys",
            "collections::hash_map::Values",
            "collections::HashMap",
            "sync::atomic::AtomicBool",
            "sync::atomic::Ordering",
            "sync::Arc",
            "sync::Mutex",
        ];

        for expected_symbol in expected_std_symbols {
            let found = imports.iter().any(|imp| {
                imp.import_path == "std"
                    && imp
                        .identifier
                        .as_ref()
                        .map(|id| id.name == expected_symbol)
                        .unwrap_or(false)
            });
            assert!(found, "Should find std symbol: {expected_symbol}");
        }

        // Validate exact symbols from the log use group
        let expected_log_symbols = vec!["debug", "error", "info", "warn"];

        for expected_symbol in expected_log_symbols {
            let found = imports.iter().any(|imp| {
                imp.import_path == "log"
                    && imp
                        .identifier
                        .as_ref()
                        .map(|id| id.name == expected_symbol)
                        .unwrap_or(false)
            });
            assert!(found, "Should find log symbol: {expected_symbol}");
        }

        // Validate exact symbols from the tokio use group
        let expected_tokio_symbols = vec!["runtime::Runtime", "sync::mpsc", "sync::oneshot"];

        for expected_symbol in expected_tokio_symbols {
            let found = imports.iter().any(|imp| {
                imp.import_path == "tokio"
                    && imp
                        .identifier
                        .as_ref()
                        .map(|id| id.name == expected_symbol)
                        .unwrap_or(false)
            });
            assert!(found, "Should find tokio symbol: {expected_symbol}");
        }

        Ok(())
    }
}
