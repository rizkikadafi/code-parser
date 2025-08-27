use super::super::types::TypeScriptSwcAst;
use crate::imports::ImportIdentifier;
use crate::typescript::types::{
    TypeScriptFqn, TypeScriptImportType, TypeScriptImportedSymbolInfo,
    TypeScriptImportedSymbolInfoVec, TypeScriptScopeStack,
};
use crate::utils::{Position, Range};
use smallvec::smallvec;
use swc_common::Spanned;
use swc_common::{SourceMap, Span, sync::Lrc};
use swc_ecma_ast::{
    CallExpr, Callee, Expr, ImportDecl, ImportDefaultSpecifier, ImportNamedSpecifier,
    ImportSpecifier, ImportStarAsSpecifier, Lit, ModuleDecl, VarDecl, VarDeclarator,
};
use swc_ecma_visit::{Visit, VisitWith};

/// Extracts imports from an SWC Module AST
pub fn extract_swc_imports(ast: &TypeScriptSwcAst) -> TypeScriptImportedSymbolInfoVec {
    let mut extractor = SwcImportExtractor::new(ast.source_map.clone());
    ast.module.visit_with(&mut extractor);
    extractor.imports
}

/// Visitor that extracts imports from SWC AST nodes
struct SwcImportExtractor {
    imports: TypeScriptImportedSymbolInfoVec,
    scope_stack: TypeScriptScopeStack,
    source_map: Lrc<SourceMap>,
}

impl SwcImportExtractor {
    fn new(source_map: Lrc<SourceMap>) -> Self {
        Self {
            source_map,
            imports: smallvec![],
            scope_stack: smallvec![],
        }
    }

    fn span_to_range(&self, span: Span) -> Range {
        let lo = self.source_map.lookup_char_pos_adj(span.lo);
        let hi = self.source_map.lookup_char_pos_adj(span.hi);
        Range::new(
            // SWC uses 1-based line numbers, but the codebase expects 0-based indexing
            Position::new(lo.line.saturating_sub(1), lo.col.0),
            Position::new(hi.line.saturating_sub(1), hi.col.0),
            (span.lo.0 as usize, span.hi.0 as usize),
        )
    }

    fn create_import_info(
        &self,
        import_type: TypeScriptImportType,
        import_path: String,
        identifier: Option<ImportIdentifier>,
        span: Span,
    ) -> TypeScriptImportedSymbolInfo {
        let range = self.span_to_range(span);
        let scope = if self.scope_stack.is_empty() {
            None
        } else {
            Some(TypeScriptFqn::new(self.scope_stack.clone()))
        };

        TypeScriptImportedSymbolInfo {
            import_type,
            import_path,
            identifier,
            range,
            scope,
        }
    }

    fn clean_source_string(&self, source: &str) -> String {
        source
            .trim_start_matches(['\'', '"'])
            .trim_end_matches(['\'', '"'])
            .to_string()
    }

    fn extract_string_literal(&self, expr: &Expr) -> Option<String> {
        match expr {
            Expr::Lit(Lit::Str(str_lit)) => Some(self.clean_source_string(&str_lit.value)),
            _ => None,
        }
    }

    fn is_require_or_import_call(&self, call: &CallExpr) -> bool {
        match &call.callee {
            Callee::Expr(expr) => match expr.as_ref() {
                Expr::Ident(ident) => {
                    matches!(ident.sym.as_ref(), "require" | "import")
                }
                _ => false,
            },
            Callee::Import(_) => true, // Handle dynamic import() calls
            _ => false,
        }
    }

    fn extract_call_source(&self, call: &CallExpr) -> Option<String> {
        if self.is_require_or_import_call(call)
            && !call.args.is_empty()
            && let Some(first_arg) = call.args.first()
        {
            return self.extract_string_literal(&first_arg.expr);
        }
        None
    }

    fn handle_import_decl(&mut self, import: &ImportDecl) {
        let source_path = self.clean_source_string(&import.src.value);

        // Handle side effect imports: import 'module'
        if import.specifiers.is_empty() {
            self.imports.push(self.create_import_info(
                TypeScriptImportType::SideEffectImport,
                source_path,
                None,
                import.span(),
            ));
            return;
        }

        // Handle each specifier
        for specifier in &import.specifiers {
            match specifier {
                ImportSpecifier::Named(named) => {
                    self.handle_named_import_specifier(named, &source_path);
                }
                ImportSpecifier::Default(default) => {
                    self.handle_default_import_specifier(default, &source_path);
                }
                ImportSpecifier::Namespace(namespace) => {
                    self.handle_namespace_import_specifier(namespace, &source_path);
                }
            }
        }
    }

