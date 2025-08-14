use crate::kotlin::{
    ast::node_names::COMPANION_OBJECT,
    symbols::{
        table::KotlinSymbolTable,
        types::{Scope, SymbolData, SymbolId, SymbolOrigin, SymbolType},
    },
    types::{
        KotlinExpression, KotlinExpressionPart, KotlinExpressionPartType, KotlinReferenceInfo,
        KotlinReferenceTarget, KotlinReferenceType, KotlinReferences, KotlinTargetResolution,
    },
};
use rustc_hash::FxHashMap;

pub(in crate::kotlin) fn resolve_references(
    references: &Vec<SymbolId>,
    symbol_table: &mut KotlinSymbolTable,
) -> KotlinReferences {
    let mut resolver = Resolver::new(symbol_table);

    let mut resolved_references = Vec::with_capacity(references.len());

    for reference in references {
        let target = resolver.resolve_reference(reference);

        if target.is_none() {
            continue;
        }

        let symbol = resolver.symbol_table.get_symbol(*reference).unwrap();
        let scope_definition_node = resolver
            .symbol_table
            .get_scope_definition_node(&symbol.scope);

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
            scope: scope_definition_node.map(|d| d.fqn.clone()),
            metadata: None,
        });
    }

    resolved_references
}

struct Resolver<'a> {
    symbol_table: &'a mut KotlinSymbolTable,
    // Caches to avoid repeatedly traversing scope chains / type signatures
    // (scope, name) -> candidates
    name_lookup_cache: FxHashMap<(Scope, String), Vec<SymbolId>>,
    // value symbol -> declared/inferred type symbol
    symbol_type_cache: FxHashMap<SymbolId, Option<SymbolId>>,
    // (symbol, as_receiver) -> target
    target_resolution_cache: FxHashMap<(SymbolId, bool), Option<KotlinTargetResolution>>,
    // Recursion guard to prevent infinite loops during name resolution
    resolution_stack: Vec<(Scope, String)>,
    // Recursion guard to prevent infinite loops during symbol resolution
    symbol_resolution_stack: Vec<SymbolId>,
}

impl<'a> Resolver<'a> {
    fn new(symbol_table: &'a mut KotlinSymbolTable) -> Self {
        Self {
            symbol_table,
            name_lookup_cache: FxHashMap::default(),
            symbol_type_cache: FxHashMap::default(),
            target_resolution_cache: FxHashMap::default(),
            resolution_stack: Vec::new(),
            symbol_resolution_stack: Vec::new(),
        }
    }

    fn resolve_reference(&mut self, reference: &SymbolId) -> Option<KotlinReferenceTarget> {
        let outcome = self.resolve_expression_segment_symbol(reference);

        if outcome.found_symbols.is_empty() {
            return Some(KotlinReferenceTarget::Unresolved());
        }

        // Ignore references to local symbols (parameters/properties) with unknown origin
        for resolved_symbol_id in outcome.resolved_symbol_ids.iter() {
            let symbol = self.symbol_table.get_symbol(*resolved_symbol_id).unwrap();
            if (symbol.is_parameter() || symbol.is_property())
                && matches!(symbol.origin, SymbolOrigin::Other)
            {
                return None;
            }
        }

        if outcome.unresolved_symbols.is_empty() {
            let last_segment = outcome.found_symbols.last().unwrap();
            return if last_segment.target.is_some() {
                last_segment.target.clone()
            } else {
                Some(KotlinReferenceTarget::Unresolved())
            };
        }

        // Partially resolved chain
        let partial_resolution = KotlinExpression {
            parts: outcome
                .found_symbols
                .into_iter()
                .chain(outcome.unresolved_symbols)
                .collect(),
        };

        Some(KotlinReferenceTarget::Resolved(
            KotlinTargetResolution::PartialResolution(partial_resolution),
        ))
    }

    fn resolve_expression_segment_symbol(&mut self, symbol_id: &SymbolId) -> ResolutionOutcome {
        let mut found_symbols = Vec::new();
        let mut unresolved_symbols = Vec::new();

        let resolved_symbol_ids = self.resolve_symbol(
            symbol_id,
            &mut found_symbols,
            &mut unresolved_symbols,
            false, // First symbol is not a receiver
        );

        ResolutionOutcome {
            found_symbols,
            unresolved_symbols,
            resolved_symbol_ids,
        }
    }

