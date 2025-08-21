use super::super::types::TypeScriptAst;
use crate::typescript::types::{
    TypeScriptDefinitionInfo, TypeScriptDefinitionType, TypeScriptFqn, TypeScriptFqnPart,
    TypeScriptScopeStack,
};
use crate::utils::{Position, Range};
use smallvec::smallvec;
use std::sync::Arc;
use swc_common::Spanned;
use swc_common::source_map::SmallPos;
use swc_common::{SourceMap, Span, sync::Lrc};
use swc_ecma_ast::{
    ClassDecl, Decl, FnDecl, TsEnumDecl, TsInterfaceDecl, TsModuleDecl, TsTypeAliasDecl, VarDecl,
    VarDeclKind, VarDeclarator,
};
use swc_ecma_visit::{Visit, VisitWith};

/// Extracts definitions from an SWC Module AST
pub fn extract_swc_definitions(ast: &TypeScriptAst) -> Vec<TypeScriptDefinitionInfo> {
    let mut extractor = SwcDefinitionExtractor::new(ast.source_map.clone());
    ast.module.visit_with(&mut extractor);
    extractor.definitions
}

/// Visitor that extracts definitions from SWC AST nodes
struct SwcDefinitionExtractor {
    definitions: Vec<TypeScriptDefinitionInfo>,
    scope_stack: TypeScriptScopeStack,
    source_map: Lrc<SourceMap>,
}

impl SwcDefinitionExtractor {
    fn new(source_map: Lrc<SourceMap>) -> Self {
        Self {
            source_map,
            definitions: Vec::new(),
            scope_stack: smallvec![],
        }
    }

    fn span_to_range(&self, span: Span) -> Range {
        let lo = self.source_map.lookup_char_pos_adj(span.lo);
        let hi = self.source_map.lookup_char_pos_adj(span.hi);
        Range::new(
            Position::new(lo.line, lo.col.to_usize()),
            Position::new(hi.line, hi.col.to_usize()),
            (span.lo.to_usize(), span.hi.to_usize()),
        )
    }

    fn create_fqn(
        &self,
        name: &str,
        def_type: TypeScriptDefinitionType,
        span: Span,
    ) -> TypeScriptFqn {
        let mut fqn_parts = self.scope_stack.clone();
        let new_part = TypeScriptFqnPart::new(def_type, name.to_string(), self.span_to_range(span));
        fqn_parts.push(new_part);
        Arc::new(fqn_parts)
    }

    fn add_definition(&mut self, name: &str, def_type: TypeScriptDefinitionType, span: Span) {
        let fqn = self.create_fqn(name, def_type, span);
        let definition = TypeScriptDefinitionInfo::new(
            def_type,
            name.to_string(),
            fqn,
            self.span_to_range(span),
        );
        self.definitions.push(definition);
    }

    fn enter_scope(&mut self, name: &str, def_type: TypeScriptDefinitionType, span: Span) {
        let new_part = TypeScriptFqnPart::new(def_type, name.to_string(), self.span_to_range(span));
        self.scope_stack.push(new_part);
    }

    fn exit_scope(&mut self) {
        self.scope_stack.pop();
    }
}

impl Visit for SwcDefinitionExtractor {
    fn visit_decl(&mut self, decl: &Decl) {
        match decl {
            Decl::Class(class_decl) => {
                self.visit_class_decl(class_decl);
            }
            Decl::Fn(fn_decl) => {
                self.visit_fn_decl(fn_decl);
            }
            Decl::Var(var_decl) => {
                self.visit_var_decl(var_decl);
            }
            Decl::TsInterface(interface_decl) => {
                self.visit_ts_interface_decl(interface_decl);
            }
            Decl::TsTypeAlias(type_alias_decl) => {
                self.visit_ts_type_alias_decl(type_alias_decl);
            }
            Decl::TsEnum(enum_decl) => {
                self.visit_ts_enum_decl(enum_decl);
            }
            // Decl::TsModule(module_decl) => {
            //     self.visit_ts_module_decl(module_decl);
            // }
            _ => {
                // Handle other declaration types or continue visiting children
                decl.visit_children_with(self);
            }
        }
    }