    fn handle_named_import_specifier(&mut self, named: &ImportNamedSpecifier, source_path: &str) {
        let import_name = match &named.imported {
            Some(name) => match name {
                swc_ecma_ast::ModuleExportName::Ident(ident) => ident.sym.to_string(),
                swc_ecma_ast::ModuleExportName::Str(str_lit) => str_lit.value.to_string(),
            },
            None => named.local.sym.to_string(),
        };

        let local_name = named.local.sym.to_string();

        let (import_type, identifier) = if import_name != local_name {
            // Aliased import: import { foo as bar } from 'module'
            (
                TypeScriptImportType::AliasedImport,
                ImportIdentifier {
                    name: import_name,
                    alias: Some(local_name),
                },
            )
        } else {
            // Named import: import { foo } from 'module'
            (
                TypeScriptImportType::NamedImport,
                ImportIdentifier {
                    name: import_name,
                    alias: None,
                },
            )
        };

        self.imports.push(self.create_import_info(
            import_type,
            source_path.to_string(),
            Some(identifier),
            named.span(),
        ));
    }

    fn handle_default_import_specifier(
        &mut self,
        default: &ImportDefaultSpecifier,
        source_path: &str,
    ) {
        let identifier = ImportIdentifier {
            name: default.local.sym.to_string(),
            alias: None,
        };

        self.imports.push(self.create_import_info(
            TypeScriptImportType::DefaultImport,
            source_path.to_string(),
            Some(identifier),
            default.span(),
        ));
    }

    fn handle_namespace_import_specifier(
        &mut self,
        namespace: &ImportStarAsSpecifier,
        source_path: &str,
    ) {
        let identifier = ImportIdentifier {
            name: "*".to_string(),
            alias: Some(namespace.local.sym.to_string()),
        };

        self.imports.push(self.create_import_info(
            TypeScriptImportType::NamespaceImport,
            source_path.to_string(),
            Some(identifier),
            namespace.span(),
        ));
    }

    fn handle_var_declarator(&mut self, declarator: &VarDeclarator) {
        if let Some(init) = &declarator.init {
            match init.as_ref() {
                // Handle: const foo = require('module') or const foo = import('module')
                Expr::Call(call) => {
                    if let Some(source_path) = self.extract_call_source(call) {
                        self.handle_require_or_import_assignment(declarator, &source_path, call);
                    }
                }
                // Handle: const foo = await require('module') or const foo = await import('module')
                Expr::Await(await_expr) => {
                    if let Expr::Call(call) = await_expr.arg.as_ref()
                        && let Some(source_path) = self.extract_call_source(call)
                    {
                        self.handle_require_or_import_assignment(declarator, &source_path, call);
                    }
                }
                _ => {}
            }
        }
    }

