
use crate::typescript::references::lookup::ByteRangeSpatialIndex;
use crate::typescript::references::types::{TypeScriptExpression, TypeScriptReferenceMetadata};
use crate::typescript::references::types::{
    TypeScriptReferenceInfo, TypeScriptReferenceTarget, TypeScriptReferenceType, TypeScriptSymbol,
    TypeScriptSymbolType, TypeScriptTargetResolution, ExpressionSymbolInfo,
};
use crate::typescript::references::utils::{expression_index, fold_expressions};
use crate::typescript::types::{
    TypeScriptDefinitionInfo, TypeScriptDefinitionType, TypeScriptImportedSymbolInfo,
};
use crate::utils::Range;

use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use std::collections::HashMap;

pub fn iter_ast(ast: &AstGrep<StrDoc<SupportLang>>, mut f: impl FnMut(&Node<StrDoc<SupportLang>>)) {
    let mut stack = vec![ast.root()];
    while let Some(node) = stack.pop() {
        f(&node);
        let children: Vec<_> = node.children().collect();
        for child in children.into_iter().rev() {
            stack.push(child);
        }
    }
}

/// Find expression chains within the same scope where variables are assigned and then used
/// Returns a vector of expression chains, where each chain starts with an assignment
/// and is followed by all uses of that variable in the same scope
/// For example: x = new DatabaseConnection(); x.connect(); x.disconnect()
/// Would yield: [x = new DatabaseConnection(), x.connect()] and [x = new DatabaseConnection(), x.disconnect()]
pub fn find_shared_scope_expressions(
    expressions: &[TypeScriptExpression], 
    symbol_index: &ByteRangeSpatialIndex<TypeScriptSymbol>, 
    _expression_index: &ByteRangeSpatialIndex<TypeScriptExpression>
) -> Vec<Vec<TypeScriptExpression>> {
    let mut scope_groups = std::collections::HashMap::<String, (TypeScriptSymbol, Vec<TypeScriptExpression>, Vec<TypeScriptExpression>)>::new();
    
    // First pass: group expressions by scope and categorize as assignments or uses
    for expression in expressions {
        // Find the containing scope for this expression
        let expr_start = expression.range.byte_offset.0 as u64;
        let expr_end = expression.range.byte_offset.1 as u64;
        
        if let Some(containing_scope) = symbol_index.find_containing(expr_start, expr_end) {
            // Create a unique key for this scope based on its range and type
            let scope_key = format!("{}:{}-{}", 
                containing_scope.symbol_type() as u8,
                containing_scope.range().byte_offset.0,
                containing_scope.range().byte_offset.1
            );
            
            // Get or create the scope group
            let scope_group = scope_groups.entry(scope_key).or_insert_with(|| {
                (containing_scope.clone(), Vec::new(), Vec::new())
            });
            
            // Check if this expression is an assignment (creates new variables)
            let is_assignment = !expression.assigment_target_symbols.is_empty();
            
            if is_assignment {
                scope_group.1.push(expression.clone()); // assignments
            }
            
            // Check if this expression contains identifier references (uses existing variables)
            // Note: An expression can be both an assignment AND a use (e.g., y = x.connect())
            let has_identifier_use = expression.symbols.iter().any(|sym| {
                matches!(sym.symbol_type, 
                    TypeScriptSymbolType::Identifier |
                    TypeScriptSymbolType::Call |
                    TypeScriptSymbolType::MethodCall
                )
            });
            
            if has_identifier_use {
                scope_group.2.push(expression.clone()); // uses
            }
        }
    }
    
    let mut expression_chains = Vec::new();
    
    // Second pass: build expression chains by linking assignments to their uses
    for (_, assignments, uses) in scope_groups.into_values() {
        if assignments.is_empty() || uses.is_empty() {
            continue;
        }
        
        // For each assignment, find all uses that reference the same variable
        for assignment in &assignments {
            let assignment_target_names: std::collections::HashSet<String> = assignment
                .assigment_target_symbols
                .iter()
                .map(|sym| sym.name.clone())
                .collect();
            
            // Find all uses that reference any of the assignment target names
            for use_expr in &uses {
                let use_names: std::collections::HashSet<String> = use_expr
                    .symbols
                    .iter()
                    .map(|sym| sym.name.clone())
                    .collect();
                
                // If this use references any of the assignment targets, create a chain
                if !assignment_target_names.is_disjoint(&use_names) {
                    let mut chain = Vec::new();
                    chain.push(assignment.clone());
                    chain.push(use_expr.clone());
                    expression_chains.push(chain);
                }
            }
        }
    }
    
    expression_chains
}

