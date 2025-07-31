use crate::typescript::fqn::typescript_fqn_to_string;
use crate::typescript::types::{TypeScriptFqn, TypeScriptImportedSymbolInfo, TypeScriptNodeFqnMap};
use crate::utils::{Range, node_to_range};

use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashSet;
use smallvec::smallvec;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResolvedReference {
    pub reference_range: Range,
    pub reference_text: String,
    pub resolution: ReferenceResolution,
    pub context: ReferenceContext,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ReferenceContext {
    /// Reference is the function being called
    FunctionCall,
    /// Reference is in function call arguments
    CallArgument,
    /// Reference is the object in a method call (obj.method())
    MethodCallObject,
    /// Reference is the method in a method call (obj.method())
    MethodCallFunction,
    /// Reference is in a method chain
    MethodChain,
    /// Reference is a constructor call (new Something())
    ConstructorCall,
    // /// Reference is a super call (super() or super.method())
    // SuperCall,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ReferenceResolution {
    /// Reference resolves to a local definition
    LocalDefinition {
        definition_fqn: TypeScriptFqn,
        definition_range: Range,
    },
    /// Reference resolves to an imported symbol
    ImportedSymbol {
        import_info: TypeScriptImportedSymbolInfo,
        /// The name being referenced (could be alias or original)
        referenced_name: String,
    },
    /// Reference could not be resolved
    Unresolved { reason: String },
}

impl ReferenceResolution {
    pub fn name(&self) -> &str {
        match self {
            ReferenceResolution::LocalDefinition { .. } => "local_definition",
            ReferenceResolution::ImportedSymbol { .. } => "imported_symbol",
            ReferenceResolution::Unresolved { .. } => "unresolved",
        }
    }

    pub fn definition_fqn(&self) -> Option<String> {
        match self {
            ReferenceResolution::LocalDefinition { definition_fqn, .. } => {
                Some(typescript_fqn_to_string(definition_fqn))
            }
            _ => None,
        }
    }
}

/// Scope chain for tracking lexical scoping during traversal
#[derive(Debug, Clone)]
struct ScopeChain {
    /// Stack of scopes, each containing variable names and their FQN ranges
    scopes: Vec<HashMap<String, Range>>,
}

impl ScopeChain {
    fn new() -> Self {
        Self {
            scopes: vec![HashMap::new()], // Start with global scope
        }
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    fn add_binding(&mut self, name: String, range: Range) {
        if let Some(current_scope) = self.scopes.last_mut() {
            current_scope.insert(name, range);
        }
    }

    fn resolve_binding(&self, name: &str) -> Option<Range> {
        // Search from innermost to outermost scope
        for scope in self.scopes.iter().rev() {
            if let Some(range) = scope.get(name) {
                return Some(*range);
            }
        }
        None
    }
}

/// Main entry point for resolving function call references in a TypeScript/JavaScript file
pub fn resolve_references<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
    node_fqn_map: &'a TypeScriptNodeFqnMap<'a>,
    imported_symbols: &'a [TypeScriptImportedSymbolInfo],
) -> Vec<ResolvedReference> {
    let resolver = ReferenceResolver::new(node_fqn_map, imported_symbols);
    resolver.resolve_ast(ast)
}

struct ReferenceResolver<'a> {
    node_fqn_map: &'a TypeScriptNodeFqnMap<'a>,
    imported_symbols: &'a [TypeScriptImportedSymbolInfo],
    /// Map from import alias/name to import info for quick lookup
    import_name_map: HashMap<String, &'a TypeScriptImportedSymbolInfo>,
    resolved_references: FxHashSet<ResolvedReference>,
    scope_chain: ScopeChain,
}

impl<'a> ReferenceResolver<'a> {
    fn new(
        node_fqn_map: &'a TypeScriptNodeFqnMap<'a>,
        imported_symbols: &'a [TypeScriptImportedSymbolInfo],
    ) -> Self {
        // Build import name map for quick lookups
        let mut import_name_map = HashMap::new();
        for import in imported_symbols {
            if let Some(ref identifier) = import.identifier {
                // Map both alias and original name to the import
                if let Some(ref alias) = identifier.alias {
                    import_name_map.insert(alias.clone(), import);
                } else {
                    import_name_map.insert(identifier.name.clone(), import);
                }
            }
        }

        Self {
            node_fqn_map,
            imported_symbols,
            import_name_map,
            resolved_references: FxHashSet::default(),
            scope_chain: ScopeChain::new(),
        }
    }

