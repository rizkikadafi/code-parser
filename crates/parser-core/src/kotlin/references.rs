use crate::kotlin::{
    symbols::{
        table::KotlinSymbolTable,
        types::{Scope, SymbolData, SymbolId, SymbolOrigin, SymbolType},
    },
    types::{
        KotlinExpression, KotlinExpressionPart, KotlinExpressionPartType, KotlinReferenceInfo,
        KotlinReferenceTarget, KotlinReferenceType, KotlinReferences, KotlinTargetResolution,
    },
};

pub(in crate::kotlin) fn resolve_references(
    references: &Vec<SymbolId>,
    symbol_table: &mut KotlinSymbolTable,
) -> KotlinReferences {
    let mut resolved_references = Vec::with_capacity(references.len());

    for reference in references {
        let target = resolve_reference(reference, symbol_table);

        if target.is_none() {
            continue;
        }

        let symbol = symbol_table.get_symbol(*reference).unwrap();
        resolved_references.push(KotlinReferenceInfo {
            name: symbol.name.clone(),
            range: symbol.range,
            reference_type: match symbol.data {
                SymbolData::MemberCall { .. } | SymbolData::Call { .. } => {
                    KotlinReferenceType::MethodCall
                }
                _ => KotlinReferenceType::PropertyReference,
            },
            target: target.unwrap(),
            metadata: None,
        });
    }

    resolved_references
}

fn resolve_reference(
    reference: &SymbolId,
    symbol_table: &mut KotlinSymbolTable,
) -> Option<KotlinReferenceTarget> {
    // Get the current scope of the reference.
    let (found_symbols, unresolved_symbols, resolved_symbol_ids) =
        resolve_expression_segment_symbol(reference, symbol_table);

    // Nothing was resolved, so we can't resolve the reference.
    if found_symbols.is_empty() {
        return Some(KotlinReferenceTarget::Unresolved());
    }

    // Ignore references to local symbols.
    for resolved_symbol_id in resolved_symbol_ids {
        let symbol = symbol_table.get_symbol(resolved_symbol_id).unwrap();
        if (symbol.is_parameter() || symbol.is_property())
            && matches!(symbol.origin, SymbolOrigin::Other) {
                return None;
            }
    }

    if unresolved_symbols.is_empty() {
        let last_segment = found_symbols.last().unwrap();

        return if last_segment.target.is_some() {
            last_segment.target.clone()
        } else {
            Some(KotlinReferenceTarget::Unresolved())
        };
    };

    // Here we have found symbols and some that were unresolved.
    let partial_resolution = KotlinExpression {
        parts: found_symbols
            .into_iter()
            .chain(unresolved_symbols)
            .collect(),
    };

    Some(KotlinReferenceTarget::Resolved(
        KotlinTargetResolution::PartialResolution(partial_resolution),
    ))
}

// Resolve an expression starting from its first symbol.
fn resolve_expression_segment_symbol(
    symbol_id: &SymbolId,
    symbol_table: &mut KotlinSymbolTable,
) -> (
    Vec<KotlinExpressionPart>,
    Vec<KotlinExpressionPart>,
    Vec<SymbolId>,
) {
    let mut found_symbols = Vec::new();
    let mut unresolved_symbols = Vec::new();

    let resolved_symbol_ids = resolve_symbol(
        symbol_id,
        symbol_table,
        &mut found_symbols,
        &mut unresolved_symbols,
        false, // The first symbol is not a receiver, so we don't prefer the value's type.
    );

    (found_symbols, unresolved_symbols, resolved_symbol_ids)
}