pub fn find_references(
    expression: &TypeScriptExpression, 
    expression_index: &ByteRangeSpatialIndex<TypeScriptExpression>, 
    symbol_index: &ByteRangeSpatialIndex<TypeScriptSymbol>
) -> Vec<TypeScriptReferenceInfo> {
    let mut references = vec![];
    
    if LOG_RESOLUTION {
        println!("DEBUG: Processing expression: '{}' with {} symbols", 
                expression.string, expression.symbols.len());
        for (i, sym) in expression.symbols.iter().enumerate() {
            println!("  Symbol {}: '{}' (type: {:?})", i, sym.name, sym.symbol_type);
        }
    }
    
    // Step 1: Check if this expression is part of an assignment chain in the same scope
    // We look for patterns like: x = new Class(); y = x.foo();
    let all_expressions_in_containing_scope = get_expressions_in_containing_scope(expression, expression_index, symbol_index);
    let expression_chains = find_shared_scope_expressions(&all_expressions_in_containing_scope, symbol_index, expression_index);
    
    if LOG_RESOLUTION && !expression_chains.is_empty() {
        println!("  Found {} expression chains", expression_chains.len());
    }

    for (i, chain) in expression_chains.iter().enumerate() {
        println!("  Expression chain {}:", i);
        for (j, expr) in chain.iter().enumerate() {
            println!("    [{}]: {}", j, expr.string);
        }
    }
    
    let target_symbols = resolve_target_symbols(expression, &expression_chains);
    
    if LOG_RESOLUTION {
        println!("  Target symbols: {:?}", target_symbols);
    }
    
    // If no target symbols were identified (e.g., all built-in methods), but the expression 
    // contains calls that might be of interest, create an unresolved reference
    if target_symbols.is_empty() {
        // Check if this expression contains any calls at all
        let has_calls = expression.symbols.iter().any(|sym| {
            matches!(sym.symbol_type, 
                TypeScriptSymbolType::Call | 
                TypeScriptSymbolType::MethodCall | 
                TypeScriptSymbolType::ConstructorCall
            )
        });
        
        if has_calls {
            // Create an unresolved reference for the whole expression
            let unresolved_reference = TypeScriptReferenceInfo {
                name: expression.string.clone(),
                range: expression.range,
                reference_type: determine_reference_type(expression),
                target: TypeScriptReferenceTarget::Unresolved(),
                metadata: extract_reference_metadata(expression),
                scope: None,
            };
            
            if LOG_RESOLUTION {
                println!("  Created unresolved reference for expression with no targets: '{}'", expression.string);
            }
            references.push(unresolved_reference);
        }
        
        return references;
    }
    
    // Step 2: For each target symbol, traverse up the scope hierarchy to find matching definitions
    for target_symbol in target_symbols {
        let matches = traverse_scopes_for_symbol(&target_symbol, expression, symbol_index);
        
        if matches.is_empty() {
            // Create an unresolved reference
            let unresolved_reference = TypeScriptReferenceInfo {
                name: target_symbol.clone(),
                range: expression.range,
                reference_type: determine_reference_type(expression),
                target: TypeScriptReferenceTarget::Unresolved(),
                metadata: extract_reference_metadata(expression),
                scope: None, // TODO: Extract scope FQN from expression context
            };
            
            if LOG_RESOLUTION {
                println!("  Created unresolved reference for target '{}'", target_symbol);
            }
            references.push(unresolved_reference);
        } else if matches.len() == 1 {
            // Single resolved reference
            if LOG_RESOLUTION {
                println!("  Found single reference for target '{}': {:?}", target_symbol, matches[0].reference_type);
            }
            references.push(matches[0].clone());
        } else {
            // Ambiguous reference - multiple possible targets
            let match_count = matches.len();
            let ambiguous_reference = TypeScriptReferenceInfo {
                name: target_symbol.clone(),
                range: expression.range,
                reference_type: determine_reference_type(expression),
                target: TypeScriptReferenceTarget::Ambiguous(
                    matches.into_iter().map(|m| {
                        match m.target {
                            TypeScriptReferenceTarget::Resolved(resolution) => resolution,
                            _ => TypeScriptTargetResolution::PartialResolution(expression.clone())
                        }
                    }).collect()
                ),
                metadata: extract_reference_metadata(expression),
                scope: None, // TODO: Extract scope FQN from expression context
            };
            
            if LOG_RESOLUTION {
                println!("  Created ambiguous reference for target '{}' with {} matches", target_symbol, match_count);
            }
            references.push(ambiguous_reference);
        }
    }
    
    references
}

