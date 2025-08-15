use std::collections::HashSet;

use crate::python::types::{PythonDefinitionInfo, PythonDefinitionType, ScopeGroup, ScopeGroupType, ScopeType};
use crate::utils::Range;
use crate::{
    python::types::{
        Binding, BindingValue, Connector, PartialResolution, PythonReferenceInfo,
        PythonReferenceType, PythonTargetResolution, Symbol, SymbolChain, SymbolTable,
        SymbolTableId, SymbolTableTree,
    },
    references::ReferenceTarget,
};

// Structures

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
struct BindingWithScope {
    pub binding: Binding,
    pub scope_id: SymbolTableId,
}

// Main

/// Resolves references
pub fn find_references(scope_tree: &SymbolTableTree) -> Vec<PythonReferenceInfo> {
    let mut references = Vec::new();

    for (scope_id, scope) in scope_tree.iter() {
        for (reference_chain, reference_location) in &scope.references {
            let targets =
                resolve_reference(reference_chain, reference_location, &scope_id, scope_tree);
            let reference = PythonReferenceInfo {
                name: reference_chain.as_str(),
                range: *reference_location,
                target: if targets.len() > 1 {
                    ReferenceTarget::Ambiguous(targets)
                } else if targets.len() == 1 {
                    // TODO: Technically, even a single target can be ambiguous (if the alternative is a dead-end)
                    ReferenceTarget::Resolved(targets[0].clone())
                } else {
                    ReferenceTarget::Unresolved()
                },
                reference_type: PythonReferenceType::Call,
                metadata: None,
                scope: scope.fqn.clone(),
            };
            references.push(reference);
        }
    }

    references
}

// Helpers

fn resolve_reference(
    symbol_chain: &SymbolChain,
    location: &Range,
    scope_id: &SymbolTableId,
    scope_tree: &SymbolTableTree,
) -> Vec<PythonTargetResolution> {
    // Pop the last `Call` symbol
    let function_chain = get_function(symbol_chain.clone());

    // Try to resolve full chain first
    let targets = resolve_symbol_chain(&function_chain, location, scope_id, scope_tree);

    // If no resolution found, try partial resolution
    if targets.is_empty() && function_chain.symbols.len() > 1 {
        let mut partial_chain = function_chain.clone();

        while partial_chain.symbols.len() > 1 {
            // Drop last symbol from chain and try resolution again
            partial_chain.symbols.pop(); // TODO: Pop to the next identifer (don't have a trailing connector)
            let partial_targets =
                resolve_symbol_chain(&partial_chain, location, scope_id, scope_tree);

            if !partial_targets.is_empty() {
                let last_index = partial_chain.symbols.len() - 1;
                let mut final_resolutions = Vec::new();

                for partial_target in partial_targets {
                    // Check if partially resolved to a class definition
                    if let PythonTargetResolution::Definition(def_info) = &partial_target {
                        if matches!(def_info.definition_type, PythonDefinitionType::Class | PythonDefinitionType::DecoratedClass) {
                            // Try to continue reoslution within the class scope
                            if let Some(class_resolutions) = resolve_within_class(
                                def_info,
                                &function_chain,
                                partial_chain.symbols.len(), // Hmm?
                                scope_tree
                            ) {
                                final_resolutions.extend(class_resolutions);
                                continue; // Skip adding as a partial resolution
                            }
                        }
                    }

                    // If not a class or couldn't resolve within class, add as partial resolution
                    let partial_resolution = PythonTargetResolution::PartialResolution(PartialResolution {
                        symbol_chain: symbol_chain.clone(),
                        index: last_index,
                        target: Box::new(partial_target),
                    });
                    final_resolutions.push(partial_resolution);
                }

                return final_resolutions;
            }
        }
    }

    targets
}

/// Returns all possible targets for a symbol chain.
fn resolve_symbol_chain(
    symbol_chain: &SymbolChain,
    location: &Range,
    scope_id: &SymbolTableId,
    scope_tree: &SymbolTableTree,
) -> Vec<PythonTargetResolution> {
    let mut visited = HashSet::new(); // To avoid infinite loops in chain following
    resolve_chain_recursive(symbol_chain, location, scope_id, scope_tree, &mut visited)
}

