use std::{any, collections::HashSet};

use crate::{python::types::{
    Binding, BindingValue, Connector, PartialResolution, PythonReferenceInfo, PythonReferenceType, PythonTargetResolution, Symbol, SymbolChain, SymbolTable, SymbolTableId, SymbolTableTree
}, references::ReferenceTarget};
use crate::utils::Range;

// Structures

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
struct BindingWithScope<'a> {
    pub binding: &'a Binding,
    pub scope_id: SymbolTableId
}

// Main

/// Resolves references
pub fn find_references(
    scope_tree: &SymbolTableTree
) -> Vec<PythonReferenceInfo> {
    let mut references = Vec::new();

    for (scope_id, scope) in scope_tree.iter() {
        for (reference_chain, reference_location) in &scope.references {
            let targets = resolve_reference(&reference_chain, &reference_location, scope_id, scope_tree);
            let reference = PythonReferenceInfo {
                name: reference_chain.as_str(),
                range: reference_location.clone(),
                target: if targets.len() > 1 {
                    ReferenceTarget::Ambiguous(targets)
                } else if targets.len() == 1 { // TODO: We can have just one ambiguous target
                    ReferenceTarget::Resolved(targets[0].clone())
                } else {
                    ReferenceTarget::Unresolved()
                },
                reference_type: PythonReferenceType::Call,
                metadata: None,
                scope: scope.fqn.clone()
            };
            references.push(reference);
        }
    }

    references
}

// Helpers

fn resolve_reference(symbol_chain: &SymbolChain, location: &Range, scope_id: SymbolTableId, scope_tree: &SymbolTableTree) -> Vec<PythonTargetResolution> {
    // Pop the last `Call` symbol
    let function_chain = get_function(symbol_chain.clone());

    // Try to resolve full chain first
    let targets = resolve_symbol_chain(&function_chain, location, scope_id, scope_tree);
    
    // If no resolution found, try partial resolution 
    if targets.is_empty() && function_chain.symbols.len() > 1 {
        let mut partial_chain = function_chain.clone();
        
        while partial_chain.symbols.len() > 1 {
            // Drop last symbol from chain and try resolution again
            partial_chain.symbols.pop();
            let partial_targets = resolve_symbol_chain(&partial_chain, location, scope_id, scope_tree);
            // TODO: Use location of sub-chain, not whole-chain

            if !partial_targets.is_empty() {
                let last_index = partial_chain.symbols.len() - 1;
                let mut partial_resolutions = Vec::new();
                for partial_target in partial_targets {
                    let partial_resolution = PythonTargetResolution::PartialResolution(PartialResolution {
                        symbol_chain: symbol_chain.clone(),
                        index: last_index,
                        target: Box::new(partial_target)
                    });
                    partial_resolutions.push(partial_resolution);
                }

                return partial_resolutions;

                // TODO: If the partial resolution is a class, then we can continue the search
            }
        }
    }

    return targets;
}

/// Returns all possible targets for a symbol chain.
fn resolve_symbol_chain(symbol_chain: &SymbolChain, location: &Range, scope_id: SymbolTableId, scope_tree: &SymbolTableTree) -> Vec<PythonTargetResolution> {
    let mut visited = HashSet::new(); // To avoid infinite loops in chain following
    resolve_chain_recursive(symbol_chain, location, scope_id, scope_tree, &mut visited)
}

fn resolve_chain_recursive(symbol_chain: &SymbolChain, location: &Range, scope_id: SymbolTableId, scope_tree: &SymbolTableTree, visited: &mut HashSet<String>) -> Vec<PythonTargetResolution> {
    // TODO: Handle circular references using `visited`
    visited.insert(symbol_chain.as_str());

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
                let nested_targets = resolve_chain_recursive(&chain, &result.binding.location, result.scope_id, scope_tree, visited);
                targets.extend(nested_targets);
            }
            _ => {} // Ignore dead ends
        }
    }

    targets
}

/// Get all possible bindings (values) of the symbol chain.
fn find_bindings<'a>(symbol_chain: &'a SymbolChain, location: &'a Range, scope_id: SymbolTableId, scope_tree: &'a SymbolTableTree) -> HashSet<BindingWithScope<'a>> {
    let mut current_location = location;
    let mut current_scope_id = Some(scope_id);

    while let Some(scope_id) = current_scope_id {
        let bindings = find_bindings_in_scope(symbol_chain, current_location, scope_id, scope_tree);
        if bindings.is_empty() {
            // Move up the scope tree, following LEGB rule
            if let Some(scope) = scope_tree.get(scope_id) {
                current_location = &scope.location;
                current_scope_id = scope.parent;
                continue;
            }
            
            // TODO: Special case for scopes that are *inside* a class. If the base of the symbol chain is not a Receiver,
            // then we cannot search the enclosing class scope. We must continue up the tree until we hit the first 
            // non-class scope.
        }

        return bindings;
    }

    // Loop never broke, no bindings found
    HashSet::new()
}