/// Get all expressions that are in the same containing scope as the given expression
fn get_expressions_in_containing_scope(
    expression: &TypeScriptExpression,
    expression_index: &ByteRangeSpatialIndex<TypeScriptExpression>,
    symbol_index: &ByteRangeSpatialIndex<TypeScriptSymbol>
) -> Vec<TypeScriptExpression> {
    let expr_start = expression.range.byte_offset.0 as u64;
    let expr_end = expression.range.byte_offset.1 as u64;
    
    // Find the containing scope for this expression
    if let Some(containing_scope) = symbol_index.find_containing(expr_start, expr_end) {
        let scope_start = containing_scope.range().byte_offset.0 as u64;
        let scope_end = containing_scope.range().byte_offset.1 as u64;
        
        // Find all expressions within this scope
        expression_index.find_contained(scope_start, scope_end)
            .into_iter()
            .cloned()
            .collect()
    } else {
        // If no containing scope, just return the expression itself
        vec![expression.clone()]
    }
}

/// Resolve the target symbols we need to look for based on assignment chains
fn resolve_target_symbols(
    expression: &TypeScriptExpression,
    expression_chains: &[Vec<TypeScriptExpression>]
) -> Vec<String> {
    let mut target_symbols = Vec::new();
    
    // Built-in JavaScript/TypeScript objects and methods that we should skip
    let builtin_objects = [
        "Date", "Math", "JSON", "Object", "Array", "String", "Number", "Boolean",
        "Promise", "setTimeout", "setInterval", "console", "Error", "Map", "Set"
    ];
    
    let builtin_methods = [
        "now", "random", "min", "max", "floor", "ceil", "round", "abs", "pow",
        "toString", "valueOf", "substr", "substring", "slice", "replace", "test",
        "stringify", "parse", "log", "error", "warn", "info", "get", "set", "delete",
        "then", "catch", "resolve", "reject"
    ];
    
    // Extract the primary symbol names from the expression
    let expression_symbol_names: std::collections::HashSet<String> = expression.symbols
        .iter()
        .map(|sym| sym.name.clone())
        .collect();
    
    // TODO: The expression chains analysis could be used to enhance symbol resolution
    // For now, we'll use direct symbol resolution as it's more reliable
    // This prevents compound names like "delay.calculateExponentialBackoff" which are incorrect
    
    // In the future, we could use the expression chains to follow variable assignments
    // and resolve through the chains, but simpler is better for now.

    println!("expression_symbol_names: {:?}", expression_symbol_names);
    println!("expression_chains count: {}", expression_chains.len());
    
    // If no assignment chain found, use the expression symbols directly but filter built-ins
    if target_symbols.is_empty() {
        // Handle different types of expressions
        for symbol in expression.symbols.iter() {
            match symbol.symbol_type {
                TypeScriptSymbolType::Call => {
                    // Only include user-defined functions, not built-ins
                    if !builtin_methods.contains(&symbol.name.as_str()) && !builtin_objects.contains(&symbol.name.as_str()) {
                        target_symbols.push(symbol.name.clone());
                    }
                }
                TypeScriptSymbolType::MethodCall => {
                    // For method calls, only add the method name itself
                    // Don't add intermediate property accesses as separate references
                    if !builtin_methods.contains(&symbol.name.as_str()) {
                        target_symbols.push(symbol.name.clone());
                    }
                }
                TypeScriptSymbolType::ConstructorCall => {
                    // Only include user-defined constructors
                    if !builtin_objects.contains(&symbol.name.as_str()) {
                        target_symbols.push(symbol.name.clone());
                    }
                }
                // Don't create references for intermediate property accesses or method call sources
                // Only create references for actual calls (handled above)
                _ => {}
            }
        }
    }
    
    // Remove duplicates while preserving order
    let mut unique_targets = Vec::new();
    for target in target_symbols {
        if !unique_targets.contains(&target) {
            unique_targets.push(target);
        }
    }
    
    unique_targets
}