    fn visit_class_decl(&mut self, class_decl: &ClassDecl) {
        let name = class_decl.ident.sym.as_ref();
        self.add_definition(name, TypeScriptDefinitionType::Class, class_decl.span());

        // Enter class scope for methods
        self.enter_scope(name, TypeScriptDefinitionType::Class, class_decl.span());

        // Visit class body for methods
        class_decl.class.visit_with(self);

        self.exit_scope();
    }

    fn visit_class_method(&mut self, node: &swc_ecma_ast::ClassMethod) {
        let name = node.key.as_ident().expect("Expected method name");
        let name = name.sym.as_ref();
        self.add_definition(name, TypeScriptDefinitionType::Method, node.span());
    }

    fn visit_fn_decl(&mut self, fn_decl: &FnDecl) {
        let name = fn_decl.ident.sym.as_ref();
        self.add_definition(name, TypeScriptDefinitionType::Function, fn_decl.span());

        // Enter function scope
        self.enter_scope(name, TypeScriptDefinitionType::Function, fn_decl.span());

        // Visit function body
        fn_decl.function.visit_with(self);

        self.exit_scope();
    }

    fn visit_var_decl(&mut self, var_decl: &VarDecl) {
        for declarator in &var_decl.decls {
            self.visit_var_declarator(declarator, var_decl.kind);
        }
    }

    fn visit_ts_interface_decl(&mut self, interface_decl: &TsInterfaceDecl) {
        let name = interface_decl.id.sym.as_ref();
        self.add_definition(
            name,
            TypeScriptDefinitionType::Interface,
            interface_decl.span(),
        );

        // Enter interface scope
        self.enter_scope(
            name,
            TypeScriptDefinitionType::Interface,
            interface_decl.span(),
        );

        // Visit interface body
        interface_decl.visit_children_with(self);

        self.exit_scope();
    }

    fn visit_ts_type_alias_decl(&mut self, type_alias_decl: &TsTypeAliasDecl) {
        let name = type_alias_decl.id.sym.as_ref();
        self.add_definition(name, TypeScriptDefinitionType::Type, type_alias_decl.span());
    }

    fn visit_ts_enum_decl(&mut self, enum_decl: &TsEnumDecl) {
        let name = enum_decl.id.sym.as_ref();
        self.add_definition(name, TypeScriptDefinitionType::Enum, enum_decl.span());

        // Enter enum scope
        self.enter_scope(name, TypeScriptDefinitionType::Enum, enum_decl.span());

        // Visit enum members
        enum_decl.visit_children_with(self);

        self.exit_scope();
    }

    fn visit_ts_module_decl(&mut self, module_decl: &TsModuleDecl) {
        if let Some(name) = module_decl.id.as_ident() {
            let name_str = name.sym.as_ref();
            self.add_definition(
                name_str,
                TypeScriptDefinitionType::Namespace,
                module_decl.span(),
            );

            // Enter namespace scope
            self.enter_scope(
                name_str,
                TypeScriptDefinitionType::Namespace,
                module_decl.span(),
            );

            // Visit namespace body
            module_decl.visit_children_with(self);

            self.exit_scope();
        }
    }
}

