use rustc_hash::FxHashSet as HashSet;
use rustc_hash::FxHashMap as HashMap;

use crate::python::types::{
    PythonDefinitionInfo, PythonDefinitionType, ScopeGroup, ScopeGroupType, ScopeType,
};
use crate::utils::Range;
use crate::{
    python::types::{
        Binding, BindingValue, Connector, PartialResolution, PythonReferenceInfo,
        PythonReferenceType, PythonTargetResolution, Symbol, SymbolChain, SymbolTable,
        SymbolTableId, SymbolTableTree,
    },
    references::ReferenceTarget,
};

// Types

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
struct BindingWithScope {
    pub binding: Binding,
    pub scope_id: SymbolTableId,
}

type BindingCache = HashMap<(SymbolChain, Range, SymbolTableId), HashSet<BindingWithScope>>;

// Main

/// Resolves references
pub fn find_references(scope_tree: &SymbolTableTree) -> Vec<PythonReferenceInfo> {
    let mut binding_cache = BindingCache::default();
    let mut references = Vec::new();

    for (scope_id, scope) in scope_tree.iter() {
        for (reference_chain, reference_location) in &scope.references {
            let targets =
                resolve_reference(reference_chain, reference_location, &scope_id, scope_tree, &mut binding_cache);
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
    binding_cache: &mut BindingCache
) -> Vec<PythonTargetResolution> {
    // Pop the last `Call` symbol
    let function_chain = get_function(symbol_chain.clone());

    // Try to resolve full chain first
    let targets = resolve_symbol_chain(&function_chain, location, scope_id, scope_tree, binding_cache);

    // If no resolution found, try partial resolution
    if targets.is_empty() && function_chain.symbols.len() > 1 {
        let mut partial_chain = function_chain.clone();

        while partial_chain.symbols.len() > 1 {
            // Drop last symbol from chain and try resolution again
            pop_last_symbol(&mut partial_chain);

            let partial_targets =
                resolve_symbol_chain(&partial_chain, location, scope_id, scope_tree, binding_cache);

            if !partial_targets.is_empty() {
                let last_index = partial_chain.symbols.len() - 1;
                let mut final_resolutions = Vec::new();

                for partial_target in partial_targets {
                    // Check if partially resolved to a class definition
                    if let PythonTargetResolution::Definition(def_info) = &partial_target
                        && matches!(
                            def_info.definition_type,
                            PythonDefinitionType::Class | PythonDefinitionType::DecoratedClass
                        )
                    {
                        // Try to continue reoslution within the class scope
                        if let Some(class_resolutions) = resolve_within_class(
                            def_info,
                            &function_chain,
                            partial_chain.symbols.len(), // Hmm?
                            scope_tree,
                            binding_cache
                        ) {
                            final_resolutions.extend(class_resolutions);
                            continue; // Skip adding as a partial resolution
                        }
                    }

                    // If not a class or couldn't resolve within class, add as partial resolution
                    let partial_resolution =
                        PythonTargetResolution::PartialResolution(PartialResolution {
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
    binding_cache: &mut BindingCache
) -> Vec<PythonTargetResolution> {
    let mut visited = HashSet::default(); // TODO: Confirm this makes sense
    resolve_chain_recursive(symbol_chain, location, scope_id, scope_tree,binding_cache, &mut visited)
}

fn resolve_chain_recursive(
    symbol_chain: &SymbolChain,
    location: &Range,
    scope_id: &SymbolTableId,
    scope_tree: &SymbolTableTree,
    binding_cache: &mut BindingCache,
    visited: &mut HashSet<(String, SymbolTableId)>,
) -> Vec<PythonTargetResolution> {
    // Check for circular references
    let key = (symbol_chain.as_str(), *scope_id);
    if visited.contains(&key) {
        return Vec::new(); // Break circular reference
    }
    visited.insert(key);

    // Get all possible bindings for this chain
    let possible_bindings = find_bindings(symbol_chain, location, scope_id, scope_tree, binding_cache);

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
                    binding_cache,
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
    binding_cache: &mut BindingCache,
) -> HashSet<BindingWithScope> {
    let mut current_location = *location;
    let mut current_scope_id = Some(*scope_id);

    while let Some(scope_id) = current_scope_id {
        let bindings =
            find_bindings_in_scope(symbol_chain, &current_location, &scope_id, scope_tree, binding_cache);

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
    HashSet::default()
}

/// Looks for matching bindings in a single scope (including conditional sub-scopes).
fn find_bindings_in_scope(
    symbol_chain: &SymbolChain,
    cutoff: &Range, // We can only search *above* this point, never below
    scope_id: &SymbolTableId,
    scope_tree: &SymbolTableTree,
    binding_cache: &mut BindingCache
) -> HashSet<BindingWithScope> {
    let cache_key = (symbol_chain.clone(), *cutoff, *scope_id);
    if let Some(cached_result) = binding_cache.get(&cache_key) {
        println!("\t\t\tCACHE HIT for {:?} at scope {:?}", symbol_chain.as_str(), scope_id); // TEMP
        return cached_result.clone();
    }

    let mut bindings = HashSet::default();
    let scope = match scope_tree.get(*scope_id) {
        Some(s) => s,
        None => return bindings,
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
                get_conditional_bindings(symbol_chain, cutoff, conditional, scope_tree, binding_cache);

            if !conditional_bindings.is_empty() {
                // These bindings are closer to the cutoff than the unconditional binding
                bindings.extend(conditional_bindings);
                break;
            }
        } else {
            // This conditional (and all subsequent ones) are further from cutoff than the unconditional binding
            break;
        }
    }

    // If no *closer* conditional bindings are found, we return the unconditional binding
    if let Some(ref unconditional_binding) = unconditional_binding {
        bindings.insert(unconditional_binding.clone());
    }

    binding_cache.insert(cache_key ,bindings.clone());
    bindings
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
/// TODO: For each scope in the group, get all the *local* bindings. If no local bindings, or there's local bindings but no alternative, then
/// run find_bindings on the top-of-scope.
fn get_conditional_bindings(
    symbol_chain: &SymbolChain,
    cutoff: &Range,
    scope_group: ScopeGroup,
    scope_tree: &SymbolTableTree,
    binding_cache: &mut BindingCache
) -> HashSet<BindingWithScope> {
    let mut bindings = HashSet::default();
    let should_search_alternative = match scope_group.group_type {
        ScopeGroupType::If => {
            let mut should_handle_alternative = true;
            for scope_id in &scope_group.scope_ids {
                if let Some(scope) = scope_tree.get(*scope_id) {
                    let if_bindings = find_bindings(symbol_chain, cutoff, scope_id, scope_tree, binding_cache);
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
            let loop_bindings = find_bindings(symbol_chain, cutoff, &scope_id, scope_tree, binding_cache);
            bindings.extend(loop_bindings);

            true // Handle case where loop never executes
        }
        ScopeGroupType::Match | ScopeGroupType::Try => {
            let mut should_handle_alternative = true;
            for scope_id in &scope_group.scope_ids {
                if let Some(scope) = scope_tree.get(*scope_id) {
                    let match_bindings = find_bindings(symbol_chain, cutoff, scope_id, scope_tree, binding_cache);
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
                binding_cache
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

    // TODO: Pre-sort conditionals

    valid_groups
}

fn resolve_within_class(
    class_def: &PythonDefinitionInfo,
    original_chain: &SymbolChain,
    resolved_up_to_index: usize,
    scope_tree: &SymbolTableTree,
    binding_cache: &mut BindingCache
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
    let chain_location = Range::new(
        class_scope.location.end,
        class_scope.location.end,
        (
            class_scope.location.byte_offset.1,
            class_scope.location.byte_offset.1,
        ),
    );

    let resolutions = resolve_symbol_chain(&class_chain, &chain_location, &scope_id, scope_tree, binding_cache);

    if !resolutions.is_empty() {
        Some(resolutions)
    } else {
        None
    }
}

/// Removes the last `Call` symbol in a chain.
fn get_function(symbol_chain: SymbolChain) -> SymbolChain {
    if let Some(last_symbol) = symbol_chain.symbols.last()
        && matches!(last_symbol, Symbol::Connector(Connector::Call))
    {
        return SymbolChain::new(symbol_chain.symbols[0..symbol_chain.symbols.len() - 1].to_vec());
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

fn pop_last_symbol(symbol_chain: &mut SymbolChain) {
    if symbol_chain.symbols.len() > 1 {
        symbol_chain.symbols.pop();
    }

    match symbol_chain.symbols.last() {
        Some(Symbol::Identifier(_)) | Some(Symbol::Receiver()) => {}
        Some(Symbol::Connector(Connector::Call)) => {}
        _ => {
            symbol_chain.symbols.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::SupportedLanguage;
    use crate::python::analyzer::{PythonAnalysisResult, PythonAnalyzer};
    use crate::references::ReferenceTarget;
    use crate::rules::{RuleManager, run_rules};
    use crate::{LanguageParser, parser::GenericParser};

    fn analyze_python_code(code: &str) -> crate::Result<PythonAnalysisResult> {
        let analyzer = PythonAnalyzer::new();
        let parser = GenericParser::default_for_language(SupportedLanguage::Python);
        let parse_result = parser.parse(code, Some("test.py"))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Python);
        let matches = run_rules(&parse_result.ast, Some("test.py"), &rule_manager);
        analyzer.analyze(&matches, &parse_result)
    }

    fn get_reference_by_name<'a>(
        result: &'a PythonAnalysisResult,
        name: &'a str,
    ) -> Option<&'a PythonReferenceInfo> {
        result.references.iter().find(|r| r.name == name)
    }

    #[test]
    fn test_simple_function_reference() -> crate::Result<()> {
        let code = r#"
def foo():
    pass

foo()
"#;
        let result = analyze_python_code(code)?;

        // Should find the function call
        let reference =
            get_reference_by_name(&result, "foo()").expect("Should find foo() reference");

        // Should resolve to the function definition
        match &reference.target {
            ReferenceTarget::Resolved(target) => match target {
                crate::python::types::PythonTargetResolution::Definition(def_info) => {
                    assert_eq!(def_info.name, "foo".to_string());
                }
                _ => panic!("Expected Definition target"),
            },
            _ => panic!("Expected resolved reference"),
        }

        Ok(())
    }

    #[test]
    fn test_method_call_on_instance() -> crate::Result<()> {
        let code = r#"
class MyClass:
    def method(self):
        pass

obj = MyClass()
obj.method()
"#;
        let result = analyze_python_code(code)?;

        // Should find the method call
        let reference = get_reference_by_name(&result, "obj.method()")
            .expect("Should find obj.method() reference");

        // Should resolve to the method definition
        match &reference.target {
            ReferenceTarget::Resolved(target) => match target {
                crate::python::types::PythonTargetResolution::Definition(def_info) => {
                    assert_eq!(def_info.name, "method".to_string());
                }
                _ => panic!("Expected Definition target"),
            },
            _ => panic!("Expected resolved reference"),
        }

        Ok(())
    }

    #[test]
    fn test_unresolved_reference() -> crate::Result<()> {
        let code = r#"
undefined_function()
"#;
        let result = analyze_python_code(code)?;

        let reference = get_reference_by_name(&result, "undefined_function()")
            .expect("Should find undefined_function() reference");

        // Should be unresolved
        match &reference.target {
            ReferenceTarget::Unresolved() => {}
            _ => panic!("Expected unresolved reference"),
        }

        Ok(())
    }

    #[test]
    fn test_imported_function_reference() -> crate::Result<()> {
        let code = r#"
from math import sqrt
sqrt()
"#;
        let result = analyze_python_code(code)?;

        let reference =
            get_reference_by_name(&result, "sqrt()").expect("Should find sqrt() reference");

        // Should resolve to imported symbol
        match &reference.target {
            ReferenceTarget::Resolved(target) => match target {
                crate::python::types::PythonTargetResolution::ImportedSymbol(import_info) => {
                    assert!(import_info.identifier.as_ref().unwrap().name == "sqrt");
                }
                _ => panic!("Expected ImportedSymbol target"),
            },
            _ => panic!("Expected resolved reference"),
        }

        Ok(())
    }

    #[test]
    fn test_aliased_import_reference() -> crate::Result<()> {
        let code = r#"
import numpy as np
np.array()
"#;
        let result = analyze_python_code(code)?;

        // This should result in a partial resolution since we can't resolve beyond the module
        let reference =
            get_reference_by_name(&result, "np.array()").expect("Should find np.array() reference");

        match &reference.target {
            ReferenceTarget::Resolved(target) => {
                match target {
                    crate::python::types::PythonTargetResolution::PartialResolution(partial) => {
                        assert_eq!(partial.symbol_chain.as_str(), "np.array()");
                        // The partial resolution should point to the import
                        match *partial.target {
                            crate::python::types::PythonTargetResolution::ImportedSymbol(_) => {}
                            _ => panic!("Expected ImportedSymbol in partial resolution"),
                        }
                    }
                    _ => panic!("Expected PartialResolution"),
                }
            }
            _ => panic!("Expected resolved reference"),
        }

        Ok(())
    }

    #[test]
    fn test_nested_function_scope() -> crate::Result<()> {
        let code = r#"
def outer():
    def inner():
        pass
    inner()

outer()
"#;
        let result = analyze_python_code(code)?;

        // Both function calls should be resolved
        let outer_ref =
            get_reference_by_name(&result, "outer()").expect("Should find outer() reference");
        let inner_ref =
            get_reference_by_name(&result, "inner()").expect("Should find inner() reference");

        match &outer_ref.target {
            ReferenceTarget::Resolved(_) => {}
            _ => panic!("outer() should be resolved"),
        }

        match &inner_ref.target {
            ReferenceTarget::Resolved(_) => {}
            _ => panic!("inner() should be resolved"),
        }

        Ok(())
    }

    #[test]
    fn test_class_method_types() -> crate::Result<()> {
        let code = r#"
class MyClass:
    def instance_method(self):
        pass
    
    @classmethod
    def class_method(cls):
        pass
    
    @staticmethod
    def static_method():
        pass

obj = MyClass()
obj.instance_method()
MyClass.class_method()
MyClass.static_method()
"#;
        let result = analyze_python_code(code)?;

        // All method calls should be resolved
        let instance_ref = get_reference_by_name(&result, "obj.instance_method()")
            .expect("Should find instance method reference");
        let class_ref = get_reference_by_name(&result, "MyClass.class_method()")
            .expect("Should find class method reference");
        let static_ref = get_reference_by_name(&result, "MyClass.static_method()")
            .expect("Should find static method reference");

        for reference in [instance_ref, class_ref, static_ref] {
            match &reference.target {
                ReferenceTarget::Resolved(_) => {}
                _ => panic!("Method reference should be resolved"),
            }
        }

        Ok(())
    }

    #[test]
    fn test_lambda_reference() -> crate::Result<()> {
        let code = r#"
my_lambda = lambda x: x * 2
my_lambda()
"#;
        let result = analyze_python_code(code)?;

        let reference = get_reference_by_name(&result, "my_lambda()")
            .expect("Should find my_lambda() reference");

        match &reference.target {
            ReferenceTarget::Resolved(target) => {
                match target {
                    crate::python::types::PythonTargetResolution::Definition(def_info) => {
                        // Lambda functions get special names
                        assert_eq!(def_info.name, "my_lambda".to_string());
                    }
                    _ => panic!("Expected Definition target"),
                }
            }
            _ => panic!("Expected resolved reference"),
        }

        Ok(())
    }

    #[test]
    fn test_conditional_binding() -> crate::Result<()> {
        let code = r#"
def foo():
    pass

def bar():
    pass

if True:
    x = foo
else:
    x = bar

x()
"#;
        let result = analyze_python_code(code)?;

        let reference = get_reference_by_name(&result, "x()").expect("Should find x() reference");

        // Should be ambiguous since x could be either foo or bar
        match &reference.target {
            ReferenceTarget::Ambiguous(targets) => {
                assert_eq!(targets.len(), 2, "Should have 2 possible targets");
            }
            _ => panic!("Expected ambiguous reference"),
        }

        Ok(())
    }

    #[test]
    fn test_chained_attribute_access() -> crate::Result<()> {
        let code = r#"
class A:
    def method_a(self):
        return self

class B:
    def get_a(self):
        return A()

b = B()
a = b.get_a()
a.method_a()
"#;
        let result = analyze_python_code(code)?;

        // Both method calls should be found
        let get_a_ref =
            get_reference_by_name(&result, "b.get_a()").expect("Should find b.get_a() reference");
        let method_a_ref = get_reference_by_name(&result, "a.method_a()")
            .expect("Should find a.method_a() reference");

        match &get_a_ref.target {
            ReferenceTarget::Resolved(_) => {}
            _ => panic!("b.get_a() should be resolved"),
        }

        // a.method_a() might not resolve fully since we don't track return types
        // but it should at least be found as a reference
        assert!(method_a_ref.name == "a.method_a()");

        Ok(())
    }

    #[test]
    fn test_self_method_call() -> crate::Result<()> {
        let code = r#"
class MyClass:
    def method1(self):
        self.method2()
    
    def method2(self):
        pass
"#;
        let result = analyze_python_code(code)?;

        let reference = get_reference_by_name(&result, "self.method2()")
            .expect("Should find self.method2() reference");
        match &reference.target {
            ReferenceTarget::Resolved(target) => match target {
                crate::python::types::PythonTargetResolution::Definition(def_info) => {
                    assert_eq!(def_info.name, "method2".to_string());
                }
                _ => panic!("Expected Definition target"),
            },
            _ => panic!("Expected resolved reference"),
        }

        Ok(())
    }

    #[test]
    fn test_for_loop_variable() -> crate::Result<()> {
        let code = r#"
def process():
    pass

items = [1, 2, 3]
for item in items:
    process()
"#;
        let result = analyze_python_code(code)?;

        // The function call inside the loop should still resolve
        let reference =
            get_reference_by_name(&result, "process()").expect("Should find process() reference");

        match &reference.target {
            ReferenceTarget::Resolved(_) => {}
            _ => panic!("process() should be resolved"),
        }

        Ok(())
    }

    #[test]
    fn test_reassignment() -> crate::Result<()> {
        let code = r#"
def foo():
    pass

def bar():
    pass

x = foo
x = bar
x()
"#;
        let result = analyze_python_code(code)?;

        let reference = get_reference_by_name(&result, "x()").expect("Should find x() reference");

        // Should resolve to bar (the latest assignment)
        match &reference.target {
            ReferenceTarget::Resolved(target) => match target {
                crate::python::types::PythonTargetResolution::Definition(def_info) => {
                    assert_eq!(def_info.name, "bar".to_string());
                }
                _ => panic!("Expected Definition target"),
            },
            _ => panic!("Expected resolved reference"),
        }

        Ok(())
    }

    #[test]
    fn test_global_vs_local_scope() -> crate::Result<()> {
        let code = r#"
def global_func():
    pass

def outer():
    def global_func():  # Shadows the global
        pass
    global_func()

global_func()
"#;
        let result = analyze_python_code(code)?;

        // Both calls should be resolved (to different targets)
        let references: Vec<_> = result
            .references
            .iter()
            .filter(|r| r.name == "global_func()")
            .collect();

        assert_eq!(references.len(), 2, "Should find 2 global_func() calls");

        for reference in references {
            match &reference.target {
                ReferenceTarget::Resolved(_) => {}
                _ => panic!("global_func() should be resolved"),
            }
        }

        Ok(())
    }

    #[test]
    fn test_try_except_bindings() -> crate::Result<()> {
        let code = r#"
def foo():
    pass

def bar():
    pass

try:
    x = foo
except:
    x = bar

x()
"#;
        let result = analyze_python_code(code)?;

        let reference = get_reference_by_name(&result, "x()").expect("Should find x() reference");

        // Should be ambiguous since x could be either foo or bar
        match &reference.target {
            ReferenceTarget::Ambiguous(targets) => {
                assert_eq!(targets.len(), 2, "Should have 2 possible targets");
            }
            _ => panic!("Expected ambiguous reference"),
        }

        Ok(())
    }

    #[test]
    fn test_comprehension_scope() -> crate::Result<()> {
        let code = r#"
def process(x):
    pass

result = [process(i) for i in range(10)]
"#;
        let result = analyze_python_code(code)?;

        let reference =
            get_reference_by_name(&result, "process()").expect("Should find process(i) reference");
        println!("reference {reference:?}");
        match &reference.target {
            ReferenceTarget::Resolved(_) => {}
            _ => panic!("process(i) should be resolved"),
        }

        Ok(())
    }

    #[test]
    fn test_nested_class_reference() -> crate::Result<()> {
        let code = r#"
class Outer:
    class Inner:
        def inner_method(self):
            pass

obj = Outer.Inner()
obj.inner_method()
"#;
        let result = analyze_python_code(code)?;

        // The Outer.Inner() call should be found
        let constructor_ref = get_reference_by_name(&result, "Outer.Inner()");
        assert!(
            constructor_ref.is_some(),
            "Should find Outer.Inner() reference"
        );

        // The method call should be found
        let method_ref = get_reference_by_name(&result, "obj.inner_method()");
        assert!(
            method_ref.is_some(),
            "Should find obj.inner_method() reference"
        );

        Ok(())
    }

    #[test]
    fn test_decorator_reference() -> crate::Result<()> {
        let code = r#"
def my_decorator(func):
    return func

@my_decorator
def decorated():
    pass

decorated()
"#;
        let result = analyze_python_code(code)?;

        let reference = get_reference_by_name(&result, "decorated()")
            .expect("Should find decorated() reference");

        match &reference.target {
            ReferenceTarget::Resolved(target) => match target {
                crate::python::types::PythonTargetResolution::Definition(def_info) => {
                    assert_eq!(def_info.name, "decorated".to_string());
                }
                _ => panic!("Expected Definition target"),
            },
            _ => panic!("Expected resolved reference"),
        }

        Ok(())
    }

    #[test]
    fn test_multiple_imports_same_name() -> crate::Result<()> {
        let code = r#"
from module1 import func
from module2 import func  # Shadows the first import

func()
"#;
        let result = analyze_python_code(code)?;

        let reference =
            get_reference_by_name(&result, "func()").expect("Should find func() reference");

        // Should resolve to the second import (latest binding)
        match &reference.target {
            ReferenceTarget::Resolved(target) => {
                match target {
                    crate::python::types::PythonTargetResolution::ImportedSymbol(import_info) => {
                        // Should resolve to module2.func
                        assert!(import_info.import_path.contains("module2"));
                    }
                    _ => panic!("Expected ImportedSymbol target"),
                }
            }
            _ => panic!("Expected resolved reference"),
        }

        Ok(())
    }

    #[test]
    fn test_walrus_operator_reference() -> crate::Result<()> {
        let code = r#"
def get_value():
    return 42

if (x := get_value()):
    pass

get_value()
"#;
        let result = analyze_python_code(code)?;

        // Both calls to get_value() should be found and resolved
        let references: Vec<_> = result
            .references
            .iter()
            .filter(|r| r.name == "get_value()")
            .collect();

        assert_eq!(references.len(), 2, "Should find 2 get_value() calls");

        for reference in references {
            match &reference.target {
                ReferenceTarget::Resolved(_) => {}
                _ => panic!("get_value() should be resolved"),
            }
        }

        Ok(())
    }

    #[test]
    fn test_reference_count() -> crate::Result<()> {
        let code = r#"
def func1():
    pass

def func2():
    func1()
    func1()

func1()
func2()
"#;
        let result = analyze_python_code(code)?;

        // Should find 3 calls to func1() and 1 call to func2()
        let func1_refs: Vec<_> = result
            .references
            .iter()
            .filter(|r| r.name == "func1()")
            .collect();
        let func2_refs: Vec<_> = result
            .references
            .iter()
            .filter(|r| r.name == "func2()")
            .collect();

        assert_eq!(func1_refs.len(), 3, "Should find 3 func1() calls");
        assert_eq!(func2_refs.len(), 1, "Should find 1 func2() call");

        Ok(())
    }
}