/// Traverse up the scope hierarchy to find matching symbol definitions
/// Returns a list of all possible matches - for ambiguous references, multiple matches
/// For unresolved references, returns empty list
fn traverse_scopes_for_symbol(
    target_symbol: &str,
    expression: &TypeScriptExpression,
    symbol_index: &ByteRangeSpatialIndex<TypeScriptSymbol>
) -> Vec<TypeScriptReferenceInfo> {
    let expr_start = expression.range.byte_offset.0 as u64;
    let expr_end = expression.range.byte_offset.1 as u64;
    let mut matches = Vec::new();
    
    if LOG_RESOLUTION {
        println!("    Traversing scopes for target: '{}'", target_symbol);
    }
    
    // First, check all symbols in the entire file (not just in containing scopes)
    // This handles global function declarations like generateUniqueId, validateEmail, etc.
    let all_symbols = symbol_index.find_contained(0, u64::MAX);
    
    if LOG_RESOLUTION {
        println!("    Found {} total symbols in file", all_symbols.len());
    }
    
    for symbol in &all_symbols {
        if let Some(symbol_name) = symbol.name() {
            if LOG_RESOLUTION && symbol_name.contains(target_symbol) {
                println!("    Checking symbol '{}' for target '{}'", symbol_name, target_symbol);
            }
            
            // Check if names match
            if symbol_name == target_symbol {
                if let Some(reference_info) = create_reference_info(symbol, expression, target_symbol) {
                    if LOG_RESOLUTION {
                        println!("    ✓ Found direct match for '{}'", target_symbol);
                    }
                    matches.push(reference_info);
                }
            }
        }
    }
    
    // Then traverse up the scope hierarchy for more complex cases
    let mut current_scope_opt = symbol_index.find_containing(expr_start, expr_end);
    let mut scope_level = 0;
    
    while let Some(current_scope) = current_scope_opt {
        if LOG_RESOLUTION {
            println!("    Checking scope level {}: {:?}", scope_level, current_scope.name());
        }
        
        // Check all symbols contained in this scope
        let scope_start = current_scope.range().byte_offset.0 as u64;
        let scope_end = current_scope.range().byte_offset.1 as u64;
        
        let contained_symbols = symbol_index.find_contained(scope_start, scope_end);
        
        if LOG_RESOLUTION {
            println!("      Found {} symbols in this scope", contained_symbols.len());
        }
        
        for symbol in contained_symbols {
            if let Some(symbol_name) = symbol.name() {
                // Check if names match and symbol types are compatible
                if symbol_name == target_symbol || target_symbol.contains(&symbol_name) {
                    if let Some(reference_info) = create_reference_info(symbol, expression, target_symbol) {
                        // Check if we already found this exact match
                        if !matches.iter().any(|m| {
                            match (&m.target, &reference_info.target) {
                                (TypeScriptReferenceTarget::Resolved(TypeScriptTargetResolution::Definition(d1)),
                                 TypeScriptReferenceTarget::Resolved(TypeScriptTargetResolution::Definition(d2))) => {
                                    d1.range == d2.range
                                }
                                _ => false
                            }
                        }) {
                            if LOG_RESOLUTION {
                                println!("    ✓ Found scoped match for '{}'", target_symbol);
                            }
                            matches.push(reference_info);
                        }
                    }
                }
            }
        }
        
        // Move to the parent scope
        current_scope_opt = symbol_index.find_containing(scope_start, scope_end);
        scope_level += 1;
        
        // Prevent infinite loops
        if scope_level > 10 {
            break;
        }
    }
    
    if LOG_RESOLUTION {
        if matches.is_empty() {
            println!("    ✗ No match found for '{}'", target_symbol);
        } else {
            println!("    ✓ Found {} matches for '{}'", matches.len(), target_symbol);
        }
    }
    
    matches
}

/// Create a TypeScriptReferenceInfo from a matched symbol
fn create_reference_info(
    symbol: &TypeScriptSymbol,
    expression: &TypeScriptExpression,
    target_symbol: &str
) -> Option<TypeScriptReferenceInfo> {
    match symbol {
        TypeScriptSymbol::Definition(def) => {
            // Check if this definition type is compatible with the expression
            let is_compatible = match def.definition_type {
                TypeScriptDefinitionType::Method => {
                    expression.symbols.iter().any(|s| matches!(s.symbol_type, TypeScriptSymbolType::MethodCall))
                }
                TypeScriptDefinitionType::Function => {
                    expression.symbols.iter().any(|s| matches!(s.symbol_type, TypeScriptSymbolType::Call))
                }
                TypeScriptDefinitionType::Class => {
                    expression.symbols.iter().any(|s| matches!(s.symbol_type, TypeScriptSymbolType::ConstructorCall))
                }
                _ => true // Default to compatible for other types
            };
            
            if is_compatible {
                // Check for async compatibility if relevant
                let is_async_compatible = check_async_compatibility(expression, def);
                
                if is_async_compatible {
                    Some(TypeScriptReferenceInfo {
                        name: target_symbol.to_string(),
                        range: expression.range,
                        reference_type: determine_reference_type(expression),
                        target: TypeScriptReferenceTarget::Resolved(
                            TypeScriptTargetResolution::Definition(def.clone())
                        ),
                        metadata: extract_reference_metadata(expression),
                        scope: None, // TODO: Extract scope FQN from expression context
                    })
                } else {
                    None
                }
            } else {
                None
            }
        }
        _ => None // For now, only handle definitions
    }
}

