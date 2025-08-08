use crate::kotlin::{
    symbols::{
        table::KotlinSymbolTable,
        types::{Scope, SymbolData, SymbolId, SymbolOrigin, SymbolType},
    },
    types::{
        KotlinReferenceInfo, KotlinReferenceTarget, KotlinReferenceType, KotlinReferences,
        KotlinTargetResolution,
    },
};

pub(in crate::kotlin) fn resolve_references(
    references: &Vec<SymbolId>,
    symbol_table: &mut KotlinSymbolTable,
) -> KotlinReferences {
    let mut resolved_references = Vec::with_capacity(references.len());

    for reference in references {
        if let Some(resolved) = resolve_reference(reference, symbol_table) {
            resolved_references.push(resolved);
        }
    }

    resolved_references
}

fn resolve_reference(
    reference: &SymbolId,
    symbol_table: &mut KotlinSymbolTable,
) -> Option<KotlinReferenceInfo> {
    let (symbol_data, symbol_range, symbol_scope) = {
        let symbol = symbol_table.get_symbol(*reference)?;
        (symbol.data.clone(), symbol.range, symbol.scope.clone())
    };

    match &symbol_data {
        SymbolData::Call {
            receiver,
            resolved_type,
        } => {
            if let Some(resolved_type) = resolved_type {
                let called_symbol = symbol_table.get_symbol(*resolved_type)?;

                let target_resolution = match &called_symbol.origin {
                    SymbolOrigin::Definition(definition) => {
                        KotlinTargetResolution::Definition(definition.clone())
                    }
                    SymbolOrigin::Import(import) => {
                        KotlinTargetResolution::ImportedSymbol(import.clone())
                    }
                    _ => return None,
                };

                return Some(KotlinReferenceInfo::new(
                    called_symbol.name.clone(),
                    symbol_range,
                    KotlinReferenceTarget::Resolved(target_resolution),
                    KotlinReferenceType::MethodCall,
                    None,
                ));
            }

            let called_symbol_id = match receiver {
                SymbolType::Symbol(symbol_id) => {
                    symbol_table.lookup_and_resolve_expression(*symbol_id)?
                }
                SymbolType::Unresolved(name) => {
                    let resolved = symbol_table.lookup_and_resolve_symbol(&symbol_scope, name);

                    if resolved.is_none() {
                        return Some(KotlinReferenceInfo::new(
                            name.clone(),
                            symbol_range,
                            KotlinReferenceTarget::Unresolved(),
                            KotlinReferenceType::MethodCall,
                            None,
                        ));
                    }

                    resolved.unwrap()
                }
                _ => return None,
            };

            let called_symbol = symbol_table.get_symbol(called_symbol_id)?;
            let (name, target_resolution) = match &called_symbol.origin {
                SymbolOrigin::Definition(definition) => (
                    definition.name.clone(),
                    KotlinTargetResolution::Definition(definition.clone()),
                ),
                SymbolOrigin::Import(import) => (
                    import.identifier.as_ref().unwrap().name.clone(),
                    KotlinTargetResolution::ImportedSymbol(import.clone()),
                ),
                _ => return None,
            };

            Some(KotlinReferenceInfo::new(
                name,
                symbol_range,
                KotlinReferenceTarget::Resolved(target_resolution),
                KotlinReferenceType::MethodCall,
                None,
            ))
        }
        SymbolData::Identifier { .. } => {
            let resolved_symbol_id = match symbol_table.lookup_and_resolve_expression(*reference) {
                Some(id) => id,
                None => {
                    let symbol = symbol_table.get_symbol(*reference)?;
                    let name = match &symbol.data {
                        SymbolData::Identifier {
                            receiver: SymbolType::Unresolved(name),
                            ..
                        } => name.clone(),
                        _ => symbol.name.clone(),
                    };

                    return Some(KotlinReferenceInfo::new(
                        name,
                        symbol_range,
                        KotlinReferenceTarget::Unresolved(),
                        KotlinReferenceType::PropertyReference,
                        None,
                    ));
                }
            };

            let resolved_symbol = symbol_table.get_symbol(resolved_symbol_id)?;
            let (name, target_resolution) = match &resolved_symbol.origin {
                SymbolOrigin::Definition(definition) => (
                    definition.name.clone(),
                    KotlinTargetResolution::Definition(definition.clone()),
                ),
                SymbolOrigin::Import(import) => (
                    import.identifier.as_ref().unwrap().name.clone(),
                    KotlinTargetResolution::ImportedSymbol(import.clone()),
                ),
                _ => return None,
            };

            Some(KotlinReferenceInfo::new(
                name,
                symbol_range,
                KotlinReferenceTarget::Resolved(target_resolution),
                KotlinReferenceType::PropertyReference,
                None,
            ))
        }
        SymbolData::MemberCall { .. } => {
            // Resolve the call expression first to figure out the member symbol.
            let resolved_symbol_id = symbol_table.lookup_and_resolve_expression(*reference)?;
            let resolved_symbol = symbol_table.get_symbol(resolved_symbol_id)?;

            let (name, target_resolution) = match &resolved_symbol.origin {
                SymbolOrigin::Definition(definition) => (
                    definition.name.clone(),
                    KotlinTargetResolution::Definition(definition.clone()),
                ),
                SymbolOrigin::Import(import) => (
                    import.identifier.as_ref().unwrap().name.clone(),
                    KotlinTargetResolution::ImportedSymbol(import.clone()),
                ),
                _ => return None,
            };

            Some(KotlinReferenceInfo::new(
                name,
                symbol_range,
                KotlinReferenceTarget::Resolved(target_resolution),
                KotlinReferenceType::MethodCall,
                None,
            ))
        }
        SymbolData::MemberAccess { .. } => {
            // Resolve the access expression first to figure out the member symbol.
            let resolved_symbol_id = symbol_table.lookup_and_resolve_expression(*reference)?;
            let resolved_symbol = symbol_table.get_symbol(resolved_symbol_id)?;

            let (name, target_resolution) = match &resolved_symbol.origin {
                SymbolOrigin::Definition(definition) => (
                    definition.name.clone(),
                    KotlinTargetResolution::Definition(definition.clone()),
                ),
                SymbolOrigin::Import(import) => (
                    import.identifier.as_ref().unwrap().name.clone(),
                    KotlinTargetResolution::ImportedSymbol(import.clone()),
                ),
                _ => return None,
            };

            Some(KotlinReferenceInfo::new(
                name,
                symbol_range,
                KotlinReferenceTarget::Resolved(target_resolution),
                KotlinReferenceType::PropertyReference,
                None,
            ))
        }
        _ => None,
    }
}

