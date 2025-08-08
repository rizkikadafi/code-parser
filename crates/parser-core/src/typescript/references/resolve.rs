use crate::typescript::ast::typescript_fqn_to_string;
use crate::typescript::references::lookup::ByteRangeSpatialIndex;
use crate::typescript::references::types::TypeScriptExpression;
use crate::typescript::references::types::{
    TypeScriptReferenceInfo, TypeScriptReferenceTarget, TypeScriptReferenceType, TypeScriptSymbol,
    TypeScriptSymbolType, TypeScriptTargetResolution,
};
use crate::typescript::references::utils::{expression_index, fold_expressions};
use crate::typescript::types::{TypeScriptDefinitionInfo, TypeScriptImportedSymbolInfo};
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

// pub fn find_assignments(ast: &AstGrep<StrDoc<SupportLang>>) -> V{
//     let mut assignments = vec![];
//     iter_ast(ast, |node| {
//         let assignment = TypeScriptAssignment::from_node(&node);
//         if assignment.valid() {
//             assignments.push(assignment);
//         }
//     });
//     assignments
// }

pub fn find_references(expression: &TypeScriptExpression) -> Vec<TypeScriptReferenceInfo> {
    let mut references = vec![];

    // TODO: Do we really need this mapping??
    for symbol in &expression.symbols {
        // Convert TypeScriptSymbolType to TypeScriptReferenceType
        let reference_type = match symbol.symbol_type {
            TypeScriptSymbolType::Call => TypeScriptReferenceType::FunctionCall,
            TypeScriptSymbolType::MethodCall => TypeScriptReferenceType::MethodCall,
            TypeScriptSymbolType::ConstructorCall => TypeScriptReferenceType::ConstructorCall,
            TypeScriptSymbolType::Property => TypeScriptReferenceType::PropertyAccess,
            TypeScriptSymbolType::Identifier | TypeScriptSymbolType::MethodCallSource => {
                TypeScriptReferenceType::VariableReference
            }
            _ => continue,
        };

        // Create unresolved reference
        references.push(TypeScriptReferenceInfo::new(
            symbol.name.clone(),
            symbol.range,
            TypeScriptReferenceTarget::Unresolved(),
            reference_type,
            symbol.metadata.clone(),
        ));
    }

    references
}

pub struct References {
    pub unresolved: Vec<TypeScriptReferenceInfo>,
    pub partially_resolved: Vec<TypeScriptReferenceInfo>,
    pub resolved: Vec<TypeScriptReferenceInfo>,
}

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

    // // Get all references from all expressions
    let mut all_references = vec![];
    // for expression in &expressions {
    //     let references = find_references(expression);
    //     for r in references {
    //         symbols.push((r.range, TypeScriptSymbol::Reference(r.clone())));
    //         all_references.push(r);
    //     }
    // }

    let expression_scope_index = expression_index(&expressions);
    let symbol_table = build_symbol_table(&symbols);
    let symbol_scope_index = ByteRangeSpatialIndex::new(symbols);
    let mut unresolved_references = vec![];
    let mut resolved_references: Vec<TypeScriptReferenceInfo> = vec![];
    let mut partially_resolved_references: Vec<TypeScriptReferenceInfo> = vec![];

    // Basic resolution phase
    while let Some(r) = all_references.pop() {
        if let Some((target, num_matches)) = basic_resolve(&symbol_table, &r) {
            match &target {
                TypeScriptSymbol::Definition(def) => {
                    if LOG_RESOLUTION {
                        println!(
                            "Resolved definition: FQN({:?})[{}, {}] for reference: NAME({:?})[{}, {}]",
                            typescript_fqn_to_string(&def.fqn),
                            def.range.start.line,
                            def.range.end.line,
                            r.name,
                            r.range.start.line,
                            r.range.end.line,
                        );
                    }
                    if num_matches == 1 {
                        resolved_references.push(TypeScriptReferenceInfo::new(
                            r.name.clone(),
                            r.range,
                            TypeScriptReferenceTarget::Resolved(
                                TypeScriptTargetResolution::Definition(def.clone()),
                            ),
                            r.reference_type,
                            r.metadata,
                        ));
                    } else {
                        let targets = symbol_table.get(&r.name).unwrap();
                        let (start_byte, end_byte) =
                            (r.range.byte_offset.0 as u64, r.range.byte_offset.1 as u64);
                        let containing_expression =
                            expression_scope_index.find_containing(start_byte, end_byte);
                        if let Some(expression) = containing_expression {
                            partially_resolved_references.push(TypeScriptReferenceInfo::new(
                                r.name.clone(),
                                r.range,
                                TypeScriptReferenceTarget::Ambiguous(
                                    targets
                                        .iter()
                                        .filter_map(|s| match s {
                                            TypeScriptSymbol::Reference(_) => {
                                                Some(TypeScriptTargetResolution::PartialResolution(
                                                    expression.clone(),
                                                ))
                                            }
                                            _ => None,
                                        })
                                        .collect(),
                                ),
                                r.reference_type,
                                r.metadata,
                            ));
                        }
                    }
                }
                TypeScriptSymbol::Import(imp) => {
                    if LOG_RESOLUTION {
                        println!(
                            "Resolved import: NAME/ALIAS({:?})[{}, {}] for reference: NAME({:?})[{}, {}]",
                            &target.name().unwrap_or_default(),
                            imp.range.start.line,
                            imp.range.end.line,
                            r.name,
                            r.range.start.line,
                            r.range.end.line,
                        );
                    }
                    if num_matches == 1 {
                        resolved_references.push(TypeScriptReferenceInfo::new(
                            r.name.clone(),
                            r.range,
                            TypeScriptReferenceTarget::Resolved(
                                TypeScriptTargetResolution::ImportedSymbol(imp.clone()),
                            ),
                            r.reference_type,
                            r.metadata,
                        ));
                    } else {
                        let _targets = symbol_table.get(&r.name).unwrap();
                        unresolved_references.push(r.clone());
                        // partially_resolved_references.push(TypeScriptReferenceInfo::new(
                        //     r.name.clone(),
                        //     r.range,
                        //     TypeScriptReferenceTarget::Ambiguous(targets.iter().filter_map(|s| {
                        //         match s {
                        //             TypeScriptSymbol::Import(_) => {
                        //                 Some(TypeScriptTargetResolution::ImportedSymbol(s.clone()))
                        //             }
                        //             _ => None,
                        //         }
                        //     }).collect()),
                        //     r.reference_type,
                        //     r.metadata,
                        // ));
                    }
                }
                _ => {}
            }
        } else {
            if LOG_RESOLUTION {
                println!(
                    "Unresolved reference: NAME({:?})[{}, {}]",
                    r.name, r.range.start.line, r.range.end.line
                );
            }
            unresolved_references.push(r.clone());
        }
    }

    // for r in &unresolved_references {
    //     try_resolve_reference_with_scope(&expression_scope_index, &symbol_scope_index, r);
    //     println!("--------------------------------");
    // }

    for e in &expressions {
        try_resolve_reference_with_expression(e, &symbol_scope_index);
        println!("--------------------------------");
    }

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