    // Resolve a member lookup (both for MemberAccess and MemberCall) against a receiver.
    // This centralizes the common logic used by both branches.
    fn resolve_member_lookup(
        &mut self,
        current_symbol_id: &SymbolId,
        receiver: &SymbolType,
        member_name: &str,
        found_symbols: &mut Vec<KotlinExpressionPart>,
        unresolved_symbols: &mut Vec<KotlinExpressionPart>,
    ) -> Vec<SymbolId> {
        let receiver_symbols = match receiver {
            SymbolType::Symbol(child_id) => {
                // Prefer resolving the receiver to its type when part of a chain
                self.resolve_symbol(child_id, found_symbols, unresolved_symbols, true)
            }
            SymbolType::Unresolved(name) => {
                // Resolve the unresolved receiver name from the current expression segment context
                self.resolve_unqualified_from_symbol(current_symbol_id, name)
            }
            _ => vec![],
        };

        let mut found = Vec::new();
        for receiver_symbol_id in receiver_symbols {
            let receiver_symbol_data = self
                .symbol_table
                .get_symbol(receiver_symbol_id)
                .unwrap()
                .data
                .clone();

            // We can only resolve the member lookup if the receiver is a known type
            let resolved_type =
                match &receiver_symbol_data {
                    SymbolData::Parameter { .. } => self
                        .resolve_parameter_type_symbol(&receiver_symbol_id, &receiver_symbol_data),
                    SymbolData::Function { .. } => self
                        .resolve_function_type_symbol(&receiver_symbol_id, &receiver_symbol_data),
                    SymbolData::Property { .. } => self
                        .resolve_property_type_symbol(&receiver_symbol_id, &receiver_symbol_data),
                    SymbolData::Class { .. } => Some(receiver_symbol_id),
                    _ => None,
                };

            if let Some(resolved_type) = resolved_type {
                found.extend(self.resolve_unqualified_from_symbol(&resolved_type, member_name));
            }
        }
        found
    }

    // Recursively resolve an expression symbol, building found/unresolved parts along the way.
    fn resolve_symbol(
        &mut self,
        symbol_id: &SymbolId,
        found_symbols: &mut Vec<KotlinExpressionPart>,
        unresolved_symbols: &mut Vec<KotlinExpressionPart>,
        as_receiver: bool,
    ) -> Vec<SymbolId> {
        // Check if we're already resolving this symbol to prevent infinite recursion
        if self.symbol_resolution_stack.contains(symbol_id) {
            return vec![];
        }

        let symbol = self.symbol_table.get_symbol(*symbol_id);
        if symbol.is_none() {
            return vec![];
        }
        let symbol = symbol.unwrap();

        if !symbol.is_expression() {
            return vec![*symbol_id];
        }

        // Add to symbol resolution stack to track current resolution
        self.symbol_resolution_stack.push(*symbol_id);

        let symbol_data = symbol.data.clone();
        let resolved_symbol_ids = match symbol_data {
            SymbolData::This => {
                let scope = symbol.scope.clone();
                self.resolve_this(&scope)
            }
            SymbolData::Call { receiver } => match receiver {
                SymbolType::Symbol(child_id) => {
                    self.resolve_symbol(&child_id, found_symbols, unresolved_symbols, false)
                }
                SymbolType::Unresolved(name) => {
                    self.resolve_unqualified_from_symbol(symbol_id, &name)
                }
                _ => vec![],
            },
            SymbolData::Identifier { receiver } => match receiver {
                SymbolType::Symbol(child_id) => {
                    self.resolve_symbol(&child_id, found_symbols, unresolved_symbols, false)
                }
                SymbolType::Unresolved(name) => {
                    self.resolve_unqualified_from_symbol(symbol_id, &name)
                }
                _ => vec![],
            },
            SymbolData::MemberCall { receiver, member } => match member {
                SymbolType::Symbol(child_id) => {
                    self.resolve_symbol(&child_id, found_symbols, unresolved_symbols, false)
                }
                SymbolType::Unresolved(member_name) => self.resolve_member_lookup(
                    symbol_id,
                    &receiver,
                    &member_name,
                    found_symbols,
                    unresolved_symbols,
                ),
                _ => vec![],
            },
            SymbolData::MemberAccess { receiver, member } => match member {
                SymbolType::Symbol(child_id) => {
                    self.resolve_symbol(&child_id, found_symbols, unresolved_symbols, false)
                }
                SymbolType::Unresolved(member_name) => self.resolve_member_lookup(
                    symbol_id,
                    &receiver,
                    &member_name,
                    found_symbols,
                    unresolved_symbols,
                ),
                _ => vec![],
            },
            SymbolData::Index { receiver } => match receiver {
                SymbolType::Symbol(child_id) => {
                    // Index receiver is a chain; prefer resolving to its type
                    self.resolve_symbol(&child_id, found_symbols, unresolved_symbols, true)
                }
                SymbolType::Unresolved(name) => {
                    self.resolve_unqualified_from_symbol(symbol_id, &name)
                }
                _ => vec![],
            },
            _ => {
                let symbol = self.symbol_table.get_symbol(*symbol_id).unwrap();
                let expression_part = KotlinExpressionPart {
                    name: symbol.name.clone(),
                    part_type: symbol_data_to_expression_part_type(&symbol.data),
                    target: None,
                };
                unresolved_symbols.push(expression_part);
                Vec::new()
            }
        };

        // Annotate the current expression segment based on the resolution outcome
        if resolved_symbol_ids.is_empty() {
            let symbol = self.symbol_table.get_symbol(*symbol_id).unwrap();
            let expression_part = KotlinExpressionPart {
                name: symbol.name.clone(),
                part_type: symbol_data_to_expression_part_type(&symbol.data),
                target: None,
            };
            unresolved_symbols.push(expression_part);
        } else if resolved_symbol_ids.len() == 1 {
            let symbol = self.symbol_table.get_symbol(*symbol_id).unwrap();
            let expression_part = KotlinExpressionPart {
                name: symbol.name.clone(),
                part_type: symbol_data_to_expression_part_type(&symbol.data),
                target: self
                    .symbol_to_target_resolution(resolved_symbol_ids.first().unwrap(), as_receiver)
                    .map(KotlinReferenceTarget::Resolved),
            };
            found_symbols.push(expression_part);
        } else {
            let symbol = self.symbol_table.get_symbol(*symbol_id).unwrap();
            let symbol_name = symbol.name.clone();
            let symbol_type = symbol_data_to_expression_part_type(&symbol.data);

            let mut ambiguous_resolutions = Vec::new();
            for resolved_symbol_id in resolved_symbol_ids.iter() {
                if let Some(target) =
                    self.symbol_to_target_resolution(resolved_symbol_id, as_receiver)
                {
                    ambiguous_resolutions.push(target);
                }
            }

            found_symbols.push(KotlinExpressionPart {
                name: symbol_name,
                part_type: symbol_type,
                target: Some(KotlinReferenceTarget::Ambiguous(ambiguous_resolutions)),
            });
        }

        // Remove from symbol resolution stack before returning
        self.symbol_resolution_stack.pop();
        resolved_symbol_ids
    }

