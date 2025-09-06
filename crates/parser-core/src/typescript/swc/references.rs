use super::super::types::TypeScriptSwcAst;
use super::utils::apply_swc_resolver;
use crate::references::ReferenceTarget;
use crate::typescript::swc::types::{
    AssignmentInfo, AssignmentSource, TypeScriptReferenceInfo, TypeScriptReferenceTarget,
    TypeScriptReferenceType, TypeScriptSwcTargetResolution,
};
use crate::typescript::types::{TypeScriptImportedSymbolInfo, TypeScriptSwcDefinitionInfo};
use crate::utils::{Position, Range};
use std::collections::HashMap;
use swc_common::{Mark, SourceMap, Span, SyntaxContext, sync::Lrc};
use swc_ecma_ast::{
    AssignExpr, CallExpr, Callee, Expr, MemberExpr, Module, NewExpr, ReturnStmt, VarDeclarator,
};
use swc_ecma_visit::{Visit, VisitWith};

pub fn extract_swc_references(
    ast: &TypeScriptSwcAst,
    definitions: &[TypeScriptSwcDefinitionInfo],
    _imports: &[TypeScriptImportedSymbolInfo],
) -> Vec<TypeScriptReferenceInfo> {
    apply_swc_resolver(ast, |module, unresolved_mark, top_level_mark| {
        let mut extractor = SwcReferenceExtractor::new(
            ast.source_map.clone(),
            definitions,
            unresolved_mark,
            top_level_mark,
            module.clone(),
        );
        module.visit_with(&mut extractor);
        extractor.references
    })
}

/// Visitor that extracts references from SWC AST nodes
struct SwcReferenceExtractor {
    references: Vec<TypeScriptReferenceInfo>,
    source_map: Lrc<SourceMap>,
    definition_lookup: HashMap<Option<SyntaxContext>, Vec<TypeScriptSwcDefinitionInfo>>,
    assignment_lookup: HashMap<SyntaxContext, Vec<AssignmentInfo>>,
    unresolved_mark: Mark,
    _top_level_mark: Mark,
    module: Module, // Store reference to the module for AST analysis
}

impl SwcReferenceExtractor {
    fn new(
        source_map: Lrc<SourceMap>,
        definitions: &[TypeScriptSwcDefinitionInfo],
        unresolved_mark: Mark,
        top_level_mark: Mark,
        module: Module,
    ) -> Self {
        // Collect definitions by syntax context
        let mut definition_lookup: HashMap<
            Option<SyntaxContext>,
            Vec<TypeScriptSwcDefinitionInfo>,
        > = HashMap::new();
        for definition in definitions {
            let syntax_context = definition
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.syntax_context);
            definition_lookup
                .entry(syntax_context)
                .or_default()
                .push(definition.clone());
        }

