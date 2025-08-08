use crate::kotlin::{
    symbols::{table::KotlinSymbolTable, types::SymbolId},
    types::{KotlinReferenceInfo, KotlinReferences},
};

pub(in crate::kotlin) fn resolve_references(
    references: &Vec<SymbolId>,
    symbol_table: &mut KotlinSymbolTable,
) -> KotlinReferences {
    // FIXME: Remove
    println!("Symbol table: {}", symbol_table.dump());

    let mut resolved_references = Vec::with_capacity(references.len());

    for reference in references {
        let symbol = symbol_table.get_symbol(*reference);
        if symbol.is_none() {
            continue;
        }

        resolved_references.push(resolve_reference(reference, symbol_table));
    }

    resolved_references
}

fn resolve_reference(
    reference: &SymbolId,
    symbol_table: &KotlinSymbolTable,
) -> KotlinReferenceInfo {
    // print every reference and its symbol
    println!("Resolving reference: {reference:?}");
    println!("Symbol table: {}", symbol_table.dump());

    todo!()
}

#[cfg(test)]
mod tests {
    use crate::{
        LanguageParser, SupportedLanguage,
        kotlin::{
            ast::parse_ast_information,
            types::{
                AstParseResult, KotlinDefinitionInfo, KotlinExpression, KotlinImportedSymbolInfo,
                KotlinReferenceInfo, KotlinReferenceTarget, KotlinReferenceType,
                KotlinTargetResolution,
            },
        },
        parser::GenericParser,
    };

    use super::*;

    impl KotlinReferenceTarget {
        fn get_resolved_definition(&self) -> KotlinDefinitionInfo {
            match self {
                KotlinReferenceTarget::Resolved(resolution) => match resolution {
                    KotlinTargetResolution::Definition(def) => def.clone(),
                    _ => panic!("Expected a definition, got {resolution:?}."),
                },
                _ => panic!("Expected a definition, got {self:?}."),
            }
        }

        fn get_resolved_import(&self) -> KotlinImportedSymbolInfo {
            match self {
                KotlinReferenceTarget::Resolved(resolution) => match resolution {
                    KotlinTargetResolution::ImportedSymbol(import) => import.clone(),
                    _ => panic!("Expected an imported symbol, got {resolution:?}."),
                },
                _ => panic!("Expected an imported symbol, got {self:?}."),
            }
        }

        fn get_ambiguous_resolutions(&self) -> Vec<KotlinTargetResolution> {
            match self {
                KotlinReferenceTarget::Ambiguous(resolutions) => resolutions.clone(),
                _ => panic!("Expected an ambiguous resolution, got {self:?}."),
            }
        }

        fn get_partial_resolution(&self) -> Option<&KotlinExpression> {
            match self {
                KotlinReferenceTarget::Resolved(resolution) => match resolution {
                    KotlinTargetResolution::PartialResolution(partial_resolution) => {
                        Some(partial_resolution)
                    }
                    _ => None,
                },
                _ => None,
            }
        }

        fn is_unresolved(&self) -> bool {
            matches!(self, KotlinReferenceTarget::Unresolved())
        }
    }

    impl KotlinTargetResolution {
        fn get_resolved_definition(&self) -> KotlinDefinitionInfo {
            match self {
                KotlinTargetResolution::Definition(def) => def.clone(),
                _ => panic!("Expected a definition, got {self:?}."),
            }
        }

        fn get_imported_symbol(&self) -> KotlinImportedSymbolInfo {
            match self {
                KotlinTargetResolution::ImportedSymbol(import) => import.clone(),
                _ => panic!("Expected an imported symbol, got {self:?}."),
            }
        }
    }

    fn parse_kotlin_references(code: &str) -> KotlinReferences {
        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(code, Some("test.kt")).unwrap();
        let AstParseResult {
            references,
            mut symbol_table,
            ..
        } = parse_ast_information(&parse_result.ast);
        resolve_references(&references, &mut symbol_table)
    }

    #[test]
    fn test_resolve_references() {
        let references = parse_kotlin_references(
            r#"
            import kotlin.io.File
            import kotlin.io.println
            import kotlin.io.ROOT_PATH

            fun main() {
                File(ROOT_PATH)
                println("Hello, world!")
            }
        "#,
        );

        assert_eq!(references.len(), 3);

        let println = find_single_reference_by_name(&references, "println");
        assert_eq!(println.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            println.target.get_resolved_import().import_path,
            "kotlin.io.println"
        );

        let root_path = find_single_reference_by_name(&references, "ROOT_PATH");
        assert_eq!(
            root_path.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            root_path.target.get_resolved_import().import_path,
            "kotlin.io.ROOT_PATH"
        );

        let file = find_single_reference_by_name(&references, "File");
        assert_eq!(file.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            file.target.get_resolved_import().import_path,
            "kotlin.io.File"
        );
    }

    fn find_single_reference_by_name<'a>(
        references: &'a [KotlinReferenceInfo],
        name: &str,
    ) -> &'a KotlinReferenceInfo {
        let found_reference = references.iter().find(|reference| reference.name == name);

        if found_reference.is_none() {
            panic!("Reference not found: {name}");
        }

        found_reference.unwrap()
    }
}