fn resolve_chain_recursive(
    symbol_chain: &SymbolChain,
    location: &Range,
    scope_id: &SymbolTableId,
    scope_tree: &SymbolTableTree,
    visited: &mut HashSet<(String, SymbolTableId)>,
) -> Vec<PythonTargetResolution> {
    // Check for circular references
    let key = (symbol_chain.as_str(), *scope_id);
    if visited.contains(&key) {
        return Vec::new(); // Break circular reference
    }
    visited.insert(key);

    // Get all possible bindings for this chain
    let possible_bindings = find_bindings(symbol_chain, location, scope_id, scope_tree);

    // Process each binding based on its type
    let mut targets = Vec::new();
    for result in possible_bindings {
        match &result.binding.value {
            BindingValue::Definition(def_info) => {
                targets.push(PythonTargetResolution::Definition(def_info.clone()));
            }
            BindingValue::ImportedSymbol(import_info) => {
                targets.push(PythonTargetResolution::ImportedSymbol(import_info.clone()));
            }
            BindingValue::SymbolChain(chain) => {
                // Follow the chain recursively
                let nested_targets = resolve_chain_recursive(
                    chain,
                    &result.binding.location,
                    &result.scope_id,
                    scope_tree,
                    visited,
                );
                targets.extend(nested_targets);
            }
            _ => {} // Ignore dead ends
        }
    }

    targets
}

/// Get all possible bindings (values) of the symbol chain.
fn find_bindings(
    symbol_chain: &SymbolChain,
    location: &Range,
    scope_id: &SymbolTableId,
    scope_tree: &SymbolTableTree,
) -> HashSet<BindingWithScope> {
    let mut current_location = *location;
    let mut current_scope_id = Some(*scope_id);

    while let Some(scope_id) = current_scope_id {
        let bindings =
            find_bindings_in_scope(symbol_chain, &current_location, &scope_id, scope_tree);

        if !bindings.is_empty() {
            return bindings;
        }

        // Move up the scope tree, following Python's LEGB rule
        if let Some(scope) = scope_tree.get(scope_id) {
            // Class bodies aren't enclosing scopes, so unless the base of the chain is a receiver ('self'),
            // we recurse up the tree until we hit a non-class scope
            if is_isolated_scope(&scope.scope_type) && !is_receiver_base(symbol_chain) {
                current_scope_id = skip_class_scopes(scope.parent.as_ref(), scope_tree);
            } else {
                current_scope_id = scope.parent;
            }

            if current_scope_id.is_some() {
                current_location = scope.location;
            }
        } else {
            break;
        }
    }

    // Loop never broke, no bindings found
    HashSet::new()
}

/// Looks for matching bindings in a single scope (including conditional sub-scopes).
fn find_bindings_in_scope(
    symbol_chain: &SymbolChain,
    cutoff: &Range, // We can only search *above* this point, never below
    scope_id: &SymbolTableId,
    scope_tree: &SymbolTableTree,
) -> HashSet<BindingWithScope> {
    let scope = match scope_tree.get(*scope_id) {
        Some(s) => s,
        None => return HashSet::new(),
    };

    // Get the *unconditional* binding in the scope
    let unconditional_binding = get_unconditional_binding(symbol_chain, cutoff, scope_id, scope);

    // Get all control flow structures sorted by proximity to cutoff (closest first)
    let conditionals = get_sorted_conditionals(cutoff, scope);

    // Check each scope group in order of proximity to the cutoff
    for conditional in conditionals {
        // Check if group is *closer* to the cutoff than the unconditional binding
        let is_closer_than_unconditional =
            if let Some(ref unconditional_binding) = unconditional_binding {
                unconditional_binding.binding.location.byte_offset.1
                    < conditional.location.byte_offset.1
            } else {
                true // If no unconditional binding, any conditional is relevant
            };

        if is_closer_than_unconditional {
            let conditional_bindings =
                get_conditional_bindings(symbol_chain, cutoff, conditional, scope_tree);

            if !conditional_bindings.is_empty() {
                // These bindings are closer to the cutoff than the unconditional binding
                return conditional_bindings;
            }
        } else {
            // This conditional (and all subsequent ones) are further from cutoff than the unconditional binding
            break;
        }
    }

    // If no *closer* conditional bindings are found, we return the unconditional binding
    if let Some(ref unconditional_binding) = unconditional_binding {
        let mut bindings = HashSet::new();
        bindings.insert(unconditional_binding.clone());
        return bindings;
    }

    HashSet::new()
}

