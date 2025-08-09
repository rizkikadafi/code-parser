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
                if let Some((name, target_resolution)) =
                    resolve_symbol_name_and_resolution(symbol_table, *resolved_type)
                {
                    return Some(KotlinReferenceInfo::new(
                        name,
                        symbol_range,
                        KotlinReferenceTarget::Resolved(target_resolution),
                        KotlinReferenceType::MethodCall,
                        None,
                    ));
                }
                return None;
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

            let (name, target_resolution) =
                resolve_symbol_name_and_resolution(symbol_table, called_symbol_id)?;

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

            // This checks that the resolved property is not local to a function.
            let symbol = symbol_table.get_symbol(resolved_symbol_id)?;
            if matches!(symbol.data, SymbolData::Property { .. })
                && symbol.origin.is_unknown() {
                    return None;
                }

            let (name, target_resolution) =
                resolve_symbol_name_and_resolution(symbol_table, resolved_symbol_id)?;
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
            let (name, target_resolution) =
                resolve_symbol_name_and_resolution(symbol_table, resolved_symbol_id)?;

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
            let (name, target_resolution) =
                resolve_symbol_name_and_resolution(symbol_table, resolved_symbol_id)?;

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

/// Return the display name and resolved target for a symbol, if supported.
fn resolve_symbol_name_and_resolution(
    symbol_table: &KotlinSymbolTable,
    symbol_id: SymbolId,
) -> Option<(String, KotlinTargetResolution)> {
    let symbol = symbol_table.get_symbol(symbol_id)?;
    match &symbol.origin {
        SymbolOrigin::Definition(definition) => Some((
            definition.name.clone(),
            KotlinTargetResolution::Definition(definition.clone()),
        )),
        SymbolOrigin::Import(import) => Some((
            import.identifier.as_ref()?.name.clone(),
            KotlinTargetResolution::ImportedSymbol(import.clone()),
        )),
        _ => None,
    }
}

impl KotlinSymbolTable {
    /// Resolve an expression symbol to its target symbol id.
    /// - If the symbol is not an expression, returns it as-is.
    /// - If already resolved, returns the cached type.
    /// - Otherwise, resolves via the symbol's receiver and memoizes the result.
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
            }
            | SymbolData::Index {
                receiver,
                resolved_type,
            }
            | SymbolData::Call {
                receiver,
                resolved_type,
            } => {
                if let Some(resolved_type) = resolved_type {
                    return Some(*resolved_type);
                }

                self.resolve_from_receiver(symbol_id, receiver, &symbol_scope)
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
                    let receiver_type_scope =
                        self.resolve_receiver_type_scope(receiver_resolved_symbol_id)?;

                    // Resolve the member within the receiver TYPE's scope
                    self.resolve_member_in_scope(member, &receiver_type_scope)?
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
                    let receiver_type_scope =
                        self.resolve_receiver_type_scope(receiver_resolved_symbol_id)?;

                    // Resolve the member within the receiver TYPE's scope
                    self.resolve_member_in_scope(member, &receiver_type_scope)?
                };

                self.update_resolved_symbol(symbol_id, resolved_symbol_id);
                Some(resolved_symbol_id)
            }
            _ => None,
        }
    }

    /// Resolve a symbol by following its receiver within the provided scope and memoize it.
    fn resolve_from_receiver(
        &mut self,
        current_symbol_id: SymbolId,
        receiver: &SymbolType,
        current_symbol_scope: &Scope,
    ) -> Option<SymbolId> {
        let resolved_symbol_id = match receiver {
            SymbolType::Symbol(symbol_id) => self.lookup_and_resolve_expression(*symbol_id)?,
            SymbolType::Unresolved(name) => {
                self.lookup_and_resolve_symbol(current_symbol_scope, name)?
            }
            _ => return None,
        };

        self.update_resolved_symbol(current_symbol_id, resolved_symbol_id);
        Some(resolved_symbol_id)
    }

    /// Given the resolved receiver symbol id, derive the scope used to resolve its members.
    /// This models Kotlin's member resolution: prefer the receiver's type scope; if unknown,
    /// fall back to an associated scope (e.g., class/object) or the receiver's own scope.
    fn resolve_receiver_type_scope(
        &mut self,
        receiver_resolved_symbol_id: SymbolId,
    ) -> Option<Scope> {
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
                    Some(SymbolType::Unresolved(type_name)) => {
                        self.lookup_and_resolve_symbol(&receiver_scope_clone, type_name)
                    }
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
                    Some(SymbolType::Unresolved(type_name)) => {
                        self.lookup_and_resolve_symbol(&receiver_scope_clone, type_name)
                    }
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
            // If the receiver's type was derived from its initializer, persist the type
            // back onto the symbol to improve subsequent resolutions.
            match &receiver_data {
                SymbolData::Property {
                    property_type,
                    initializer,
                    ..
                } => {
                    if matches!(property_type, SymbolType::Unknown | SymbolType::Unit)
                        && initializer.is_some()
                    {
                        if let Some(sym) = self.get_symbol_mut(receiver_resolved_symbol_id) {
                            sym.set_property_type(SymbolType::Symbol(type_symbol_id));
                        }
                    }
                }
                SymbolData::Function {
                    return_type,
                    initializer,
                    ..
                } => {
                    if matches!(return_type, SymbolType::Unknown | SymbolType::Unit)
                        && initializer.is_some()
                    {
                        if let Some(sym) = self.get_symbol_mut(receiver_resolved_symbol_id) {
                            sym.set_return_type(SymbolType::Symbol(type_symbol_id));
                        }
                    }
                }
                _ => {}
            }

            Some(
                self.get_associated_scope_of_symbol(type_symbol_id)
                    .unwrap_or_else(|| {
                        self.get_symbol(type_symbol_id)
                            .map(|s| s.scope.clone())
                            .unwrap_or(receiver_scope_clone.clone())
                    }),
            )
        } else {
            // Fall back to the associated scope of the receiver symbol if any, otherwise its own scope
            Some(
                self.get_associated_scope_of_symbol(receiver_resolved_symbol_id)
                    .unwrap_or(receiver_scope_clone),
            )
        }
    }

    /// Resolve a member symbol within a given receiver type scope.
    fn resolve_member_in_scope(
        &mut self,
        member: &SymbolType,
        receiver_type_scope: &Scope,
    ) -> Option<SymbolId> {
        match member {
            SymbolType::Symbol(symbol_id) => self.lookup_and_resolve_expression(*symbol_id),
            SymbolType::Unresolved(name) => {
                self.lookup_and_resolve_symbol(receiver_type_scope, name)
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