    fn resolve_ast(mut self, ast: &'a AstGrep<StrDoc<SupportLang>>) -> Vec<ResolvedReference> {
        let mut stack: Vec<(Node<StrDoc<SupportLang>>, bool)> = vec![(ast.root(), false)];

        while let Some((node, is_scope_end)) = stack.pop() {
            if is_scope_end {
                // Pop scope when exiting a scope-creating node
                self.scope_chain.pop_scope();
                continue;
            }

            let node_kind = node.kind();
            let creates_scope = self.creates_scope(&node_kind);

            // Handle scope creation
            if creates_scope {
                self.scope_chain.push_scope();
                // Mark that we need to pop this scope
                stack.push((node.clone(), true));
            }

            // Process current node for definitions and call expressions
            self.process_node(node.clone());

            // Add children to stack (in reverse order for left-to-right traversal)
            let children: Vec<_> = node.children().collect();
            for child in children.into_iter().rev() {
                stack.push((child, false));
            }
        }

        self.resolved_references.into_iter().collect()
    }

    fn creates_scope(&self, node_kind: &str) -> bool {
        matches!(
            node_kind,
            "function_declaration"
                | "function_expression"
                | "arrow_function"
                | "generator_function_declaration"
                | "generator_function"
                | "method_definition"
                | "class_declaration"
                | "class"
                | "interface_declaration"
                | "type_alias_declaration"
                | "internal_module"
                | "enum_declaration"
                | "statement_block"
                | "if_statement"
                | "while_statement"
                | "for_statement"
                | "for_in_statement"
                | "for_of_statement"
                | "try_statement"
                | "catch_clause"
                | "switch_statement"
        )
    }

    fn process_node(&mut self, node: Node<StrDoc<SupportLang>>) {
        let node_kind = node.kind();

        match node_kind.as_ref() {
            // Handle variable declarations - add to scope
            "variable_declarator" => {
                if let Some(name_node) = node.field("name") {
                    self.process_variable_declaration(name_node);
                }
            }

            // Handle function parameters - add to scope
            "formal_parameters" => {
                for param in node.children() {
                    self.process_parameter(param);
                }
            }

            // PRIMARY FOCUS: Handle call expressions
            "call_expression" => {
                self.process_call_expression(node);
            }

            // Handle constructor calls: new Something()
            "new_expression" => {
                if let Some(constructor) = node.field("constructor") {
                    self.process_expression_for_references(
                        constructor,
                        ReferenceContext::ConstructorCall,
                    );
                }
                // Process arguments
                if let Some(arguments) = node.field("arguments") {
                    for arg in arguments.children() {
                        self.process_expression_for_references(arg, ReferenceContext::CallArgument);
                    }
                }
            }

            // Handle return statements that might contain function calls
            "return_statement" => {
                for child in node.children() {
                    if child.kind() == "call_expression" || child.kind() == "new_expression" {
                        self.process_node(child);
                    }
                }
            }

            // Handle assignment expressions that might contain function calls
            "assignment_expression" => {
                if let Some(right) = node.field("right") {
                    // Only process actual call expressions, not all expressions
                    if right.kind() == "call_expression" || right.kind() == "new_expression" {
                        self.process_node(right);
                    }
                }
            }

            _ => {
                // For other nodes, just handle any definitions they might contain
                // but don't process references unless they're in call expressions
            }
        }
    }