/// Gets the unconditional (i.e. not within a conditional scope) value for a chain
/// that is closest to the cutoff
fn get_unconditional_binding(
    symbol_chain: &SymbolChain,
    cutoff: &Range,
    scope_id: &SymbolTableId,
    scope: &SymbolTable,
) -> Option<BindingWithScope> {
    if let Some(bindings) = scope.symbols.get(symbol_chain) {
        let nearest_binding = bindings
            .iter()
            .filter(|b| b.location.byte_offset.1 <= cutoff.byte_offset.0)
            .min_by_key(|b| cutoff.byte_offset.0 - b.location.byte_offset.1);

        if let Some(nearest_binding) = nearest_binding {
            return Some(BindingWithScope {
                binding: nearest_binding.clone(),
                scope_id: *scope_id,
            });
        }
    }

    None
}

/// Gets the value of a chain *in each branch* of a control flow structure (e.g. if/elif/else) that is
/// closest to the cutoff
fn get_conditional_bindings(
    symbol_chain: &SymbolChain,
    cutoff: &Range,
    scope_group: ScopeGroup,
    scope_tree: &SymbolTableTree,
) -> HashSet<BindingWithScope> {
    let mut bindings = HashSet::new();
    let should_search_alternative = match scope_group.group_type {
        ScopeGroupType::If => {
            let mut should_handle_alternative = true;
            for scope_id in &scope_group.scope_ids {
                if let Some(scope) = scope_tree.get(*scope_id) {
                    let if_bindings = find_bindings(symbol_chain, cutoff, scope_id, scope_tree);
                    bindings.extend(if_bindings);

                    if scope.scope_type == ScopeType::Else {
                        should_handle_alternative = false;
                    }
                }
            }

            should_handle_alternative // Handle case where no else clause exists
        }
        ScopeGroupType::Loop | ScopeGroupType::Comprehension => {
            let scope_id = *scope_group
                .scope_ids
                .first()
                .expect("Loop scope group should have one scope");
            let loop_bindings = find_bindings(symbol_chain, cutoff, &scope_id, scope_tree);
            bindings.extend(loop_bindings);

            true // Handle case where loop never executes
        }
        ScopeGroupType::Match | ScopeGroupType::Try => {
            let mut should_handle_alternative = true;
            for scope_id in &scope_group.scope_ids {
                if let Some(scope) = scope_tree.get(*scope_id) {
                    let match_bindings = find_bindings(symbol_chain, cutoff, scope_id, scope_tree);
                    bindings.extend(match_bindings);

                    if scope.scope_type == ScopeType::DefaultCase
                        || scope.scope_type == ScopeType::Except
                    {
                        should_handle_alternative = false;
                    }
                }
            }

            should_handle_alternative // Handle case where no pattern matches (or no except clause exists)
        }
    };

    // Handle conditional scopes with no alternative (e.g. an if statement without an else clause, or
    // a match statement without a default case)
    if let Some(scope_id) = scope_group.scope_ids.first() {
        let found_ancestor_binding = bindings
            .iter()
            .any(|b| is_ancestor_scope(&b.scope_id, scope_id, scope_tree));
        if !found_ancestor_binding && should_search_alternative {
            let alt_bindings = find_bindings(
                symbol_chain,
                &scope_group.location.clone(),
                scope_id,
                scope_tree,
            );
            bindings.extend(alt_bindings);
        }
    }

    bindings
}

