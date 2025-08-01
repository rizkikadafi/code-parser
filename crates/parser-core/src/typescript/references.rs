use crate::typescript::fqn::typescript_fqn_to_string;
use crate::typescript::types::{
    ByteRangeSpatialIndex, TypeScriptDefinitionInfo, TypeScriptDefinitionType, TypeScriptFqn,
    TypeScriptImportedSymbolInfo, TypeScriptNodeFqnMap, TypeScriptReferenceInfo,
    TypeScriptReferenceTarget, TypeScriptReferenceType, TypeScriptSymbol, TypeScriptSymbolType,
    TypeScriptTargetResolution,
};
use crate::utils::{Range, node_to_range};

use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;

pub fn find_references<'a>(ast: &'a AstGrep<StrDoc<SupportLang>>) -> Vec<TypeScriptReferenceInfo> {
    let mut references = vec![];
    let mut stack = vec![ast.root()];

    while let Some(node) = stack.pop() {
        let node_kind = node.kind();
        
        // Process current node
        match node_kind.as_ref() {
            "call_expression" => {
                // Skip require/import calls - these are handled by import processing
                if !is_require_or_import_call(&node) {
                    if let Some(function_name) = extract_function_name(&node) {
                        let range = node_to_range(&node);
                        references.push(TypeScriptReferenceInfo::new(
                            function_name,
                            range,
                            TypeScriptReferenceTarget::Unresolved(),
                            TypeScriptReferenceType::FunctionCall,
                            None,
                        ));
                    }
                }
            }
            "new_expression" => {
                if let Some(constructor_name) = extract_constructor_name(&node) {
                    let range = node_to_range(&node);
                    references.push(TypeScriptReferenceInfo::new(
                        constructor_name,
                        range,
                        TypeScriptReferenceTarget::Unresolved(),
                        TypeScriptReferenceType::ConstructorCall,
                        None,
                    ));
                }
            }
            // "member_expression" => {
            //     if let Some(property_name) = extract_property_access(&node) {
            //         let range = node_to_range(&node);
            //         references.push(TypeScriptReferenceInfo::new(
            //             property_name,
            //             range,
            //             TypeScriptReferenceTarget::Unresolved(),
            //             TypeScriptReferenceType::PropertyAccess,
            //             None,
            //         ));
            //     }
            // }
            // "identifier" => {
            //     // Only process identifiers that are not part of declarations or require/import calls
            //     if is_reference_context(&node) && !is_identifier_in_import_expression(&node) {
            //         let name = node.text().to_string();
            //         let range = node_to_range(&node);
            //         references.push(TypeScriptReferenceInfo::new(
            //             name,
            //             range,
            //             TypeScriptReferenceTarget::Unresolved(),
            //             TypeScriptReferenceType::VariableReference,
            //             None,
            //         ));
            //     }
            // }
            _ => {}
        }

        // Add children to stack in reverse order for left-to-right traversal
        let children: Vec<_> = node.children().collect();
        for child in children.into_iter().rev() {
            stack.push(child);
        }
    }

    references
}

/// Extract function name from call expression
fn extract_function_name(node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    // Get the function being called (first child)
    if let Some(function_node) = node.children().next() {
        match function_node.kind().as_ref() {
            "identifier" => Some(function_node.text().to_string()),
            "member_expression" => extract_member_expression_name(&function_node),
            _ => Some(function_node.text().to_string()),
        }
    } else {
        None
    }
}

/// Extract constructor name from new expression
fn extract_constructor_name(node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    // Skip the 'new' keyword and get the constructor
    for child in node.children() {
        if child.kind() != "new" {
            match child.kind().as_ref() {
                "identifier" => return Some(child.text().to_string()),
                "member_expression" => return extract_member_expression_name(&child),
                _ => return Some(child.text().to_string()),
            }
        }
    }
    None
}

/// Extract property name from member expression (obj.property)
fn extract_property_access(node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    extract_member_expression_name(node)
}

/// Extract the full name from member expression (e.g., "obj.method" or "namespace.Class")
fn extract_member_expression_name(node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    let mut parts = vec![];
    let mut current = Some(node.clone());
    
    while let Some(node) = current {
        match node.kind().as_ref() {
            "member_expression" => {
                let mut children: Vec<_> = node.children().collect();
                if children.len() >= 2 {
                    // Get property (last part)
                    if let Some(property) = children.pop() {
                        if property.kind() == "property_identifier" || property.kind() == "identifier" {
                            parts.insert(0, property.text().to_string());
                        }
                    }
                    // Continue with object (first part)
                    current = children.into_iter().next();
                } else {
                    break;
                }
            }
            "identifier" => {
                parts.insert(0, node.text().to_string());
                break;
            }
            _ => break,
        }
    }
    
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("."))
    }
}

