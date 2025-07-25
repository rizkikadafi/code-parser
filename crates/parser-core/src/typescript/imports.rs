use crate::imports::ImportIdentifier;
use crate::rules::MatchWithNodes;
use crate::typescript::fqn::find_typescript_fqn_for_node;
use crate::typescript::types::{
    TypeScriptImportType, TypeScriptImportedSymbolInfo, TypeScriptNodeFqnMap,
};
use crate::typescript::typescript_ast::TypeScriptMatchKind;
use crate::utils::{Position, Range};
use rustc_hash::FxHashMap;

/// Type-safe constants for capture variable names used in the TypeScript import rules
pub mod ts_import_meta_vars {
    // Default imports: import React from 'react'
    pub const DEFAULT_IMPORT_NAME: &str = "DEFAULT_IMPORT_NAME";
    pub const DEFAULT_IMPORT_SOURCE: &str = "DEFAULT_IMPORT_SOURCE";

    // Named imports: import { useState } from 'react'
    pub const NAMED_IMPORT_NAME: &str = "NAMED_IMPORT_NAME";
    pub const NAMED_IMPORT_SOURCE: &str = "NAMED_IMPORT_SOURCE";

    // Aliased imports: import { Component as ReactComponent } from 'react'
    pub const ALIASED_IMPORT_ORIGINAL: &str = "ALIASED_IMPORT_ORIGINAL";
    pub const ALIASED_IMPORT_ALIAS: &str = "ALIASED_IMPORT_ALIAS";
    pub const ALIASED_IMPORT_SOURCE: &str = "ALIASED_IMPORT_SOURCE";

    // Require Or Import imports: const VAR_NAME = opt<await> either(require('SOURCE'), import('SOURCE'))
    pub const SVA_REQUIRE_OR_IMPORT_NAME: &str = "SVA_REQUIRE_OR_IMPORT_NAME";
    pub const SVA_REQUIRE_OR_IMPORT_SOURCE: &str = "SVA_REQUIRE_OR_IMPORT_SOURCE";

    // Destructured require: const { readFile } = opt<await> either(require('fs'), import('fs'))
    pub const DESTRUCTURED_REQUIRE_OR_IMPORT_NAME: &str = "DESTRUCTURED_REQUIRE_OR_IMPORT_NAME";
    pub const DESTRUCTURED_REQUIRE_OR_IMPORT_SOURCE: &str = "DESTRUCTURED_REQUIRE_OR_IMPORT_SOURCE";

    // Aliased require: const { readFile: fsRead } = opt<await> either(require('fs'), import('fs'))
    pub const ALIASED_REQUIRE_OR_IMPORT_NAME: &str = "ALIASED_REQUIRE_OR_IMPORT_NAME";
    pub const ALIASED_REQUIRE_OR_IMPORT_ALIAS: &str = "ALIASED_REQUIRE_OR_IMPORT_ALIAS";
    pub const ALIASED_REQUIRE_OR_IMPORT_SOURCE: &str = "ALIASED_REQUIRE_OR_IMPORT_SOURCE";

    // Namespace imports: import * as React from 'react'
    pub const NAMESPACE_IMPORT_NAME: &str = "NAMESPACE_IMPORT_NAME";
    pub const NAMESPACE_IMPORT_SOURCE: &str = "NAMESPACE_IMPORT_SOURCE";

    // Import-require: import express = require('express')
    pub const IMPORT_AND_REQUIRE_NAME: &str = "IMPORT_AND_REQUIRE_NAME";
    pub const IMPORT_AND_REQUIRE_SOURCE: &str = "IMPORT_AND_REQUIRE_SOURCE";

    // Side effect imports: import 'reflect-metadata'
    pub const SIDE_EFFECT_IMPORT_SOURCE: &str = "SIDE_EFFECT_IMPORT_SOURCE";

    // Side effect requires: opt<await> either(require('SOURCE'), import('SOURCE'))
    pub const SIDE_EFFECT_IMPORT_OR_REQUIRE_SOURCE: &str = "SIDE_EFFECT_IMPORT_OR_REQUIRE_SOURCE";

    // Type-only imports: import type { FC } from 'react'
    pub const TYPE_ONLY_IMPORT_NAME: &str = "TYPE_ONLY_IMPORT_NAME";
    pub const TYPE_ONLY_IMPORT_SOURCE: &str = "TYPE_ONLY_IMPORT_SOURCE";
}

