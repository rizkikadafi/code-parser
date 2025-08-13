use crate::references;
use crate::typescript::references::lookup::ByteRangeSpatialIndex;
use crate::typescript::references::types::{
    ExpressionSymbolInfo, TypeScriptReferenceInfo, TypeScriptReferenceTarget,
    TypeScriptReferenceType, TypeScriptSymbol, TypeScriptSymbolType, TypeScriptTargetResolution,
};
use crate::typescript::references::types::{TypeScriptExpression, TypeScriptReferenceMetadata};
use crate::typescript::references::utils::{expression_index, find_shared_scope_expressions, fold_expressions, crawl_scope_enhanced, get_expressions_in_containing_scope};
use crate::typescript::types::{
    TypeScriptDefinitionInfo, TypeScriptDefinitionType, TypeScriptImportedSymbolInfo,
};
use crate::utils::Range;

use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep};
use ast_grep_language::SupportLang;
use std::collections::HashMap;
use std::collections::HashSet;


pub fn find_references(
    ast: &AstGrep<StrDoc<SupportLang>>,
    expression: &TypeScriptExpression,
    expression_index: &ByteRangeSpatialIndex<TypeScriptExpression>,
    symbol_index: &ByteRangeSpatialIndex<TypeScriptSymbol>,
    symbols: &Vec<(Range, TypeScriptSymbol)>,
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
    let mut seen_assignments: HashSet<Range> = HashSet::new();
    println!("expression_chains: {:?}", expression_chains.len());

    references
}

/// Main entry point for resolving function call references in a TypeScript/JavaScript file
pub fn resolve_references<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
    definitions: &'a [TypeScriptDefinitionInfo],
    imports: &'a [TypeScriptImportedSymbolInfo],
    expressions: &'a [TypeScriptExpression],
) -> Vec<TypeScriptReferenceInfo> {
    let mut symbols = vec![];

    for d in definitions {
        // println!("Definition: {d:?}");
        symbols.push((d.range, TypeScriptSymbol::Definition(d.clone())));
    }

    for i in imports {
        // println!("Import: {i:?}");
        symbols.push((i.range, TypeScriptSymbol::Import(i.clone())));
    }

    let _expression_scope_index = expression_index(&expressions);
    let symbol_lookup_table = build_lookup_table(&symbols);
    let symbol_scope_index = ByteRangeSpatialIndex::new(symbols.clone());

    let mut references = vec![];

    let mut exprs_to_remove = vec![];
    for expr in expressions {
        if let Some(reference) = resolve_simple_call(expr, &symbol_lookup_table) {
            references.push(reference);
            exprs_to_remove.push(expr.range);
        }
        // println!("--------------------------------");
    }
    // Remove expressions from the search space that we've already resolved
    let expressions: Vec<TypeScriptExpression> = expressions
        .iter()
        .filter(|expr| !exprs_to_remove.contains(&expr.range))
        .cloned()
        .collect();

    for expr in expressions {
        find_references(ast, &expr, &_expression_scope_index, &symbol_scope_index, &symbols);
    }

    references
}