/// Check if the async nature of the expression matches the definition
fn check_async_compatibility(_expression: &TypeScriptExpression, _def: &TypeScriptDefinitionInfo) -> bool {
    // For now, just return true. In a full implementation, you'd check:
    // 1. If the expression is awaited (has await)
    // 2. If the definition is async
    // 3. Match them appropriately
    true
}

/// Determine the reference type based on the expression
fn determine_reference_type(expression: &TypeScriptExpression) -> TypeScriptReferenceType {
    for symbol in &expression.symbols {
        match symbol.symbol_type {
            TypeScriptSymbolType::MethodCall => return TypeScriptReferenceType::MethodCall,
            TypeScriptSymbolType::Call => return TypeScriptReferenceType::FunctionCall,
            TypeScriptSymbolType::ConstructorCall => return TypeScriptReferenceType::ConstructorCall,
            TypeScriptSymbolType::Property => return TypeScriptReferenceType::PropertyAccess,
            _ => {}
        }
    }
    TypeScriptReferenceType::VariableReference
}

/// Extract metadata from the expression for the reference
fn extract_reference_metadata(expression: &TypeScriptExpression) -> Option<TypeScriptReferenceMetadata> {
    // Look for call metadata in the expression symbols
    for symbol in &expression.symbols {
        if let Some(metadata) = &symbol.metadata {
            return Some(metadata.clone());
        }
    }
    None
}

pub struct References {
    pub unresolved: Vec<TypeScriptReferenceInfo>,
    pub partially_resolved: Vec<TypeScriptReferenceInfo>,
    pub resolved: Vec<TypeScriptReferenceInfo>,
}

#[allow(dead_code)]
const LOG_RESOLUTION: bool = false;

/// Main entry point for resolving function call references in a TypeScript/JavaScript file
pub fn resolve_references<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
    definitions: &'a [TypeScriptDefinitionInfo],
    imports: &'a [TypeScriptImportedSymbolInfo],
) -> References {
    let mut symbols = vec![];

    for d in definitions {
        // println!("Definition: {d:?}");
        symbols.push((d.range, TypeScriptSymbol::Definition(d.clone())));
    }

    for i in imports {
        // println!("Import: {i:?}");
        symbols.push((i.range, TypeScriptSymbol::Import(i.clone())));
    }

    // Find all expressions in the AST first
    let mut expressions = vec![];
    iter_ast(ast, |node| {
        let expression = TypeScriptExpression::from_node(node);
        if expression.valid() {
            expressions.push(expression);
        }
    });
    let expressions = fold_expressions::<TypeScriptExpression>(&expressions);

    let _expression_scope_index = expression_index(&expressions);
    let _symbol_table = build_symbol_table(&symbols);
    let _symbol_scope_index = ByteRangeSpatialIndex::new(symbols.clone());
    let unresolved_references = vec![];
    let resolved_references: Vec<TypeScriptReferenceInfo> = vec![];
    let partially_resolved_references: Vec<TypeScriptReferenceInfo> = vec![];

    let mut symbol_table_exprs : HashMap<Range, Vec<ExpressionSymbolInfo>> = HashMap::new();
    for expression in &expressions {
        for symbol in &expression.symbols {
            match symbol.symbol_type {
                TypeScriptSymbolType::MethodCall | TypeScriptSymbolType::Call | TypeScriptSymbolType::ConstructorCall => {
                    symbol_table_exprs.entry(expression.range).or_default().push(symbol.clone());
                }
                _ => {}
            }
        }
    }

    let mut expr_to_range = HashMap::new();
    for expression in &expressions {
        expr_to_range.insert(expression.range, expression);
    }

    for (range, symbols) in &symbol_table_exprs {
        let expr = expr_to_range.get(range).unwrap();
        println!("expr: {:?}", expr.string);
        for symbol in symbols {
            println!("symbol_name: {:?}, symbol_type: {:?}", symbol.name, symbol.symbol_type);
        }
        println!("--------------------------------");
    }

    // for symbol in _symbol_table.keys() {
    //     println!("symbol: {:?}", symbol);
    //     for v in _symbol_table.get(symbol).unwrap() {
    //         println!("  value: {:?}", v);
    //     }
    // }

    // if LOG_RESOLUTION {
    //     println!("DEBUG: Found {} total expressions", expressions.len());
    //     println!("DEBUG: Found {} total symbols", &symbols.len());
        
    //     // Debug: Print all definitions found
    //     println!("DEBUG: Definitions found:");
    //     for (i, (_, symbol)) in symbols.iter().enumerate() {
    //         if let TypeScriptSymbol::Definition(def) = symbol {
    //             println!("  {}: '{}' ({:?}) at {:?}", i, def.name, def.definition_type, def.range);
    //         }
    //     }
    // }

    // for expression in &expressions {
    //     let references = find_references(expression, &expression_scope_index, &symbol_scope_index);
        
    //     if LOG_RESOLUTION && !references.is_empty() {
    //         println!("DEBUG: Expression '{}' found {} references", expression.string, references.len());
    //     }
        
    //     for r in &references {
    //         match r.target {
    //             TypeScriptReferenceTarget::Resolved(TypeScriptTargetResolution::Definition(_)) => {
    //                 resolved_references.push(r.clone());
    //             }
    //             TypeScriptReferenceTarget::Resolved(TypeScriptTargetResolution::ImportedSymbol(_)) => {
    //                 partially_resolved_references.push(r.clone());
    //             }
    //             TypeScriptReferenceTarget::Resolved(TypeScriptTargetResolution::PartialResolution(_)) => {
    //                 partially_resolved_references.push(r.clone());
    //             }
    //             TypeScriptReferenceTarget::Ambiguous(_) => {
    //                 // Ambiguous references go to partially resolved
    //                 partially_resolved_references.push(r.clone());
    //             }
    //             TypeScriptReferenceTarget::Unresolved() => {
    //                 unresolved_references.push(r.clone());
    //             }
    //         }
    //     }
    // }

    References {
        unresolved: unresolved_references,
        partially_resolved: partially_resolved_references,
        resolved: resolved_references,
    }
}

