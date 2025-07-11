use crate::{
    Position, Range,
    imports::{ImportIdentifier, ImportTypeInfo, ImportedSymbolInfo},
    java::{java_ast::JavaMatchKind, types::JavaFqn},
    rules::MatchWithNodes,
};
use rustc_hash::FxHashMap;

pub mod meta_vars {
    pub const IMPORT: &str = "IMPORT";
    pub const IMPORT_PATH: &str = "IMPORT_PATH";
    pub const STATIC_IMPORT: &str = "STATIC_IMPORT";
    pub const WILDCARD_IMPORT: &str = "WILDCARD_IMPORT";
}

#[derive(Debug)]
struct ImportedSymbolExtractor {
    import_type: JavaImportType,
    import_path: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<String>,
    identifier: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<ImportIdentifier>,
    env_node:
        fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<&crate::rules::MetaVarNode>,
}

pub type JavaImportedSymbolInfo = ImportedSymbolInfo<JavaImportType, JavaFqn>;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum JavaImportType {
    Import,
    WildcardImport,
    StaticImport,
}

impl ImportTypeInfo for JavaImportType {
    fn as_str(&self) -> &str {
        match self {
            JavaImportType::Import => "Import",
            JavaImportType::WildcardImport => "WildcardImport",
            JavaImportType::StaticImport => "StaticImport",
        }
    }
}

fn create_imported_symbol_extractors() -> Vec<ImportedSymbolExtractor> {
    vec![
        ImportedSymbolExtractor {
            import_type: JavaImportType::Import,
            import_path: |meta_vars| {
                meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| node.text.clone())
            },
            identifier: |meta_vars| {
                meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| ImportIdentifier {
                        name: node.text.clone(),
                        alias: None,
                    })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::IMPORT),
        },
        ImportedSymbolExtractor {
            import_type: JavaImportType::WildcardImport,
            import_path: |meta_vars| {
                meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| node.text.clone())
            },
            identifier: |_| {
                Some(ImportIdentifier {
                    name: "*".to_string(),
                    alias: None,
                })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::WILDCARD_IMPORT),
        },
        ImportedSymbolExtractor {
            import_type: JavaImportType::StaticImport,
            import_path: |meta_vars| {
                meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| node.text.clone())
            },
            identifier: |meta_vars| {
                meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| ImportIdentifier {
                        name: node.text.clone(),
                        alias: None,
                    })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::STATIC_IMPORT),
        },
    ]
}

pub fn find_imports(matches: &[MatchWithNodes]) -> Vec<JavaImportedSymbolInfo> {
    let mut imported_symbols = Vec::with_capacity(32); // We expect most of the files to have less than 32 imports.

    for match_item in matches {
        if JavaMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != JavaMatchKind::ImportedSymbol
        {
            continue;
        }

        if let Some(imported_symbol_info) = extract_imported_symbol_info(match_item) {
            imported_symbols.push(imported_symbol_info);
        }
    }

    imported_symbols
}

fn extract_imported_symbol_info(match_item: &MatchWithNodes) -> Option<JavaImportedSymbolInfo> {
    let env = &match_item.match_info.meta_var_map;

    for extractor in create_imported_symbol_extractors() {
        if let Some(env_node) = (extractor.env_node)(env) {
            let range = Range::new(
                Position::new(env_node.range.0, env_node.range.1),
                Position::new(env_node.range.2, env_node.range.3),
                env_node.byte_offset,
            );

            return Some(JavaImportedSymbolInfo {
                import_type: extractor.import_type,
                import_path: (extractor.import_path)(env).unwrap_or_else(|| "".to_string()),
                identifier: (extractor.identifier)(env),
                range,
                scope: None,
            });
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
        expected_imports: Vec<(JavaImportType, &str, ImportIdentifier)>, // (import_type, import_path, identifier)
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(code, Some("test.java")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Java);
        let matches = run_rules(&parse_result.ast, Some("test.java"), &rule_manager);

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
    fn test_regular_imports() {
        let code = r#"
        import java.util.List;
        import java.io;
        import code;
        "#;
        let expected_imports = vec![
            (
                JavaImportType::Import,
                "java.util.List",
                ImportIdentifier {
                    name: "java.util.List".to_string(),
                    alias: None,
                },
            ),
            (
                JavaImportType::Import,
                "java.io",
                ImportIdentifier {
                    name: "java.io".to_string(),
                    alias: None,
                },
            ),
            (
                JavaImportType::Import,
                "code",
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
        import java.io.*;
        import code.*;
        "#;
        let expected_imports = vec![
            (
                JavaImportType::WildcardImport,
                "java.io",
                ImportIdentifier {
                    name: "*".to_string(),
                    alias: None,
                },
            ),
            (
                JavaImportType::WildcardImport,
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
    fn test_static_imports() {
        let code = r#"
        import static java.util.Map.entry;
        import static java.lang.Math.PI;
        "#;
        let expected_imports = vec![
            (
                JavaImportType::StaticImport,
                "java.util.Map.entry",
                ImportIdentifier {
                    name: "java.util.Map.entry".to_string(),
                    alias: None,
                },
            ),
            (
                JavaImportType::StaticImport,
                "java.lang.Math.PI",
                ImportIdentifier {
                    name: "java.lang.Math.PI".to_string(),
                    alias: None,
                },
            ),
        ];

        test_import_extraction(code, expected_imports, "Static imports");
    }
}