    // Resolve `this` to the enclosing class/object or extension receiver type, if any
    fn resolve_this(&mut self, starting_scope: &Scope) -> Vec<SymbolId> {
        let mut current_scope = Some(starting_scope.clone());
        while let Some(scope) = current_scope {
            if let Some(associated_symbol_id) =
                self.symbol_table.get_scope_associated_symbol(&scope)
                && let Some(associated_symbol) = self.symbol_table.get_symbol(associated_symbol_id)
            {
                match &associated_symbol.data {
                    SymbolData::Function { extension_of, .. }
                    | SymbolData::Property { extension_of, .. } => {
                        if let Some(SymbolType::Symbol(extension_of_symbol_id)) = extension_of {
                            return vec![*extension_of_symbol_id];
                        }
                    }
                    SymbolData::Class { .. } => {
                        return vec![associated_symbol_id];
                    }
                    _ => {}
                }
            }
            current_scope = self.symbol_table.get_parent_scope(&scope);
        }
        vec![]
    }

    // Resolve unqualified name starting from a symbol's lookup scope.
    fn resolve_unqualified_from_symbol(
        &mut self,
        symbol_id: &SymbolId,
        name: &str,
    ) -> Vec<SymbolId> {
        let scope = self.get_lookup_scope_for_symbol(symbol_id);
        self.resolve_unqualified(&scope, name)
    }