    fn process_variable_declaration(&mut self, name_node: Node<StrDoc<SupportLang>>) {
        match name_node.kind().as_ref() {
            "identifier" => {
                let name = name_node.text();
                let range = node_to_range(&name_node);
                self.scope_chain.add_binding(name.to_string(), range);
            }
            "object_pattern" => {
                // Handle destructuring: const { a, b } = obj
                for child in name_node.children() {
                    match child.kind().as_ref() {
                        "shorthand_property_identifier_pattern" => {
                            let name = child.text();
                            let range = node_to_range(&child);
                            self.scope_chain.add_binding(name.to_string(), range);
                        }
                        "pair_pattern" => {
                            if let Some(value) = child.field("value") {
                                if value.kind() == "identifier" {
                                    let name = value.text();
                                    let range = node_to_range(&value);
                                    self.scope_chain.add_binding(name.to_string(), range);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            "array_pattern" => {
                // Handle array destructuring: const [a, b] = arr
                for child in name_node.children() {
                    if child.kind() == "identifier" {
                        let name = child.text();
                        let range = node_to_range(&child);
                        self.scope_chain.add_binding(name.to_string(), range);
                    }
                }
            }
            _ => {}
        }
    }

    fn process_parameter(&mut self, param_node: Node<StrDoc<SupportLang>>) {
        match param_node.kind().as_ref() {
            "identifier" => {
                let name = param_node.text();
                let range = node_to_range(&param_node);
                self.scope_chain.add_binding(name.to_string(), range);
            }
            "required_parameter" | "optional_parameter" => {
                if let Some(pattern) = param_node.field("pattern") {
                    self.process_parameter(pattern);
                }
            }
            "object_pattern" | "array_pattern" => {
                self.process_variable_declaration(param_node);
            }
            _ => {}
        }
    }

    fn process_call_expression(&mut self, node: Node<StrDoc<SupportLang>>) {
        if let Some(function) = node.field("function") {
            match function.kind().as_ref() {
                "identifier" => {
                    // Simple function call: functionName()
                    self.process_function_call(function, ReferenceContext::FunctionCall);
                }
                "member_expression" => {
                    // Method call: object.method()
                    self.process_member_expression_call(function);
                }
                _ => {
                    // Other types of calls (e.g., higher-order functions)
                    // Process recursively to find any nested references
                    self.process_expression_for_references(
                        function,
                        ReferenceContext::FunctionCall,
                    );
                }
            }
        }

        // Process arguments - this is where we capture references in call arguments
        if let Some(arguments) = node.field("arguments") {
            for arg in arguments.children() {
                self.process_expression_for_references(arg, ReferenceContext::CallArgument);
            }
        }
    }

    fn process_member_expression_call(&mut self, member_expr: Node<StrDoc<SupportLang>>) {
        // For obj.method(), process both object and method
        if let Some(object) = member_expr.field("object") {
            self.process_expression_for_references(object, ReferenceContext::MethodCallObject);
        }

        if let Some(property) = member_expr.field("property") {
            if property.kind() == "identifier" || property.kind() == "property_identifier" {
                self.process_function_call(property, ReferenceContext::MethodCallFunction);
            }
        }
    }

    fn process_expression_for_references(
        &mut self,
        node: Node<StrDoc<SupportLang>>,
        context: ReferenceContext,
    ) {
        match node.kind().as_ref() {
            "identifier" => {
                // Only capture identifiers if we're in a function call context or call argument context
                match context {
                    ReferenceContext::FunctionCall
                    | ReferenceContext::MethodCallFunction
                    | ReferenceContext::ConstructorCall
                    | ReferenceContext::CallArgument
                    | ReferenceContext::MethodCallObject => {
                        self.process_function_call(node, context);
                    }
                    _ => {
                        // Don't capture identifiers in other contexts (like property access chains)
                    }
                }
            }
            "member_expression" => {
                // For member expressions, only process if they're in a call context
                match context {
                    ReferenceContext::FunctionCall
                    | ReferenceContext::MethodCallFunction
                    | ReferenceContext::MethodCallObject
                    | ReferenceContext::CallArgument => {
                        if let Some(object) = node.field("object") {
                            self.process_expression_for_references(
                                object,
                                ReferenceContext::MethodCallObject,
                            );
                        }
                        if let Some(property) = node.field("property") {
                            if property.kind() == "identifier"
                                || property.kind() == "property_identifier"
                            {
                                self.process_function_call(property, ReferenceContext::MethodChain);
                            }
                        }
                    }
                    _ => {
                        // For other contexts, only look for nested call expressions
                        self.find_nested_calls(node);
                    }
                }
            }
            "call_expression" => {
                // Always process call expressions
                self.process_call_expression(node);
            }
            _ => {
                // For other expression types, look for nested calls
                self.find_nested_calls(node);
            }
        }
    }

    /// Find nested call expressions without capturing intermediate property accesses
    fn find_nested_calls(&mut self, node: Node<StrDoc<SupportLang>>) {
        for child in node.children() {
            match child.kind().as_ref() {
                "call_expression" => {
                    self.process_call_expression(child);
                }
                "new_expression" => {
                    self.process_node(child);
                }
                "object" => {
                    // Process expressions in object literals (e.g., {method: HttpMethod.POST})
                    for pair in child.children() {
                        if pair.kind() == "pair" {
                            if let Some(value) = pair.field("value") {
                                self.process_expression_for_references(
                                    value,
                                    ReferenceContext::CallArgument,
                                );
                            }
                        }
                    }
                }
                "array" => {
                    // Process expressions in array literals
                    for element in child.children() {
                        self.process_expression_for_references(
                            element,
                            ReferenceContext::CallArgument,
                        );
                    }
                }
                _ => {
                    // Continue searching in children
                    self.find_nested_calls(child);
                }
            }
        }
    }

    fn process_function_call(
        &mut self,
        function_node: Node<StrDoc<SupportLang>>,
        context: ReferenceContext,
    ) {
        let name = function_node.text();
        let range = node_to_range(&function_node);

        // Try to resolve the function call
        let resolution = self.resolve_identifier_reference(&name, &range);

        self.resolved_references.insert(ResolvedReference {
            reference_range: range,
            reference_text: name.to_string(),
            resolution,
            context,
        });
    }

    fn resolve_identifier_reference(&self, name: &str, _range: &Range) -> ReferenceResolution {
        // 1. First check imports (functions, enums, types that can be called)
        if let Some(import_info) = self.import_name_map.get(name) {
            return ReferenceResolution::ImportedSymbol {
                import_info: (*import_info).clone(),
                referenced_name: name.to_string(),
            };
        }

        // 2. Check local scope chain
        if let Some(definition_range) = self.scope_chain.resolve_binding(name) {
            // Try to get the FQN for this definition
            if let Some(fqn) = self.node_fqn_map.get(&definition_range) {
                return ReferenceResolution::LocalDefinition {
                    definition_fqn: fqn.1.clone(),
                    definition_range,
                };
            } else {
                // Found in scope but no FQN (e.g., local variable)
                return ReferenceResolution::LocalDefinition {
                    definition_fqn: TypeScriptFqn::new(smallvec![]),
                    definition_range,
                };
            }
        }

        // 3. Check if it's a local function/class by looking in FQN map
        for (def_range, (_, fqn_parts)) in self.node_fqn_map {
            if let Some(last_part) = fqn_parts.last() {
                if last_part.node_name == name {
                    return ReferenceResolution::LocalDefinition {
                        definition_fqn: fqn_parts.clone(),
                        definition_range: *def_range,
                    };
                }
            }
        }

        // 4. Could not resolve
        ReferenceResolution::Unresolved {
            reason: format!("Could not resolve identifier '{}'", name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};
    use crate::typescript::fqn::build_fqn_and_node_indices;
    use crate::typescript::imports::find_imports;

    #[test]
    fn test_basic_reference_resolution() {
        let code = r#"
        const globalVar = "global";
        
        function testFunction() {
            const localVar = "local";
            console.log(globalVar); // Should resolve to global
            console.log(localVar);  // Should resolve to local
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();

        let node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some("test.ts"), &rule_manager);
        let imported_symbols = find_imports(&matches, &node_fqn_map);

        let references = resolve_references(&parse_result.ast, &node_fqn_map, &imported_symbols);

        println!("Found {} references:", references.len());
        for reference in &references {
            println!(
                "Reference '{}' at {:?} (context: {:?}): {:?}",
                reference.reference_text,
                reference.reference_range,
                reference.context,
                reference.resolution
            );
        }

        // Should find references to globalVar, localVar, console, log, etc.
        assert!(!references.is_empty());
    }

    #[test]
    fn test_import_reference_resolution() {
        let code = r#"
        import { useState } from 'react';
        
        function component() {
            const [state, setState] = useState(null);
            return state;
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();

        let node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some("test.ts"), &rule_manager);
        let imported_symbols = find_imports(&matches, &node_fqn_map);

        let references = resolve_references(&parse_result.ast, &node_fqn_map, &imported_symbols);

        // Should find reference to useState that resolves to import
        let use_state_refs: Vec<_> = references
            .iter()
            .filter(|r| r.reference_text == "useState")
            .collect();

        assert!(!use_state_refs.is_empty());

        for reference in &references {
            println!(
                "Reference '{}' (context: {:?}): {:?}",
                reference.reference_text, reference.context, reference.resolution
            );
        }
    }

    #[test]
    fn test_complex_realworld_patterns() {
        let code = include_str!("fixtures/typescript/references/complex.ts");
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("complex_test.ts")).unwrap();

        let node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some("complex_test.ts"), &rule_manager);
        let imported_symbols = find_imports(&matches, &node_fqn_map);

        let references = resolve_references(&parse_result.ast, &node_fqn_map, &imported_symbols);

        println!("Found {} references in complex test:", references.len());

        // Categorize references for analysis
        let mut import_refs = FxHashSet::default();
        let mut local_refs = FxHashSet::default();
        let mut unresolved_refs = FxHashSet::default();

        for reference in &references {
            match &reference.resolution {
                ReferenceResolution::ImportedSymbol { .. } => {
                    import_refs.insert(reference.clone());
                }
                ReferenceResolution::LocalDefinition { .. } => {
                    if reference.context != ReferenceContext::CallArgument {
                        local_refs.insert(reference.clone());
                    }
                }
                ReferenceResolution::Unresolved { .. } => {
                    if reference.context != ReferenceContext::CallArgument {
                        unresolved_refs.insert(reference.clone());
                    }
                }
            }
        }

        let mut import_refs = import_refs.into_iter().collect::<Vec<_>>();
        let mut local_refs = local_refs.into_iter().collect::<Vec<_>>();
        let mut unresolved_refs = unresolved_refs.into_iter().collect::<Vec<_>>();

        // Sort by range start line and column
        import_refs.sort_by_key(|r| (r.reference_range.start.line));
        local_refs.sort_by_key(|r| (r.reference_range.start.line));
        unresolved_refs.sort_by_key(|r| (r.reference_range.start.line));

        for reference in &import_refs {
            println!(
                "Import ref name={}, context={:?}, range=[sl={}, sc={}, el={}, ec={}]",
                reference.reference_text,
                reference.context,
                reference.reference_range.start.line,
                reference.reference_range.start.column,
                reference.reference_range.end.line,
                reference.reference_range.end.column,
            );
        }
        println!("--------------------------------");
        for reference in &local_refs {
            println!(
                "Local ref name={}, context={:?}, range=[sl={}, sc={}, el={}, ec={}] def_fqn={:?}",
                reference.reference_text,
                reference.context,
                reference.reference_range.start.line,
                reference.reference_range.start.column,
                reference.reference_range.end.line,
                reference.reference_range.end.column,
                reference.resolution.definition_fqn().unwrap()
            );
        }
        println!("--------------------------------");
        for reference in &unresolved_refs {
            println!(
                "Unresolved ref name={}, context={:?}, range=[sl={}, sc={}, el={}, ec={}] resolution={:?}",
                reference.reference_text,
                reference.context,
                reference.reference_range.start.line,
                reference.reference_range.start.column,
                reference.reference_range.end.line,
                reference.reference_range.end.column,
                reference.resolution.definition_fqn()
            );
        }

        // Verify we found the expected patterns
        assert!(
            references.len() > 90,
            "Should find many references in complex code"
        );
        assert!(import_refs.len() > 0, "Should find import references");
        assert!(local_refs.len() > 0, "Should find local references");

        // Verify specific patterns work
        let logger_refs: Vec<_> = references
            .iter()
            .filter(|r| r.reference_text == "logger")
            .collect();
        assert!(!logger_refs.is_empty(), "Should find logger references");

        let processor_refs: Vec<_> = references
            .iter()
            .filter(|r| r.reference_text == "processor")
            .collect();
        assert!(
            !processor_refs.is_empty(),
            "Should find processor references"
        );

        // Verify inheritance and method override patterns
        let super_refs: Vec<_> = references
            .iter()
            .filter(|r| r.reference_text == "super")
            .collect();
        assert!(
            !super_refs.is_empty(),
            "Should find super references in inheritance"
        );

        // Verify enum references
        let enum_refs: Vec<_> = references
            .iter()
            .filter(|r| r.reference_text == "NotificationType" || r.reference_text == "Priority")
            .collect();
        assert!(!enum_refs.is_empty(), "Should find enum references");
    }
}
