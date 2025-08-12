use crate::references;
use crate::typescript::references::lookup::ByteRangeSpatialIndex;
use crate::typescript::references::types::{
    ExpressionSymbolInfo, TypeScriptReferenceInfo, TypeScriptReferenceTarget,
    TypeScriptReferenceType, TypeScriptSymbol, TypeScriptSymbolType, TypeScriptTargetResolution,
};
use crate::typescript::references::types::{TypeScriptExpression, TypeScriptReferenceMetadata};
use crate::typescript::references::utils::{crawl_scope, expression_index, fold_expressions};
use crate::typescript::types::{
    TypeScriptDefinitionInfo, TypeScriptDefinitionType, TypeScriptImportedSymbolInfo,
};
use crate::utils::Range;

use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use std::collections::HashMap;
use std::collections::HashSet;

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
    _expression_index: &ByteRangeSpatialIndex<TypeScriptExpression>,
) -> Vec<Vec<TypeScriptExpression>> {
    let mut scope_groups = std::collections::HashMap::<
        String,
        (
            TypeScriptSymbol,
            Vec<TypeScriptExpression>,
            Vec<TypeScriptExpression>,
        ),
    >::new();

    // First pass: group expressions by scope and categorize as assignments or uses
    for expression in expressions {
        // Find the containing scope for this expression
        let expr_start = expression.range.byte_offset.0 as u64;
        let expr_end = expression.range.byte_offset.1 as u64;

        if let Some(containing_scope) = symbol_index.find_containing(expr_start, expr_end) {
            // Create a unique key for this scope based on its range and type
            let scope_key = format!(
                "{}:{}-{}",
                containing_scope.symbol_type() as u8,
                containing_scope.range().byte_offset.0,
                containing_scope.range().byte_offset.1
            );

            // Get or create the scope group
            let scope_group = scope_groups
                .entry(scope_key)
                .or_insert_with(|| (containing_scope.clone(), Vec::new(), Vec::new()));

            // Check if this expression is an assignment (creates new variables)
            let is_assignment = !expression.assigment_target_symbols.is_empty();

            if is_assignment {
                scope_group.1.push(expression.clone()); // assignments
            }

            // Check if this expression contains identifier references (uses existing variables)
            // Note: An expression can be both an assignment AND a use (e.g., y = x.connect())
            let has_identifier_use = expression.symbols.iter().any(|sym| {
                matches!(
                    sym.symbol_type,
                    TypeScriptSymbolType::Identifier
                        | TypeScriptSymbolType::Call
                        | TypeScriptSymbolType::MethodCall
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
    symbol_index: &ByteRangeSpatialIndex<TypeScriptSymbol>,
) -> Vec<TypeScriptReferenceInfo> {
    let mut references = vec![];

    // Step 1: Check if this expression is part of an assignment chain in the same scope
    // We look for patterns like: x = new Class(); y = x.foo();
    let all_expressions_in_containing_scope =
        get_expressions_in_containing_scope(expression, expression_index, symbol_index);
    let expression_chains = find_shared_scope_expressions(
        &all_expressions_in_containing_scope,
        symbol_index,
        expression_index,
    );
    // let target_symbols = resolve_target_symbols(expression, &expression_chains);
    // let resolved_exprs: HashMap<Range, TypeScriptExpression> = HashMap::new();
    let mut seen_assignments: HashSet<Range> = HashSet::new();
    println!("expression_chains: {:?}", expression_chains.len());

    if !expression_chains.is_empty() {
        // for chain in &expression_chains {
        //     let assignment = &chain[0];
        //     println!("assignment: {:?}", assignment.string);
        //     if seen_assignments.contains(&assignment.range) {
        //         continue;
        //     }
        //     seen_assignments.insert(assignment.range);
        //     let tracked_symbol = crawl_scope(assignment, symbol_index, |symbol, _parent, _expr| {
        //         if symbol.symbol_type() == TypeScriptSymbolType::Definition {
        //             if let Some(definition) = symbol.definition() {
        //                 // Heuristics here.
        //                 //
        //                 return false;
        //             }
        //         }
        //         true
        //     });
        //     break;
        // }
    } else {
        crawl_scope(expression, symbol_index, |symbol, _parent, _expr| {
            if symbol.symbol_type() == TypeScriptSymbolType::Definition {
                if let Some(definition) = symbol.definition() {
                    println!("definition: {:?}", definition.name);
                    if let Some(parent) = _parent {
                        println!("parent: {:?}", parent.range());
                    } else {
                        println!("no parent");
                    }
                    println!("expr: {:?}", _expr.string);
                    return false;
                }
            }
            true
        });
    }

    references
}

/// Extremely simple identifier resolution - just match by name in current scope
fn resolve_simple_identifier(
    symbol: &ExpressionSymbolInfo,
    expression: &TypeScriptExpression,
    symbol_index: &ByteRangeSpatialIndex<TypeScriptSymbol>,
) -> Option<TypeScriptDefinitionInfo> {
    // Use crawl_scope to find a definition with the same name
    let target_symbol = crawl_scope(expression, symbol_index, |scope_symbol, _parent, _expr| {
        if scope_symbol.symbol_type() == TypeScriptSymbolType::Definition {
            if let Some(definition) = scope_symbol.definition() {
                // Simple name matching
                if definition.name == symbol.name {
                    return false; // Found it, stop searching
                }
            }
        }
        true // Continue searching
    });

    // Return the definition if we found one
    if target_symbol != TypeScriptSymbol::Unknown {
        target_symbol.definition().cloned()
    } else {
        None
    }
}

/// Get all expressions that are in the same containing scope as the given expression
fn get_expressions_in_containing_scope(
    expression: &TypeScriptExpression,
    expression_index: &ByteRangeSpatialIndex<TypeScriptExpression>,
    symbol_index: &ByteRangeSpatialIndex<TypeScriptSymbol>,
) -> Vec<TypeScriptExpression> {
    let expr_start = expression.range.byte_offset.0 as u64;
    let expr_end = expression.range.byte_offset.1 as u64;

    // Find the containing scope for this expression
    if let Some(containing_scope) = symbol_index.find_containing(expr_start, expr_end) {
        let scope_start = containing_scope.range().byte_offset.0 as u64;
        let scope_end = containing_scope.range().byte_offset.1 as u64;

        // Find all expressions within this scope
        expression_index
            .find_contained(scope_start, scope_end)
            .into_iter()
            .cloned()
            .collect()
    } else {
        vec![]
    }
}

pub struct References {
    pub unresolved: Vec<TypeScriptReferenceInfo>,
    pub partially_resolved: Vec<TypeScriptReferenceInfo>,
    pub resolved: Vec<TypeScriptReferenceInfo>,
}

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
    let mut resolved_references: Vec<TypeScriptReferenceInfo> = vec![];
    let partially_resolved_references: Vec<TypeScriptReferenceInfo> = vec![];

    let mut symbol_table_exprs: HashMap<Range, Vec<ExpressionSymbolInfo>> = HashMap::new();
    for expression in &expressions {
        for symbol in &expression.symbols {
            match symbol.symbol_type {
                TypeScriptSymbolType::MethodCall
                | TypeScriptSymbolType::Call
                | TypeScriptSymbolType::ConstructorCall => {
                    symbol_table_exprs
                        .entry(expression.range)
                        .or_default()
                        .push(symbol.clone());
                }
                _ => {}
            }
        }
    }

    let mut expr_to_range = HashMap::new();
    for expression in &expressions {
        expr_to_range.insert(expression.range, expression);
    }

    for expr in &expressions {
        if let Some(reference) = resolve_simple_call(expr, &_symbol_scope_index, &_symbol_table) {
            resolved_references.push(reference);
        }
        println!("--------------------------------");
    }

    for r in &resolved_references {
        println!("resolved reference: {:?}", r.name);
    }

    // for expr in &expressions {
    //     find_references(expr, &_expression_scope_index, &_symbol_scope_index);
    // }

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

fn resolve_simple_call(
    expression: &TypeScriptExpression,
    symbol_index: &ByteRangeSpatialIndex<TypeScriptSymbol>,
    symbol_table: &HashMap<String, Vec<TypeScriptSymbol>>,
) -> Option<TypeScriptReferenceInfo> {
    let head = expression.symbols.first();
    if let Some(head) = head {
        if head.symbol_type == TypeScriptSymbolType::Call {
            println!("expression with head Call: {:?}", expression.string);
            let symbols = symbol_table.get(&head.name);
            if let Some(symbols) = symbols {
                if symbols.len() == 1 {
                    let symbol = &symbols[0];
                    println!("symbol: {:?}", symbol.name());
                    let symbol_start = symbol.range().byte_offset.0 as u64;
                    let symbol_end = symbol.range().byte_offset.1 as u64;
                    let is_global_scope = symbol_index
                        .find_containing(symbol_start, symbol_end)
                        .is_none();
                    if is_global_scope {
                        println!("is global scope");
                        match symbol.symbol_type() {
                            TypeScriptSymbolType::Definition => {
                                if let Some(definition) = symbol.definition() {
                                    return Some(TypeScriptReferenceInfo::new(
                                        head.name.clone(),
                                        head.range,
                                        references::ReferenceTarget::Resolved(TypeScriptTargetResolution::Definition(definition.clone())),
                                        TypeScriptReferenceType::FunctionCall,
                                        None,
                                        None,
                                    ));
                                }
                            }
                            TypeScriptSymbolType::Import => {
                                if let Some(import) = symbol.import() {
                                    return Some(TypeScriptReferenceInfo::new(
                                        head.name.clone(),
                                        head.range,
                                        references::ReferenceTarget::Resolved(TypeScriptTargetResolution::ImportedSymbol(import.clone())),
                                        TypeScriptReferenceType::FunctionCall,
                                        None,
                                        None,
                                    ));
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    None
}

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
            println!(
                "    Assignment targets: {:?}",
                expr.assigment_target_symbols
                    .iter()
                    .map(|s| &s.name)
                    .collect::<Vec<_>>()
            );
            println!(
                "    Symbols: {:?}",
                expr.symbols.iter().map(|s| &s.name).collect::<Vec<_>>()
            );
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

        let expression_chains =
            find_shared_scope_expressions(&expressions, &symbol_index, &expression_index);

        println!("Found {} expression chains", expression_chains.len());
        for (i, chain) in expression_chains.iter().enumerate() {
            println!("Chain {}:", i);
            for (j, expr) in chain.iter().enumerate() {
                let head = expr.symbols.first().unwrap();
                println!("  [{}]: {}", j, head.name);
            }
        }

        // Should find at least one expression chain
        assert!(
            !expression_chains.is_empty(),
            "Should find at least one expression chain"
        );

        // Verify that we found meaningful chains (each chain should have at least 2 expressions)
        let first_chain = &expression_chains[0];
        assert!(
            first_chain.len() >= 2,
            "Each chain should have at least 2 expressions (assignment + use)"
        );

        // Check that the first expression in each chain is an assignment
        assert!(
            !first_chain[0].assigment_target_symbols.is_empty(),
            "First expression in chain should be an assignment"
        );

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
        assert!(
            !shared_names.is_empty(),
            "Should have shared variable names between assignment and use in chain"
        );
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
            println!(
                "    Assignment targets: {:?}",
                expr.assigment_target_symbols
                    .iter()
                    .map(|s| &s.name)
                    .collect::<Vec<_>>()
            );
            println!(
                "    Symbols: {:?}",
                expr.symbols.iter().map(|s| &s.name).collect::<Vec<_>>()
            );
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

        let expression_chains =
            find_shared_scope_expressions(&expressions, &symbol_index, &expression_index);

        println!("Found {} expression chains", expression_chains.len());
        for (i, chain) in expression_chains.iter().enumerate() {
            println!("Chain {}:", i);
            for (j, expr) in chain.iter().enumerate() {
                if j == 0 {
                    println!(
                        "  [{}] Assignment: {} (targets: {:?})",
                        j,
                        expr.string,
                        expr.assigment_target_symbols
                            .iter()
                            .map(|s| &s.name)
                            .collect::<Vec<_>>()
                    );
                } else {
                    println!(
                        "  [{}] Use: {} (symbols: {:?})",
                        j,
                        expr.string,
                        expr.symbols.iter().map(|s| &s.name).collect::<Vec<_>>()
                    );
                }
            }
        }

        // Should find at least one expression chain
        assert!(
            !expression_chains.is_empty(),
            "Should find at least one expression chain"
        );

        // Verify that we found meaningful chains (each chain should have at least 2 expressions)
        assert!(
            expression_chains.iter().all(|chain| chain.len() >= 2),
            "Each chain should have at least 2 expressions (assignment + use)"
        );

        // Collect all chains that contain database-related expressions
        let db_chains: Vec<_> = expression_chains
            .iter()
            .filter(|chain| {
                chain.iter().any(|expr| {
                    expr.string.contains("DatabaseConnection") || expr.string.contains("x.")
                })
            })
            .collect();

        println!("Found {} database-related chains", db_chains.len());
        assert!(
            !db_chains.is_empty(),
            "Should find database-related expression chains"
        );

        // Check for specific expected patterns in the database chains
        let has_class_instantiation = db_chains
            .iter()
            .any(|chain| chain[0].string.contains("new DatabaseConnection"));

        let has_method_calls = db_chains.iter().any(|chain| {
            chain.iter().skip(1).any(|expr| {
                expr.string.contains("x.connect") || expr.string.contains("x.disconnect")
            })
        });

        println!(
            "Has database class instantiation: {}",
            has_class_instantiation
        );
        println!("Has database method calls: {}", has_method_calls);

        // Verify we have the expected patterns
        assert!(
            has_class_instantiation,
            "Should have database class instantiation"
        );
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
            println!(
                "    Assignment targets: {:?}",
                expr.assigment_target_symbols
                    .iter()
                    .map(|s| &s.name)
                    .collect::<Vec<_>>()
            );
            println!(
                "    Symbols: {:?}",
                expr.symbols.iter().map(|s| &s.name).collect::<Vec<_>>()
            );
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

        let expression_chains =
            find_shared_scope_expressions(&expressions, &symbol_index, &expression_index);

        println!("Found {} expression chains", expression_chains.len());
        for (i, chain) in expression_chains.iter().enumerate() {
            println!("Chain {}:", i);
            for (j, expr) in chain.iter().enumerate() {
                if j == 0 {
                    println!(
                        "  [{}] Assignment: {} (targets: {:?})",
                        j,
                        expr.string,
                        expr.assigment_target_symbols
                            .iter()
                            .map(|s| &s.name)
                            .collect::<Vec<_>>()
                    );
                } else {
                    println!(
                        "  [{}] Use: {} (symbols: {:?})",
                        j,
                        expr.string,
                        expr.symbols.iter().map(|s| &s.name).collect::<Vec<_>>()
                    );
                }
            }
        }
    }
}