    // Unqualified name lookup with supertype/extension consideration and parent scope walk.
    // Mirrors previous behavior and preserves ordering semantics used by tests.
    fn resolve_unqualified(&mut self, scope: &Scope, name: &str) -> Vec<SymbolId> {
        println!("Resolving unqualified name: {} in scope: {:?}", name, scope);
        let cache_key = (scope.clone(), name.to_string());
        if let Some(cached) = self.name_lookup_cache.get(&cache_key) {
            return cached.clone();
        }

        // Check if we're already resolving this (scope, name) combination to prevent infinite recursion
        if self.resolution_stack.contains(&cache_key) {
            // We're in a recursive loop, return empty result and let resolution continue through other paths
            return Vec::new();
        }

        // Add to resolution stack to track current resolution
        self.resolution_stack.push(cache_key.clone());

        // Insert an in-progress empty result to prevent infinite recursion
        self.name_lookup_cache.insert(cache_key.clone(), Vec::new());

        let mut current_scope = Some(scope.clone());
        let mut found_symbols: Vec<SymbolId> = Vec::new();

        while let Some(ref s) = current_scope {
            if let Some(symbol) = self.symbol_table.lookup(s, name) {
                found_symbols.push(symbol.id);
                self.name_lookup_cache
                    .insert(cache_key.clone(), found_symbols.clone());
                // Remove from resolution stack before returning
                self.resolution_stack.pop();
                return found_symbols;
            }

            // Try to resolve from the symbol associated with this scope via extensions or supertypes
            if let Some(symbol_id) = self.symbol_table.get_scope_associated_symbol(s)
                && let Some(symbol_data) = self
                    .symbol_table
                    .get_symbol(symbol_id)
                    .map(|s| s.data.clone())
            {
                match symbol_data {
                    SymbolData::Function { extension_of, .. }
                    | SymbolData::Property { extension_of, .. } => {
                        if let Some(extension_of) = extension_of
                            && let SymbolType::Symbol(extension_of_symbol_id) = extension_of
                        {
                            let is_imported = self
                                .symbol_table
                                .get_symbol(extension_of_symbol_id)
                                .map(|s| s.is_imported())
                                .unwrap_or(false);

                            if is_imported {
                                // Imported extension type as a candidate
                                found_symbols.push(extension_of_symbol_id);
                            } else if let Some(extension_scope) = self
                                .symbol_table
                                .get_associated_scope_of_symbol(extension_of_symbol_id)
                            {
                                let extension_found =
                                    self.resolve_unqualified(&extension_scope, name);
                                if let Some(found_symbol_id) = extension_found.into_iter().next() {
                                    found_symbols.push(found_symbol_id);
                                    // Prefer local over imported
                                    // Clear previously queued imported types
                                    // (Behavior preserved by reusing the same vector semantics)
                                    break;
                                }
                            }
                        }
                    }
                    SymbolData::Class { super_types, .. } => {
                        // Companion scope first
                        if let Some(found_in_companion) = self.resolve_in_companion_scope(s, name) {
                            found_symbols.push(found_in_companion);
                        }

                        // Then supertypes
                        let (found_in_super, imported_supers) =
                            self.resolve_in_supertypes(&super_types, name);
                        if let Some(found_symbol_id) = found_in_super {
                            found_symbols.push(found_symbol_id);
                        }
                        found_symbols.extend(imported_supers);
                    }
                    _ => {}
                }
            }

            if let Some(result) = self.return_if_resolved_to_definition(&cache_key, &found_symbols)
            {
                // Remove from resolution stack before returning
                self.resolution_stack.pop();
                return result;
            }

            let parent_scope = self.symbol_table.get_parent_scope(s);
            current_scope = parent_scope;
        }

        self.name_lookup_cache
            .insert(cache_key.clone(), found_symbols.clone());
        // Remove from resolution stack before returning
        self.resolution_stack.pop();
        found_symbols
    }

    // Try to resolve an unqualified name inside the class's companion scope, if any
    fn resolve_in_companion_scope(&mut self, class_scope: &Scope, name: &str) -> Option<SymbolId> {
        if let Some(companion_symbol) = self.symbol_table.lookup(class_scope, COMPANION_OBJECT)
            && let Some(companion_scope) = self
                .symbol_table
                .get_associated_scope_of_symbol(companion_symbol.id)
        {
            let found = self.resolve_unqualified(&companion_scope, name);
            if let Some(found_symbol_id) = found.into_iter().next() {
                return Some(found_symbol_id);
            }
        }
        None
    }

    // Walk supertypes, preferring local over imported; return first local match and collect imported candidates
    fn resolve_in_supertypes(
        &mut self,
        super_types: &Vec<SymbolType>,
        name: &str,
    ) -> (Option<SymbolId>, Vec<SymbolId>) {
        let mut imported_super_types: Vec<SymbolId> = Vec::with_capacity(super_types.len());
        for super_type in super_types {
            if let SymbolType::Symbol(super_type_symbol_id) = super_type {
                let is_imported = self
                    .symbol_table
                    .get_symbol(*super_type_symbol_id)
                    .map(|s| s.is_imported())
                    .unwrap_or(false);

                if is_imported {
                    imported_super_types.push(*super_type_symbol_id);
                    continue;
                }

                if let Some(super_scope) = self
                    .symbol_table
                    .get_associated_scope_of_symbol(*super_type_symbol_id)
                {
                    let found = self.resolve_unqualified(&super_scope, name);
                    if let Some(found_symbol_id) = found.into_iter().next() {
                        return (Some(found_symbol_id), vec![]);
                    }
                }
            }
        }
        (None, imported_super_types)
    }

    // Early return if any non-imported results exist
    fn return_if_resolved_to_definition(
        &mut self,
        cache_key: &(Scope, String),
        found_symbols: &[SymbolId],
    ) -> Option<Vec<SymbolId>> {
        if !found_symbols.is_empty()
            && !found_symbols
                .iter()
                .all(|sid| self.symbol_table.get_symbol(*sid).unwrap().is_imported())
        {
            self.name_lookup_cache
                .insert(cache_key.clone(), found_symbols.to_owned());
            return Some(found_symbols.to_owned());
        }
        None
    }

