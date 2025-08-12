use crate::typescript::ast::typescript_fqn_to_string;
use crate::typescript::references::lookup::ByteRangeSpatialIndex;
use crate::typescript::references::types::{TypeScriptExpression, TypeScriptReferenceMetadata};
use crate::typescript::references::types::{
    TypeScriptReferenceInfo, TypeScriptReferenceTarget, TypeScriptReferenceType, TypeScriptSymbol,
    TypeScriptSymbolType, TypeScriptTargetResolution,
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
            None,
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

    // Get all references from all expressions
    let mut all_references: Vec<TypeScriptReferenceInfo> = vec![];
    for expression in &expressions {
        let references = find_references(expression);
        for r in references {
            // We intentionally do NOT add references into the symbol index to keep
            // the scope index focused on definitions/imports only.
            all_references.push(r);
        }
    }

    let expression_scope_index = expression_index(&expressions);
    let symbol_table = build_symbol_table(&symbols);
    let symbol_scope_index = ByteRangeSpatialIndex::new(symbols);
    let mut unresolved_references = vec![];
    let mut resolved_references: Vec<TypeScriptReferenceInfo> = vec![];
    let mut partially_resolved_references: Vec<TypeScriptReferenceInfo> = vec![];

    // Scope-aware resolution phase
    while let Some(r) = all_references.pop() {
        let (start_byte, end_byte) = (r.range.byte_offset.0 as u64, r.range.byte_offset.1 as u64);
        let containing_expression = expression_scope_index.find_containing(start_byte, end_byte);

        // Derive possible lookup keys (use dotted tail as fallback)
        let mut lookup_keys: Vec<String> = vec![r.name.clone()];
        if let Some(pos) = r.name.rfind('.') {
            let tail = r.name[(pos + 1)..].to_string();
            if tail != r.name {
                lookup_keys.push(tail);
            }
        }

        // Collect candidate symbols by name using first matching key
        let mut candidates: Vec<TypeScriptSymbol> = vec![];
        for key in &lookup_keys {
            if let Some(list) = symbol_table.get(key)
                && !list.is_empty()
            {
                candidates = list.clone();
                break;
            }
        }

        // If no global candidates, attempt local/lexical resolution via assignments within scope
        if candidates.is_empty() {
            // Find nearest containing definition scope
            let mut containing_def_scope: Option<Range> = None;
            let mut cur_start = r.range.byte_offset.0 as u64;
            let mut cur_end = r.range.byte_offset.1 as u64;
            while let Some(scope) = symbol_scope_index.find_containing(cur_start, cur_end) {
                if let TypeScriptSymbol::Definition(def) = scope {
                    containing_def_scope = Some(def.range);
                    break;
                }
                let next = scope.range();
                cur_start = next.byte_offset.0 as u64;
                cur_end = next.byte_offset.1 as u64;
            }

            // Scan expressions within the definition scope for assignment targets matching the name
            let mut local_assignment_expr: Option<TypeScriptExpression> = None;
            if let Some(scope_range) = containing_def_scope {
                let contained_exprs = expression_scope_index.find_contained(
                    scope_range.byte_offset.0 as u64,
                    scope_range.byte_offset.1 as u64,
                );
                for expr in contained_exprs {
                    if expr
                        .assigment_target_symbols
                        .iter()
                        .any(|s| s.name == r.name)
                    {
                        local_assignment_expr = Some(expr.clone());
                        break;
                    }
                }
            }

            if let Some(expr) = local_assignment_expr.or_else(|| containing_expression.cloned()) {
                partially_resolved_references.push(TypeScriptReferenceInfo::new(
                    r.name.clone(),
                    r.range,
                    TypeScriptReferenceTarget::Ambiguous(vec![
                        TypeScriptTargetResolution::PartialResolution(expr),
                    ]),
                    r.reference_type,
                    r.metadata,
                    r.scope,
                ));
                continue;
            } else {
                // If we have aliasing info nearby, try to resolve using aliased_from
                if let Some(scope_range) = containing_def_scope {
                    let contained_exprs = expression_scope_index.find_contained(
                        scope_range.byte_offset.0 as u64,
                        scope_range.byte_offset.1 as u64,
                    );
                    let mut aliased_name: Option<String> = None;
                    'outer: for expr in contained_exprs {
                        for s in &expr.assigment_target_symbols {
                            if s.name == r.name
                                && let Some(TypeScriptReferenceMetadata::Assignment {
                                    aliased_from,
                                    ..
                                }) = &s.metadata
                                && let Some(orig) = aliased_from
                            {
                                aliased_name = Some(orig.clone());
                                break 'outer;
                            }
                        }
                    }
                    if let Some(alias_to) = aliased_name
                        && let Some(list) = symbol_table.get(&alias_to)
                        && list.len() == 1
                    {
                        match list[0].clone() {
                            TypeScriptSymbol::Definition(def) => {
                                resolved_references.push(TypeScriptReferenceInfo::new(
                                    r.name.clone(),
                                    r.range,
                                    TypeScriptReferenceTarget::Resolved(
                                        TypeScriptTargetResolution::Definition(def.clone()),
                                    ),
                                    r.reference_type,
                                    r.metadata.clone(),
                                    r.scope,
                                ));
                                continue;
                            }
                            TypeScriptSymbol::Import(imp) => {
                                resolved_references.push(TypeScriptReferenceInfo::new(
                                    r.name.clone(),
                                    r.range,
                                    TypeScriptReferenceTarget::Resolved(
                                        TypeScriptTargetResolution::ImportedSymbol(imp.clone()),
                                    ),
                                    r.reference_type,
                                    r.metadata.clone(),
                                    r.scope,
                                ));
                                continue;
                            }
                            _ => {}
                        }
                    }
                }
                // Heuristic: treat dotted or this/super-prefixed names as partial
                if (r.name.contains('.')
                    || r.name.starts_with("this.")
                    || r.name.starts_with("super."))
                    && let Some(expr) = containing_expression.cloned()
                {
                    partially_resolved_references.push(TypeScriptReferenceInfo::new(
                        r.name.clone(),
                        r.range,
                        TypeScriptReferenceTarget::Ambiguous(vec![
                            TypeScriptTargetResolution::PartialResolution(expr),
                        ]),
                        r.reference_type,
                        r.metadata,
                        r.scope,
                    ));
                    continue;
                }

                if LOG_RESOLUTION {
                    println!(
                        "Unresolved reference (no candidates): NAME({:?})[{}, {}]",
                        r.name, r.range.start.line, r.range.end.line
                    );
                }
                unresolved_references.push(r);
                continue;
            }
        }

        // Resolve by walking up scope chain and picking the innermost matching definition,
        // and if nothing is found, continue walking outward to file/global scope.
        let mut resolved_target: Option<TypeScriptReferenceTarget> = None;
        let mut remaining = candidates;

        // Helper: get full scope chain (innermost -> outermost)
        let mut scope_chain: Vec<TypeScriptSymbol> = vec![];
        let mut cur_start = r.range.byte_offset.0 as u64;
        let mut cur_end = r.range.byte_offset.1 as u64;
        while let Some(scope) = symbol_scope_index.find_containing(cur_start, cur_end) {
            let scope_sym = scope.clone();
            cur_start = scope_sym.range().byte_offset.0 as u64;
            cur_end = scope_sym.range().byte_offset.1 as u64;
            scope_chain.push(scope_sym);
        }

        // Determine containing class name (if any)
        let containing_class_name: Option<String> = scope_chain.iter().find_map(|s| match s {
            TypeScriptSymbol::Definition(def)
                if def.definition_type == TypeScriptDefinitionType::Class
                    || def.definition_type == TypeScriptDefinitionType::NamedClassExpression =>
            {
                Some(def.name.clone())
            }
            _ => None,
        });

        // Try resolution by narrowing with innermost scopes first
        for scope in &scope_chain {
            let scope_range = scope.range();
            let scope_start = scope_range.byte_offset.0;
            let scope_end = scope_range.byte_offset.1;

            // Keep symbols fully contained in the current scope
            let narrowed: Vec<TypeScriptSymbol> = remaining
                .iter()
                .filter(|&s| {
                    let r = s.range();
                    r.byte_offset.0 >= scope_start && r.byte_offset.1 <= scope_end
                })
                .cloned()
                .collect();

            if !narrowed.is_empty() {
                remaining = narrowed;
            }
        }

        // Special handling
        // - Constructor calls prefer Class definitions
        // - Method calls on this/super prefer methods within the containing class
        let mut specialized: Vec<TypeScriptSymbol> = remaining.clone();
        match r.reference_type {
            TypeScriptReferenceType::ConstructorCall => {
                let class_defs: Vec<TypeScriptSymbol> = remaining
                    .iter()
                    .filter(|&s| match s {
                        TypeScriptSymbol::Definition(def) => {
                            def.definition_type == TypeScriptDefinitionType::Class
                                || def.definition_type
                                    == TypeScriptDefinitionType::NamedClassExpression
                        }
                        _ => false,
                    })
                    .cloned()
                    .collect();
                if !class_defs.is_empty() {
                    specialized = class_defs;
                }
            }
            TypeScriptReferenceType::MethodCall => {
                if let Some(class_name) = &containing_class_name {
                    let method_in_class: Vec<TypeScriptSymbol> = remaining
                        .iter()
                        .filter(|&s| match s {
                            TypeScriptSymbol::Definition(def)
                                if def.definition_type == TypeScriptDefinitionType::Method =>
                            {
                                // Check whether the method's FQN contains the class
                                def.fqn.iter().any(|part| {
                                    part.node_type == TypeScriptDefinitionType::Class
                                        && part.node_name == class_name.as_str()
                                })
                            }
                            _ => false,
                        })
                        .cloned()
                        .collect();
                    if !method_in_class.is_empty() {
                        specialized = method_in_class;
                    }
                }
            }
            _ => {}
        }

        // If this is a property access with computed indexing, prefer partial (no strong target)
        if let Some(TypeScriptReferenceMetadata::Property { is_computed, .. }) = &r.metadata
            && *is_computed
            && let Some(expr) = containing_expression.cloned()
        {
            partially_resolved_references.push(TypeScriptReferenceInfo::new(
                r.name.clone(),
                r.range,
                TypeScriptReferenceTarget::Ambiguous(vec![
                    TypeScriptTargetResolution::PartialResolution(expr),
                ]),
                r.reference_type,
                r.metadata.clone(),
                r.scope,
            ));
            continue;
        }

        // If we have exactly one candidate, resolve
        if specialized.len() == 1 {
            match specialized.into_iter().next().unwrap() {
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
                    resolved_target = Some(TypeScriptReferenceTarget::Resolved(
                        TypeScriptTargetResolution::Definition(def.clone()),
                    ));
                }
                TypeScriptSymbol::Import(imp) => {
                    if LOG_RESOLUTION {
                        println!(
                            "Resolved import: NAME/ALIAS({:?})[{}, {}] for reference: NAME({:?})[{}, {}]",
                            &imp.identifier
                                .as_ref()
                                .map(|i| i.alias.clone().unwrap_or(i.name.clone()))
                                .unwrap_or_default(),
                            imp.range.start.line,
                            imp.range.end.line,
                            r.name,
                            r.range.start.line,
                            r.range.end.line,
                        );
                    }
                    resolved_target = Some(TypeScriptReferenceTarget::Resolved(
                        TypeScriptTargetResolution::ImportedSymbol(imp.clone()),
                    ));
                }
                TypeScriptSymbol::Reference(_) => {}
            }
        } else if specialized.is_empty() {
            // Nothing narrowed down by scope; try imports if there is exactly one
            let import_only: Vec<TypeScriptSymbol> = remaining
                .iter()
                .filter(|&s| matches!(s, TypeScriptSymbol::Import(_)))
                .cloned()
                .collect();
            if import_only.len() == 1
                && let TypeScriptSymbol::Import(imp) = import_only.into_iter().next().unwrap()
            {
                resolved_target = Some(TypeScriptReferenceTarget::Resolved(
                    TypeScriptTargetResolution::ImportedSymbol(imp.clone()),
                ));
            }
        }

        // If still unresolved, attempt to resolve by looking at outermost (file-level) symbols
        if resolved_target.is_none() && remaining.len() == 1 {
            match remaining[0].clone() {
                TypeScriptSymbol::Definition(def) => {
                    resolved_target = Some(TypeScriptReferenceTarget::Resolved(
                        TypeScriptTargetResolution::Definition(def),
                    ));
                }
                TypeScriptSymbol::Import(imp) => {
                    resolved_target = Some(TypeScriptReferenceTarget::Resolved(
                        TypeScriptTargetResolution::ImportedSymbol(imp),
                    ));
                }
                _ => {}
            }
        }

        // If still unresolved and we have multiple possibilities, mark as ambiguous with expression context
        if let Some(target) = resolved_target {
            resolved_references.push(TypeScriptReferenceInfo::new(
                r.name.clone(),
                r.range,
                target,
                r.reference_type,
                r.metadata,
                r.scope,
            ));
        } else {
            // Prefer partial resolution when we have surrounding expression context
            if let Some(expr) = containing_expression.cloned() {
                partially_resolved_references.push(TypeScriptReferenceInfo::new(
                    r.name.clone(),
                    r.range,
                    TypeScriptReferenceTarget::Ambiguous(vec![
                        TypeScriptTargetResolution::PartialResolution(expr),
                    ]),
                    r.reference_type,
                    r.metadata,
                    r.scope,
                ));
            } else {
                unresolved_references.push(r);
            }
        }
    }

    // for r in &unresolved_references {
    //     try_resolve_reference_with_scope(&expression_scope_index, &symbol_scope_index, r);
    //     println!("--------------------------------");
    // }

    // Optional debug for expressions and scopes (disabled by default)
    // for e in &expressions {
    //     try_resolve_reference_with_expression(e, &symbol_scope_index, &symbol_table);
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
}
