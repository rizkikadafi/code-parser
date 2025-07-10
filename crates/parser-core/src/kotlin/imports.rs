use crate::{
    Position, Range,
    imports::{ImportIdentifier, ImportTypeInfo, ImportedSymbolInfo},
    kotlin::{kotlin_ast::KotlinMatchKind, types::KotlinFqn},
    rules::MatchWithNodes,
};
use rustc_hash::FxHashMap;

pub mod meta_vars {
    pub const IMPORT: &str = "IMPORT";
    pub const IMPORT_PATH: &str = "IMPORT_PATH";
    pub const WILDCARD_IMPORT: &str = "WILDCARD_IMPORT";
    pub const ALIASED_IMPORT: &str = "ALIASED_IMPORT";
    pub const IMPORT_ALIAS: &str = "IMPORT_ALIAS";
}

#[derive(Debug)]
struct ImportedSymbolExtractor {
    import_type: KotlinImportType,
    #[allow(clippy::type_complexity)]
    import_path_and_symbol:
        fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<(String, ImportIdentifier)>, // import_path and import_symbol
    #[allow(clippy::type_complexity)]
    env_node:
        fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<&crate::rules::MetaVarNode>,
}

pub type KotlinImportedSymbolInfo = ImportedSymbolInfo<KotlinImportType, KotlinFqn>;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum KotlinImportType {
    Import,
    WildcardImport,
    AliasedImport,
}

impl ImportTypeInfo for KotlinImportType {
    fn as_str(&self) -> &str {
        match self {
            KotlinImportType::Import => "Import",
            KotlinImportType::WildcardImport => "WildcardImport",
            KotlinImportType::AliasedImport => "AliasedImport",
        }
    }
}

/// Extracts both the import path and symbol from a dot-separated path in a single pass.
/// Examples:
/// - "com.example.MyClass" -> ("com.example", "MyClass")
/// - "com.example" -> ("com", "example")
/// - "MyClass" -> ("", "MyClass")
/// - "" -> ("", "")
fn extract_import_path_and_symbol(path: &str) -> (&str, &str) {
    if path.is_empty() {
        return ("", "");
    }

    if let Some(last_dot_pos) = path.rfind('.') {
        (&path[..last_dot_pos], &path[last_dot_pos + 1..])
    } else {
        ("", path)
    }
}

fn create_imported_symbol_extractors() -> Vec<ImportedSymbolExtractor> {
    vec![
        ImportedSymbolExtractor {
            import_type: KotlinImportType::Import,
            import_path_and_symbol: |meta_vars| {
                meta_vars.get(meta_vars::IMPORT_PATH).map(|node| {
                    let (import_path, symbol) = extract_import_path_and_symbol(&node.text);
                    (
                        import_path.to_string(),
                        ImportIdentifier {
                            name: symbol.to_string(),
                            alias: None,
                        },
                    )
                })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::IMPORT),
        },
        ImportedSymbolExtractor {
            import_type: KotlinImportType::WildcardImport,
            import_path_and_symbol: |meta_vars| {
                meta_vars.get(meta_vars::IMPORT_PATH).map(|node| {
                    (
                        node.text.clone(),
                        ImportIdentifier {
                            name: "*".to_string(),
                            alias: None,
                        },
                    )
                })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::WILDCARD_IMPORT),
        },
        ImportedSymbolExtractor {
            import_type: KotlinImportType::AliasedImport,
            import_path_and_symbol: |meta_vars| {
                meta_vars.get(meta_vars::IMPORT_PATH).map(|node| {
                    let (import_path, symbol) = extract_import_path_and_symbol(&node.text);
                    (
                        import_path.to_string(),
                        ImportIdentifier {
                            name: symbol.to_string(),
                            alias: meta_vars
                                .get(meta_vars::IMPORT_ALIAS)
                                .map(|alias_node| alias_node.text.clone()),
                        },
                    )
                })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::ALIASED_IMPORT),
        },
    ]
}

pub fn find_imports(matches: &[MatchWithNodes]) -> Vec<KotlinImportedSymbolInfo> {
    let mut imported_symbols = Vec::with_capacity(32); // We expect most of the files to have less than 32 imports.

    for match_item in matches {
        if KotlinMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != KotlinMatchKind::ImportedSymbol
        {
            continue;
        }

        if let Some(imported_symbol_info) = extract_imported_symbol_info(match_item) {
            imported_symbols.push(imported_symbol_info);
        }
    }

    imported_symbols
}