    // Compute the lookup scope for an unresolved name relative to a symbol.
    fn get_lookup_scope_for_symbol(&mut self, symbol_id: &SymbolId) -> Scope {
        let (symbol_data, starting_symbol_scope) = {
            let symbol = self.symbol_table.get_symbol(*symbol_id).unwrap();
            (symbol.data.clone(), symbol.scope.clone())
        };

        let resolved_type = match &symbol_data {
            SymbolData::Parameter { .. } => {
                self.resolve_parameter_type_symbol(symbol_id, &symbol_data)
            }
            SymbolData::Function { .. } => {
                self.resolve_function_type_symbol(symbol_id, &symbol_data)
            }
            SymbolData::Property { .. } => {
                self.resolve_property_type_symbol(symbol_id, &symbol_data)
            }
            SymbolData::Class { .. } => Some(*symbol_id),
            _ => None,
        };

        if let Some(type_symbol) = resolved_type {
            self.symbol_table
                .get_associated_scope_of_symbol(type_symbol)
                .unwrap_or(Scope::Root)
        } else {
            starting_symbol_scope
        }
    }

    // Resolve declared or inferred type symbol for a Parameter
    fn resolve_parameter_type_symbol(
        &mut self,
        symbol_id: &SymbolId,
        symbol_data: &SymbolData,
    ) -> Option<SymbolId> {
        if let Some(cached) = self.symbol_type_cache.get(symbol_id) {
            return *cached;
        }

        let result = match symbol_data {
            SymbolData::Parameter { parameter_type } => match parameter_type {
                SymbolType::Symbol(type_id) => Some(*type_id),
                SymbolType::Unresolved(name) => self.resolve_unresolved_type_by_name(
                    &self
                        .symbol_table
                        .get_symbol(*symbol_id)
                        .unwrap()
                        .scope
                        .clone(),
                    name,
                ),
                _ => None,
            },
            _ => None,
        };

        self.symbol_type_cache.insert(*symbol_id, result);
        result
    }