fn build_lookup_table(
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

// NOTE: This does not handle shadowing
fn resolve_simple_call(
    expression: &TypeScriptExpression,
    symbol_table: &HashMap<String, Vec<TypeScriptSymbol>>,
) -> Option<TypeScriptReferenceInfo> {
    let head = expression.symbols.first();
    if let Some(head) = head {
        if head.symbol_type == TypeScriptSymbolType::Call {
            // println!("expression with head Call: {:?}", expression.string);
            let symbols = symbol_table.get(&head.name);
            if let Some(symbols) = symbols {
                if symbols.len() == 1 {
                    let symbol = &symbols[0];
                    match symbol.symbol_type() {
                        TypeScriptSymbolType::Definition => {
                            let definition = symbol.definition().unwrap();
                            return Some(TypeScriptReferenceInfo::new(
                                head.name.clone(),
                                head.range,
                                references::ReferenceTarget::Resolved(
                                    TypeScriptTargetResolution::Definition(
                                        definition.clone(),
                                    ),
                                ),
                                TypeScriptReferenceType::FunctionCall,
                                None,
                                None,
                            ));
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    None
}


/// Resolve a member access expression (e.g., this.getData()) to its target
pub fn resolve_member_access(
    expression: &TypeScriptExpression,
    symbol_index: &ByteRangeSpatialIndex<TypeScriptSymbol>,
) -> Option<TypeScriptSymbol> {
    // Look for method call patterns in the expression
    let method_calls: Vec<_> = expression.symbols.iter()
        .filter(|s| s.symbol_type == TypeScriptSymbolType::MethodCall)
        .collect();

    let _method_call_sources: Vec<_> = expression.symbols.iter()
        .filter(|s| s.symbol_type == TypeScriptSymbolType::MethodCallSource)
        .collect();
    
    // If we have method calls, try to resolve them
    if !method_calls.is_empty() {
        let method = method_calls[0];
        let method_name = method.name.clone();
        
        // Use enhanced scope crawling to find the containing class/object
        crawl_scope_enhanced(expression, symbol_index, |symbol, _parent, _expr, context, _expr_symbols| {
            // Look for class definitions that might contain this method
            if let TypeScriptSymbol::Definition(def) = symbol {
                if def.definition_type == TypeScriptDefinitionType::Class {
                    // Check if this class contains a method with the target name
                    if let Some(children) = context.get_scope_children(symbol) {
                        for child in children {
                            if let TypeScriptSymbol::Definition(child_def) = child {
                                if child_def.definition_type == TypeScriptDefinitionType::Method 
                                   && child_def.name == method_name {
                                    return false; // Found it, stop traversal
                                }
                            }
                        }
                    }
                }
            }
            true // Continue searching
        })
    } else {
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::typescript::ast::parse_ast;
    use crate::typescript::definitions::find_definitions;
    use crate::references::ReferenceTarget;

    fn print_references(references: &Vec<TypeScriptReferenceInfo>) {
        println!("--------------------------------");
        for r in references {
            match &r.target {
                ReferenceTarget::Resolved(_) => {
                    println!(
                        "Resolved reference: NAME({:?})[sl={}, el={}] (type={:?})",
                        r.name, r.range.start.line, r.range.end.line, r.reference_type
                    );
                }
                ReferenceTarget::Ambiguous(_) => {
                    println!(
                        "Partially resolved reference: NAME({:?})[sl={}, el={}] (type={:?})",
                        r.name, r.range.start.line, r.range.end.line, r.reference_type
                    );
                }
                ReferenceTarget::Unresolved() => {
                    println!(
                        "Unresolved reference: NAME({:?})[sl={}, el={}] (type={:?})",
                        r.name, r.range.start.line, r.range.end.line, r.reference_type
                    );
                }
            }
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

        let (node_fqn_map, imports, expressions) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        let references = resolve_references(&parse_result.ast, &definitions, &imports, &expressions);
        println!("references: {:?}", references.len());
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

        let (node_fqn_map, imports, expressions) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        let references = resolve_references(&parse_result.ast, &definitions, &imports, &expressions);
        println!("references: {:?}", references.len());
    }

    #[test]
    fn test_complex_references() {
        let code = include_str!("../fixtures/typescript/references/complex.ts");
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();

        let (node_fqn_map, imports, expressions) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        let references = resolve_references(&parse_result.ast, &definitions, &imports, &expressions);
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
        let (node_fqn_map, imports, expressions) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        let references = resolve_references(&parse_result.ast, &definitions, &imports, &expressions);
        println!("references: {:?}", references.len());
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
            z = x;
            z.connect();
            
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
    fn test_member_access_resolution() {
        use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
        use crate::typescript::ast::parse_ast;
        use crate::typescript::definitions::find_definitions;

        let code = r#"
        class EmailService {
            sendEmail(to, subject, body) {
                console.log('Sending email');
            }
        }
        
        class EmailNotificationHandler {
            constructor(emailService) {
                this.emailService = emailService;
            }
            
            doHandle(notification) {
                this.emailService.sendEmail(notification.to, notification.subject, notification.body);
            }
        }
        
        const handler = new EmailNotificationHandler(new EmailService());
        handler.doHandle({to: 'test@example.com', subject: 'Test', body: 'Test body'});
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let (node_fqn_map, imports, expressions) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);

        // Build symbol index
        let mut symbols = vec![];
        for d in &definitions {
            symbols.push((d.range, TypeScriptSymbol::Definition(d.clone())));
        }
        for i in &imports {
            symbols.push((i.range, TypeScriptSymbol::Import(i.clone())));
        }
        let symbol_index = ByteRangeSpatialIndex::new(symbols);

        // Test member access resolution
        for expression in &expressions {
            // Look for this.emailService.sendEmail expressions
            if expression.string.contains("this.emailService.sendEmail") {
                println!("Testing member access resolution for: {}", expression.string);
                
                let resolved = resolve_member_access(expression, &symbol_index);
                
                if let Some(resolved_symbol) = resolved {
                    println!("Resolved to: {}", resolved_symbol.name().unwrap_or_else(|| "unnamed".to_string()));
                    // Should resolve to a class or method definition
                    match resolved_symbol {
                        TypeScriptSymbol::Definition(def) => {
                            assert!(
                                def.definition_type == crate::typescript::types::TypeScriptDefinitionType::Class ||
                                def.definition_type == crate::typescript::types::TypeScriptDefinitionType::Method,
                                "Should resolve to a class or method definition"
                            );
                        }
                        _ => panic!("Should resolve to a definition"),
                    }
                } else {
                    println!("No resolution found");
                }
            }
        }
    }

    #[test]
    fn test_crawl_scope_with_this_method_calls() {
        use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
        use crate::typescript::ast::parse_ast;
        use crate::typescript::definitions::find_definitions;

        let code = r#"
        import { EventEmitter } from 'events';

        class NotificationProcessor extends EventEmitter {
            private handlerFactory: NotificationHandlerFactory;
            
            constructor(handlerFactory) {
                super();
                this.handlerFactory = handlerFactory;
                this.setupEventListeners();
            }
            
            processNotification(notification) {
                // Expression like this.getData() - we want to resolve getData to the containing class
                return this.handlerFactory.createHandler(notification.type);
            }
            
            setupEventListeners() {
                // Complex closure with this references
                this.on('notification:queue', (notification) => {
                    this.processNotification(notification)
                        .then(() => this.emit('notification:success', notification))
                        .catch(error => this.emit('notification:failed', notification, error.message));
                });
            }
            
            getData() {
                return this.handlerFactory.getAll();
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let (node_fqn_map, imports, expressions) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);

        // Build symbol index
        let mut symbols = vec![];
        for d in &definitions {
            symbols.push((d.range, TypeScriptSymbol::Definition(d.clone())));
        }
        for i in &imports {
            symbols.push((i.range, TypeScriptSymbol::Import(i.clone())));
        }
        let symbol_index = ByteRangeSpatialIndex::new(symbols);
        let expressions = fold_expressions::<TypeScriptExpression>(&expressions);
        println!("Testing enhanced crawl_scope with this.method() patterns:");
        
        // Find expressions that contain "this.processNotification" or similar patterns
        for expression in &expressions {
            if expression.string.contains("this.") && 
               expression.symbols.iter().any(|s| s.symbol_type == crate::typescript::references::types::TypeScriptSymbolType::MethodCall) {
                
                println!("\n=== Analyzing expression: {} ===", expression.string);
                
                // Use enhanced crawl_scope to understand the context
                let result = crawl_scope_enhanced(expression, &symbol_index, |symbol, parent, _expr, context, _expr_symbols| {
                    let symbol_name = symbol.name().unwrap_or_else(|| "unnamed".to_string());
                    let parent_name = parent.as_ref()
                        .map(|p| p.name().unwrap_or_else(|| "unnamed".to_string()))
                        .unwrap_or_else(|| "none".to_string());
                    
                    println!("  Scope: {} (parent: {})", symbol_name, parent_name);
                    
                    // Show the scope chain to understand containment
                    let scope_chain = context.get_scope_chain_for(symbol);
                    let chain_names: Vec<String> = scope_chain.iter()
                        .map(|s| s.name().unwrap_or_else(|| "unnamed".to_string()))
                        .collect();
                    println!("    Chain: {:?}", chain_names);
                    
                    // If this is a class, show its methods
                    if let TypeScriptSymbol::Definition(def) = symbol {
                        if def.definition_type == crate::typescript::types::TypeScriptDefinitionType::Class {
                            if let Some(children) = context.get_scope_children(symbol) {
                                let method_names: Vec<String> = children.iter()
                                    .filter_map(|child| {
                                        if let TypeScriptSymbol::Definition(child_def) = child {
                                            if child_def.definition_type == crate::typescript::types::TypeScriptDefinitionType::Method {
                                                Some(child_def.name.clone())
                                            } else { None }
                                        } else { None }
                                    })
                                    .collect();
                                
                                if !method_names.is_empty() {
                                    println!("    Available methods: {:?}", method_names);
                                    
                                    // Check if any method in the expression matches available methods
                                    for expr_symbol in &_expr.symbols {
                                        if expr_symbol.symbol_type == crate::typescript::references::types::TypeScriptSymbolType::MethodCall {
                                            if method_names.contains(&expr_symbol.name) {
                                                println!("    ✓ Method '{}' resolved to class '{}'", expr_symbol.name, symbol_name);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    
                    true // Continue traversal
                });
                
                if let Some(resolved) = result {
                    println!("  Final resolution: {}", resolved.name().unwrap_or_else(|| "unnamed".to_string()));
                }
            }
        }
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