// Recursively resolve a symbol starting from its expression children all the way up to the root symbol.
fn resolve_symbol(
    symbol_id: &SymbolId,
    symbol_table: &mut KotlinSymbolTable,
    found_symbols: &mut Vec<KotlinExpressionPart>,
    unresolved_symbols: &mut Vec<KotlinExpressionPart>,
    as_receiver: bool,
) -> Vec<SymbolId> {
    let symbol = symbol_table.get_symbol(*symbol_id);

    if symbol.is_none() {
        return vec![];
    }

    let symbol = symbol.unwrap();
    if !symbol.is_expression() {
        return vec![*symbol_id];
    }

    let symbol_data = symbol.data.clone();
    let resolved_symbol_ids = match symbol_data {
        SymbolData::Call { receiver } => match receiver {
            SymbolType::Symbol(symbol_id) => resolve_symbol(
                &symbol_id,
                symbol_table,
                found_symbols,
                unresolved_symbols,
                false,
            ),
            SymbolType::Unresolved(name) => {
                resolve_symbol_by_name_from_symbol(symbol_id, &name, symbol_table)
            }
            _ => vec![],
        },
        SymbolData::Identifier { receiver } => match receiver {
            SymbolType::Symbol(symbol_id) => resolve_symbol(
                &symbol_id,
                symbol_table,
                found_symbols,
                unresolved_symbols,
                false,
            ),
            SymbolType::Unresolved(name) => {
                resolve_symbol_by_name_from_symbol(symbol_id, &name, symbol_table)
            }
            _ => vec![],
        },
        SymbolData::MemberCall { receiver, member } => match member {
            SymbolType::Symbol(symbol_id) => resolve_symbol(
                &symbol_id,
                symbol_table,
                found_symbols,
                unresolved_symbols,
                false,
            ),
            SymbolType::Unresolved(member_name) => {
                let receiver_symbols = match receiver {
                    SymbolType::Symbol(symbol_id) => {
                        // The receiver of a member call is part of a call chain; prefer resolving to its type
                        resolve_symbol(
                            &symbol_id,
                            symbol_table,
                            found_symbols,
                            unresolved_symbols,
                            true,
                        )
                    }
                    SymbolType::Unresolved(name) => {
                        resolve_symbol_by_name_from_symbol(symbol_id, &name, symbol_table)
                    }
                    _ => vec![],
                };

                let mut found_symbols = Vec::new();
                for receiver_symbol in receiver_symbols {
                    found_symbols.extend(resolve_symbol_by_name_from_symbol(
                        &receiver_symbol,
                        &member_name,
                        symbol_table,
                    ));
                }
                found_symbols
            }
            _ => vec![],
        },
        SymbolData::MemberAccess { receiver, member } => match member {
            SymbolType::Symbol(symbol_id) => resolve_symbol(
                &symbol_id,
                symbol_table,
                found_symbols,
                unresolved_symbols,
                false,
            ),
            SymbolType::Unresolved(member_name) => {
                let receiver_symbols = match receiver {
                    SymbolType::Symbol(symbol_id) => {
                        // The receiver of a member access is part of a chain; prefer resolving to its type
                        resolve_symbol(
                            &symbol_id,
                            symbol_table,
                            found_symbols,
                            unresolved_symbols,
                            true,
                        )
                    }
                    SymbolType::Unresolved(name) => {
                        resolve_symbol_by_name_from_symbol(symbol_id, &name, symbol_table)
                    }
                    _ => vec![],
                };

                let mut found_symbols = Vec::new();
                for receiver_symbol in receiver_symbols {
                    found_symbols.extend(resolve_symbol_by_name_from_symbol(
                        &receiver_symbol,
                        &member_name,
                        symbol_table,
                    ));
                }
                found_symbols
            }
            _ => vec![],
        },
        SymbolData::Index { receiver } => match receiver {
            SymbolType::Symbol(symbol_id) => {
                // Index receiver is also a chain; prefer resolving to its type
                resolve_symbol(
                    &symbol_id,
                    symbol_table,
                    found_symbols,
                    unresolved_symbols,
                    true,
                )
            }
            SymbolType::Unresolved(name) => {
                resolve_symbol_by_name_from_symbol(symbol_id, &name, symbol_table)
            }
            _ => vec![],
        },
        _ => {
            let symbol = symbol_table.get_symbol(*symbol_id).unwrap();
            let expression_part = KotlinExpressionPart {
                name: symbol.name.clone(),
                part_type: symbol_data_to_expression_part_type(&symbol.data),
                target: None, // Unknown origin, so no specific target
            };
            unresolved_symbols.push(expression_part);
            return vec![];
        }
    };

    // If the symbol is unresolved, add it to the unresolved symbols list.
    if resolved_symbol_ids.is_empty() {
        let symbol = symbol_table.get_symbol(*symbol_id).unwrap();

        let expression_part = KotlinExpressionPart {
            name: symbol.name.clone(),
            part_type: symbol_data_to_expression_part_type(&symbol.data),
            target: None, // Unknown origin, so no specific target
        };

        unresolved_symbols.push(expression_part);
    } else if resolved_symbol_ids.len() == 1 {
        let symbol = symbol_table.get_symbol(*symbol_id).unwrap();

        let expression_part = KotlinExpressionPart {
            name: symbol.name.clone(),
            part_type: symbol_data_to_expression_part_type(&symbol.data),
            target: symbol_to_target_resolution(
                resolved_symbol_ids.first().unwrap(),
                symbol_table,
                as_receiver,
            ).map(KotlinReferenceTarget::Resolved),
        };

        found_symbols.push(expression_part);
    } else {
        let symbol = symbol_table.get_symbol(*symbol_id).unwrap();

        let symbol_name = symbol.name.clone();
        let symbol_data = symbol_data_to_expression_part_type(&symbol.data);

        let mut ambiguous_resolutions = Vec::new();
        for resolved_symbol_id in resolved_symbol_ids.iter() {
            if let Some(target) =
                symbol_to_target_resolution(resolved_symbol_id, symbol_table, as_receiver)
            {
                ambiguous_resolutions.push(target);
            }
        }

        found_symbols.push(KotlinExpressionPart {
            name: symbol_name,
            part_type: symbol_data,
            target: Some(KotlinReferenceTarget::Ambiguous(ambiguous_resolutions)),
        });
    }

    resolved_symbol_ids
}

fn resolve_symbol_by_name_from_symbol(
    symbol_id: &SymbolId,
    name: &str,
    symbol_table: &mut KotlinSymbolTable,
) -> Vec<SymbolId> {
    let scope = get_lookup_scope_for_symbol(symbol_id, symbol_table);
    resolve_symbol_by_name(&scope, name, symbol_table)
}

// Resolve an unresolved symbol by name. This will go up the scope chain until the symbol is resolved.
fn resolve_symbol_by_name(
    scope: &Scope,
    name: &str,
    symbol_table: &mut KotlinSymbolTable,
) -> Vec<SymbolId> {
    let mut current_scope = Some(scope.clone());
    let mut found_symbols = Vec::new();
    while let Some(ref scope) = current_scope {
        let symbol = symbol_table.lookup(scope, name);
        if symbol.is_some() {
            found_symbols.push(symbol.unwrap().id);
            return found_symbols;
        }

        // If the symbol is not found, we can try to resolve it using the super types or the extension properties.
        let symbol_id = symbol_table.get_scope_associated_symbol(scope);
        if symbol_id.is_some() {
            let symbol_data = symbol_table
                .get_symbol(symbol_id.unwrap())
                .map(|s| s.data.clone());

            if symbol_data.is_some() {
                match &symbol_data.unwrap() {
                    SymbolData::Function { extension_of, .. }
                    | SymbolData::Property { extension_of, .. } => {
                        if extension_of.is_some() {
                            match extension_of.as_ref().unwrap() {
                                SymbolType::Symbol(extension_of_symbol_id) => {
                                    let extension_of_symbol =
                                        symbol_table.get_symbol(*extension_of_symbol_id);
                                    if extension_of_symbol.is_some()
                                        && extension_of_symbol.unwrap().is_imported()
                                    {
                                        found_symbols.push(*extension_of_symbol_id);
                                    } else {
                                        let scope = symbol_table.get_associated_scope_of_symbol(
                                            *extension_of_symbol_id,
                                        );
                                        if scope.is_some() {
                                            found_symbols.extend(resolve_symbol_by_name(
                                                &scope.unwrap(),
                                                name,
                                                symbol_table,
                                            ));
                                        }
                                    }
                                }
                                _ => continue, // TODO: Handle other symbol types
                            }
                        }
                    }
                    SymbolData::Class { super_types, .. } => {
                        let mut imported_super_types = Vec::with_capacity(super_types.len());

                        for super_type in super_types {
                            match super_type {
                                SymbolType::Symbol(super_type_symbol_id) => {
                                    let super_type_symbol =
                                        symbol_table.get_symbol(*super_type_symbol_id);

                                    if super_type_symbol.is_some()
                                        && super_type_symbol.unwrap().is_imported()
                                    {
                                        imported_super_types.push(*super_type_symbol_id);
                                        continue;
                                    }

                                    let scope = symbol_table
                                        .get_associated_scope_of_symbol(*super_type_symbol_id);
                                    if scope.is_some() {
                                        let found = resolve_symbol_by_name(
                                            &scope.unwrap(),
                                            name,
                                            symbol_table,
                                        );

                                        for found_symbol in found {
                                            found_symbols.push(found_symbol);
                                            imported_super_types.clear();
                                            break;
                                        }
                                    }
                                }
                                _ => continue, // TODO: Handle other symbol types
                            }
                        }

                        found_symbols.extend(imported_super_types);
                    }
                    _ => {}
                }
            }
        }

        // If the found symbols are not all imported, we can return them.
        if !found_symbols.is_empty()
            && !found_symbols
                .iter()
                .all(|symbol_id| symbol_table.get_symbol(*symbol_id).unwrap().is_imported())
        {
            return found_symbols;
        }

        current_scope = symbol_table.get_parent_scope(scope);
    }

    found_symbols
}