/// Configuration for extracting different types of imports
#[derive(Debug)]
struct ImportedSymbolExtractor {
    import_type: TypeScriptImportType,
    import_path: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<String>,
    identifier: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<ImportIdentifier>,
    env_node:
        fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<&crate::rules::MetaVarNode>,
}

/// Unified entry point for finding imported symbols
pub fn find_imports(
    matches: &[MatchWithNodes],
    node_fqn_map: &TypeScriptNodeFqnMap,
) -> Vec<TypeScriptImportedSymbolInfo> {
    let mut imported_symbols = Vec::new();

    for match_item in matches {
        // Only process import matches
        if TypeScriptMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != TypeScriptMatchKind::Import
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

/// Create the imported symbol extractors configuration
fn create_imported_symbol_extractors() -> Vec<ImportedSymbolExtractor> {
    use ts_import_meta_vars::*;
    vec![
        // Default imports: import React from 'react'
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::DefaultImport,
            import_path: |env| {
                env.get(DEFAULT_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(DEFAULT_IMPORT_NAME)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            env_node: |env| {
                env.get("import_statement")
                    .or_else(|| env.get(DEFAULT_IMPORT_SOURCE))
            },
        },
        // Named imports: import { useState } from 'react'
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::NamedImport,
            import_path: |env| {
                env.get(NAMED_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(NAMED_IMPORT_NAME)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            env_node: |env| {
                env.get("import_statement")
                    .or_else(|| env.get(NAMED_IMPORT_SOURCE))
            },
        },
        // Aliased imports: import { Component as ReactComponent } from 'react'
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::AliasedImport,
            import_path: |env| {
                env.get(ALIASED_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(ALIASED_IMPORT_ORIGINAL)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier {
                        name,
                        alias: env.get(ALIASED_IMPORT_ALIAS).map(|node| node.text.clone()),
                    })
            },
            env_node: |env| {
                env.get("import_statement")
                    .or_else(|| env.get(ALIASED_IMPORT_SOURCE))
            },
        },
        // Require imports: const fs = require('fs')
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::SvaRequireOrImport,
            import_path: |env| {
                env.get(SVA_REQUIRE_OR_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(SVA_REQUIRE_OR_IMPORT_NAME)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            env_node: |env| {
                env.get("variable_declarator")
                    .or_else(|| env.get(SVA_REQUIRE_OR_IMPORT_SOURCE))
            },
        },
        // Destructured require: const { readFile } = require('fs')
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::DestructuredImportOrRequire,
            import_path: |env| {
                env.get(DESTRUCTURED_REQUIRE_OR_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(DESTRUCTURED_REQUIRE_OR_IMPORT_NAME)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            env_node: |env| {
                env.get("shorthand_property_identifier_pattern")
                    .or_else(|| env.get(DESTRUCTURED_REQUIRE_OR_IMPORT_SOURCE))
            },
        },
        // Aliased require: const { readFile: fsRead } = require('fs')
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::AliasedImportOrRequire,
            import_path: |env| {
                env.get(ALIASED_REQUIRE_OR_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(ALIASED_REQUIRE_OR_IMPORT_NAME)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier {
                        name,
                        alias: env
                            .get(ALIASED_REQUIRE_OR_IMPORT_ALIAS)
                            .map(|node| node.text.clone()),
                    })
            },
            env_node: |env| {
                env.get("pair_pattern")
                    .or_else(|| env.get(ALIASED_REQUIRE_OR_IMPORT_SOURCE))
            },
        },
        // Import-require: import express = require('express')
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::ImportAndRequire,
            import_path: |env| {
                env.get(IMPORT_AND_REQUIRE_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(IMPORT_AND_REQUIRE_NAME)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            env_node: |env| {
                env.get("import_statement")
                    .or_else(|| env.get(IMPORT_AND_REQUIRE_SOURCE))
            },
        },
        // Namespace imports: import * as React from 'react'
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::NamespaceImport,
            import_path: |env| {
                env.get(NAMESPACE_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(NAMESPACE_IMPORT_NAME)
                    .map(|node| node.text.clone())
                    .map(|alias| ImportIdentifier {
                        name: "*".to_string(),
                        alias: Some(alias),
                    })
            },
            env_node: |env| {
                env.get("import_statement")
                    .or_else(|| env.get(NAMESPACE_IMPORT_SOURCE))
            },
        },
        // Side effect imports: import 'reflect-metadata'
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::SideEffectImport,
            import_path: |env| {
                env.get(SIDE_EFFECT_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |_env| None, // Side effect imports don't have identifiers
            env_node: |env| {
                env.get("import_statement")
                    .or_else(|| env.get(SIDE_EFFECT_IMPORT_SOURCE))
            },
        },
        // Require side effect: either(require('reflect-metadata'), import('reflect-metadata'))
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::SideEffectImportOrRequire,
            import_path: |env| {
                env.get(SIDE_EFFECT_IMPORT_OR_REQUIRE_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |_env| None, // Side effect requires don't have identifiers
            env_node: |env| env.get(SIDE_EFFECT_IMPORT_OR_REQUIRE_SOURCE),
        },
    ]
}

/// Helper function to clean source strings by removing quotes
fn clean_source_string(source: &str) -> String {
    source
        .trim_start_matches(['\'', '"'])
        .trim_end_matches(['\'', '"'])
        .to_string()
}

fn extract_imported_symbol_info(
    match_item: &MatchWithNodes,
    node_fqn_map: &TypeScriptNodeFqnMap,
) -> Option<TypeScriptImportedSymbolInfo> {
    let env = &match_item.match_info.meta_var_map;

    // Try each extractor until we find one that matches
    // Each extractor will only match if its specific meta variables are present
    for extractor in create_imported_symbol_extractors() {
        if let Some(import_path) = (extractor.import_path)(env) {
            if let Some(env_node) = (extractor.env_node)(env) {
                let range = Range::new(
                    Position::new(env_node.range.0, env_node.range.1),
                    Position::new(env_node.range.2, env_node.range.3),
                    env_node.byte_offset,
                );
                let scope = find_typescript_fqn_for_node(&range, node_fqn_map);
                return Some(TypeScriptImportedSymbolInfo {
                    import_type: extractor.import_type,
                    import_path,
                    identifier: (extractor.identifier)(env),
                    range,
                    scope,
                });
            }
        }
    }

    None
}

#[cfg(test)]
mod import_tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};
    use crate::typescript::fqn::build_fqn_and_node_indices;

    fn test_import_extraction(
        code: &str,
        expected_imported_symbols: Vec<(TypeScriptImportType, &str, Option<ImportIdentifier>)>,
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some("test.ts"), &rule_manager);

        let node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let imported_symbols = find_imports(&matches, &node_fqn_map);

        for symbol in &imported_symbols {
            println!("symbol: {symbol:?}");
        }

        assert_eq!(
            imported_symbols.len(),
            expected_imported_symbols.len(),
            "Expected {} imported symbols, found {}",
            expected_imported_symbols.len(),
            imported_symbols.len()
        );

        println!("Found {} imported symbols:", imported_symbols.len());
        for (expected_type, expected_path, expected_identifier) in expected_imported_symbols {
            let _matching_symbol = imported_symbols
                .iter()
                .find(|i| {
                    i.import_type == expected_type
                        && i.import_path == expected_path
                        && i.identifier == expected_identifier.clone()
                })
                .unwrap_or_else(|| {
                    panic!(
                        "Could not find: type={:?}, path={}, name={:?}, alias={:?}",
                        expected_type,
                        expected_path,
                        expected_identifier.as_ref().unwrap().name,
                        expected_identifier.as_ref().unwrap().alias
                    )
                });

            if expected_identifier.is_some() {
                println!(
                    "Found: type={:?}, path={}, name={:?}, alias={:?}",
                    expected_type,
                    expected_path,
                    expected_identifier.as_ref().unwrap().name,
                    expected_identifier.as_ref().unwrap().alias
                );
            } else {
                println!(
                    "Found: type={:?}, path={}, name={:?}, alias={:?}",
                    expected_type, expected_path, "None", "None"
                );
            }
        }
        println!("✅ All assertions passed for: {description}\n");
    }

    #[test]
    fn test_import_extraction_typescript_code() -> crate::Result<()> {
        let path = "src/typescript/fixtures/typescript/imports.ts";
        let code = std::fs::read_to_string(path)?;
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(&code, Some("test.ts")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some("test.ts"), &rule_manager);

        let node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let imported_symbols = find_imports(&matches, &node_fqn_map);

        for symbol in &imported_symbols {
            if symbol.import_type == TypeScriptImportType::SideEffectImport {
                println!(
                    "Found: type={:?}, path={}, name={:?}, alias={:?}",
                    symbol.import_type, symbol.import_path, "None", "None"
                );
            }
        }

        Ok(())
    }

    #[test]
    fn test_mixed_imports() -> crate::Result<()> {
        let code = r#"
        import React, { useState, useEffect, banana as apple } from 'react';
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::DefaultImport,
                "react",
                Some(ImportIdentifier {
                    name: "React".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "useState".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "useEffect".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::AliasedImport,
                "react",
                Some(ImportIdentifier {
                    name: "banana".to_string(),
                    alias: Some("apple".to_string()),
                }),
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Mixed imports");
        Ok(())
    }

    #[test]
    fn test_sva_require_or_import() -> crate::Result<()> {
        let code = r#"
        const VAR_NAME_1 = await require("hello1");
        const VAR_NAME_2 = require("hello2");
        const VAR_NAME_3 = import("hello3");
        const VAR_NAME_4 = await import("hello4");
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::SvaRequireOrImport,
                "hello1",
                Some(ImportIdentifier {
                    name: "VAR_NAME_1".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::SvaRequireOrImport,
                "hello2",
                Some(ImportIdentifier {
                    name: "VAR_NAME_2".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::SvaRequireOrImport,
                "hello3",
                Some(ImportIdentifier {
                    name: "VAR_NAME_3".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::SvaRequireOrImport,
                "hello4",
                Some(ImportIdentifier {
                    name: "VAR_NAME_4".to_string(),
                    alias: None,
                }),
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "SvaRequireOrImport");
        Ok(())
    }

    #[test]
    fn test_import_with_assignment() -> crate::Result<()> {
        let code = r#"
        import express = require('express');
        "#;
        let expected_imported_symbols = vec![(
            TypeScriptImportType::ImportAndRequire,
            "express",
            Some(ImportIdentifier {
                name: "express".to_string(),
                alias: None,
            }),
        )];
        test_import_extraction(code, expected_imported_symbols, "Import with assignment");
        Ok(())
    }

    #[test]
    fn test_advanced_import_or_require() -> crate::Result<()> {
        // const { NAME: ALIAS } = opt<await> either(require('SOURCE'), import('SOURCE'))
        // const { NAME } = opt<await> either(require('SOURCE'), import('SOURCE'))
        let code = r#"
        const { VAR_NAME_1: ALIAS_1 } = await require("hello1");
        const { VAR_NAME_2: ALIAS_2 } = require("hello2");
        const { VAR_NAME_3: ALIAS_3 } = import("hello3");
        const { VAR_NAME_4: ALIAS_4 } = await import("hello4");
        const { VAR_NAME_5 } = await require("hello5");
        const { VAR_NAME_6 } = require("hello6");
        const { VAR_NAME_7 } = import("hello7");
        const { VAR_NAME_8 } = await import("hello8");
        const { VAR_NAME_9: ALIAS_9, VAR_NAME_10: ALIAS_10 } = await require("hello9");
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "hello1",
                Some(ImportIdentifier {
                    name: "VAR_NAME_1".to_string(),
                    alias: Some("ALIAS_1".to_string()),
                }),
            ),
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "hello2",
                Some(ImportIdentifier {
                    name: "VAR_NAME_2".to_string(),
                    alias: Some("ALIAS_2".to_string()),
                }),
            ),
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "hello3",
                Some(ImportIdentifier {
                    name: "VAR_NAME_3".to_string(),
                    alias: Some("ALIAS_3".to_string()),
                }),
            ),
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "hello4",
                Some(ImportIdentifier {
                    name: "VAR_NAME_4".to_string(),
                    alias: Some("ALIAS_4".to_string()),
                }),
            ),
            (
                TypeScriptImportType::DestructuredImportOrRequire,
                "hello5",
                Some(ImportIdentifier {
                    name: "VAR_NAME_5".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::DestructuredImportOrRequire,
                "hello6",
                Some(ImportIdentifier {
                    name: "VAR_NAME_6".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::DestructuredImportOrRequire,
                "hello7",
                Some(ImportIdentifier {
                    name: "VAR_NAME_7".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::DestructuredImportOrRequire,
                "hello8",
                Some(ImportIdentifier {
                    name: "VAR_NAME_8".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "hello9",
                Some(ImportIdentifier {
                    name: "VAR_NAME_9".to_string(),
                    alias: Some("ALIAS_9".to_string()),
                }),
            ),
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "hello9",
                Some(ImportIdentifier {
                    name: "VAR_NAME_10".to_string(),
                    alias: Some("ALIAS_10".to_string()),
                }),
            ),
        ];
        test_import_extraction(
            code,
            expected_imported_symbols,
            "Advanced import or require",
        );
        Ok(())
    }

    #[test]
    fn test_dynamic_imports() -> crate::Result<()> {
        let code = r#"
        await import('reflect-metadata-3');
        import('reflect-metadata-4');
        await require('reflect-metadata-5');
        require('reflect-metadata-6');
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::SideEffectImportOrRequire,
                "reflect-metadata-3",
                None,
            ),
            (
                TypeScriptImportType::SideEffectImportOrRequire,
                "reflect-metadata-4",
                None,
            ),
            (
                TypeScriptImportType::SideEffectImportOrRequire,
                "reflect-metadata-5",
                None,
            ),
            (
                TypeScriptImportType::SideEffectImportOrRequire,
                "reflect-metadata-6",
                None,
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Dynamic imports");
        Ok(())
    }

    #[test]
    fn test_require_imports_advanced() -> crate::Result<()> {
        let code = r#"
        const APP = require('SOURCE_1');
        const { BigApple } = require('SOURCE_2');
        const { MyApp : MyAppAlias } = require('SOURCE_3');
        const { MyApp : MyAppAlias, BigApple } = require('SOURCE_4');
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::SvaRequireOrImport,
                "SOURCE_1",
                Some(ImportIdentifier {
                    name: "APP".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::DestructuredImportOrRequire,
                "SOURCE_2",
                Some(ImportIdentifier {
                    name: "BigApple".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "SOURCE_3",
                Some(ImportIdentifier {
                    name: "MyApp".to_string(),
                    alias: Some("MyAppAlias".to_string()),
                }),
            ),
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "SOURCE_4",
                Some(ImportIdentifier {
                    name: "MyApp".to_string(),
                    alias: Some("MyAppAlias".to_string()),
                }),
            ),
            (
                TypeScriptImportType::DestructuredImportOrRequire,
                "SOURCE_4",
                Some(ImportIdentifier {
                    name: "BigApple".to_string(),
                    alias: None,
                }),
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Require imports");
        Ok(())
    }

    #[test]
    fn test_side_effect_imports_all() -> crate::Result<()> {
        let code = r#"
        import 'reflect-metadata';
        require('reflect-metadata-2');
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::SideEffectImport,
                "reflect-metadata",
                None,
            ),
            (
                TypeScriptImportType::SideEffectImportOrRequire,
                "reflect-metadata-2",
                None,
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Side effect imports");
        Ok(())
    }

    #[test]
    fn test_namespace_imports() {
        let code = r#"
        import * as React from 'react';
        import * as fs from 'fs';
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::NamespaceImport,
                "react",
                Some(ImportIdentifier {
                    name: "*".to_string(),
                    alias: Some("React".to_string()),
                }),
            ),
            (
                TypeScriptImportType::NamespaceImport,
                "fs",
                Some(ImportIdentifier {
                    name: "*".to_string(),
                    alias: Some("fs".to_string()),
                }),
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Namespace imports");
    }

    #[test]
    fn test_type_only_imports() {
        let code = r#"
        import type { FC } from 'react';
        import type React from 'react';
        import { type FC2 } from 'react';
        import { type FC3, type FC4 } from 'react';
        import type { FC5, FC6 } from 'react';
        import type { FC7 as FC8 } from 'react';
        import { type FC9 as FC10 } from 'react';
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::DefaultImport,
                "react",
                Some(ImportIdentifier {
                    name: "React".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC2".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC3".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC4".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC5".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC6".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::AliasedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC7".to_string(),
                    alias: Some("FC8".to_string()),
                }),
            ),
            (
                TypeScriptImportType::AliasedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC9".to_string(),
                    alias: Some("FC10".to_string()),
                }),
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Type only imports");
    }
}