fn build_symbol_table(
    symbols: &Vec<(Range, TypeScriptSymbol)>,
) -> HashMap<String, Vec<TypeScriptSymbol>> {
    let mut symbol_table: HashMap<String, Vec<TypeScriptSymbol>> = HashMap::new();
    for (_range, symbol) in symbols {
        if symbol.symbol_type() == TypeScriptSymbolType::Reference {
            continue;
        }
        if let Some(name) = symbol.name() {
            symbol_table.entry(name).or_default().push(symbol.clone());
        }
    }
    symbol_table
}

// Removed unused debug helpers to keep the module lean

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::typescript::ast::parse_ast;
    use crate::typescript::definitions::find_definitions;

    fn print_references(references: &References) {
        println!("--------------------------------");
        for r in &references.unresolved {
            println!(
                "Unresolved reference: NAME({:?})[sl={}, el={}] (type={:?})",
                r.name, r.range.start.line, r.range.end.line, r.reference_type
            );
        }
        for r in &references.partially_resolved {
            println!(
                "Partially resolved reference: NAME({:?})[sl={}, el={}] (type={:?})",
                r.name, r.range.start.line, r.range.end.line, r.reference_type
            );
        }
        for r in &references.resolved {
            println!(
                "Resolved reference: NAME({:?})[sl={}, el={}] (type={:?})",
                r.name, r.range.start.line, r.range.end.line, r.reference_type
            );
        }
    }

    #[test]
    fn test_basic_global_function_resolution() {
        let code = r#"
        const { getRequest } = require("express");

        function globalFunction() {
            return "hello";
        }
        
        function anotherFunction() {
            return "world";
        }
        
        // This should resolve to the globalFunction above
        globalFunction();
        
        // This should resolve to anotherFunction above  
        anotherFunction();
        
        // This should not resolve (no definition)
        unknownFunction();
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();

        let (node_fqn_map, imports, _expressions) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        let references = resolve_references(&parse_result.ast, &definitions, &imports);
        print_references(&references);
    }

    #[test]
    fn test_scope_shadowing() {
        let code = r#"
        const { getRequest } = require("express");

        function globalFunction() {
            return "global";
        }
        
        function testShadowing() {
            function globalFunction() {
                return "local";
            }
            // This should resolve to the local function, not the global one
            globalFunction();
            unknownFunction();
        }

        testShadowing();
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();

        let (node_fqn_map, imports, _expressions) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        let references = resolve_references(&parse_result.ast, &definitions, &imports);
        print_references(&references);
    }

    #[test]
    fn test_complex_references() {
        let code = include_str!("../fixtures/typescript/references/complex.ts");
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();

        let (node_fqn_map, imports, _expressions) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        let references = resolve_references(&parse_result.ast, &definitions, &imports);
        print_references(&references);
    }

    #[test]
    fn test_require_import_filtering() {
        let code = r#"
            // These should be filtered out
            const fs = require('fs');
            const path = await import('path');
            const { readFile, writeFile } = require('fs/promises');
            
            // // These should be included
            console.log('test');
            someFunction();
            obj.method();
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let (node_fqn_map, imports, _expressions) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        let references = resolve_references(&parse_result.ast, &definitions, &imports);
        print_references(&references);
    }

    #[test]
    fn test_shared_scope_expressions() {
        let code = r#"
        function testScope() {
            x = foo();    // assignment (call expression)
            x();          // use (call expression)
            
            y = bar();    // assignment (call expression)
            console.log(y); // use (call expression)
            
            // Different scope
            function innerScope() {
                z = baz();  // assignment in different scope
                z();        // use in different scope
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let (node_fqn_map, imports, expressions) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        
        // Debug: print what expressions we found
        println!("Raw expressions found:");
        for expr in &expressions {
            println!("  Expression: {}", expr.string);
            println!("    Assignment targets: {:?}", expr.assigment_target_symbols.iter().map(|s| &s.name).collect::<Vec<_>>());
            println!("    Symbols: {:?}", expr.symbols.iter().map(|s| &s.name).collect::<Vec<_>>());
        }
        
        let mut symbols = vec![];
        for d in &definitions {
            symbols.push((d.range, TypeScriptSymbol::Definition(d.clone())));
        }
        for i in &imports {
            symbols.push((i.range, TypeScriptSymbol::Import(i.clone())));
        }
        
        // Debug: print what symbols we found
        println!("Symbols found:");
        for (range, symbol) in &symbols {
            println!("  Symbol: {:?} at {:?}", symbol.name(), range);
        }
        
        let expressions = fold_expressions::<TypeScriptExpression>(&expressions);
        let expression_index = expression_index(&expressions);
        let symbol_index = ByteRangeSpatialIndex::new(symbols);
        
        let expression_chains = find_shared_scope_expressions(&expressions, &symbol_index, &expression_index);
        
        println!("Found {} expression chains", expression_chains.len());
        for (i, chain) in expression_chains.iter().enumerate() {
            println!("Chain {}:", i);
            for (j, expr) in chain.iter().enumerate() {
                let head = expr.symbols.first().unwrap();
                println!("  [{}]: {}", j, head.name);
            }
        }
        
        // Should find at least one expression chain
        assert!(!expression_chains.is_empty(), "Should find at least one expression chain");
        
        // Verify that we found meaningful chains (each chain should have at least 2 expressions)
        let first_chain = &expression_chains[0];
        assert!(first_chain.len() >= 2, "Each chain should have at least 2 expressions (assignment + use)");
        
        // Check that the first expression in each chain is an assignment
        assert!(!first_chain[0].assigment_target_symbols.is_empty(), "First expression in chain should be an assignment");
        
        // Check that subsequent expressions use the assigned variable
        let assignment_target_names: std::collections::HashSet<String> = first_chain[0]
            .assigment_target_symbols
            .iter()
            .map(|sym| sym.name.clone())
            .collect();
            
        let use_names: std::collections::HashSet<String> = first_chain[1]
            .symbols
            .iter()
            .map(|sym| sym.name.clone())
            .collect();
            
        let shared_names: Vec<_> = assignment_target_names.intersection(&use_names).collect();
        println!("Shared variable names: {:?}", shared_names);
        assert!(!shared_names.is_empty(), "Should have shared variable names between assignment and use in chain");
    }

    #[test]
    fn test_shared_scope_class_and_property_access() {
        let code = r#"
        function processData() {
            // Class instantiation and method calls
            x = new DatabaseConnection();
            y = x.connect();        // x is used here
            x.disconnect();         // x is used again (no assignment)
            
            // Property access and method chaining
            config = getConfig();
            result = config.database.host;  // config is used here
            config.validate();      // config is used again (no assignment)
            
            // Array/object indexing and method calls
            z = obj[idx];
            zz = z.bar();          // z is used here
            z.cleanup();           // z is used again (no assignment)
            
            // Method chaining
            service = createService();
            data = service.getData().transform();  // service is used here
            service.reset();       // service is used again (no assignment)
            
            // Different scope to test isolation
            function innerProcess() {
                inner = new LocalService();
                output = inner.process();  // inner is used here
                inner.close();     // inner is used again (no assignment)
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let (node_fqn_map, imports, expressions) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        
        // Debug: print what expressions we found
        println!("Raw expressions found:");
        for expr in &expressions {
            println!("  Expression: {}", expr.string);
            println!("    Assignment targets: {:?}", expr.assigment_target_symbols.iter().map(|s| &s.name).collect::<Vec<_>>());
            println!("    Symbols: {:?}", expr.symbols.iter().map(|s| &s.name).collect::<Vec<_>>());
        }
        
        let mut symbols = vec![];
        for d in &definitions {
            symbols.push((d.range, TypeScriptSymbol::Definition(d.clone())));
        }
        for i in &imports {
            symbols.push((i.range, TypeScriptSymbol::Import(i.clone())));
        }
        
        let expressions = fold_expressions::<TypeScriptExpression>(&expressions);
        let expression_index = expression_index(&expressions);
        let symbol_index = ByteRangeSpatialIndex::new(symbols);
        
        let expression_chains = find_shared_scope_expressions(&expressions, &symbol_index, &expression_index);
        
        println!("Found {} expression chains", expression_chains.len());
        for (i, chain) in expression_chains.iter().enumerate() {
            println!("Chain {}:", i);
            for (j, expr) in chain.iter().enumerate() {
                if j == 0 {
                    println!("  [{}] Assignment: {} (targets: {:?})", j, expr.string, expr.assigment_target_symbols.iter().map(|s| &s.name).collect::<Vec<_>>());
                } else {
                    println!("  [{}] Use: {} (symbols: {:?})", j, expr.string, expr.symbols.iter().map(|s| &s.name).collect::<Vec<_>>());
                }
            }
        }
        
        // Should find at least one expression chain
        assert!(!expression_chains.is_empty(), "Should find at least one expression chain");
        
        // Verify that we found meaningful chains (each chain should have at least 2 expressions)
        assert!(expression_chains.iter().all(|chain| chain.len() >= 2), "Each chain should have at least 2 expressions (assignment + use)");
        
        // Collect all chains that contain database-related expressions
        let db_chains: Vec<_> = expression_chains.iter()
            .filter(|chain| {
                chain.iter().any(|expr| expr.string.contains("DatabaseConnection") || expr.string.contains("x."))
            })
            .collect();
        
        println!("Found {} database-related chains", db_chains.len());
        assert!(!db_chains.is_empty(), "Should find database-related expression chains");
        
        // Check for specific expected patterns in the database chains
        let has_class_instantiation = db_chains.iter().any(|chain| {
            chain[0].string.contains("new DatabaseConnection")
        });
        
        let has_method_calls = db_chains.iter().any(|chain| {
            chain.iter().skip(1).any(|expr| expr.string.contains("x.connect") || expr.string.contains("x.disconnect"))
        });
        
        println!("Has database class instantiation: {}", has_class_instantiation);
        println!("Has database method calls: {}", has_method_calls);
        
        // Verify we have the expected patterns
        assert!(has_class_instantiation, "Should have database class instantiation");
        assert!(has_method_calls, "Should have database method calls");
        
        // At minimum, we should detect some form of assignment and use patterns
        assert!(expression_chains.len() > 0, "Should have expression chains");
    }

    #[test]
    fn test_shared_scope_class_and_property_access_complex() {
        let code = include_str!("../fixtures/typescript/references/complex.ts");

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let (node_fqn_map, imports, expressions) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        
        // Debug: print what expressions we found
        println!("Raw expressions found:");
        for expr in &expressions {
            println!("  Expression: {}", expr.string);
            println!("    Assignment targets: {:?}", expr.assigment_target_symbols.iter().map(|s| &s.name).collect::<Vec<_>>());
            println!("    Symbols: {:?}", expr.symbols.iter().map(|s| &s.name).collect::<Vec<_>>());
        }
        
        let mut symbols = vec![];
        for d in &definitions {
            symbols.push((d.range, TypeScriptSymbol::Definition(d.clone())));
        }
        for i in &imports {
            symbols.push((i.range, TypeScriptSymbol::Import(i.clone())));
        }
        
        let expressions = fold_expressions::<TypeScriptExpression>(&expressions);
        let expression_index = expression_index(&expressions);
        let symbol_index = ByteRangeSpatialIndex::new(symbols);
        
        let expression_chains = find_shared_scope_expressions(&expressions, &symbol_index, &expression_index);
        
        println!("Found {} expression chains", expression_chains.len());
        for (i, chain) in expression_chains.iter().enumerate() {
            println!("Chain {}:", i);
            for (j, expr) in chain.iter().enumerate() {
                if j == 0 {
                    println!("  [{}] Assignment: {} (targets: {:?})", j, expr.string, expr.assigment_target_symbols.iter().map(|s| &s.name).collect::<Vec<_>>());
                } else {
                    println!("  [{}] Use: {} (symbols: {:?})", j, expr.string, expr.symbols.iter().map(|s| &s.name).collect::<Vec<_>>());
                }
            }
        }
        
    }
}