fn extract_imported_symbol_info(match_item: &MatchWithNodes) -> Option<KotlinImportedSymbolInfo> {
    let env = &match_item.match_info.meta_var_map;

    for extractor in create_imported_symbol_extractors() {
        if let Some(env_node) = (extractor.env_node)(env) {
            let range = Range::new(
                Position::new(env_node.range.0, env_node.range.1),
                Position::new(env_node.range.2, env_node.range.3),
                env_node.byte_offset,
            );

            if let Some((import_path, identifier)) = (extractor.import_path_and_symbol)(env) {
                return Some(KotlinImportedSymbolInfo {
                    import_type: extractor.import_type,
                    import_path,
                    identifier: Some(identifier),
                    range,
                    scope: None,
                });
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LanguageParser;
    use crate::parser::{GenericParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};

    /// Helper function to test import extraction with a code snippet
    fn test_import_extraction(
        code: &str,
        expected_imports: Vec<(KotlinImportType, &str, ImportIdentifier)>, // (import_type, import_path, identifier)
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(code, Some("test.kt")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Kotlin);
        let matches = run_rules(&parse_result.ast, Some("test.kt"), &rule_manager);

        let imported_symbols = find_imports(&matches);

        println!("Found {} imported symbols:", imported_symbols.len());
        for import in &imported_symbols {
            println!(
                "  {:?}: {} -> {}",
                import.import_type,
                import.import_path,
                import
                    .identifier
                    .as_ref()
                    .map(|id| format!("{id:?}"))
                    .unwrap_or_else(|| "None".to_string()),
            );
        }

        assert_eq!(
            imported_symbols.len(),
            expected_imports.len(),
            "Expected {} imported symbols, found {}",
            expected_imports.len(),
            imported_symbols.len()
        );

        for (expected_type, expected_path, expected_identifier) in expected_imports {
            let matching_imports: Vec<_> = imported_symbols
                .iter()
                .filter(|i| {
                    i.import_type == expected_type
                        && i.import_path == expected_path
                        && i.identifier == Some(expected_identifier.clone())
                })
                .collect();

            assert!(
                !matching_imports.is_empty(),
                "Could not find import: type={expected_type:?}, path={expected_path}, identifier={expected_identifier:?}"
            );

            println!(
                "Found: type={expected_type:?}, path={expected_path}, identifier={expected_identifier:?}"
            );
        }
        println!("✅ All assertions passed for: {description}\n");
    }

    #[test]
    fn test_extract_import_path_and_symbol() {
        assert_eq!(
            extract_import_path_and_symbol("com.example.MyClass"),
            ("com.example", "MyClass")
        );
        assert_eq!(
            extract_import_path_and_symbol("com.example"),
            ("com", "example")
        );
        assert_eq!(extract_import_path_and_symbol("MyClass"), ("", "MyClass"));
        assert_eq!(extract_import_path_and_symbol(""), ("", ""));
    }

    #[test]
    fn test_regular_imports() {
        let code = r#"
        import java.util.List
        import java.io
        import code;
        "#;
        let expected_imports = vec![
            (
                KotlinImportType::Import,
                "java.util",
                ImportIdentifier {
                    name: "List".to_string(),
                    alias: None,
                },
            ),
            (
                KotlinImportType::Import,
                "java",
                ImportIdentifier {
                    name: "io".to_string(),
                    alias: None,
                },
            ),
            (
                KotlinImportType::Import,
                "",
                ImportIdentifier {
                    name: "code".to_string(),
                    alias: None,
                },
            ),
        ];

        test_import_extraction(code, expected_imports, "Regular imports");
    }

    #[test]
    fn test_wildcard_imports() {
        let code = r#"
        import java.io.*
        import code.*;
        "#;
        let expected_imports = vec![
            (
                KotlinImportType::WildcardImport,
                "java.io",
                ImportIdentifier {
                    name: "*".to_string(),
                    alias: None,
                },
            ),
            (
                KotlinImportType::WildcardImport,
                "code",
                ImportIdentifier {
                    name: "*".to_string(),
                    alias: None,
                },
            ),
        ];

        test_import_extraction(code, expected_imports, "Wildcard imports");
    }

    #[test]
    fn test_aliased_imports() {
        let code = r#"
        import java.util.HashMap as Map
        import com.example.LongClassName as Short;
        "#;
        let expected_imports = vec![
            (
                KotlinImportType::AliasedImport,
                "java.util",
                ImportIdentifier {
                    name: "HashMap".to_string(),
                    alias: Some("Map".to_string()),
                },
            ),
            (
                KotlinImportType::AliasedImport,
                "com.example",
                ImportIdentifier {
                    name: "LongClassName".to_string(),
                    alias: Some("Short".to_string()),
                },
            ),
        ];

        test_import_extraction(code, expected_imports, "Aliased imports");
    }
}