/// Check if an identifier is part of a require/import call expression
fn is_identifier_in_import_expression(node: &Node<StrDoc<SupportLang>>) -> bool {
    let name = node.text();
    println!("is_identifier_in_import_expression::Name: {:?}", name);
    if matches!(name.as_ref(), "require" | "import") {
        // Check if this identifier is the function being called
        if let Some(parent) = node.parent() {
            if parent.kind() == "call_expression" {
                // Check if this identifier is the first child (the function)
                if let Some(first_child) = parent.children().next() {
                    return first_child.range() == node.range();
                }
            }
        }
    }
    false
}

/// Check if a call expression is a require/import call that should be skipped
fn is_require_or_import_call(node: &Node<StrDoc<SupportLang>>) -> bool {
    // Get the function being called (first child)
    if let Some(function_node) = node.children().next() {
        println!("is_require_or_import_call::Function node: {:?}", function_node.text());
        match function_node.text().as_ref() {
            "require" | "import" => true,
            _ => false,
        }
    } else {
        false
    }
}

/// Check if an identifier is in a reference context (not a declaration)
fn is_reference_context(node: &Node<StrDoc<SupportLang>>) -> bool {
    if let Some(parent) = node.parent() {
        match parent.kind().as_ref() {
            // Skip identifiers that are part of declarations
            "function_declaration" | "variable_declarator" | "parameter" 
            | "class_declaration" | "interface_declaration" | "type_alias_declaration"
            | "enum_declaration" | "import_specifier" | "property_identifier" => false,
            
            // Skip identifiers that are property names in object literals
            "pair" => {
                // Check if this identifier is the key in a key-value pair
                if let Some(first_child) = parent.children().next() {
                    first_child.range() == node.range()
                } else {
                    false
                }
            }
            
            // These are likely references
            "call_expression" | "member_expression" | "assignment_expression" 
            | "binary_expression" | "return_statement" | "expression_statement" => true,
            
            _ => true,
        }
    } else {
        false
    }
}

/// Main entry point for resolving function call references in a TypeScript/JavaScript file
pub fn resolve_references<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
    definitions: &'a [TypeScriptDefinitionInfo],
    imports: &'a [TypeScriptImportedSymbolInfo],
) -> Vec<TypeScriptReferenceInfo> {
    let mut symbols = vec![];

    for d in definitions {
        println!("Definition: {:?}", d);
        symbols.push((d.range, TypeScriptSymbol::Definition(d.clone())));
    }

    for i in imports {
        println!("Import: {:?}", i);
        symbols.push((i.range, TypeScriptSymbol::Import(i.clone())));
    }

    let references = find_references(ast);

    for r  in &references {
        println!("Reference: {:?}", r);
        symbols.push((r.range, TypeScriptSymbol::Reference(r.clone())));
    }

    let spatial_index = ByteRangeSpatialIndex::new(symbols);

    let mut resolved_references: Vec<TypeScriptReferenceInfo> = vec![];
    let mut partially_resolved_references: Vec<TypeScriptReferenceInfo> = vec![];
    let mut unresolved_references: Vec<TypeScriptReferenceInfo> = vec![];

    // After building the spatial index, now we have an implicit scope tree
    for r in &references {
        let (start, end) = (r.range.byte_offset.0 as u64, r.range.byte_offset.1 as u64);
        if let Some(target) = spatial_index.find_containing(start, end) {
            println!("Reference in local scope: {:?}", target);
            // get entirely of local scope
            let local_scope = spatial_index.find_contained(start, end);
            for s in local_scope {
                println!("Local scope symbol: {:?}", s);
            }
        } else {
            println!("Reference in GLOBAL scope: {:?}", r.name);
        }
        println!("--------------------------------");
    }

    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};
    use crate::typescript::definitions::find_definitions;
    use crate::typescript::fqn::build_fqn_and_node_indices;
    use crate::typescript::imports::find_imports;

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
        let _references = resolve_references(
            &parse_result.ast,
            &definitions,
            &imported_symbols,
        );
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
        let references = resolve_references(
            &parse_result.ast,
            &definitions,
            &imported_symbols,
        );
    }

    #[test]
    fn test_complex_references() {
        let code = include_str!("fixtures/typescript/references/complex.ts");
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();

        let node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some("test.ts"), &rule_manager);

        let definitions = find_definitions(&node_fqn_map);
        let imports = find_imports(&matches, &node_fqn_map);
        let _references = resolve_references(&parse_result.ast, &definitions, &imports);
    }

    #[test]
    fn test_require_import_filtering() {
        let code = r#"
            // These should be filtered out
            const fs = require('fs');
            const path = await import('path');
            const { readFile, writeFile } = require('fs/promises');
            
            // // These should be included
            // console.log('test');
            // someFunction();
            // obj.method();
        "#;
        
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let _references = find_references(&parse_result.ast);
    }
}