impl SwcDefinitionExtractor {
    fn visit_var_declarator(&mut self, declarator: &VarDeclarator, _kind: VarDeclKind) {
        if let Some(name) = declarator.name.as_ident() {
            let name_str = name.id.sym.as_ref();

            // Check if this is a function assignment
            if let Some(init) = &declarator.init {
                match init.as_ref() {
                    swc_ecma_ast::Expr::Arrow(_) => {
                        self.add_definition(
                            name_str,
                            TypeScriptDefinitionType::NamedArrowFunction,
                            declarator.span(),
                        );
                    }
                    swc_ecma_ast::Expr::Fn(_) => {
                        self.add_definition(
                            name_str,
                            TypeScriptDefinitionType::NamedFunctionExpression,
                            declarator.span(),
                        );
                    }
                    swc_ecma_ast::Expr::Class(_) => {
                        self.add_definition(
                            name_str,
                            TypeScriptDefinitionType::NamedClassExpression,
                            declarator.span(),
                        );
                    }
                    // swc_ecma_ast::Expr::Call(_) => {
                    //     // This could be a named call expression like `const POST = withSession(...)`
                    //     self.add_definition(
                    //         name_str,
                    //         TypeScriptDefinitionType::NamedCallExpression,
                    //         declarator.span(),
                    //     );
                    // }
                    _ => {
                        // Regular variable declaration - we might not want to track these
                        // or we could add a Variable definition type
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typescript::parser::parse_ast;
    use crate::typescript::types::TypeScriptDefinitionType;

    #[test]
    fn test_swc_class_definition_extraction() {
        let code = r#"
        class MyClass {
            method() {
                return 42;
            }
        }
        "#;

        let ast = parse_ast(
            crate::typescript::parser::EcmaDialect::TypeScript,
            "test.ts",
            code,
        )
        .unwrap();

        for item in &ast.module.body {
            println!("Item: {:?}", item);
        }

        let definitions = extract_swc_definitions(&ast);

        assert_eq!(definitions.len(), 2);
        assert_eq!(definitions[0].name, "MyClass");
        assert_eq!(
            definitions[0].definition_type,
            TypeScriptDefinitionType::Class
        );

        assert_eq!(definitions[1].name, "method");
        assert_eq!(
            definitions[1].definition_type,
            TypeScriptDefinitionType::Method
        );

        for definition in definitions {
            println!("Definition: {:?}", definition);
        }
    }

    #[test]
    fn test_swc_function_definition_extraction() {
        let code = r#"
            function myFunction() {
                return 42;
            }
        "#;

        let module = parse_ast(
            crate::typescript::parser::EcmaDialect::TypeScript,
            "test.ts",
            code,
        )
        .unwrap();

        let definitions = extract_swc_definitions(&module);

        assert_eq!(definitions.len(), 1);
        assert_eq!(definitions[0].name, "myFunction");
        assert_eq!(
            definitions[0].definition_type,
            TypeScriptDefinitionType::Function
        );
    }

    #[test]
    fn test_swc_typescript_definitions() {
        let code = r#"
            interface MyInterface {
                prop: string;
            }
            
            type MyType = string | number;
            
            enum MyEnum {
                A, B, C
            }
            
            namespace MyNamespace {
                export const value = 42;
            }
        "#;

        let module = parse_ast(
            crate::typescript::parser::EcmaDialect::TypeScript,
            "test.ts",
            code,
        )
        .unwrap();

        let definitions = extract_swc_definitions(&module);

        assert_eq!(definitions.len(), 4);

        let interface_def = definitions
            .iter()
            .find(|d| d.name == "MyInterface")
            .unwrap();
        assert_eq!(
            interface_def.definition_type,
            TypeScriptDefinitionType::Interface
        );

        let type_def = definitions.iter().find(|d| d.name == "MyType").unwrap();
        assert_eq!(type_def.definition_type, TypeScriptDefinitionType::Type);

        let enum_def = definitions.iter().find(|d| d.name == "MyEnum").unwrap();
        assert_eq!(enum_def.definition_type, TypeScriptDefinitionType::Enum);

        let namespace_def = definitions
            .iter()
            .find(|d| d.name == "MyNamespace")
            .unwrap();
        assert_eq!(
            namespace_def.definition_type,
            TypeScriptDefinitionType::Namespace
        );
    }

    #[test]
    fn test_swc_arrow_function_extraction() {
        let code = r#"
            const myArrowFunction = () => {
                return 42;
            };
            
            // Note that call expressions are not supported yet
            const myCallExpression = withSession(async () => {
                return "hello";
            });
        "#;

        let module = parse_ast(
            crate::typescript::parser::EcmaDialect::TypeScript,
            "test.ts",
            code,
        )
        .unwrap();

        let definitions = extract_swc_definitions(&module);

        assert_eq!(definitions.len(), 1);

        let arrow_def = definitions
            .iter()
            .find(|d| d.name == "myArrowFunction")
            .unwrap();
        assert_eq!(
            arrow_def.definition_type,
            TypeScriptDefinitionType::NamedArrowFunction
        );
    }
}
