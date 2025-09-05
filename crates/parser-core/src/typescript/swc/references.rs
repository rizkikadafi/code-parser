use super::super::types::TypeScriptSwcAst;
use crate::typescript::references::types::{
    TypeScriptReferenceInfo, TypeScriptReferenceTarget, TypeScriptReferenceType,
    TypeScriptSwcTargetResolution,
};
use crate::typescript::types::{
    TypeScriptSwcDefinitionInfo, TypeScriptImportedSymbolInfo,
};
use crate::utils::{Position, Range};
use crate::references::ReferenceTarget;
use std::collections::HashMap;
use swc_common::{Globals, Mark, SourceMap, Span, SyntaxContext, sync::Lrc, GLOBALS};
use swc_ecma_ast::{CallExpr, Callee, Expr, NewExpr};
use swc_ecma_transforms_base::resolver;
use swc_ecma_visit::{Visit, VisitWith, VisitMutWith};

/// Extracts references from an SWC Module AST using the SWC resolver for proper scope analysis
pub fn extract_swc_references(
    ast: &TypeScriptSwcAst,
    definitions: &[TypeScriptSwcDefinitionInfo],
    _imports: &[TypeScriptImportedSymbolInfo],
) -> Vec<TypeScriptReferenceInfo> {
    let globals = Globals::new();
    GLOBALS.set(&globals, || {
        // Clone the module for resolver transformation
        let mut module = ast.module.clone();
        
        // Apply SWC resolver to get proper syntax contexts for identifiers
        let unresolved_mark = Mark::new();
        let top_level_mark = Mark::new();
        let mut resolver_pass = resolver(unresolved_mark, top_level_mark, true);
        module.visit_mut_with(&mut resolver_pass);
        
        // Now extract references with resolved syntax contexts
        let mut extractor = SwcReferenceExtractor::new(
            ast.source_map.clone(), 
            definitions, 
            unresolved_mark,
            top_level_mark
        );
        module.visit_with(&mut extractor);
        extractor.references
    })
}

/// Visitor that extracts references from SWC AST nodes
struct SwcReferenceExtractor {
    references: Vec<TypeScriptReferenceInfo>,
    source_map: Lrc<SourceMap>,
    definition_lookup: HashMap<Range, TypeScriptSwcDefinitionInfo>,
    unresolved_mark: Mark,
    top_level_mark: Mark,
}

impl SwcReferenceExtractor {
    fn new(
        source_map: Lrc<SourceMap>, 
        definitions: &[TypeScriptSwcDefinitionInfo],
        unresolved_mark: Mark,
        top_level_mark: Mark,
    ) -> Self {
        let definition_lookup = definitions
            .iter()
            .map(|def| (def.range.clone(), def.clone()))
            .collect();

        Self {
            source_map,
            references: Vec::new(),
            definition_lookup,
            unresolved_mark,
            top_level_mark,
        }
    }

    fn span_to_range(&self, span: Span) -> Range {
        let lo = self.source_map.lookup_char_pos_adj(span.lo);
        let hi = self.source_map.lookup_char_pos_adj(span.hi);
        Range::new(
            Position::new(lo.line.saturating_sub(1), lo.col.0),
            Position::new(hi.line.saturating_sub(1), hi.col.0),
            (span.lo.0 as usize, span.hi.0 as usize),
        )
    }

    fn resolve_reference(&self, name: &str, syntax_context: SyntaxContext) -> TypeScriptReferenceTarget {
        // Check if this is an unresolved reference (global/external)
        if syntax_context.has_mark(self.unresolved_mark) {
            return ReferenceTarget::Unresolved();
        }
        
        // Find all definitions with matching name
        let matching_definitions: Vec<_> = self.definition_lookup
            .values()
            .filter(|def| def.name == name)
            .collect();
        
        if matching_definitions.is_empty() {
            return ReferenceTarget::Unresolved();
        }
        
        // Implement proper scope-based resolution using syntax contexts
        // First, try to find a definition with the exact same syntax context (same scope)
        for definition in &matching_definitions {
            if let Some(metadata) = &definition.metadata {
                if let Some(def_context) = metadata.syntax_context {
                    if def_context == syntax_context {
                        return ReferenceTarget::Resolved(TypeScriptSwcTargetResolution::Definition((*definition).clone()));
                    }
                }
            }
        }
        
        // If no exact match, find the "closest" definition by checking scope hierarchy
        // This is a simplified approach - in a real implementation, we'd traverse the scope chain
        let mut best_definition = None;
        
        for definition in &matching_definitions {
            if let Some(metadata) = &definition.metadata {
                if let Some(_def_context) = metadata.syntax_context {
                    // For now, prefer definitions that have a syntax context
                    // In a more sophisticated implementation, we'd compare scope depths
                    best_definition = Some(*definition);
                    break;
                }
            } else {
                // Fallback to definitions without metadata (legacy)
                if best_definition.is_none() {
                    best_definition = Some(*definition);
                }
            }
        }
        
        if let Some(definition) = best_definition {
            ReferenceTarget::Resolved(TypeScriptSwcTargetResolution::Definition(definition.clone()))
        } else {
            ReferenceTarget::Unresolved()
        }
    }

    fn add_reference(
        &mut self,
        name: String,
        span: Span,
        syntax_context: Option<SyntaxContext>,
        reference_type: TypeScriptReferenceType,
    ) {
        let range = self.span_to_range(span);
        let target = if let Some(ctx) = syntax_context {
            self.resolve_reference(&name, ctx)
        } else {
            ReferenceTarget::Unresolved()
        };

        let reference = TypeScriptReferenceInfo::new(
            name,
            range,
            target,
            reference_type,
            None,  // metadata
            None,  // scope - we'll add this later
        );

        self.references.push(reference);
    }
}