// Handles resolving the search scope of a symbol.
fn get_lookup_scope_for_symbol(
    symbol_id: &SymbolId,
    symbol_table: &mut KotlinSymbolTable,
) -> Scope {
    let (symbol_data, starting_symbol_scope) = {
        let symbol = symbol_table.get_symbol(*symbol_id).unwrap();
        (symbol.data.clone(), symbol.scope.clone())
    };

    let resolved_type = match &symbol_data {
        SymbolData::Parameter { .. } => {
            resolve_parameter_type_signature(symbol_id, &symbol_data, symbol_table)
        }
        SymbolData::Function { .. } => {
            resolve_function_type_signature(symbol_id, &symbol_data, symbol_table)
        }
        SymbolData::Property { .. } => {
            resolve_property_type_signature(symbol_id, &symbol_data, symbol_table)
        }
        SymbolData::Class { .. } => Some(*symbol_id),
        _ => None,
    };

    if resolved_type.is_some() {
        symbol_table
            .get_associated_scope_of_symbol(resolved_type.unwrap())
            .unwrap_or(Scope::Root)
    } else {
        starting_symbol_scope
    }
}

fn resolve_parameter_type_signature(
    symbol_id: &SymbolId,
    symbol_data: &SymbolData,
    symbol_table: &mut KotlinSymbolTable,
) -> Option<SymbolId> {
    match &symbol_data {
        SymbolData::Parameter { parameter_type } => {
            match parameter_type {
                SymbolType::Symbol(parameter_type_symbol_id) => Some(*parameter_type_symbol_id),
                SymbolType::Unresolved(parameter_type_name) => {
                    let scope = symbol_table.get_symbol(*symbol_id).unwrap().scope.clone();
                    let found = resolve_symbol_by_name(&scope, parameter_type_name, symbol_table);

                    // When dealing with parameter types, there can only be one matching symbol.
                    if !found.is_empty() {
                        Some(*found.first().unwrap())
                    } else {
                        None
                    }
                }
                _ => None, // TODO: Handle other symbol types
            }
        }
        _ => None,
    }
}

fn resolve_property_type_signature(
    symbol_id: &SymbolId,
    symbol_data: &SymbolData,
    symbol_table: &mut KotlinSymbolTable,
) -> Option<SymbolId> {
    match &symbol_data {
        SymbolData::Property {
            property_type,
            initializer,
            ..
        } => {
            match property_type {
                SymbolType::Symbol(property_type_symbol_id) => Some(*property_type_symbol_id),
                SymbolType::Unresolved(property_type_name) => {
                    let scope = symbol_table.get_symbol(*symbol_id).unwrap().scope.clone();
                    let found = resolve_symbol_by_name(&scope, property_type_name, symbol_table);

                    // When dealing with property types, there can only be one matching symbol.
                    if !found.is_empty() {
                        Some(*found.first().unwrap())
                    } else {
                        None
                    }
                }
                SymbolType::Unknown => {
                    if let Some(initializer) = initializer {
                        match initializer {
                            SymbolType::Symbol(initializer_symbol_id) => {
                                // FIXME: Ideally we have a version without the found_symbols and unresolved_symbols.
                                // We should be able to resolve the symbol without having to pass the found_symbols and unresolved_symbols.
                                let found = resolve_symbol(
                                    initializer_symbol_id,
                                    symbol_table,
                                    &mut Vec::new(),
                                    &mut Vec::new(),
                                    false,
                                );

                                // When dealing with initializer types, there can only be one matching symbol.
                                if !found.is_empty() {
                                    Some(*found.first().unwrap())
                                } else {
                                    None
                                }
                            }
                            _ => None, // TODO: Handle other symbol types
                        }
                    } else {
                        None
                    }
                }
                _ => None, // TODO: Handle other symbol types
            }
        }
        _ => None,
    }
}