impl KotlinSymbolTable {
    fn lookup_and_resolve_expression(&mut self, symbol_id: SymbolId) -> Option<SymbolId> {
        // Do not hold a immutable borrow of the symbol table.
        let (symbol_scope, is_expression, symbol_data) = {
            let symbol = self.get_symbol(symbol_id)?;
            (
                symbol.scope.clone(),
                symbol.is_expression(),
                symbol.data.clone(),
            )
        };

        if !is_expression {
            return Some(symbol_id);
        }

        match &symbol_data {
            SymbolData::Identifier {
                receiver,
                resolved_type,
            } => {
                if let Some(resolved_type) = resolved_type {
                    return Some(*resolved_type);
                }

                let resolved_symbol_id = match receiver {
                    SymbolType::Symbol(symbol_id) => {
                        self.lookup_and_resolve_expression(*symbol_id)?
                    }
                    SymbolType::Unresolved(name) => {
                        self.lookup_and_resolve_symbol(&symbol_scope, name)?
                    }
                    _ => return None,
                };

                self.update_resolved_symbol(symbol_id, resolved_symbol_id);
                Some(resolved_symbol_id)
            }
            SymbolData::Index {
                receiver,
                resolved_type,
            } => {
                if let Some(resolved_type) = resolved_type {
                    return Some(*resolved_type);
                }

                let resolved_symbol_id = match receiver {
                    SymbolType::Symbol(symbol_id) => {
                        self.lookup_and_resolve_expression(*symbol_id)?
                    }
                    SymbolType::Unresolved(name) => {
                        self.lookup_and_resolve_symbol(&symbol_scope, name)?
                    }
                    _ => return None,
                };

                self.update_resolved_symbol(symbol_id, resolved_symbol_id);
                Some(resolved_symbol_id)
            }
            SymbolData::Call {
                receiver,
                resolved_type,
            } => {
                if let Some(resolved_type) = resolved_type {
                    return Some(*resolved_type);
                }

                let resolved_symbol_id = match receiver {
                    SymbolType::Symbol(symbol_id) => {
                        self.lookup_and_resolve_expression(*symbol_id)?
                    }
                    SymbolType::Unresolved(name) => {
                        self.lookup_and_resolve_symbol(&symbol_scope, name)?
                    }
                    _ => return None,
                };

                self.update_resolved_symbol(symbol_id, resolved_symbol_id);
                Some(resolved_symbol_id)
            }
            SymbolData::MemberAccess {
                receiver,
                member,
                resolved_type,
            } => {
                if let Some(resolved_type) = resolved_type {
                    return Some(*resolved_type);
                }

                let resolved_symbol_id: SymbolId = {
                    // Resolve the receiver expression/type first
                    let receiver_resolved_symbol_id = match receiver {
                        SymbolType::Symbol(symbol_id) => {
                            self.lookup_and_resolve_expression(*symbol_id)?
                        }
                        SymbolType::Unresolved(name) => {
                            self.lookup_and_resolve_symbol(&symbol_scope, name)?
                        }
                        _ => return None,
                    };

                    // Determine the appropriate scope to resolve the member from the receiver's TYPE
                    let receiver_type_scope = {
                        // Clone data to avoid borrowing self across mutable calls
                        let (receiver_scope_clone, receiver_data) = {
                            let s = self.get_symbol(receiver_resolved_symbol_id)?;
                            (s.scope.clone(), s.data.clone())
                        };

                        // Try to derive type from common symbol kinds
                        let mut deferred_init_symbol: Option<SymbolId> = None;
                        let mut maybe_type_symbol_id: Option<SymbolId> = match &receiver_data {
                            SymbolData::Parameter { parameter_type } => match parameter_type {
                                SymbolType::Symbol(type_symbol_id) => Some(*type_symbol_id),
                                SymbolType::Unresolved(type_name) => {
                                    self.lookup_and_resolve_symbol(&receiver_scope_clone, type_name)
                                }
                                _ => None,
                            },
                            SymbolData::Property {
                                property_type,
                                initializer,
                                ..
                            } => match property_type {
                                SymbolType::Symbol(type_symbol_id) => Some(*type_symbol_id),
                                SymbolType::Unresolved(type_name) => {
                                    self.lookup_and_resolve_symbol(&receiver_scope_clone, type_name)
                                }
                                SymbolType::Unknown | SymbolType::Unit => match initializer {
                                    Some(SymbolType::Symbol(init_symbol_id)) => {
                                        deferred_init_symbol = Some(*init_symbol_id);
                                        None
                                    }
                                    Some(SymbolType::Unresolved(type_name)) => self
                                        .lookup_and_resolve_symbol(
                                            &receiver_scope_clone,
                                            type_name,
                                        ),
                                    _ => None,
                                },
                                _ => None,
                            },
                            // If the receiver is a function, try to derive its return type
                            SymbolData::Function {
                                return_type,
                                initializer,
                                ..
                            } => match return_type {
                                SymbolType::Symbol(type_symbol_id) => Some(*type_symbol_id),
                                SymbolType::Unresolved(type_name) => {
                                    self.lookup_and_resolve_symbol(&receiver_scope_clone, type_name)
                                }
                                SymbolType::Unknown | SymbolType::Unit => match initializer {
                                    Some(SymbolType::Symbol(init_symbol_id)) => {
                                        deferred_init_symbol = Some(*init_symbol_id);
                                        None
                                    }
                                    Some(SymbolType::Unresolved(type_name)) => self
                                        .lookup_and_resolve_symbol(
                                            &receiver_scope_clone,
                                            type_name,
                                        ),
                                    _ => None,
                                },
                            },
                            _ => None,
                        };

                        if maybe_type_symbol_id.is_none() {
                            if let Some(init_id) = deferred_init_symbol {
                                maybe_type_symbol_id = self.lookup_and_resolve_expression(init_id);
                            }
                        }

                        if let Some(type_symbol_id) = maybe_type_symbol_id {
                            self.get_associated_scope_of_symbol(type_symbol_id)
                                .unwrap_or_else(|| {
                                    self.get_symbol(type_symbol_id)
                                        .map(|s| s.scope.clone())
                                        .unwrap_or(receiver_scope_clone)
                                })
                        } else {
                            // Fall back to the associated scope of the receiver symbol if any, otherwise its own scope
                            self.get_associated_scope_of_symbol(receiver_resolved_symbol_id)
                                .unwrap_or(receiver_scope_clone)
                        }
                    };

                    // Resolve the member within the receiver TYPE's scope
                    

                    match member {
                        SymbolType::Symbol(symbol_id) => {
                            self.lookup_and_resolve_expression(*symbol_id)?
                        }
                        SymbolType::Unresolved(name) => {
                            self.lookup_and_resolve_symbol(&receiver_type_scope, name)?
                        }
                        _ => return None,
                    }
                };

                self.update_resolved_symbol(symbol_id, resolved_symbol_id);
                Some(resolved_symbol_id)
            }
            SymbolData::MemberCall {
                receiver,
                member,
                resolved_type,
            } => {
                if let Some(resolved_type) = resolved_type {
                    return Some(*resolved_type);
                }

                let resolved_symbol_id = {
                    // Resolve the receiver expression/type first
                    let receiver_resolved_symbol_id = match receiver {
                        SymbolType::Symbol(symbol_id) => {
                            self.lookup_and_resolve_expression(*symbol_id)?
                        }
                        SymbolType::Unresolved(name) => {
                            self.lookup_and_resolve_symbol(&symbol_scope, name)?
                        }
                        _ => return None,
                    };

                    // Determine the appropriate scope to resolve the member from the receiver's TYPE
                    let receiver_type_scope = {
                        // Clone data to avoid borrowing self across mutable calls
                        let (receiver_scope_clone, receiver_data) = {
                            let s = self.get_symbol(receiver_resolved_symbol_id)?;
                            (s.scope.clone(), s.data.clone())
                        };

                        // Try to derive type from common symbol kinds
                        let mut deferred_init_symbol: Option<SymbolId> = None;
                        let mut maybe_type_symbol_id: Option<SymbolId> = match &receiver_data {
                            SymbolData::Parameter { parameter_type } => match parameter_type {
                                SymbolType::Symbol(type_symbol_id) => Some(*type_symbol_id),
                                SymbolType::Unresolved(type_name) => {
                                    self.lookup_and_resolve_symbol(&receiver_scope_clone, type_name)
                                }
                                _ => None,
                            },
                            SymbolData::Property {
                                property_type,
                                initializer,
                                ..
                            } => match property_type {
                                SymbolType::Symbol(type_symbol_id) => Some(*type_symbol_id),
                                SymbolType::Unresolved(type_name) => {
                                    self.lookup_and_resolve_symbol(&receiver_scope_clone, type_name)
                                }
                                SymbolType::Unknown | SymbolType::Unit => match initializer {
                                    Some(SymbolType::Symbol(init_symbol_id)) => {
                                        deferred_init_symbol = Some(*init_symbol_id);
                                        None
                                    }
                                    Some(SymbolType::Unresolved(type_name)) => self
                                        .lookup_and_resolve_symbol(
                                            &receiver_scope_clone,
                                            type_name,
                                        ),
                                    _ => None,
                                },
                                _ => None,
                            },
                            // If the receiver is a function, try to derive its return type
                            SymbolData::Function {
                                return_type,
                                initializer,
                                ..
                            } => match return_type {
                                SymbolType::Symbol(type_symbol_id) => Some(*type_symbol_id),
                                SymbolType::Unresolved(type_name) => {
                                    self.lookup_and_resolve_symbol(&receiver_scope_clone, type_name)
                                }
                                SymbolType::Unknown | SymbolType::Unit => match initializer {
                                    Some(SymbolType::Symbol(init_symbol_id)) => {
                                        deferred_init_symbol = Some(*init_symbol_id);
                                        None
                                    }
                                    Some(SymbolType::Unresolved(type_name)) => self
                                        .lookup_and_resolve_symbol(
                                            &receiver_scope_clone,
                                            type_name,
                                        ),
                                    _ => None,
                                },
                            },
                            _ => None,
                        };

                        if maybe_type_symbol_id.is_none() {
                            if let Some(init_id) = deferred_init_symbol {
                                maybe_type_symbol_id = self.lookup_and_resolve_expression(init_id);
                            }
                        }

                        if let Some(type_symbol_id) = maybe_type_symbol_id {
                            self.get_associated_scope_of_symbol(type_symbol_id)
                                .unwrap_or_else(|| {
                                    self.get_symbol(type_symbol_id)
                                        .map(|s| s.scope.clone())
                                        .unwrap_or(receiver_scope_clone)
                                })
                        } else {
                            // Fall back to the associated scope of the receiver symbol if any, otherwise its own scope
                            self.get_associated_scope_of_symbol(receiver_resolved_symbol_id)
                                .unwrap_or(receiver_scope_clone)
                        }
                    };

                    // Resolve the member within the receiver TYPE's scope
                    

                    match member {
                        SymbolType::Symbol(symbol_id) => {
                            self.lookup_and_resolve_expression(*symbol_id)?
                        }
                        SymbolType::Unresolved(name) => {
                            self.lookup_and_resolve_symbol(&receiver_type_scope, name)?
                        }
                        _ => return None,
                    }
                };

                self.update_resolved_symbol(symbol_id, resolved_symbol_id);
                Some(resolved_symbol_id)
            }
            _ => None,
        }
    }