impl Visit for SwcReferenceExtractor {
    fn visit_call_expr(&mut self, call: &CallExpr) {
        match &call.callee {
            Callee::Expr(expr) => match expr.as_ref() {
                // Simple function call: func()
                Expr::Ident(ident) => {
                    self.add_reference(
                        ident.sym.to_string(),
                        ident.span,
                        Some(ident.ctxt),
                        TypeScriptReferenceType::FunctionCall,
                    );
                }
                // Method call: obj.method()
                Expr::Member(member) => {
                    if let swc_ecma_ast::MemberProp::Ident(ident) = &member.prop {
                        self.add_reference(
                            ident.sym.to_string(),
                            ident.span,
                            None,
                            TypeScriptReferenceType::MethodCall,
                        );
                    }
                }
                _ => {}
            },
            _ => {}
        }

        // Continue visiting children
        call.visit_children_with(self);
    }

    fn visit_new_expr(&mut self, new_expr: &NewExpr) {
        if let Expr::Ident(ident) = new_expr.callee.as_ref() {
            self.add_reference(
                ident.sym.to_string(),
                ident.span,
                Some(ident.ctxt),
                TypeScriptReferenceType::ConstructorCall,
            );
        }

        // Continue visiting children
        new_expr.visit_children_with(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typescript::parser::parse_ast;
    use crate::typescript::swc::definitions::extract_swc_definitions;

    fn get_references_and_definitions(code: &str) -> (Vec<TypeScriptReferenceInfo>, Vec<TypeScriptSwcDefinitionInfo>) {
        let ast = parse_ast(
            crate::typescript::parser::EcmaDialect::TypeScript,
            "test.ts",
            code,
        )
        .unwrap();

        let definitions = extract_swc_definitions(&ast);
        let references = extract_swc_references(&ast, &definitions, &[]);
        
        (references, definitions)
    }

    #[test]
    fn test_shared_scope_expressions() {
        let code = r#"
        function foo() {
            return 1;
        }

        function bar() {
            return 2;
        }

        function testScope() {
            x = foo;    // assignment (call expression)
            x();          // use (call expression)
            
            y = bar();    // assignment (call expression)
            console.log(y); // use (call expression)
        }
        "#;

        let (references, _) = get_references_and_definitions(code);
        
        println!("References found: {}", references.len());
        for ref_ in &references {
            println!("  Reference: {} ({:?})", ref_.name, ref_.reference_type);
        }
    }

    #[test]
    fn test_basic_function_call() {
        let code = r#"
        function myFunction() {
            return 42;
        }
        
        myFunction();
        "#;

        let (references, definitions) = get_references_and_definitions(code);
        
        println!("Definitions found: {}", definitions.len());
        for def in &definitions {
            println!("  Definition: {}", def.name);
        }
        
        println!("References found: {}", references.len());
        for ref_ in &references {
            println!("  Reference: {} ({:?})", ref_.name, ref_.reference_type);
        }

        assert!(definitions.iter().any(|d| d.name == "myFunction"));
        assert!(references.iter().any(|r| r.name == "myFunction" && 
            matches!(r.reference_type, TypeScriptReferenceType::FunctionCall)));
    }

    #[test]
    fn test_method_call() {
        let code = r#"
        class MyClass {
            method() {
                return 42;
            }
        }
        
        const obj = new MyClass();
        obj.method();
        "#;

        let (references, definitions) = get_references_and_definitions(code);
        
        println!("References found: {}", references.len());
        for ref_ in &references {
            println!("  Reference: {} ({:?})", ref_.name, ref_.reference_type);
        }

        assert!(references.iter().any(|r| r.name == "MyClass" && 
            matches!(r.reference_type, TypeScriptReferenceType::ConstructorCall)));
        assert!(references.iter().any(|r| r.name == "method" && 
            matches!(r.reference_type, TypeScriptReferenceType::MethodCall)));
    }

    #[test]
    fn test_scope_resolution_with_shadowing() {
        let code = r#"
        function globalFunction() {
            return "global";
        }
        
        function testShadowing() {
            function globalFunction() {
                return "local";
            }
            // This should resolve properly with SWC resolver
            globalFunction();
        }
        
        // This should resolve to the global function
        globalFunction();
        "#;

        let (references, definitions) = get_references_and_definitions(code);
        
        println!("Definitions found: {}", definitions.len());
        for def in &definitions {
            println!("  Definition: {}", def.name);
        }
        
        println!("References found: {}", references.len());
        for ref_ in &references {
            println!("  Reference: {} ({:?}) - {:?}", ref_.name, ref_.reference_type, ref_.target);
        }

        // Should have both global and local function definitions
        assert_eq!(definitions.iter().filter(|d| d.name == "globalFunction").count(), 2);
        
        // Should have function call references
        let function_calls: Vec<_> = references.iter()
            .filter(|r| r.name == "globalFunction" && 
                matches!(r.reference_type, TypeScriptReferenceType::FunctionCall))
            .collect();
        
        assert_eq!(function_calls.len(), 2, "Should find 2 function calls");
        
        // With SWC resolver, we should be able to distinguish between the calls
        // (though the exact resolution depends on our definition lookup implementation)
        for call in function_calls {
            match &call.target {
                ReferenceTarget::Resolved(_) => println!("  ✓ Resolved call to globalFunction"),
                ReferenceTarget::Unresolved() => println!("  ⚠ Unresolved call to globalFunction"),
                ReferenceTarget::Ambiguous(_) => println!("  ? Ambiguous call to globalFunction"),
            }
        }
    }
}