fn resolve_function_type_signature(
    symbol_id: &SymbolId,
    symbol_data: &SymbolData,
    symbol_table: &mut KotlinSymbolTable,
) -> Option<SymbolId> {
    match &symbol_data {
        SymbolData::Function {
            return_type,
            initializer,
            ..
        } => {
            match return_type {
                SymbolType::Symbol(return_type_symbol_id) => Some(*return_type_symbol_id),
                SymbolType::Unresolved(return_type_name) => {
                    let scope = symbol_table.get_symbol(*symbol_id).unwrap().scope.clone();
                    let found = resolve_symbol_by_name(&scope, return_type_name, symbol_table);

                    // When dealing with return types, there can only be one matching symbol.
                    if !found.is_empty() {
                        Some(*found.first().unwrap())
                    } else {
                        None
                    }
                }
                SymbolType::Unknown => {
                    if let Some(initializer) = initializer {
                        match initializer {
                            SymbolType::Symbol(initializer_symbol_id) => {
                                // FIXME: Ideally we have a version without the found_symbols and unresolved_symbols.
                                // We should be able to resolve the symbol without having to pass the found_symbols and unresolved_symbols.
                                let found = resolve_symbol(
                                    initializer_symbol_id,
                                    symbol_table,
                                    &mut Vec::new(),
                                    &mut Vec::new(),
                                    false,
                                );

                                // When dealing with initializer types, there can only be one matching symbol.
                                if !found.is_empty() {
                                    Some(*found.first().unwrap())
                                } else {
                                    None
                                }
                            }
                            _ => None, // TODO: Handle other symbol types
                        }
                    } else {
                        None
                    }
                }
                _ => None, // TODO: Handle other symbol types
            }
        }
        _ => None,
    }
}

fn symbol_data_to_expression_part_type(symbol_data: &SymbolData) -> KotlinExpressionPartType {
    match symbol_data {
        SymbolData::Index { .. } => KotlinExpressionPartType::Index,
        SymbolData::MemberCall { .. } => KotlinExpressionPartType::Call,
        SymbolData::MemberAccess { .. } => KotlinExpressionPartType::Identifier,
        SymbolData::Call { .. } => KotlinExpressionPartType::Call,
        SymbolData::Identifier { .. } => KotlinExpressionPartType::Identifier,
        _ => panic!("Expected symbol data to be an expression, but got {symbol_data:?}."),
    }
}

