use crate::fqn::{FQNPart, Fqn};
use crate::typescript::types::{TypeScriptImportedSymbolInfo, TypeScriptNodeFqnMap};
use crate::utils::{Range, node_to_range};

use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use std::collections::HashMap;
use std::sync::Arc;
use rustc_hash::FxHashSet;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResolvedReference {
    pub reference_range: Range,
    pub reference_text: String,
    pub resolution: ReferenceResolution,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ReferenceResolution {
    /// Reference resolves to a local definition
    LocalDefinition {
        definition_fqn: Fqn<FQNPart>,
        definition_range: Range,
    },
    /// Reference resolves to an imported symbol
    ImportedSymbol {
        import_info: TypeScriptImportedSymbolInfo,
        /// The name being referenced (could be alias or original)
        referenced_name: String,
    },
    /// Reference could not be resolved
    Unresolved {
        reason: String,
    },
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
            ReferenceResolution::LocalDefinition { definition_fqn, .. } => Some(definition_fqn.to_string("::")),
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

/// Main entry point for resolving references in a TypeScript/JavaScript file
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

            // Process current node for definitions and references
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

            // Handle identifier references
            "identifier" => {
                // Skip if this identifier is part of a declaration
                if !self.is_declaration_context(&node) {
                    self.process_identifier_reference(node);
                }
            }

            // Handle member expressions (obj.prop)
            "member_expression" => {
                if let Some(object) = node.field("object") {
                    self.process_node(object);
                }
                // Don't process the property as it's not a reference to a binding
            }

            // Handle call expressions
            "call_expression" => {
                if let Some(function) = node.field("function") {
                    match function.kind().as_ref() {
                        "identifier" => {
                            self.process_identifier_reference(function);
                        }
                        "member_expression" => {
                            self.process_node(function);
                        }
                        _ => {}
                    }
                }
                
                // Process arguments
                if let Some(arguments) = node.field("arguments") {
                    for arg in arguments.children() {
                        self.process_node(arg);
                    }
                }
            }

            // Handle assignment expressions
            "assignment_expression" => {
                // Process right side first
                if let Some(right) = node.field("right") {
                    self.process_node(right);
                }
                // Left side might be a reference (not assignment to new variable)
                if let Some(left) = node.field("left") {
                    if left.kind() == "identifier" {
                        self.process_identifier_reference(left);
                    } else {
                        self.process_node(left);
                    }
                }
            }

            _ => {
                // For other nodes, process all children
                for child in node.children() {
                    self.process_node(child);
                }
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

    fn process_identifier_reference(&mut self, node: Node<StrDoc<SupportLang>>) {
        let name = node.text();
        let range = node_to_range(&node);

        // Try to resolve the reference
        let resolution = self.resolve_identifier_reference(&name, &range);

        self.resolved_references.insert(ResolvedReference {
            reference_range: range,
            reference_text: name.to_string(),
            resolution,
        });
    }

    fn resolve_identifier_reference(&self, name: &str, range: &Range) -> ReferenceResolution {
        // 1. First check imports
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
                    definition_fqn: Fqn {
                        parts: fqn.1.clone(),
                    },
                    definition_range,
                };
            } else {
                // Found in scope but no FQN (e.g., local variable)
                return ReferenceResolution::LocalDefinition {
                    definition_fqn: Fqn {
                        parts: Arc::new(vec![]),
                    },
                    definition_range,
                };
            }
        }

        // 3. Check if it's a global reference by looking in FQN map
        // This handles cases like referencing classes/functions defined elsewhere
        for (def_range, (_, fqn_parts)) in self.node_fqn_map {
            if let Some(last_part) = fqn_parts.last() {
                if last_part.node_name == name {
                    return ReferenceResolution::LocalDefinition {
                        definition_fqn: Fqn {
                            parts: fqn_parts.clone(),
                        },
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

    fn is_declaration_context(&self, node: &Node<StrDoc<SupportLang>>) -> bool {
        if let Some(parent) = node.parent() {
            let parent_kind = parent.kind();
            match parent_kind.as_ref() {
                "variable_declarator" => {
                    // Check if this identifier is the name being declared
                    if let Some(name_field) = parent.field("name") {
                        return name_field.range() == node.range();
                    }
                }
                "function_declaration" | "class_declaration" | "interface_declaration" 
                | "type_alias_declaration" | "enum_declaration" => {
                    if let Some(name_field) = parent.field("name") {
                        return name_field.range() == node.range();
                    }
                }
                "method_definition" => {
                    if let Some(name_field) = parent.field("name") {
                        return name_field.range() == node.range();
                    }
                }
                "import_specifier" => {
                    // This is an import, not a reference
                    return true;
                }
                "pair" => {
                    // Check if this is a property key, not a value
                    if let Some(key_field) = parent.field("key") {
                        return key_field.range() == node.range();
                    }
                }
                _ => {}
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::typescript::fqn::build_fqn_and_node_indices;
    use crate::typescript::imports::find_imports;
    use crate::rules::{RuleManager, run_rules};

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
            println!("Reference '{}' at {:?}: {:?}", 
                reference.reference_text, 
                reference.reference_range,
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
        let use_state_refs: Vec<_> = references.iter()
            .filter(|r| r.reference_text == "useState")
            .collect();
        
        assert!(!use_state_refs.is_empty());
        
        for reference in &references {
            println!("Reference '{}': {:?}", 
                reference.reference_text, 
                reference.resolution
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
                    local_refs.insert(reference.clone());
                }
                ReferenceResolution::Unresolved { .. } => {
                    unresolved_refs.insert(reference.clone());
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
            println!("Import ref name={}, range=[sl={}, sc={}, el={}, ec={}]", 
                reference.reference_text, 
                reference.reference_range.start.line,
                reference.reference_range.start.column,
                reference.reference_range.end.line,
                reference.reference_range.end.column,
            );
        }
        println!("--------------------------------");
        for reference in &local_refs {
            println!("Local ref name={}, range=[sl={}, sc={}, el={}, ec={}] def_fqn={:?}", 
                reference.reference_text, 
                reference.reference_range.start.line,
                reference.reference_range.start.column,
                reference.reference_range.end.line,
                reference.reference_range.end.column,
                reference.resolution.definition_fqn().unwrap()
            );
        }
        println!("--------------------------------");
        for reference in &unresolved_refs {
            println!("Unresolved ref name={}, range=[sl={}, sc={}, el={}, ec={}] resolution={:?}", 
                reference.reference_text, 
                reference.reference_range.start.line,
                reference.reference_range.start.column,
                reference.reference_range.end.line,
                reference.reference_range.end.column,
                reference.resolution.definition_fqn()
            );
        }
        
        // Verify we found the expected patterns
        assert!(references.len() > 100, "Should find many references in complex code");
        assert!(import_refs.len() > 0, "Should find import references");
        assert!(local_refs.len() > 0, "Should find local references");
        
        // Verify specific patterns work
        let logger_refs: Vec<_> = references.iter()
            .filter(|r| r.reference_text == "logger")
            .collect();
        assert!(!logger_refs.is_empty(), "Should find logger references");
        
        let processor_refs: Vec<_> = references.iter()
            .filter(|r| r.reference_text == "processor")
            .collect();
        assert!(!processor_refs.is_empty(), "Should find processor references");
        
        // Verify inheritance and method override patterns
        let super_refs: Vec<_> = references.iter()
            .filter(|r| r.reference_text == "super")
            .collect();
        assert!(!super_refs.is_empty(), "Should find super references in inheritance");
        
        // Verify enum references
        let enum_refs: Vec<_> = references.iter()
            .filter(|r| r.reference_text == "NotificationType" || r.reference_text == "Priority")
            .collect();
        assert!(!enum_refs.is_empty(), "Should find enum references");
    }
}