    fn handle_require_or_import_assignment(
        &mut self,
        declarator: &VarDeclarator,
        source_path: &str,
        _call: &CallExpr,
    ) {
        match &declarator.name {
            swc_ecma_ast::Pat::Ident(ident) => {
                // Simple assignment: const foo = require('module')
                let identifier = ImportIdentifier {
                    name: ident.id.sym.to_string(),
                    alias: None,
                };
                self.imports.push(self.create_import_info(
                    TypeScriptImportType::SvaRequireOrImport,
                    source_path.to_string(),
                    Some(identifier),
                    declarator.span(),
                ));
            }
            swc_ecma_ast::Pat::Object(obj_pat) => {
                // Destructuring: const { foo, bar: baz } = require('module')
                for prop in &obj_pat.props {
                    match prop {
                        swc_ecma_ast::ObjectPatProp::KeyValue(kv) => {
                            // Aliased destructuring: { foo: bar }
                            if let (
                                swc_ecma_ast::PropName::Ident(key),
                                swc_ecma_ast::Pat::Ident(value),
                            ) = (&kv.key, kv.value.as_ref())
                            {
                                let identifier = ImportIdentifier {
                                    name: key.sym.to_string(),
                                    alias: Some(value.id.sym.to_string()),
                                };
                                self.imports.push(self.create_import_info(
                                    TypeScriptImportType::AliasedImportOrRequire,
                                    source_path.to_string(),
                                    Some(identifier),
                                    kv.span(),
                                ));
                            }
                        }
                        swc_ecma_ast::ObjectPatProp::Assign(assign) => {
                            // Simple destructuring: { foo }
                            let identifier = ImportIdentifier {
                                name: assign.key.sym.to_string(),
                                alias: None,
                            };
                            self.imports.push(self.create_import_info(
                                TypeScriptImportType::DestructuredImportOrRequire,
                                source_path.to_string(),
                                Some(identifier),
                                assign.span(),
                            ));
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_standalone_call(&mut self, call: &CallExpr) {
        // Handle standalone require/import calls: require('module'); import('module');
        if let Some(source_path) = self.extract_call_source(call) {
            self.imports.push(self.create_import_info(
                TypeScriptImportType::SideEffectImportOrRequire,
                source_path,
                None,
                call.span(),
            ));
        }
    }
}

impl Visit for SwcImportExtractor {
    fn visit_module_decl(&mut self, decl: &ModuleDecl) {
        match decl {
            ModuleDecl::Import(import) => {
                self.handle_import_decl(import);
            }
            ModuleDecl::ExportAll(_) => {
                // Handle re-exports: export * from 'module'
                // TODO: Add support for re-exports if needed
            }
            ModuleDecl::ExportNamed(named_export) => {
                // Handle re-exports: export { foo } from 'module'
                if let Some(_src) = &named_export.src {
                    // TODO: Add support for named re-exports if needed
                }
            }
            _ => {}
        }

        // Continue visiting children
        decl.visit_children_with(self);
    }

    fn visit_var_decl(&mut self, var_decl: &VarDecl) {
        for declarator in &var_decl.decls {
            self.handle_var_declarator(declarator);
        }

        // Don't visit children as we've already processed all declarators
    }

    fn visit_expr_stmt(&mut self, stmt: &swc_ecma_ast::ExprStmt) {
        // Handle expression statements that might contain standalone calls
        match stmt.expr.as_ref() {
            Expr::Call(call) => {
                self.handle_standalone_call(call);
            }
            Expr::Await(await_expr) => {
                if let Expr::Call(call) = await_expr.arg.as_ref() {
                    self.handle_standalone_call(call);
                }
            }
            _ => {}
        }

        // Continue visiting children to handle nested structures
        stmt.visit_children_with(self);
    }

    // Handle TypeScript import assignment: import foo = require('module')
    fn visit_ts_import_equals_decl(&mut self, import_eq: &swc_ecma_ast::TsImportEqualsDecl) {
        if let swc_ecma_ast::TsModuleRef::TsExternalModuleRef(ext_ref) = &import_eq.module_ref {
            let source_path = self.clean_source_string(&ext_ref.expr.value);
            let identifier = ImportIdentifier {
                name: import_eq.id.sym.to_string(),
                alias: None,
            };

            self.imports.push(self.create_import_info(
                TypeScriptImportType::ImportAndRequire,
                source_path,
                Some(identifier),
                import_eq.span(),
            ));
        }

        // Continue visiting children
        import_eq.visit_children_with(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typescript::parser::parse_ast;

    #[test]
    fn test_swc_import_extraction_es6() {
        let code = r#"
        import React, { useState, useEffect } from 'react';
        import * as fs from 'fs';
        import './styles.css';
        "#;

        let ast = parse_ast(
            crate::typescript::parser::EcmaDialect::TypeScript,
            "test.ts",
            code,
        )
        .unwrap();

        let imports = extract_swc_imports(&ast);

        assert_eq!(imports.len(), 5);

        // Check default import
        let default_import = imports
            .iter()
            .find(|i| matches!(i.import_type, TypeScriptImportType::DefaultImport))
            .unwrap();
        assert_eq!(default_import.import_path, "react");
        assert_eq!(default_import.identifier.as_ref().unwrap().name, "React");

        // Check named imports
        let named_imports: Vec<_> = imports
            .iter()
            .filter(|i| matches!(i.import_type, TypeScriptImportType::NamedImport))
            .collect();
        assert_eq!(named_imports.len(), 2);

        // Check namespace import
        let namespace_import = imports
            .iter()
            .find(|i| matches!(i.import_type, TypeScriptImportType::NamespaceImport))
            .unwrap();
        assert_eq!(namespace_import.import_path, "fs");
        assert_eq!(namespace_import.identifier.as_ref().unwrap().name, "*");
        assert_eq!(
            namespace_import.identifier.as_ref().unwrap().alias,
            Some("fs".to_string())
        );

        // Check side effect import
        let side_effect_import = imports
            .iter()
            .find(|i| matches!(i.import_type, TypeScriptImportType::SideEffectImport))
            .unwrap();
        assert_eq!(side_effect_import.import_path, "./styles.css");
        assert!(side_effect_import.identifier.is_none());
    }

    #[test]
    fn test_swc_import_extraction_require() {
        let code = r#"
        const fs = require('fs');
        const { readFile, writeFile } = require('fs');
        const { readFile: fsRead } = require('fs');
        require('reflect-metadata');
        "#;

        let ast = parse_ast(
            crate::typescript::parser::EcmaDialect::TypeScript,
            "test.ts",
            code,
        )
        .unwrap();

        let imports = extract_swc_imports(&ast);

        assert_eq!(imports.len(), 5);

        // Check simple require
        let simple_require = imports
            .iter()
            .find(|i| matches!(i.import_type, TypeScriptImportType::SvaRequireOrImport))
            .unwrap();
        assert_eq!(simple_require.import_path, "fs");
        assert_eq!(simple_require.identifier.as_ref().unwrap().name, "fs");

        // Check destructured require
        let destructured_imports: Vec<_> = imports
            .iter()
            .filter(|i| {
                matches!(
                    i.import_type,
                    TypeScriptImportType::DestructuredImportOrRequire
                )
            })
            .collect();
        assert_eq!(destructured_imports.len(), 2);

        // Check aliased destructured require
        let aliased_import = imports
            .iter()
            .find(|i| matches!(i.import_type, TypeScriptImportType::AliasedImportOrRequire))
            .unwrap();
        assert_eq!(aliased_import.import_path, "fs");
        assert_eq!(aliased_import.identifier.as_ref().unwrap().name, "readFile");
        assert_eq!(
            aliased_import.identifier.as_ref().unwrap().alias,
            Some("fsRead".to_string())
        );

        // Check side effect require
        let side_effect_require = imports
            .iter()
            .find(|i| {
                matches!(
                    i.import_type,
                    TypeScriptImportType::SideEffectImportOrRequire
                )
            })
            .unwrap();
        assert_eq!(side_effect_require.import_path, "reflect-metadata");
        assert!(side_effect_require.identifier.is_none());
    }

    #[test]
    fn test_swc_import_extraction_typescript_import_equals() {
        let code = r#"
        import express = require('express');
        "#;

        let ast = parse_ast(
            crate::typescript::parser::EcmaDialect::TypeScript,
            "test.ts",
            code,
        )
        .unwrap();

        let imports = extract_swc_imports(&ast);

        assert_eq!(imports.len(), 1);

        let import_equals = &imports[0];
        assert!(matches!(
            import_equals.import_type,
            TypeScriptImportType::ImportAndRequire
        ));
        assert_eq!(import_equals.import_path, "express");
        assert_eq!(import_equals.identifier.as_ref().unwrap().name, "express");
        assert!(import_equals.identifier.as_ref().unwrap().alias.is_none());
    }

    #[test]
    fn test_swc_import_extraction_await_calls() {
        let code = r#"
        const mod1 = await import('module1');
        const mod2 = await require('module2');
        await import('side-effect');
        "#;

        let ast = parse_ast(
            crate::typescript::parser::EcmaDialect::TypeScript,
            "test.ts",
            code,
        )
        .unwrap();

        let imports = extract_swc_imports(&ast);

        assert_eq!(imports.len(), 3);

        // Check await import assignment
        let await_imports: Vec<_> = imports
            .iter()
            .filter(|i| matches!(i.import_type, TypeScriptImportType::SvaRequireOrImport))
            .collect();
        assert_eq!(await_imports.len(), 2);

        // Check await side effect
        let side_effect = imports
            .iter()
            .find(|i| {
                matches!(
                    i.import_type,
                    TypeScriptImportType::SideEffectImportOrRequire
                )
            })
            .unwrap();
        assert_eq!(side_effect.import_path, "side-effect");
        assert!(side_effect.identifier.is_none());
    }
}
