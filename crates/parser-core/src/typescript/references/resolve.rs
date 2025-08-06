use crate::typescript::fqn::typescript_fqn_to_string;
use crate::typescript::references::expression::Expression;
use crate::typescript::references::lookup::ByteRangeSpatialIndex;
use crate::typescript::types::{
    TypeScriptDefinitionInfo, TypeScriptImportedSymbolInfo, TypeScriptReferenceInfo,
    TypeScriptReferenceTarget, TypeScriptReferenceType, TypeScriptSymbolType,
    TypeScriptTargetResolution,
};
use crate::typescript::types::TypeScriptSymbol;
use crate::utils::Range;

use ast_grep_core::AstGrep;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_language::SupportLang;
use std::collections::HashMap;

pub fn find_references(ast: &AstGrep<StrDoc<SupportLang>>) -> Vec<TypeScriptReferenceInfo> {
    let mut references = vec![];
    let mut expressions = vec![];
    let mut stack = vec![ast.root()];

    while let Some(node) = stack.pop() {
        let node_kind = node.kind();
        println!("Node kind: {:?}", node_kind);
        let expression = Expression::from_node(&node);
        if expression.valid() {
            expressions.push(expression);
            // references.extend(expression.symbols.iter().map(|s| {
            //     TypeScriptReferenceInfo::new(
            //         s.name.clone(),
            //         s.range,
            //         TypeScriptReferenceTarget::Unresolved(),
            //         TypeScriptReferenceType::FunctionCall,
            //         s.metadata.clone(),
            //     )
            // }));    
        }
       

        // // Process current node
        // match node_kind.as_ref() {
        //     "call_expression" => {
        //         // Skip require/import calls - these are handled by import processing
        //         if !is_require_or_import_call(&node) {
        //             if let Some(function_name) = extract_function_name(&node) {
        //                 let range = node_to_range(&node);
        //                 references.push(TypeScriptReferenceInfo::new(
        //                     function_name,
        //                     range,
        //                     TypeScriptReferenceTarget::Unresolved(),
        //                     TypeScriptReferenceType::FunctionCall,
        //                     None,
        //                 ));
        //             }
        //         }
        //     }
        //     "new_expression" => {
        //         if let Some(constructor_name) = extract_constructor_name(&node) {
        //             let range = node_to_range(&node);
        //             references.push(TypeScriptReferenceInfo::new(
        //                 constructor_name,
        //                 range,
        //                 TypeScriptReferenceTarget::Unresolved(),
        //                 TypeScriptReferenceType::ConstructorCall,
        //                 None,
        //             ));
        //         }
        //     }
        //     _ => {}
        // }

        // Add children to stack in reverse order for left-to-right traversal
        let children: Vec<_> = node.children().collect();
        for child in children.into_iter().rev() {
            stack.push(child);
        }
    }

    for e in expressions {
        println!("Expression: {:?}", e.string);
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

    let mut all_references = find_references(ast);
    for r in &all_references {
        // println!("Reference: {r:?}");
        symbols.push((r.range, TypeScriptSymbol::Reference(r.clone())));
    }

    let symbol_table = build_symbol_table(&symbols);
    let _spatial_index = ByteRangeSpatialIndex::new(symbols);
    let mut unresolved_references = vec![];
    let mut resolved_references: Vec<TypeScriptReferenceInfo> = vec![];
    let partially_resolved_references: Vec<TypeScriptReferenceInfo> = vec![];

    // Basic resolution phase
    while let Some(r) = all_references.pop() {
        if let Some(target) = basic_resolve(&symbol_table, &r) {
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
                    resolved_references.push(TypeScriptReferenceInfo::new(
                        r.name.clone(),
                        r.range,
                        TypeScriptReferenceTarget::Resolved(
                            TypeScriptTargetResolution::Definition(def.clone()),
                        ),
                        r.reference_type,
                        r.metadata,
                    ));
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
                    resolved_references.push(TypeScriptReferenceInfo::new(
                        r.name.clone(),
                        r.range,
                        TypeScriptReferenceTarget::Resolved(
                            TypeScriptTargetResolution::ImportedSymbol(imp.clone()),
                        ),
                        r.reference_type,
                        r.metadata,
                    ));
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

    // For all partially resolved or ambiguous references, we need to resolve them

    // // After building the spatial index, now we have an implicit scope tree
    // for r in &references {
    //     let (start, end) = (r.range.byte_offset.0 as u64, r.range.byte_offset.1 as u64);
    //     if let Some(target) = spatial_index.find_containing(start, end) {
    //         println!("Reference in local scope: {:?}", target);
    //         // get entirely of local scope
    //         let local_scope = spatial_index.find_contained(start, end);
    //         for s in local_scope {
    //             println!("Local scope symbol: {:?}", s);
    //         }
    //     } else {
    //         println!("Reference in GLOBAL scope: {:?}", r.name);
    //     }
    //     println!("--------------------------------");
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

fn basic_resolve(
    symbol_table: &HashMap<String, Vec<TypeScriptSymbol>>,
    reference: &TypeScriptReferenceInfo,
) -> Option<TypeScriptSymbol> {
    let name = &reference.name;
    if let Some(symbols) = symbol_table.get(name) {
        if symbols.len() == 1 {
            // println!("Found exact match for name: {:?}", name);
            return Some(symbols[0].clone());
        }
        // println!("Multiple symbols found for name: {:?}, symbols: {:?}", name, symbols);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};
    use crate::typescript::definitions::find_definitions;
    use crate::typescript::fqn::build_fqn_and_node_indices;
    use crate::typescript::imports::find_imports;

    fn print_references(references: &References) {
        println!("--------------------------------");
        for r in &references.unresolved {
            println!(
                "Unresolved reference: NAME({:?})[{}, {}]",
                r.name, r.range.start.line, r.range.end.line
            );
        }
        for r in &references.partially_resolved {
            println!(
                "Partially resolved reference: NAME({:?})[{}, {}]",
                r.name, r.range.start.line, r.range.end.line
            );
        }
        for r in &references.resolved {
            println!(
                "Resolved reference: NAME({:?})[{}, {}]",
                r.name, r.range.start.line, r.range.end.line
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

        let node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some("test.ts"), &rule_manager);
        let imported_symbols = find_imports(&matches, &node_fqn_map);
        let definitions = find_definitions(&node_fqn_map);
        let references = resolve_references(&parse_result.ast, &definitions, &imported_symbols);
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

        let node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some("test.ts"), &rule_manager);
        let imported_symbols = find_imports(&matches, &node_fqn_map);
        let definitions = find_definitions(&node_fqn_map);
        let references = resolve_references(&parse_result.ast, &definitions, &imported_symbols);
        print_references(&references);
    }

    #[test]
    fn test_expression_modifiers() {
        let code = r#"
        await this.emailService.sendEmail(to, sanitizedSubject, sanitizedBody);
        await super.postProcess(notification);
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();

        let node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some("test.ts"), &rule_manager);
        let imported_symbols = find_imports(&matches, &node_fqn_map);
        let definitions = find_definitions(&node_fqn_map);
        let references = resolve_references(&parse_result.ast, &definitions, &imported_symbols);
        print_references(&references);
    }

    #[test]
    fn test_complex_references() {
        let code = include_str!("../fixtures/typescript/references/complex.ts");
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();

        let node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some("test.ts"), &rule_manager);

        let definitions = find_definitions(&node_fqn_map);
        let imports = find_imports(&matches, &node_fqn_map);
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
        let _references = find_references(&parse_result.ast);
        for r in _references {
            println!("Reference: {r:?}");
        }
    }
}