/// Gets the control flow structures preceding the cutoff, in order of proximity (closest first).
fn get_sorted_conditionals(cutoff: &Range, scope: &SymbolTable) -> Vec<ScopeGroup> {
    let mut valid_groups: Vec<ScopeGroup> = scope
        .conditionals
        .iter()
        .filter(|group| group.location.byte_offset.1 <= cutoff.byte_offset.0)
        .cloned()
        .collect();
    valid_groups.sort_by_key(|group| cutoff.byte_offset.0 - group.location.byte_offset.1);

    valid_groups
}

fn resolve_within_class(
    class_def: &PythonDefinitionInfo,
    original_chain: &SymbolChain,
    resolved_up_to_index: usize,
    scope_tree: &SymbolTableTree,
) -> Option<Vec<PythonTargetResolution>> {
    // Get the class scope within the tree
    let scope_id = scope_tree.get_definition_scope(class_def)?;

    // Create a fake chain for resolution within the class
    // We convert the resolved part to a receiver ('self') and append the unresolved part
    let mut class_chain_symbols = vec![Symbol::Receiver()];
    for (i, symbol) in original_chain.symbols.iter().enumerate() {
        if i < resolved_up_to_index {
            continue; // Skip already resolved parts
        }
        
        class_chain_symbols.push(symbol.clone());
    }
    let class_chain = SymbolChain::new(class_chain_symbols);

    // Create a fake location (bottom of the class definition)
    let class_scope = scope_tree.get(scope_id)?;
    let chain_location = Range::new(class_scope.location.end, class_scope.location.end, (class_scope.location.byte_offset.1, class_scope.location.byte_offset.1));
    
    let resolutions = resolve_symbol_chain(
        &class_chain,
        &chain_location,
        &scope_id,
        scope_tree
    );

    if !resolutions.is_empty() {
        Some(resolutions)
    } else {
        None
    }
}

/// Removes the last `Call` symbol in a chain.
fn get_function(symbol_chain: SymbolChain) -> SymbolChain {
    if let Some(last_symbol) = symbol_chain.symbols.last() {
        if matches!(last_symbol, Symbol::Connector(Connector::Call)) {
            return SymbolChain::new(
                symbol_chain.symbols[0..symbol_chain.symbols.len() - 1].to_vec(),
            );
        }
    }

    symbol_chain
}

fn is_isolated_scope(scope_type: &ScopeType) -> bool {
    matches!(
        scope_type,
        ScopeType::Function | ScopeType::Class | ScopeType::Lambda
    )
}

fn is_receiver_base(symbol_chain: &SymbolChain) -> bool {
    // TODO: You have to actually resolve the base
    matches!(symbol_chain.symbols[0], Symbol::Receiver())
}

fn skip_class_scopes(
    scope_id: Option<&SymbolTableId>,
    scope_tree: &SymbolTableTree,
) -> Option<SymbolTableId> {
    let mut current_scope_id = scope_id.copied();

    while let Some(id) = current_scope_id {
        if let Some(scope) = scope_tree.get(id) {
            // If this scope is not a class, return it
            if scope.scope_type != ScopeType::Class {
                return Some(id);
            }

            // Otherwise, continue climbing up to the parent
            current_scope_id = scope.parent;
        } else {
            // Scope not found in tree
            return None;
        }
    }

    // Reached the top of the tree without finding a non-class scope (should be impossible)
    None
}

/// Checks if a given scope is an ancestor of another scope
fn is_ancestor_scope(
    potential_ancestor: &SymbolTableId,
    descendant: &SymbolTableId,
    scope_tree: &SymbolTableTree,
) -> bool {
    let mut current_scope_id = Some(*descendant);

    while let Some(scope_id) = current_scope_id {
        // Check if we've reached the potential ancestor
        if scope_id == *potential_ancestor {
            return true;
        }

        // Move up to parent scope
        if let Some(scope) = scope_tree.get(scope_id) {
            current_scope_id = scope.parent;
        } else {
            break;
        }
    }

    false
}