    // Resolve declared or inferred type symbol for a Property
    fn resolve_property_type_symbol(
        &mut self,
        symbol_id: &SymbolId,
        symbol_data: &SymbolData,
    ) -> Option<SymbolId> {
        if let Some(cached) = self.symbol_type_cache.get(symbol_id) {
            return *cached;
        }

        let result = match symbol_data {
            SymbolData::Property {
                property_type,
                initializer,
                ..
            } => match property_type {
                SymbolType::Symbol(type_id) => Some(*type_id),
                SymbolType::Unresolved(name) => self.resolve_unresolved_type_by_name(
                    &self
                        .symbol_table
                        .get_symbol(*symbol_id)
                        .unwrap()
                        .scope
                        .clone(),
                    name,
                ),
                SymbolType::Unknown => {
                    if let Some(initializer) = initializer {
                        match initializer {
                            SymbolType::Symbol(init_id) => {
                                let found = self.resolve_symbol(
                                    init_id,
                                    &mut Vec::new(),
                                    &mut Vec::new(),
                                    false,
                                );
                                if !found.is_empty() {
                                    Some(*found.first().unwrap())
                                } else {
                                    None
                                }
                            }
                            _ => None,
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            },
            _ => None,
        };

        self.symbol_type_cache.insert(*symbol_id, result);
        result
    }

    // Resolve declared or inferred return type symbol for a Function
    fn resolve_function_type_symbol(
        &mut self,
        symbol_id: &SymbolId,
        symbol_data: &SymbolData,
    ) -> Option<SymbolId> {
        if let Some(cached) = self.symbol_type_cache.get(symbol_id) {
            return *cached;
        }

        let result = match symbol_data {
            SymbolData::Function {
                return_type,
                initializer,
                ..
            } => match return_type {
                SymbolType::Symbol(type_id) => Some(*type_id),
                SymbolType::Unresolved(name) => self.resolve_unresolved_type_by_name(
                    &self
                        .symbol_table
                        .get_symbol(*symbol_id)
                        .unwrap()
                        .scope
                        .clone(),
                    name,
                ),
                SymbolType::Unknown => {
                    if let Some(initializer) = initializer {
                        match initializer {
                            SymbolType::Symbol(init_id) => {
                                let found = self.resolve_symbol(
                                    init_id,
                                    &mut Vec::new(),
                                    &mut Vec::new(),
                                    false,
                                );
                                if !found.is_empty() {
                                    Some(*found.first().unwrap())
                                } else {
                                    None
                                }
                            }
                            _ => None,
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            },
            _ => None,
        };

        self.symbol_type_cache.insert(*symbol_id, result);
        result
    }

    // Shared unresolved type-name resolution
    fn resolve_unresolved_type_by_name(
        &mut self,
        starting_scope: &Scope,
        type_name: &str,
    ) -> Option<SymbolId> {
        let found = self.resolve_unqualified(starting_scope, type_name);
        if !found.is_empty() {
            Some(*found.first().unwrap())
        } else {
            None
        }
    }

    fn symbol_to_target_resolution(
        &mut self,
        symbol_id: &SymbolId,
        as_receiver: bool,
    ) -> Option<KotlinTargetResolution> {
        let cache_key = (*symbol_id, as_receiver);
        if let Some(cached) = self.target_resolution_cache.get(&cache_key) {
            return cached.clone();
        }

        let symbol = self.symbol_table.get_symbol(*symbol_id).unwrap();
        let symbol_data = symbol.data.clone();
        let symbol_origin = symbol.origin.clone();

        // Prefer resolving to the declared type when used as a receiver in a chain
        if as_receiver {
            let resolved_type = match &symbol_data {
                SymbolData::Parameter { .. } => {
                    self.resolve_parameter_type_symbol(symbol_id, &symbol_data)
                }
                SymbolData::Property { .. } => {
                    self.resolve_property_type_symbol(symbol_id, &symbol_data)
                }
                SymbolData::Function { .. } => {
                    self.resolve_function_type_symbol(symbol_id, &symbol_data)
                }
                _ => None,
            };

            if let Some(type_symbol_id) = resolved_type {
                let type_symbol = self.symbol_table.get_symbol(type_symbol_id).unwrap();
                let result = match &type_symbol.origin {
                    SymbolOrigin::Definition(def) => {
                        Some(KotlinTargetResolution::Definition(def.clone()))
                    }
                    SymbolOrigin::Import(import) => {
                        Some(KotlinTargetResolution::ImportedSymbol(import.clone()))
                    }
                    SymbolOrigin::Other => None,
                };
                self.target_resolution_cache
                    .insert(cache_key, result.clone());
                return result;
            }
        }

        let result = match &symbol_origin {
            SymbolOrigin::Definition(def) => Some(KotlinTargetResolution::Definition(def.clone())),
            SymbolOrigin::Import(import) => {
                Some(KotlinTargetResolution::ImportedSymbol(import.clone()))
            }
            SymbolOrigin::Other => {
                let resolved_type = match &symbol_data {
                    SymbolData::Parameter { .. } => {
                        self.resolve_parameter_type_symbol(symbol_id, &symbol_data)
                    }
                    SymbolData::Property { .. } => {
                        self.resolve_property_type_symbol(symbol_id, &symbol_data)
                    }
                    SymbolData::Function { .. } => {
                        self.resolve_function_type_symbol(symbol_id, &symbol_data)
                    }
                    _ => None,
                };

                if let Some(type_symbol_id) = resolved_type {
                    let type_symbol = self.symbol_table.get_symbol(type_symbol_id).unwrap();
                    match &type_symbol.origin {
                        SymbolOrigin::Definition(def) => {
                            Some(KotlinTargetResolution::Definition(def.clone()))
                        }
                        SymbolOrigin::Import(import) => {
                            Some(KotlinTargetResolution::ImportedSymbol(import.clone()))
                        }
                        SymbolOrigin::Other => None,
                    }
                } else {
                    None
                }
            }
        };

        self.target_resolution_cache
            .insert(cache_key, result.clone());
        result
    }
}

struct ResolutionOutcome {
    found_symbols: Vec<KotlinExpressionPart>,
    unresolved_symbols: Vec<KotlinExpressionPart>,
    resolved_symbol_ids: Vec<SymbolId>,
}

fn symbol_data_to_expression_part_type(symbol_data: &SymbolData) -> KotlinExpressionPartType {
    match symbol_data {
        SymbolData::This => KotlinExpressionPartType::This,
        SymbolData::Index { .. } => KotlinExpressionPartType::Index,
        SymbolData::MemberCall { .. } => KotlinExpressionPartType::Call,
        SymbolData::MemberAccess { .. } => KotlinExpressionPartType::Identifier,
        SymbolData::Call { .. } => KotlinExpressionPartType::Call,
        SymbolData::Identifier { .. } => KotlinExpressionPartType::Identifier,
        _ => panic!("Expected symbol data to be an expression, but got {symbol_data:?}."),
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
                KotlinReferenceTarget::Resolved(KotlinTargetResolution::PartialResolution(
                    partial_resolution,
                )) => Some(partial_resolution),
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
    fn test_resolves_this_in_class() {
        let references = parse_kotlin_references(
            r#"
            class User {
                fun foo() {}
                fun test() { this.foo() }
            }
            "#,
        );

        // Expect two references: `this` and `foo`
        assert_eq!(references.len(), 2);

        let this_ref = find_single_reference_by_name(&references, "this");
        assert_eq!(
            this_ref.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(this_ref.target.get_resolved_definition().name, "User");

        let foo_ref = find_single_reference_by_name(&references, "foo");
        assert_eq!(foo_ref.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(foo_ref.target.get_resolved_definition().name, "foo");
    }

    #[test]
    fn test_resolves_this_in_extension_function() {
        let references = parse_kotlin_references(
            r#"
            class User { fun foo() {} }
            fun User.ext() { this.foo() }
            "#,
        );

        // Expect two references: `this` and `foo`
        assert_eq!(references.len(), 2);

        let this_ref = find_single_reference_by_name(&references, "this");
        assert_eq!(
            this_ref.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(this_ref.target.get_resolved_definition().name, "User");

        let foo_ref = find_single_reference_by_name(&references, "foo");
        assert_eq!(foo_ref.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(foo_ref.target.get_resolved_definition().name, "foo");
    }

    #[test]
    fn test_resolves_bare_this_expression() {
        let references = parse_kotlin_references(
            r#"
            class User { fun id() = this }
            "#,
        );

        assert_eq!(references.len(), 1);

        let this_ref = find_single_reference_by_name(&references, "this");
        assert_eq!(
            this_ref.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(this_ref.target.get_resolved_definition().name, "User");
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

        let a_content = find_single_reference_by_name(&references, "AContent");
        assert_eq!(a_content.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            a_content.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::DataClass
        );
    }

    #[test]
    fn test_companion_function_resolves_inside_class() {
        let references = parse_kotlin_references(
            r#"
            class Foo {
                companion object {
                    fun companionFoo() = Unit
                }

                fun foo() = companionFoo()
            }
            "#,
        );

        let companion_call = find_single_reference_by_name(&references, "companionFoo");
        assert_eq!(
            companion_call.reference_type,
            KotlinReferenceType::MethodCall
        );
        assert_eq!(
            companion_call.target.get_resolved_definition().name,
            "companionFoo"
        );
    }

    #[test]
    fn test_companion_function_resolves_from_class_symbol() {
        let references = parse_kotlin_references(
            r#"
            class Foo {
                companion object {
                    fun companionFoo() = Unit
                }
            }

            fun main() {
                Foo.companionFoo()
            }
            "#,
        );

        let companion_call = find_single_reference_by_name(&references, "companionFoo");
        assert_eq!(
            companion_call.reference_type,
            KotlinReferenceType::MethodCall
        );
        assert_eq!(
            companion_call.target.get_resolved_definition().name,
            "companionFoo"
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

    #[test]
    fn test_it_handles_partially_resolved_references_in_nested_statements() {
        let references = parse_kotlin_references(
            r#"
            import kotlin.data.User
            import kotlin.log.info

            fun main(user: User) {
                info("Hello, ${user.name.fullName}!")
            }
        "#,
        );

        let full_name = find_single_reference_by_name(&references, "fullName");
        let full_name_resolution = full_name
            .target
            .get_partial_resolution()
            .expect("Expected partial resolution for fullName");
        assert_eq!(
            full_name.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(full_name_resolution.parts[0].name, "user");
        let name_target = full_name_resolution.parts[0]
            .target
            .clone()
            .expect("Expected name target in partial resolution");
        assert_eq!(name_target.get_resolved_import().import_path, "kotlin.data");
        assert_eq!(
            name_target.get_resolved_import().identifier.unwrap().name,
            "User"
        );

        assert_eq!(full_name_resolution.parts[1].name, "name");
        assert!(full_name_resolution.parts[1].target.is_none());

        assert_eq!(full_name_resolution.parts[2].name, "fullName");
        assert!(full_name_resolution.parts[2].target.is_none());
    }

    #[test]
    fn test_it_handles_partially_resolved_references_from_class_properties() {
        let references = parse_kotlin_references(
            r#"
            import kotlin.data.User
            import kotlin.data.Address

            data class User(val address: Address)

            fun main(my: User) {
                println(my.address.street)
            }
        "#,
        );

        let street = find_single_reference_by_name(&references, "street");
        let street_resolution = street
            .target
            .get_partial_resolution()
            .expect("Expected partial resolution for street");
        assert_eq!(
            street.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(street_resolution.parts[0].name, "my");
        assert_eq!(
            street_resolution.parts[0]
                .target
                .clone()
                .unwrap()
                .get_resolved_definition()
                .name,
            "User"
        );

        assert_eq!(street_resolution.parts[1].name, "address");
        assert_eq!(
            street_resolution.parts[1]
                .target
                .clone()
                .unwrap()
                .get_resolved_import()
                .import_path,
            "kotlin.data"
        );
        assert_eq!(
            street_resolution.parts[1]
                .target
                .clone()
                .unwrap()
                .get_resolved_import()
                .identifier
                .unwrap()
                .name,
            "Address"
        );

        assert_eq!(street_resolution.parts[2].name, "street");
        assert!(street_resolution.parts[2].target.is_none());
    }

    #[test]
    fn test_it_handles_partially_resolved_references_from_this_expression() {
        let references = parse_kotlin_references(
            r#"
            import kotlin.data.User
            import kotlin.data.Address

            data class User(val address: Address) {
                fun addressStreet() = this.address.street
            }
        "#,
        );

        let street = find_single_reference_by_name(&references, "street");
        let street_resolution = street
            .target
            .get_partial_resolution()
            .expect("Expected partial resolution for street");
        assert_eq!(
            street.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(street_resolution.parts[0].name, "this");
        assert_eq!(
            street_resolution.parts[0]
                .target
                .clone()
                .unwrap()
                .get_resolved_definition()
                .name,
            "User"
        );
        assert_eq!(street_resolution.parts[1].name, "address");
        assert_eq!(
            street_resolution.parts[1]
                .target
                .clone()
                .unwrap()
                .get_resolved_import()
                .import_path,
            "kotlin.data"
        );
        assert_eq!(
            street_resolution.parts[1]
                .target
                .clone()
                .unwrap()
                .get_resolved_import()
                .identifier
                .unwrap()
                .name,
            "Address"
        );
        assert_eq!(street_resolution.parts[2].name, "street");
        assert!(street_resolution.parts[2].target.is_none());
    }

    #[test]
    fn test_nested_when_statements_are_resolved() {
        let references = parse_kotlin_references(
            r#"
            import kotlin.data.ApolloNetworkException
            import kotlin.data.EOFException
            import kotlin.log.logger

            import kotlin.error.serverEndedConnectionNotification
            import kotlin.error.apolloNetworkExceptionNotification

            fun handleException(exception: Throwable) = when (exception) {
                is ApolloNetworkException -> when {
                    exception.cause is EOFException -> serverEndedConnectionNotification.show(exception)
                    else -> apolloNetworkExceptionNotification.show(exception)
                }
                else -> logger.error("Received unhandled exception.", exception)
            }
        "#,
        );

        assert!(!references.is_empty());

        let server_ended_connection_notification =
            find_single_reference_by_name(&references, "serverEndedConnectionNotification");
        assert_eq!(
            server_ended_connection_notification.reference_type,
            KotlinReferenceType::PropertyReference
        );

        let apollo_network_exception_notification =
            find_single_reference_by_name(&references, "apolloNetworkExceptionNotification");
        assert_eq!(
            apollo_network_exception_notification.reference_type,
            KotlinReferenceType::PropertyReference
        );

        let logger = find_single_reference_by_name(&references, "logger");
        assert_eq!(
            logger.reference_type,
            KotlinReferenceType::PropertyReference
        );

        let error = find_single_reference_by_name(&references, "error");
        assert_eq!(error.reference_type, KotlinReferenceType::MethodCall);

        let show = find_single_reference_by_name(&references, "show");
        assert_eq!(show.reference_type, KotlinReferenceType::MethodCall);
    }

    #[test]
    fn test_references_to_unresolved_identifier_dont_cause_stack_overflow() {
        let references = parse_kotlin_references(
            r#"
            package com.gitlab.plugin.onboarding

            import com.intellij.openapi.components.service

            fun printTimeFirstLaunched(): Date {
                val onboardingPersistentStateComponent = service<OnboardingPersistentStateComponent>().state
                val timeFirstLaunched = onboardingPersistentStateComponent.timeFirstLaunched

                return timeFirstLaunched
            }
        "#,
        );

        assert!(!references.is_empty());

        let service = find_single_reference_by_name(&references, "service");
        assert_eq!(service.reference_type, KotlinReferenceType::MethodCall);

        let state = find_single_reference_by_name(&references, "state");
        assert_eq!(state.reference_type, KotlinReferenceType::PropertyReference);

        let time_first_launched = find_single_reference_by_name(&references, "timeFirstLaunched");
        assert_eq!(
            time_first_launched.reference_type,
            KotlinReferenceType::PropertyReference
        );
    }

    #[test]
    fn test_variable_assignment_to_function_with_same_name_dont_cause_stack_overflow() {
        let references = parse_kotlin_references(
            r#"
            package com.gitlab.plugin.api.graphql.apollo.actioncable

            import com.gitlab.plugin.api.graphql.actioncable.ActionCableSubscription
            import java.util.Map

            val actionCableSubscriptions: MutableList<ActionCableSubscription> = mutableListOf()

            fun getActionCableSubscription(messageMap: Map<String, Any?>) {
                val actionCableSubscription = actionCableSubscription(messageMap)

                return actionCableSubscription
            }

            fun actionCableSubscription(actionCableMessage: Map<String, Any?>?) =
                actionCableMessage?.get("identifier")
                    ?.let { it as? String }
                    ?.let { id -> actionCableSubscriptions.find { sub -> id == sub.identifier } }
        "#,
        );

        assert!(!references.is_empty());
    }

    #[test]
    fn test_it_counts_named_parameters_expressions_as_references() {
        let references = parse_kotlin_references(
            r#"
            import kotlin.data.User

            data class UserBuilder(val user: User = User("John"))

            fun main(user: User = User("John")) {
                println(user.name)
            }
        "#,
        );

        assert!(!references.is_empty());

        let name = find_single_reference_by_name(&references, "name");
        assert_eq!(name.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            name.target.get_partial_resolution().unwrap().parts[0].name,
            "user"
        );
        assert_eq!(
            name.target.get_partial_resolution().unwrap().parts[0]
                .target
                .clone()
                .unwrap()
                .get_resolved_import()
                .identifier
                .unwrap()
                .name,
            "User"
        );

        let user = find_single_reference_by_name(&references, "User");
        assert_eq!(user.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            user.target.get_resolved_import().identifier.unwrap().name,
            "User"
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