fn basic_resolve(
    symbol_table: &HashMap<String, Vec<TypeScriptSymbol>>,
    reference: &TypeScriptReferenceInfo,
) -> Option<(TypeScriptSymbol, usize)> {
    let name = &reference.name;
    let symbols = symbol_table.get(name);
    match symbols {
        Some(symbols) => symbols.iter().map(|s| (s.clone(), 1)).next(),
        _ => None,
    }
}

fn try_resolve_reference_with_scope(
    expression_index: &ByteRangeSpatialIndex<TypeScriptExpression>,
    symbol_scope_index: &ByteRangeSpatialIndex<TypeScriptSymbol>,
    reference: &TypeScriptReferenceInfo,
) {
    println!(
        "Trying to resolve reference with scope: {:?}[sl={}, el={}]",
        reference.name, reference.range.start.line, reference.range.end.line
    );
    let (start_byte, end_byte) = (
        reference.range.byte_offset.0 as u64,
        reference.range.byte_offset.1 as u64,
    );
    let containing_expression = expression_index.find_containing(start_byte, end_byte);
    if let Some(expression) = containing_expression {
        let (_expr_start_byte, _expr_end_byte) = (
            expression.range.byte_offset.0 as u64,
            expression.range.byte_offset.1 as u64,
        );
        println!("Containing expression: {:?}", expression.string);
        // TODO: If no containing scope found for a reference, we might want to use the scope of the containing expression
        let containing_scope = symbol_scope_index.find_containing(start_byte, end_byte);
        if let Some(scope) = containing_scope {
            println!("Found containing scope: {:?}", scope);
        } else {
            println!("No containing scope found");
        }
    }
}

fn try_resolve_reference_with_expression(
    expression: &TypeScriptExpression,
    symbol_scope_index: &ByteRangeSpatialIndex<TypeScriptSymbol>,
) {
    let (expr_start_byte, expr_end_byte) = (
        expression.range.byte_offset.0 as u64,
        expression.range.byte_offset.1 as u64,
    );
    let containing_scope = symbol_scope_index.find_containing(expr_start_byte, expr_end_byte);
    println!("Expression: {:?}", expression.string);
    if let Some(scope) = containing_scope {
        println!("Found containing scope: {:?}", scope);
    } else {
        println!("No containing scope found");
    }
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

        let (node_fqn_map, imports) = parse_ast(&parse_result.ast);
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

        let (node_fqn_map, imports) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        let references = resolve_references(&parse_result.ast, &definitions, &imports);
        print_references(&references);
    }

    #[test]
    fn test_complex_references() {
        let code = include_str!("../fixtures/typescript/references/complex.ts");
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();

        let (node_fqn_map, imports) = parse_ast(&parse_result.ast);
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
        let (node_fqn_map, imports) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        let references = resolve_references(&parse_result.ast, &definitions, &imports);
        print_references(&references);
    }
}