        Self {
            source_map,
            references: Vec::new(),
            definition_lookup,
            assignment_lookup: HashMap::new(),
            unresolved_mark,
            _top_level_mark: top_level_mark,
            module,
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

    fn resolve_reference(
        &self,
        name: &str,
        syntax_context: SyntaxContext,
    ) -> TypeScriptReferenceTarget {
        // Check if this is an unresolved reference (global/external)
        if syntax_context.has_mark(self.unresolved_mark) {
            return ReferenceTarget::Unresolved();
        }

        println!(
            "Resolving reference: {} in syntax context: {:?}",
            name, syntax_context
        );

        // First, try direct definition lookup in the specific context
        if let Some(definitions) = self.definition_lookup.get(&Some(syntax_context)) {
            for definition in definitions {
                if definition.name == name {
                    return ReferenceTarget::Resolved(TypeScriptSwcTargetResolution::Definition(
                        definition.clone(),
                    ));
                }
            }
        }

        // If not found in specific context, try the None context (global/class-level definitions)
        if let Some(definitions) = self.definition_lookup.get(&None) {
            for definition in definitions {
                if definition.name == name {
                    return ReferenceTarget::Resolved(TypeScriptSwcTargetResolution::Definition(
                        definition.clone(),
                    ));
                }
            }
        }

        // If not found directly, try backtracking through assignments
        self.backtrack_through_assignments(name, syntax_context)
    }

    fn backtrack_through_assignments(
        &self,
        name: &str,
        syntax_context: SyntaxContext,
    ) -> TypeScriptReferenceTarget {
        println!(
            "Backtracking assignments for: {} in context: {:?}",
            name, syntax_context
        );

        // Look for assignments in the current context
        if let Some(assignments) = self.assignment_lookup.get(&syntax_context) {
            for assignment in assignments {
                if assignment.target_name == name {
                    println!(
                        "Found assignment: {} -> {:?}",
                        name, assignment.source_expression
                    );
                    return self.resolve_assignment_source(&assignment.source_expression);
                }
            }
        }

        // If not found in current context, try other scopes
        // This searches across all scopes for potential assignments
        for (ctx, assignments) in &self.assignment_lookup {
            if *ctx != syntax_context {
                for assignment in assignments {
                    if assignment.target_name == name {
                        println!(
                            "Found assignment in different scope: {} -> {:?}",
                            name, assignment.source_expression
                        );
                        return self.resolve_assignment_source(&assignment.source_expression);
                    }
                }
            }
        }

        ReferenceTarget::Unresolved()
    }

    fn resolve_assignment_source(&self, source: &AssignmentSource) -> TypeScriptReferenceTarget {
        match source {
            AssignmentSource::Identifier(ident_name, ident_context) => {
                // Recursively resolve the identifier
                self.resolve_reference(ident_name, *ident_context)
            }
            AssignmentSource::MemberAccess {
                object,
                property,
                object_context,
            } => {
                println!("Resolving member access: {}.{}", object, property);

                // First resolve the object
                let object_target = self.resolve_reference(object, *object_context);

                match object_target {
                    ReferenceTarget::Resolved(TypeScriptSwcTargetResolution::Definition(def)) => {
                        println!(
                            "Looking for property {} in definition {}",
                            property, def.name
                        );

                        // First, try to find the property directly in the resolved definition's scope
                        let direct_result = self.find_property_in_definition_scope(&def, property);
                        if let ReferenceTarget::Resolved(_) = direct_result {
                            return direct_result;
                        }

                        // If not found directly, and this is a function, check if it returns a constructor
                        if def.definition_type
                            == crate::typescript::types::TypeScriptDefinitionType::Function
                            && let Some(constructor_type) = self.analyze_function_return_type(&def)
                        {
                            println!(
                                "Function {} returns constructor: {}",
                                def.name, constructor_type
                            );
                            // Look for the property in the constructor's class
                            return self.find_property_in_class(&constructor_type, property);
                        }

                        ReferenceTarget::Unresolved()
                    }
                    _ => ReferenceTarget::Unresolved(),
                }
            }
            AssignmentSource::FunctionCall {
                callee,
                callee_context,
            } => {
                // Resolve the function being called
                self.resolve_reference(callee, *callee_context)
            }
        }
    }

    fn is_definition_in_scope(
        &self,
        container_def: &TypeScriptSwcDefinitionInfo,
        target_def: &TypeScriptSwcDefinitionInfo,
    ) -> bool {
        // Check if target_def's FQN starts with container_def's FQN
        // This means target_def is defined within container_def's scope

        if container_def.fqn.len() >= target_def.fqn.len() {
            return false;
        }

        for (i, container_part) in container_def.fqn.iter().enumerate() {
            if i >= target_def.fqn.len() {
                return false;
            }

            if container_part.node_name != target_def.fqn[i].node_name {
                return false;
            }
        }

        true
    }

    fn add_assignment(&mut self, assignment: AssignmentInfo) {
        println!(
            "Recording assignment: {} -> {:?}",
            assignment.target_name, assignment.source_expression
        );
        self.assignment_lookup
            .entry(assignment.syntax_context)
            .or_default()
            .push(assignment);
    }

    fn find_property_in_definition_scope(
        &self,
        def: &TypeScriptSwcDefinitionInfo,
        property: &str,
    ) -> TypeScriptReferenceTarget {
        // Find definitions with the same base FQN as the object
        for definitions in self.definition_lookup.values() {
            for definition in definitions {
                if definition.name == property {
                    // Check if this definition is within the same class/scope
                    // by comparing FQN prefixes
                    if self.is_definition_in_scope(def, definition) {
                        println!("Found matching property definition: {}", definition.name);
                        return ReferenceTarget::Resolved(
                            TypeScriptSwcTargetResolution::Definition(definition.clone()),
                        );
                    }
                }
            }
        }
        ReferenceTarget::Unresolved()
    }

    fn analyze_function_return_type(&self, def: &TypeScriptSwcDefinitionInfo) -> Option<String> {
        // First try to analyze the actual function body by finding it in the AST
        if let Some(constructor_type) = self.analyze_function_body(def) {
            return Some(constructor_type);
        }

        // Fallback to pattern-based analysis
        self.analyze_function_return_pattern(def)
    }

    fn analyze_function_body(&self, def: &TypeScriptSwcDefinitionInfo) -> Option<String> {
        // Find the function declaration in the module and analyze its body
        let mut analyzer = FunctionVisitor::new(&def.name);
        self.module.visit_with(&mut analyzer);
        analyzer.detected_constructor_type
    }

    fn analyze_function_return_pattern(
        &self,
        _def: &TypeScriptSwcDefinitionInfo,
    ) -> Option<String> {
        // No pattern matching based on names - only rely on actual AST analysis
        None
    }

    fn find_property_in_class(
        &self,
        class_name: &str,
        property: &str,
    ) -> TypeScriptReferenceTarget {
        println!("Looking for property {} in class {}", property, class_name);

        // Find the class definition first
        for definitions in self.definition_lookup.values() {
            for class_def in definitions {
                if class_def.name == class_name
                    && class_def.definition_type
                        == crate::typescript::types::TypeScriptDefinitionType::Class
                {
                    println!("Found class definition: {}", class_def.name);

                    // Now look for the property within this class
                    return self.find_property_in_definition_scope(class_def, property);
                }
            }
        }

        ReferenceTarget::Unresolved()
    }

    fn create_assignment_from_expr(
        &self,
        target_name: &str,
        target_context: SyntaxContext,
        expr: &Expr,
        span: Span,
    ) -> Option<AssignmentInfo> {
        let source = match expr {
            // Simple identifier assignment: const x = y;
            Expr::Ident(ident) => Some(AssignmentSource::Identifier(
                ident.sym.to_string(),
                ident.ctxt,
            )),
            // Member access assignment: const x = obj.prop;
            Expr::Member(member_expr) => {
                if let (Some(obj_ident), swc_ecma_ast::MemberProp::Ident(prop_ident)) =
                    (member_expr.obj.as_ident(), &member_expr.prop)
                {
                    Some(AssignmentSource::MemberAccess {
                        object: obj_ident.sym.to_string(),
                        property: prop_ident.sym.to_string(),
                        object_context: obj_ident.ctxt,
                    })
                } else {
                    None
                }
            }
            // Function call assignment: const x = func();
            Expr::Call(call_expr) => {
                if let Callee::Expr(callee_expr) = &call_expr.callee {
                    if let Expr::Ident(ident) = callee_expr.as_ref() {
                        Some(AssignmentSource::FunctionCall {
                            callee: ident.sym.to_string(),
                            callee_context: ident.ctxt,
                        })
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            _ => None,
        };

        source.map(|src| AssignmentInfo {
            target_name: target_name.to_string(),
            source_expression: src,
            syntax_context: target_context,
            _span: span,
        })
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
            None, // metadata
            None, // scope - we'll add this later
        );

        self.references.push(reference);
    }
}

impl Visit for SwcReferenceExtractor {
    fn visit_call_expr(&mut self, call: &CallExpr) {
        if let Callee::Expr(expr) = &call.callee {
            match expr.as_ref() {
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
                Expr::Member(member_expr) => {
                    // For member expressions, we need to handle the property access differently
                    // The prop field in MemberExpr is an MemberProp enum, not an Ident directly
                    if let swc_ecma_ast::MemberProp::Ident(prop_ident) = &member_expr.prop {
                        self.add_reference(
                            prop_ident.sym.to_string(),
                            prop_ident.span,
                            None, // IdentName doesn't have syntax context
                            TypeScriptReferenceType::MethodCall,
                        );
                    }
                }
                _ => {}
            }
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

    fn visit_var_declarator(&mut self, declarator: &VarDeclarator) {
        if let Some(name_ident) = declarator.name.as_ident()
            && let Some(init) = &declarator.init
        {
            let assignment = self.create_assignment_from_expr(
                name_ident.id.sym.as_ref(),
                name_ident.id.ctxt,
                init,
                declarator.span,
            );

            if let Some(assignment) = assignment {
                self.add_assignment(assignment);
            }
        }

        // Continue visiting children
        declarator.visit_children_with(self);
    }

    fn visit_assign_expr(&mut self, assign: &AssignExpr) {
        if let Some(left_ident) = assign.left.as_ident() {
            let assignment = self.create_assignment_from_expr(
                left_ident.id.sym.as_ref(),
                left_ident.id.ctxt,
                &assign.right,
                assign.span,
            );

            if let Some(assignment) = assignment {
                self.add_assignment(assignment);
            }
        }

        // Continue visiting children
        assign.visit_children_with(self);
    }

    fn visit_member_expr(&mut self, member_expr: &MemberExpr) {
        // Handle member access for property references
        if let (Some(_obj_ident), swc_ecma_ast::MemberProp::Ident(prop_ident)) =
            (member_expr.obj.as_ident(), &member_expr.prop)
        {
            // Add reference for the property access
            self.add_reference(
                prop_ident.sym.to_string(),
                prop_ident.span,
                None, // IdentName doesn't have syntax context
                TypeScriptReferenceType::PropertyAccess,
            );
        }

        // Continue visiting children
        member_expr.visit_children_with(self);
    }
}

/// Visitor that analyzes function bodies to detect return statement patterns
struct FunctionVisitor {
    target_function_name: String,
    detected_constructor_type: Option<String>,
    in_target_function: bool,
}

impl FunctionVisitor {
    fn new(function_name: &str) -> Self {
        Self {
            target_function_name: function_name.to_string(),
            detected_constructor_type: None,
            in_target_function: false,
        }
    }
}

impl Visit for FunctionVisitor {
    fn visit_fn_decl(&mut self, fn_decl: &swc_ecma_ast::FnDecl) {
        if fn_decl.ident.sym.as_ref() == self.target_function_name {
            self.in_target_function = true;
            fn_decl.function.visit_with(self);
            self.in_target_function = false;
        } else {
            fn_decl.visit_children_with(self);
        }
    }

    fn visit_return_stmt(&mut self, return_stmt: &ReturnStmt) {
        if self.in_target_function
            && let Some(arg) = &return_stmt.arg
        {
            self.analyze_return_expression(arg);
        }
        return_stmt.visit_children_with(self);
    }
}

impl FunctionVisitor {
    fn analyze_return_expression(&mut self, expr: &Expr) {
        match expr {
            // Direct constructor call: return new MyClass()
            Expr::New(new_expr) => {
                if let Expr::Ident(ident) = new_expr.callee.as_ref() {
                    self.detected_constructor_type = Some(ident.sym.to_string());
                }
            }
            // Variable return: return instance;
            Expr::Ident(ident) => {
                // TODO: Trace variable assignments within the same function
                let _var_name = ident.sym.as_ref();
            }
            // Call expression: return someFunction()
            Expr::Call(_call_expr) => {
                // TODO: Implement recursive function analysis
            }
            // Block expression: return { ... }
            Expr::Object(_obj_lit) => {}
            // Array expression: return [...]
            Expr::Array(_arr_lit) => {}
            // Assignment: return (variable = new Something())
            Expr::Assign(assign_expr) => {
                // Analyze the right side of the assignment
                self.analyze_return_expression(&assign_expr.right);
            }
            // Sequence: return (expr1, expr2, ...)
            Expr::Seq(seq_expr) => {
                // The last expression in the sequence is what's returned
                if let Some(last_expr) = seq_expr.exprs.last() {
                    self.analyze_return_expression(last_expr);
                }
            }
            // Conditional: return condition ? expr1 : expr2
            Expr::Cond(cond_expr) => {
                // TODO: Analyze both branches
                self.analyze_return_expression(&cond_expr.cons);
            }
            _ => {
                // TODO: Other expression types (literals, etc.) don't return constructors
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typescript::parser::parse_ast;
    use crate::typescript::swc::definitions::extract_swc_definitions;

    fn get_references_and_definitions(
        code: &str,
    ) -> (
        Vec<TypeScriptReferenceInfo>,
        Vec<TypeScriptSwcDefinitionInfo>,
    ) {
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
        assert!(references.iter().any(|r| r.name == "myFunction"
            && matches!(r.reference_type, TypeScriptReferenceType::FunctionCall)));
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

        let (references, _definitions) = get_references_and_definitions(code);

        println!("References found: {}", references.len());
        for ref_ in &references {
            println!("  Reference: {} ({:?})", ref_.name, ref_.reference_type);
        }

        assert!(references.iter().any(|r| r.name == "MyClass"
            && matches!(r.reference_type, TypeScriptReferenceType::ConstructorCall)));
        assert!(references.iter().any(|r| r.name == "method"
            && matches!(r.reference_type, TypeScriptReferenceType::MethodCall)));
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
            println!(
                "  Reference: {} ({:?}) - {:?}",
                ref_.name, ref_.reference_type, ref_.target
            );
        }

        // Should have both global and local function definitions
        assert_eq!(
            definitions
                .iter()
                .filter(|d| d.name == "globalFunction")
                .count(),
            2
        );

        // Should have function call references
        let function_calls: Vec<_> = references
            .iter()
            .filter(|r| {
                r.name == "globalFunction"
                    && matches!(r.reference_type, TypeScriptReferenceType::FunctionCall)
            })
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

    #[test]
    fn test_javascript_references_gfm_auto_complete() {
        let code = include_str!("../fixtures/javascript/references/gfm_auto_complete.js");
        let (references, _definitions) = get_references_and_definitions(code);
        println!("References found: {}", references.len());
        for ref_ in &references {
            println!(
                "  Reference: {} ({:?}) {:?}",
                ref_.name, ref_.reference_type, ref_.target
            );
        }
    }

    #[test]
    fn test_typescript_references_complex() {
        let code = include_str!("../fixtures/typescript/references/complex.ts");
        let (references, _definitions) = get_references_and_definitions(code);
        println!("References found: {}", references.len());
        for ref_ in &references {
            println!(
                "  Reference: {} ({:?}) {:?}",
                ref_.name, ref_.reference_type, ref_.target
            );
        }
    }

    #[test]
    fn test_same_scope_aliases() {
        let code = r#"
        class MyService {
            getData() {
                return this.processData();
            }
            
            processData() {
                return "processed";
            }
        }

        function createService() {
            return new MyService();
        }
        
        // Various member access patterns
        const service = createService();
        const data = service.getData();        // obj.method()
        const processor = service.processData; // obj.property
        const result = processor();            // stored_method()
        "#;

        let (references, _definitions) = get_references_and_definitions(code);
        println!("References found: {}", references.len());
        for ref_ in &references {
            println!(
                "  Reference: {} ({:?}) {:?}",
                ref_.name, ref_.reference_type, ref_.target
            );
        }
    }

    #[test]
    fn test_general_factory_pattern() {
        let code = r#"
        class UserService {
            authenticate() {
                return "authenticated";
            }
            
            validateUser() {
                return true;
            }
        }

        function makeUserService() {
            return new UserService();
        }
        
        // Test general pattern recognition
        const userSvc = makeUserService();
        const validator = userSvc.validateUser;
        const isValid = validator();
        "#;

        let (references, _definitions) = get_references_and_definitions(code);
        println!("References found: {}", references.len());
        for ref_ in &references {
            println!(
                "  Reference: {} ({:?}) {:?}",
                ref_.name, ref_.reference_type, ref_.target
            );
        }

        // Check that validator() resolves to UserService.validateUser
        let validator_refs: Vec<_> = references
            .iter()
            .filter(|r| {
                r.name == "validator"
                    && matches!(r.reference_type, TypeScriptReferenceType::FunctionCall)
            })
            .collect();

        assert_eq!(
            validator_refs.len(),
            1,
            "Should find validator function call"
        );

        if let ReferenceTarget::Resolved(TypeScriptSwcTargetResolution::Definition(def)) =
            &validator_refs[0].target
        {
            assert_eq!(
                def.name, "validateUser",
                "Should resolve to validateUser method"
            );
            assert_eq!(
                def.definition_type,
                crate::typescript::types::TypeScriptDefinitionType::Method,
                "Should be a method"
            );
        } else {
            panic!("validator() should resolve to validateUser method");
        }
    }

    #[test]
    fn test_sms_notification_handler() {
        let code = r#"
        class SmsService {
            async sendSms(to: string, message: string): Promise<void> {
                console.log(`Sending SMS to ${to}: ${message}`);
            }
        }
        
        class SmsNotificationHandler extends BaseNotificationHandler<SmsPayload> {
            private smsService: SmsService;
            
            constructor(logger: Logger, apiClient: ApiClient, smsService: SmsService) {
                super(logger, apiClient);
                this.smsService = smsService;
            }
            
            canHandle(notification: INotification<SmsPayload>): boolean {
                return notification.type === NotificationType.SMS;
            }
            
            protected async doHandle(notification: INotification<SmsPayload>): Promise<void> {
                const { to, message } = notification.payload;
                await this.smsService.sendSms(to, message);
            }
        }
        "#;
        let (references, _definitions) = get_references_and_definitions(code);
        println!("References found: {}", references.len());
        for ref_ in &references {
            println!(
                "  Reference: {} ({:?}) {:?}",
                ref_.name, ref_.reference_type, ref_.target
            );
        }
    }

    #[test]
    fn test_pure_ast_analysis() {
        let code = r#"
        class DatabaseConnection {
            query(sql) {
                return "result";
            }
            
            close() {
                return true;
            }
        }

        function randomFunctionName() {
            return new DatabaseConnection();
        }
        
        // Test with completely unrelated function name
        const db = randomFunctionName();
        const queryFunc = db.query;
        const result = queryFunc("SELECT * FROM users");
        "#;

        let (references, _definitions) = get_references_and_definitions(code);
        println!("References found: {}", references.len());
        for ref_ in &references {
            println!(
                "  Reference: {} ({:?}) {:?}",
                ref_.name, ref_.reference_type, ref_.target
            );
        }

        // Check that queryFunc() resolves to DatabaseConnection.query
        let query_refs: Vec<_> = references
            .iter()
            .filter(|r| {
                r.name == "queryFunc"
                    && matches!(r.reference_type, TypeScriptReferenceType::FunctionCall)
            })
            .collect();

        assert_eq!(query_refs.len(), 1, "Should find queryFunc function call");

        if let ReferenceTarget::Resolved(TypeScriptSwcTargetResolution::Definition(def)) =
            &query_refs[0].target
        {
            assert_eq!(def.name, "query", "Should resolve to query method");
            assert_eq!(
                def.definition_type,
                crate::typescript::types::TypeScriptDefinitionType::Method,
                "Should be a method"
            );

            // Verify it's the query method from DatabaseConnection class
            assert!(def.fqn.len() >= 2, "Should have class and method in FQN");
            assert_eq!(
                def.fqn[0].node_name, "DatabaseConnection",
                "Should be from DatabaseConnection class"
            );
            assert_eq!(def.fqn[1].node_name, "query", "Should be the query method");
        } else {
            panic!("queryFunc() should resolve to DatabaseConnection.query method");
        }
    }
}