    fn lookup_and_resolve_symbol(&self, scope: &Scope, name: &str) -> Option<SymbolId> {
        // Is the symbol in the current scope, if so, return it.
        if let Some(symbol) = self.lookup(scope, name) {
            return Some(symbol.id);
        }

        // Is the symbol in the scope associated with the current scope, if so, return it.
        if let Some(associated_symbol_id) = self.get_scope_associated_symbol(scope) {
            let symbol = self.get_symbol(associated_symbol_id)?;

            // Look for the symbol in the class's super types and extension types.
            match &symbol.data {
                SymbolData::Class { super_types } => {
                    for super_type in super_types {
                        let super_type_symbol_id = match super_type {
                            SymbolType::Symbol(symbol_id) => *symbol_id,
                            SymbolType::Unresolved(name) => {
                                self.lookup_and_resolve_symbol(&symbol.scope, name)?
                            } // FIXME: This should be memoized.
                            _ => continue,
                        };

                        let super_type_symbol = self.get_symbol(super_type_symbol_id)?;
                        let super_symbol_scope = self
                            .get_associated_scope_of_symbol(super_type_symbol_id)
                            .unwrap_or_else(|| super_type_symbol.scope.clone());
                        if let Some(found_symbol) =
                            self.lookup_and_resolve_symbol(&super_symbol_scope, name)
                        {
                            return Some(found_symbol);
                        }

                        continue;
                    }
                }
                SymbolData::Function { extension_of, .. } => {
                    if let Some(extension_of) = extension_of {
                        let extension_symbol_id = match extension_of {
                            SymbolType::Symbol(symbol_id) => *symbol_id,
                            SymbolType::Unresolved(type_name) => {
                                self.lookup_and_resolve_symbol(&symbol.scope, type_name)?
                            } // FIXME: This should be memoized.
                            _ => return None,
                        };

                        let extension_symbol = self.get_symbol(extension_symbol_id)?;
                        let extension_symbol_scope = self
                            .get_associated_scope_of_symbol(extension_symbol_id)
                            .unwrap_or_else(|| extension_symbol.scope.clone());
                        if let Some(found_symbol) =
                            self.lookup_and_resolve_symbol(&extension_symbol_scope, name)
                        {
                            return Some(found_symbol);
                        }
                    }
                }
                SymbolData::Property { extension_of, .. } => {
                    if let Some(extension_of) = extension_of {
                        let extension_symbol_id = match extension_of {
                            SymbolType::Symbol(symbol_id) => *symbol_id,
                            SymbolType::Unresolved(type_name) => {
                                self.lookup_and_resolve_symbol(&symbol.scope, type_name)?
                            } // FIXME: This should be memoized.
                            _ => return None,
                        };

                        let extension_symbol = self.get_symbol(extension_symbol_id)?;
                        let extension_symbol_scope = self
                            .get_associated_scope_of_symbol(extension_symbol_id)
                            .unwrap_or_else(|| extension_symbol.scope.clone());
                        if let Some(found_symbol) =
                            self.lookup_and_resolve_symbol(&extension_symbol_scope, name)
                        {
                            return Some(found_symbol);
                        }
                    }
                }
                SymbolData::Parameter { parameter_type } => {
                    // If parameter has a resolved type, use that type's scope to look up the name.
                    // Otherwise, try to resolve the parameter type first, then look up.
                    let resolved_type_symbol_id = match parameter_type {
                        SymbolType::Symbol(symbol_id) => Some(*symbol_id),
                        SymbolType::Unresolved(type_name) => {
                            self.lookup_and_resolve_symbol(&symbol.scope, type_name)
                        }
                        _ => None,
                    };

                    if let Some(resolved_type_symbol_id) = resolved_type_symbol_id {
                        let resolved_type_symbol = self.get_symbol(resolved_type_symbol_id)?;
                        let type_scope = self
                            .get_associated_scope_of_symbol(resolved_type_symbol_id)
                            .unwrap_or_else(|| resolved_type_symbol.scope.clone());

                        if let Some(found_symbol) =
                            self.lookup_and_resolve_symbol(&type_scope, name)
                        {
                            return Some(found_symbol);
                        }
                    }
                }
                _ => return None,
            }
        }

        if let Some(parent_scope) = self.get_parent_scope(scope) {
            return self.lookup_and_resolve_symbol(&parent_scope, name);
        }

        None
    }

    fn update_resolved_symbol(&mut self, symbol_id: SymbolId, resolved_symbol_id: SymbolId) {
        let symbol = self.get_symbol_mut(symbol_id);

        if symbol.is_none() {
            return;
        }

        symbol.unwrap().set_resolved_type(resolved_symbol_id);
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        LanguageParser, SupportedLanguage,
        kotlin::{
            ast::parse_ast_information,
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
        assert_eq!(b.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            b.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Class
        );

        let c = find_single_reference_by_name(&references, "C");
        assert_eq!(c.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            c.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Class
        );

        let println = find_single_reference_by_name(&references, "println");
        assert_eq!(println.reference_type, KotlinReferenceType::MethodCall);
        assert!(println.target.is_unresolved());

        let do_b = find_single_reference_by_name(&references, "doB");
        assert_eq!(do_b.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            do_b.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        let do_c = find_single_reference_by_name(&references, "doC");
        assert_eq!(do_c.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            do_c.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        let print = find_single_reference_by_name(&references, "print");
        assert_eq!(print.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            print.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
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