/// Looks for matching bindings in a single scope (including conditional sub-scopes).
fn find_bindings_in_scope<'a>(symbol_chain: &'a SymbolChain, location: &'a Range, scope_id: SymbolTableId, scope_tree: &'a SymbolTableTree) -> HashSet<BindingWithScope<'a>> {
    let scope = match scope_tree.get(scope_id) {
        Some(s) => s,
        None => return HashSet::new(),
    };

    // Get the most recent *definite* binding in the scope
    let local_binding = get_local_binding(symbol_chain, location, scope_id, scope);

    // Check if there's an even more recent conditional sub-scope
    if let Some(conditional_scope_id) = get_nearest_conditional_scope(location, scope_id, scope_tree) {
        if let Some(conditional_scope) = scope_tree.get(conditional_scope_id) {
            if conditional_scope.location.byte_offset.1 > location.byte_offset.1 {
                // Get the most recent *conditional* bindings in the scope
                let conditional_bindings = get_conditional_bindings(
                    symbol_chain, 
                    location, 
                    conditional_scope_id, 
                    scope_tree
                );

                if !conditional_bindings.is_empty() {
                    // Conditional bindings take priority over local b/c they're more recent
                    return conditional_bindings;
                }

                // TODO: Check the next nearest conditional sub-scope, if one exists
            }
        }
    } else if let Some(local_binding) = local_binding {
        // Local binding is the most recent
        let mut bindings = HashSet::new();
        bindings.insert(local_binding);
        return bindings;
    }

    return HashSet::new();
}

/// Finds the most recent value of a chain in a scope's symbol table.
fn get_local_binding<'a>(symbol_chain: &'a SymbolChain, location: &'a Range, scope_id: SymbolTableId, scope: &'a SymbolTable) -> Option<BindingWithScope<'a>> {
    if let Some(bindings) = scope.symbols.get(symbol_chain) {
        let nearest_binding = bindings
            .iter()
            .filter(|b| b.location.byte_offset.1 <= location.byte_offset.0)
            .min_by_key(|b| location.byte_offset.0 - b.location.byte_offset.1);
            
        if let Some(nearest_binding) = nearest_binding {
            return Some(BindingWithScope {
                binding: nearest_binding,
                scope_id
            });
        }
    }

    None
}

/// Finds the most recent value of a chain *in each branch* of a conditional scope (e.g. if/elif/else).
fn get_conditional_bindings<'a>(symbol_chain: &'a SymbolChain, location: &'a Range, scope_id: SymbolTableId, scope_tree: &SymbolTableTree) -> HashSet<BindingWithScope<'a>> {
    let mut bindings = HashSet::new();
    // for branch_scope in scope.branches.iter() {
    //     let branch_bindings = find_bindings(symbol_chain, location, branch_scope);
    //     bindings.extend(branch_bindings);
    // }
    // TODO: Implement once the symbol table is updated to support conditional groups

    // // If it's an if group, then check if there's an else. Same for try/except (treat except as an else). And case/defaultcase (treat defaultcase as an else).
    // // If no else, then we find_bindings outside the scope.
    // // If else, then check if bindings was found for every item in the group (each if, elif, and else).
    // // - If yes, then don't run find_bindings outside scope.
    // // - If no, then run find_bindings outside scope.

    bindings
}

/// Gets the nearest conditional sub-scope preceding the given location.
fn get_nearest_conditional_scope<'a>(location: &'a Range, scope_id: SymbolTableId, scope_tree: &'a SymbolTableTree) -> Option<SymbolTableId> {
    None
    // TODO: Implement once symbol table is updated to support conditional groups
}

/// Removes the last `Call` symbol in a chain.
fn get_function(symbol_chain: SymbolChain) -> SymbolChain {
    if let Some(last_symbol) = symbol_chain.symbols.last() {
        if matches!(last_symbol, Symbol::Connector(Connector::Call)) {
            return SymbolChain::new(symbol_chain.symbols[0..symbol_chain.symbols.len() - 1].to_vec());
        }
    }

    // TODO: Throw an exception
    return symbol_chain;
}