fn symbol_to_target_resolution(
    symbol_id: &SymbolId,
    symbol_table: &mut KotlinSymbolTable,
    as_receiver: bool,
) -> Option<KotlinTargetResolution> {
    let symbol = symbol_table.get_symbol(*symbol_id).unwrap();
    let symbol_data = symbol.data.clone();
    let symbol_origin = symbol.origin.clone();

    // If we prefer the value's type (e.g., when used as a receiver in a chain), try to resolve
    // to the symbol's declared type first (for parameters/properties/functions returning types).
    if as_receiver {
        let resolved_type = match &symbol_data {
            SymbolData::Parameter { .. } => {
                resolve_parameter_type_signature(symbol_id, &symbol_data, symbol_table)
            }
            SymbolData::Property { .. } => {
                resolve_property_type_signature(symbol_id, &symbol_data, symbol_table)
            }
            SymbolData::Function { .. } => {
                resolve_function_type_signature(symbol_id, &symbol_data, symbol_table)
            }
            _ => None,
        };

        if let Some(resolved_type_symbol_id) = resolved_type {
            let type_symbol = symbol_table.get_symbol(resolved_type_symbol_id).unwrap();
            return match &type_symbol.origin {
                SymbolOrigin::Definition(definition_info) => {
                    Some(KotlinTargetResolution::Definition(definition_info.clone()))
                }
                SymbolOrigin::Import(import_info) => {
                    Some(KotlinTargetResolution::ImportedSymbol(import_info.clone()))
                }
                SymbolOrigin::Other => None,
            };
        }
    }

    match &symbol_origin {
        SymbolOrigin::Definition(definition_info) => {
            Some(KotlinTargetResolution::Definition(definition_info.clone()))
        }
        SymbolOrigin::Import(import_info) => {
            Some(KotlinTargetResolution::ImportedSymbol(import_info.clone()))
        }
        SymbolOrigin::Other => {
            let resolved_type = match &symbol_data {
                SymbolData::Parameter { .. } => {
                    resolve_parameter_type_signature(symbol_id, &symbol_data, symbol_table)
                }
                SymbolData::Property { .. } => {
                    resolve_property_type_signature(symbol_id, &symbol_data, symbol_table)
                }
                SymbolData::Function { .. } => {
                    resolve_function_type_signature(symbol_id, &symbol_data, symbol_table)
                }
                _ => None,
            };

            if let Some(resolved_type_symbol_id) = resolved_type {
                let type_symbol = symbol_table.get_symbol(resolved_type_symbol_id).unwrap();
                match &type_symbol.origin {
                    SymbolOrigin::Definition(definition_info) => {
                        Some(KotlinTargetResolution::Definition(definition_info.clone()))
                    }
                    SymbolOrigin::Import(import_info) => {
                        Some(KotlinTargetResolution::ImportedSymbol(import_info.clone()))
                    }
                    SymbolOrigin::Other => None,
                }
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        LanguageParser, SupportedLanguage,
        kotlin::{
            ast::{kotlin_fqn_to_string, parse_ast_information},
            types::{
                AstParseResult, KotlinDefinitionInfo, KotlinDefinitionType, KotlinExpression,
                KotlinImportedSymbolInfo, KotlinReferenceInfo, KotlinReferenceTarget,
                KotlinReferenceType, KotlinTargetResolution,
            },
        },
        parser::GenericParser,
    };

    use super::*;

    impl KotlinImportedSymbolInfo {
        fn full(&self) -> String {
            format!(
                "{}.{}",
                self.import_path,
                self.identifier.as_ref().unwrap().name
            )
        }
    }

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

        println!("Post resolution symbol table:");
        println!("{}", symbol_table.dump());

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
            println.target.get_resolved_import().full(),
            "kotlin.io.println"
        );

        let root_path = find_single_reference_by_name(&references, "ROOT_PATH");
        assert_eq!(
            root_path.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            root_path.target.get_resolved_import().full(),
            "kotlin.io.ROOT_PATH",
        );

        let file = find_single_reference_by_name(&references, "File");
        assert_eq!(file.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(file.target.get_resolved_import().full(), "kotlin.io.File");
    }

    #[test]
    fn test_references_code_from_extension_function_type() {
        let references = parse_kotlin_references(
            r#"
            data class A(val foo: String = "foo") {
                fun bar() = "bar"
            }

            fun A.execute() {
                println(foo + bar())
            }

            fun main() {
                A().execute()
            }
        "#,
        );

        assert_eq!(references.len(), 5);

        let a = find_single_reference_by_name(&references, "A");
        assert_eq!(
            a.reference_type,
            KotlinReferenceType::MethodCall,
            "A should be a method call"
        );
        assert_eq!(
            a.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::DataClass,
            "A should be a data class"
        );

        let foo = find_single_reference_by_name(&references, "foo");
        assert_eq!(
            foo.reference_type,
            KotlinReferenceType::PropertyReference,
            "foo should be a property reference"
        );
        assert_eq!(
            foo.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property,
            "foo should be a property"
        );

        let bar = find_single_reference_by_name(&references, "bar");
        assert_eq!(
            bar.reference_type,
            KotlinReferenceType::MethodCall,
            "bar should be a method call"
        );
        assert_eq!(
            bar.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function,
            "bar should be a function"
        );

        let execute = find_single_reference_by_name(&references, "execute");
        assert_eq!(
            execute.reference_type,
            KotlinReferenceType::MethodCall,
            "execute should be a method call"
        );
        assert_eq!(
            execute.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function,
            "execute should be a function"
        );

        let println = find_single_reference_by_name(&references, "println");
        assert_eq!(
            println.reference_type,
            KotlinReferenceType::MethodCall,
            "println should be a method call"
        );
        assert!(
            println.target.is_unresolved(),
            "println should be unresolved"
        );
    }

    #[test]
    fn test_references_code_from_extension_property_type() {
        let references = parse_kotlin_references(
            r#"
            data class ServerInfo(val name: String) {
                fun randomPort() = 999
            }

            val ServerInfo.host: String = "$name:${randomPort()}"

            fun main() {
                ServerInfo("localhost").host
            }
        "#,
        );

        assert_eq!(references.len(), 4);

        let host = find_single_reference_by_name(&references, "host");
        assert_eq!(host.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            host.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let server_info = find_single_reference_by_name(&references, "ServerInfo");
        assert_eq!(server_info.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            server_info.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::DataClass
        );

        let name = find_single_reference_by_name(&references, "name");
        assert_eq!(name.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            name.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let random_port = find_single_reference_by_name(&references, "randomPort");
        assert_eq!(random_port.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            random_port.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );
    }

    #[test]
    fn test_reference_to_base_class() {
        let references = parse_kotlin_references(
            r#"
            open class Base(val baseAttribute: String) {
                fun baseMethod() = "B"
            }

            class BaseImpl: Base

            fun main(baseImpl: BaseImpl) {
                baseImpl.baseAttribute
                baseImpl.baseMethod()
            }
        "#,
        );

        assert_eq!(references.len(), 2); // We don't include references to symbols declared in the same scope

        let base_method = find_single_reference_by_name(&references, "baseMethod");
        assert_eq!(base_method.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            base_method.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        let base_attribute = find_single_reference_by_name(&references, "baseAttribute");
        assert_eq!(
            base_attribute.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            base_attribute
                .target
                .get_resolved_definition()
                .definition_type,
            KotlinDefinitionType::Property
        );
    }

    #[test]
    fn test_chain_of_method_calls() {
        let references = parse_kotlin_references(
            r#"
            class A {
                fun doB(): B {
                    return B()
                }
            }

            class B {
                fun doC(): C {
                    return C()
                }
            }

            class C {
                fun print() = println("C")
            }

            fun main(a: A) {
                a.doB().doC().print()
            }
        "#,
        );

        assert_eq!(references.len(), 6);

        let b = find_single_reference_by_name(&references, "B");
        assert_eq!(
            b.reference_type,
            KotlinReferenceType::MethodCall,
            "b should be a method call"
        );
        assert_eq!(
            b.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Class,
            "b should be a class"
        );

        let c = find_single_reference_by_name(&references, "C");
        assert_eq!(
            c.reference_type,
            KotlinReferenceType::MethodCall,
            "c should be a method call"
        );
        assert_eq!(
            c.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Class,
            "c should be a class"
        );

        let println = find_single_reference_by_name(&references, "println");
        assert_eq!(
            println.reference_type,
            KotlinReferenceType::MethodCall,
            "println should be a method call"
        );
        assert!(
            println.target.is_unresolved(),
            "println should be unresolved"
        );

        let do_b = find_single_reference_by_name(&references, "doB");
        assert_eq!(
            do_b.reference_type,
            KotlinReferenceType::MethodCall,
            "do_b should be a method call"
        );
        assert_eq!(
            do_b.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function,
            "do_b should be a function"
        );

        let do_c = find_single_reference_by_name(&references, "doC");
        assert_eq!(
            do_c.reference_type,
            KotlinReferenceType::MethodCall,
            "do_c should be a method call"
        );
        assert_eq!(
            do_c.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function,
            "do_c should be a function"
        );

        let print = find_single_reference_by_name(&references, "print");
        assert_eq!(
            print.reference_type,
            KotlinReferenceType::MethodCall,
            "print should be a method call"
        );
        assert_eq!(
            print.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function,
            "print should be a function"
        );
    }

    #[test]
    fn test_chain_of_property_reference() {
        let references = parse_kotlin_references(
            r#"
            data class AContent(val foo: String, val bar: String)
            class A(val content: AContent)

            class AFactory {
                fun createA() = A(AContent("foo", "bar"))
            }

            val factorySingleton = AFactory()

            fun main() {
                factorySingleton.createA().content.foo
            }
        "#,
        );

        assert_eq!(references.len(), 7);

        let factory_singleton = find_single_reference_by_name(&references, "factorySingleton");
        assert_eq!(
            factory_singleton.reference_type,
            KotlinReferenceType::PropertyReference
        );

        let create_a = find_single_reference_by_name(&references, "createA");
        assert_eq!(create_a.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            create_a.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        let content = find_single_reference_by_name(&references, "content");
        assert_eq!(
            content.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            content.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let foo = find_single_reference_by_name(&references, "foo");
        assert_eq!(foo.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            foo.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let a_factory = find_single_reference_by_name(&references, "AFactory");
        assert_eq!(a_factory.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            a_factory.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Class
        );

        let a = find_single_reference_by_name(&references, "A");
        assert_eq!(a.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            a.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Class
        );

        // TODO: A_Content is not resolved correctly. It's not part of the symbol table.
        let a_content = find_single_reference_by_name(&references, "AContent");
        assert_eq!(a_content.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            a_content.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::DataClass
        );
    }

    #[test]
    fn test_references_in_math_comparison_range_expressions() {
        let references = parse_kotlin_references(
            r#"
            data class Calculator(val x: Int, val y: Int) {
                fun add() = x + y
                fun multiply() = x * y
                fun isPositive() = x > 0 && y > 0
            }

            fun processRange(calc: Calculator, range: IntRange) {
                val sum = calc.add() + calc.multiply()
                val isValid = calc.x in range && calc.y >= 0
                val comparison = calc.x > calc.y || calc.isPositive()
            }
        "#,
        );

        assert_eq!(references.len(), 13);

        let add = find_single_reference_by_name(&references, "add");
        assert_eq!(add.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            add.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        let multiply = find_single_reference_by_name(&references, "multiply");
        assert_eq!(multiply.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            multiply.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        let is_positive = find_single_reference_by_name(&references, "isPositive");
        assert_eq!(is_positive.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            is_positive.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        // We should have multiple x and y references
        let x_references: Vec<_> = references.iter().filter(|r| r.name == "x").collect();
        assert_eq!(x_references.len(), 5);
        for x_ref in x_references {
            assert_eq!(x_ref.reference_type, KotlinReferenceType::PropertyReference);
        }

        let y_references: Vec<_> = references.iter().filter(|r| r.name == "y").collect();
        assert_eq!(y_references.len(), 5);
        for y_ref in y_references {
            assert_eq!(y_ref.reference_type, KotlinReferenceType::PropertyReference);
        }
    }

    #[test]
    fn test_references_with_infix_function() {
        let references = parse_kotlin_references(
            r#"
            import kotlin.math.sqrt

            data class Point(val x: Int, val y: Int) {
                infix fun distanceTo(other: Point): Double {
                    val dx: Int = x - other.x
                    val dy: Int = y - other.y
                    return sqrt((dx * dx + dy * dy).toDouble())
                }
            }

            fun main() {
                val p1: Point = Point(0, 0)
                val p2: Point = Point(3, 4)
                val distance = p1 distanceTo p2
            }
        "#,
        );

        assert_eq!(references.len(), 9);

        let point = find_single_reference_by_name(&references, "Point");

        assert_eq!(point.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            point.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::DataClass
        );

        let sqrt = find_single_reference_by_name(&references, "sqrt");
        assert_eq!(sqrt.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(sqrt.target.get_resolved_import().import_path, "kotlin.math");
        assert_eq!(
            sqrt.target.get_resolved_import().identifier.unwrap().name,
            "sqrt"
        );

        let distance_to = find_single_reference_by_name(&references, "distanceTo");
        assert_eq!(distance_to.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            distance_to.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        let x_references: Vec<_> = references.iter().filter(|r| r.name == "x").collect();
        assert_eq!(x_references.len(), 2);
        for x_ref in x_references {
            assert_eq!(x_ref.reference_type, KotlinReferenceType::PropertyReference);
        }

        let y_references: Vec<_> = references.iter().filter(|r| r.name == "y").collect();
        assert_eq!(y_references.len(), 2);
        for y_ref in y_references {
            assert_eq!(y_ref.reference_type, KotlinReferenceType::PropertyReference);
        }
    }

    #[test]
    fn test_references_with_elvis_operator() {
        let references = parse_kotlin_references(
            r#"
            data class User(val name: String?, val email: String?) {
                fun getDisplayName() = name ?: "Anonymous"
                fun getContactInfo() = email ?: "No email"
            }

            fun processUser(user: User?) {
                val displayName = user?.name ?: "Unknown"
                val contact = user?.getContactInfo() ?: "No contact"
                val safeUser = user ?: User("Default", null)
            }
        "#,
        );

        assert_eq!(references.len(), 5);

        let name = find_single_reference_by_name(&references, "name");
        assert_eq!(name.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            name.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let email = find_single_reference_by_name(&references, "email");
        assert_eq!(email.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            email.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let get_contact_info = find_single_reference_by_name(&references, "getContactInfo");
        assert_eq!(
            get_contact_info.reference_type,
            KotlinReferenceType::MethodCall
        );
        assert_eq!(
            get_contact_info
                .target
                .get_resolved_definition()
                .definition_type,
            KotlinDefinitionType::Function
        );

        let user_constructor = find_single_reference_by_name(&references, "User");
        assert_eq!(
            user_constructor.reference_type,
            KotlinReferenceType::MethodCall
        );
        assert_eq!(
            user_constructor
                .target
                .get_resolved_definition()
                .definition_type,
            KotlinDefinitionType::DataClass
        );
    }

    #[test]
    fn test_references_in_when_statement_without_type_inference() {
        let references = parse_kotlin_references(
            r#"
            import kotlin.db.MySQLDatabase
            import kotlin.db.PostgreSQLDatabase

            data class Config(val database: String)

            class DatabaseFactory {
                fun createDatabase(config: Config) = when (config.database) {
                    "MySQL" -> MySQLDatabase()
                    "PostgreSQL" -> PostgreSQLDatabase()
                    else -> throw IllegalArgumentException("Invalid database type")
                }
            }
        "#,
        );

        let database = find_single_reference_by_name(&references, "database");
        assert_eq!(
            database.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            database.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let mysql = find_single_reference_by_name(&references, "MySQLDatabase");
        assert_eq!(mysql.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(mysql.target.get_resolved_import().import_path, "kotlin.db");
        assert_eq!(
            mysql.target.get_resolved_import().identifier.unwrap().name,
            "MySQLDatabase"
        );

        let postgresql = find_single_reference_by_name(&references, "PostgreSQLDatabase");
        assert_eq!(postgresql.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            postgresql.target.get_resolved_import().import_path,
            "kotlin.db"
        );
        assert_eq!(
            postgresql
                .target
                .get_resolved_import()
                .identifier
                .unwrap()
                .name,
            "PostgreSQLDatabase"
        );

        let exception = find_single_reference_by_name(&references, "IllegalArgumentException");
        assert_eq!(exception.reference_type, KotlinReferenceType::MethodCall);
        assert!(exception.target.is_unresolved());
    }

    #[test]
    fn test_references_in_for_loop_without_type_inference() {
        let references = parse_kotlin_references(
            r#"
            data class User(val name: String, val age: Int, val id: String)

            val allUsers: List<User> = listOf(User("Alice", 25), User("Bob", 30), User("Charlie", 35))

            fun main() {
                for (forUser: User in allUsers) {
                    println(forUser.name)
                }

                var i = 0
                while (i < allUsers.size) {
                    val whileUser: User = allUsers[i]
                    println(whileUser.age)
                    i++
                }

                i = 0
                do {
                    val doWhileUser: User = allUsers[i]
                    println(doWhileUser.id)
                    i++
                } while(i < allUsers.size)
            }
        "#,
        );

        let user_references: Vec<_> = references.iter().filter(|r| r.name == "User").collect();
        assert_eq!(user_references.len(), 3);
        for user_ref in user_references {
            assert_eq!(user_ref.reference_type, KotlinReferenceType::MethodCall);
            assert_eq!(
                user_ref.target.get_resolved_definition().definition_type,
                KotlinDefinitionType::DataClass
            );
        }

        let all_users = find_single_reference_by_name(&references, "allUsers");
        assert_eq!(
            all_users.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            all_users.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let name = find_single_reference_by_name(&references, "name");
        assert_eq!(name.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            name.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let age = find_single_reference_by_name(&references, "age");
        assert_eq!(age.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            age.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let id = find_single_reference_by_name(&references, "id");
        assert_eq!(id.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            id.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );
    }

    #[test]
    fn test_resolves_extended_class_call_before_going_up_the_scope_chain() {
        let references = parse_kotlin_references(
            r#"
            class Test {
                fun myFun() = Unit
            }

            fun myFun() = Unit

            fun Test.foo() {
                myFun()
            }
        "#,
        );

        let my_fun = find_single_reference_by_name(&references, "myFun");
        assert_eq!(my_fun.reference_type, KotlinReferenceType::MethodCall);

        assert_eq!(
            my_fun.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        assert_eq!(
            kotlin_fqn_to_string(&my_fun.target.get_resolved_definition().fqn),
            "Test.myFun"
        );
    }

    #[test]
    fn test_it_resolves_the_super_type_symbols_before_the_parent_scope() {
        let references = parse_kotlin_references(
            r#"
            fun foo() = Unit

            interface Foo {
                fun foo() = Unit
            }

            class Bar : Foo {
                fun bar() = foo()
            }
        "#,
        );

        let foo = find_single_reference_by_name(&references, "foo");
        assert_eq!(foo.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            foo.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );
        assert_eq!(
            kotlin_fqn_to_string(&foo.target.get_resolved_definition().fqn),
            "Foo.foo"
        );
    }

    #[test]
    fn test_it_handles_references_in_getter_and_setter() {
        let references = parse_kotlin_references(
            r#"
            data class Config(val createdAt: String) {
                var databaseType: String
                    get() = databaseType
                    set(value) {
                        databaseType = value
                    }
                }
            }

            val Config.information: String
                get() = "Config created at $createdAt. Database type: $databaseType"
        "#,
        );

        let database_type = find_single_reference_by_name(&references, "databaseType");
        assert_eq!(
            database_type.reference_type,
            KotlinReferenceType::PropertyReference
        );

        let created_at = find_single_reference_by_name(&references, "createdAt");
        assert_eq!(
            created_at.reference_type,
            KotlinReferenceType::PropertyReference
        );
    }

    #[test]
    fn test_it_handles_shadowed_declarations_in_nested_statements() {
        let references = parse_kotlin_references(
            r#"
        data class User(val name: String)
        data class Shadow(val shadow: String)
        
        fun main() {
            val user: User = User("John")

            if (user.name == "John") {
                val user = Shadow("Hello")
                println(user.shadow)
            }
        }
        "#,
        );

        let user = find_single_reference_by_name(&references, "User");
        assert_eq!(user.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            user.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::DataClass
        );
        assert_eq!(user.target.get_resolved_definition().name, "User");

        let shadow = find_single_reference_by_name(&references, "Shadow");
        assert_eq!(shadow.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            shadow.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::DataClass
        );
        assert_eq!(shadow.target.get_resolved_definition().name, "Shadow");

        let user_name = find_single_reference_by_name(&references, "name");
        assert_eq!(
            user_name.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            user_name.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let shadow_name = find_single_reference_by_name(&references, "shadow");
        assert_eq!(
            shadow_name.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            shadow_name.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );
    }

    #[test]
    fn test_it_handles_ambiguous_imported_references_from_super_class() {
        let references = parse_kotlin_references(
            r#"
            import kotlin.log.info
            import kotlin.log.Logger

            class Foo : Logger {
                // There is two possible resolutions for this reference:
                // 1. info is a function in the Logger class
                // 2. info relates to the imported info function
                fun foo() = info("Foo")
            }
        "#,
        );

        let info = find_single_reference_by_name(&references, "info");
        assert_eq!(info.reference_type, KotlinReferenceType::MethodCall);

        let ambiguous_resolutions = info.target.get_ambiguous_resolutions();
        assert_eq!(ambiguous_resolutions.len(), 2);

        assert_eq!(
            ambiguous_resolutions[0].get_imported_symbol().import_path,
            "kotlin.log"
        );
        assert_eq!(
            ambiguous_resolutions[0]
                .get_imported_symbol()
                .identifier
                .unwrap()
                .name,
            "Logger"
        );

        assert_eq!(
            ambiguous_resolutions[1].get_imported_symbol().import_path,
            "kotlin.log"
        );
        assert_eq!(
            ambiguous_resolutions[1]
                .get_imported_symbol()
                .identifier
                .unwrap()
                .name,
            "info"
        );
    }

    #[test]
    fn test_it_handles_ambiguous_local_references_from_super_class() {
        let references = parse_kotlin_references(
            r#"
            import kotlin.log.Logger

            fun info(message: String) = println(message)

            class Foo : Logger {
                // There is two possible resolutions for this reference:
                // 1. info is a function in the Logger class
                // 2. info relates to the imported info function
                fun foo() = info("Foo")
            }
        "#,
        );

        let info = find_single_reference_by_name(&references, "info");
        assert_eq!(info.reference_type, KotlinReferenceType::MethodCall);

        let ambiguous_resolutions = info.target.get_ambiguous_resolutions();
        assert_eq!(ambiguous_resolutions.len(), 2);

        assert_eq!(
            ambiguous_resolutions[0].get_imported_symbol().import_path,
            "kotlin.log"
        );
        assert_eq!(
            ambiguous_resolutions[0]
                .get_imported_symbol()
                .identifier
                .unwrap()
                .name,
            "Logger"
        );

        assert_eq!(
            ambiguous_resolutions[1].get_resolved_definition().name,
            "info"
        );
    }

    #[test]
    fn test_it_handles_ambiguous_references_in_extension_function() {
        let references = parse_kotlin_references(
            r#"
            import kotlin.log.Logger

            fun info(message: String) = println(message)

            fun Logger.go(message: String) {
                info(message)
            }
        "#,
        );

        let info = find_single_reference_by_name(&references, "info");
        assert_eq!(info.reference_type, KotlinReferenceType::MethodCall);

        let ambiguous_resolutions = info.target.get_ambiguous_resolutions();
        assert_eq!(ambiguous_resolutions.len(), 2);

        assert_eq!(
            ambiguous_resolutions[0].get_imported_symbol().import_path,
            "kotlin.log"
        );
        assert_eq!(
            ambiguous_resolutions[0]
                .get_imported_symbol()
                .identifier
                .unwrap()
                .name,
            "Logger"
        );

        assert_eq!(
            ambiguous_resolutions[1].get_resolved_definition().name,
            "info"
        );
    }

    #[test]
    fn test_it_handles_ambiguous_references_in_extension_property() {
        let references = parse_kotlin_references(
            r#"
            import kotlin.log.Logger

            fun format(message: String) = "formatted"

            val Logger.go: String
                get() = format("Logger")
        "#,
        );

        let info = find_single_reference_by_name(&references, "format");
        assert_eq!(info.reference_type, KotlinReferenceType::MethodCall);

        let ambiguous_resolutions = info.target.get_ambiguous_resolutions();
        assert_eq!(ambiguous_resolutions.len(), 2);

        assert_eq!(
            ambiguous_resolutions[0].get_imported_symbol().import_path,
            "kotlin.log"
        );
        assert_eq!(
            ambiguous_resolutions[0]
                .get_imported_symbol()
                .identifier
                .unwrap()
                .name,
            "Logger"
        );

        assert_eq!(
            ambiguous_resolutions[1].get_resolved_definition().name,
            "format"
        );
    }

    #[test]
    fn test_it_handles_partially_resolved_function_calls_and_properties() {
        let references = parse_kotlin_references(
            r#"
            import kotlin.data.User

            fun copyName(user: User, other: User) {
                user.setName(other.name)
            }
        "#,
        );

        assert_eq!(references.len(), 2);

        let set_name = find_single_reference_by_name(&references, "setName");
        let set_name_resolution = set_name.target.get_partial_resolution().unwrap();
        assert_eq!(set_name.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(set_name_resolution.parts[0].name, "user");
        assert_eq!(
            set_name_resolution.parts[0]
                .target
                .clone()
                .unwrap()
                .get_resolved_import()
                .import_path,
            "kotlin.data"
        );
        assert_eq!(
            set_name_resolution.parts[0]
                .target
                .clone()
                .unwrap()
                .get_resolved_import()
                .identifier
                .unwrap()
                .name,
            "User"
        );
        assert_eq!(set_name_resolution.parts[1].name, "setName");
        assert!(set_name_resolution.parts[1].target.clone().is_none());

        let name = find_single_reference_by_name(&references, "name");
        let name_resolution = name.target.get_partial_resolution().unwrap();
        assert_eq!(name.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(name_resolution.parts[0].name, "other");
        assert_eq!(
            name_resolution.parts[0]
                .target
                .clone()
                .unwrap()
                .get_resolved_import()
                .import_path,
            "kotlin.data"
        );
        assert_eq!(
            name_resolution.parts[0]
                .target
                .clone()
                .unwrap()
                .get_resolved_import()
                .identifier
                .unwrap()
                .name,
            "User"
        );
        assert_eq!(name_resolution.parts[1].name, "name");
        assert!(name_resolution.parts[1].target.clone().is_none());
    }

    #[test]
    fn test_it_handles_partially_resolved_call_chains() {
        let references = parse_kotlin_references(
            r#"
            import kotlin.data.User

            val baseUser = User("John")

            fun newUser(name: String) {
                baseUser.clone().setName(name)
            }
        "#,
        );

        let set_name = find_single_reference_by_name(&references, "setName");
        let set_name_resolution = set_name
            .target
            .get_partial_resolution()
            .expect("Expected partial resolution for setName");
        assert_eq!(set_name.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(set_name_resolution.parts[0].name, "baseUser");

        let base_user_target = set_name_resolution.parts[0]
            .target
            .clone()
            .expect("Expected baseUser receiver to have a target in partial resolution");

        assert_eq!(
            base_user_target.get_resolved_import().import_path,
            "kotlin.data"
        );
        assert_eq!(
            base_user_target
                .get_resolved_import()
                .identifier
                .unwrap()
                .name,
            "User"
        );

        let clone_target = set_name_resolution.parts[1].target.clone();
        assert!(clone_target.is_none());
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
