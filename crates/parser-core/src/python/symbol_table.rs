use std::borrow::Cow::Borrowed;
use std::collections::HashMap;

use crate::python::types::{
    SymbolChain, Symbol, Binding, BindingType, MethodType, PythonDefinitionInfo,
    PythonImportedSymbolInfo, PythonTargetResolution, ScopeType, SymbolTable, SymbolChainElement, Connector
};
use crate::utils::{Range, node_to_range};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;

/// Main

pub fn build_symbol_table<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
    definitions: Vec<PythonDefinitionInfo>,
    imported_symbols: Vec<PythonImportedSymbolInfo>,
) -> SymbolTable {
    let defs_table = build_definition_lookup_table(definitions);
    let imports_table = build_imported_symbol_lookup_table(imported_symbols);

    let root = ast.root();
    let mut root_table = SymbolTable {
        symbols: HashMap::new(),
        parent: None,
        children: Vec::new(),
        location: node_to_range(&root),
        scope_type: ScopeType::Module,
    };
    process_children(&root, &mut root_table, &defs_table, &imports_table);

    root_table
}

/// Processors

fn process_children<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    for child in node.children() {
        process_node(&child, symbol_table, defs_table, imports_table);
    }
}

fn process_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    match node.kind() {
        // Isolated scopes
        Borrowed("class_definition") => {
            process_class_definition(&node, symbol_table, defs_table, imports_table)
        }
        Borrowed("function_definition") => {
            process_function_definition(&node, symbol_table, defs_table, imports_table)
        }
        Borrowed("lambda") => process_lambda_definition(&node, symbol_table, defs_table, imports_table),

        // Semi-isolated scopes
        Borrowed("list_comprehension") | Borrowed("set_comprehension") | Borrowed("dictionary_comprehension") | Borrowed("generator_expression") => process_comprehension(&node, symbol_table, defs_table, imports_table),

        // Non-isolated scopes
        Borrowed("if_statement") => process_if_statement(&node, symbol_table, defs_table, imports_table),
        Borrowed("elif_clause") => process_elif_clause(&node, symbol_table, defs_table, imports_table),
        Borrowed("else_clause") => process_else_clause(&node, symbol_table, defs_table, imports_table),
        Borrowed("for_statement") => process_for_loop(&node, symbol_table, defs_table, imports_table),
        Borrowed("while_statement") => process_while_loop(&node, symbol_table, defs_table, imports_table),
        Borrowed("try_statement") => process_try_statement(&node, symbol_table, defs_table, imports_table),
        Borrowed("match_statement") => todo!(),
        Borrowed("conditional_expression") => process_conditional_expression(&node, symbol_table, defs_table, imports_table), // x if condition else y

        // Import statements
        Borrowed("import_statement") | Borrowed("import_from_statement") | Borrowed("future_import_statement") => process_import_statement(&node, symbol_table, imports_table),

        // Assignments
        Borrowed("assignment") => process_assignment(&node, symbol_table, defs_table, imports_table),           // x = y
        Borrowed("augmented_assignment") => process_augmented_assignment(&node, symbol_table, defs_table, imports_table), // x += y
        Borrowed("type_alias_statement") => process_type_alias_statement(&node, symbol_table, defs_table, imports_table), // type x = tuple[float, float]
        Borrowed("named_expression") => process_named_expression(&node, symbol_table, defs_table, imports_table), // x := y
        Borrowed("with_item") => process_with_item(node, symbol_table, defs_table, imports_table), // with x as y

        // Deletions
        Borrowed("delete_statement") => process_deletion(&node, symbol_table, defs_table, imports_table), // del x

        _ => process_children(node, symbol_table, defs_table, imports_table),
    }
}

fn process_class_definition<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    // Create symbol table for the class scope
    let mut child_symbol_table = SymbolTable::from_parent(symbol_table, node_to_range(&node), ScopeType::Class);

    if let Some(name_node) = node.field("name") {
        let name = name_node.text().to_string();
        let name_range = node_to_range(&name_node);
        let definition_info = defs_table.get(&name_range);
        let definition_binding = Binding::new(
            if let Some(def_info) = definition_info {
                Some(PythonTargetResolution::Definition(def_info.clone()))
            } else {
                None
            },
            name_range,
            BindingType::Assignment,
        );

        // Bind the class name to the class definition
        let key = SymbolChain::new(vec![SymbolChainElement::Symbol(Symbol::unresolved(name))]);
        symbol_table.add_binding(key, definition_binding.clone());

        // Bind the receiver symbol ('self') to the class definition
        let key = SymbolChain::new(vec![SymbolChainElement::Receiver()]);
        child_symbol_table.add_binding(key, definition_binding.clone());
    }

    // Process the class scope
    // TODO: Some child assignments need to be propagated up to the parent table (e.g. class MyClass: attr = 0 -> MyClass.attr in parent scope)
    process_children(&node, &mut child_symbol_table, defs_table, imports_table);

    // Add the processed child table to the parent's children
    symbol_table.add_child(child_symbol_table);
}

fn process_function_definition<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    // Create symbol table for the function scope
    let mut child_symbol_table = SymbolTable::from_parent(symbol_table, node_to_range(&node), ScopeType::Function);

    if let Some(name_node) = node.field("name") {
        let name = name_node.text().to_string();
        let name_range = node_to_range(&name_node);
        let definition_info = defs_table.get(&name_range);
        let definition_binding = Binding::new(
            if let Some(def_info) = definition_info {
                Some(PythonTargetResolution::Definition(def_info.clone()))
            } else {
                None
            },
            name_range,
            BindingType::Assignment,
        );

        // Treat functions and methods differently
        if symbol_table.scope_type == ScopeType::Class {
            // Add 'self.{method_name}' binding to symbol table
            let key = SymbolChain::new(vec![
                SymbolChainElement::Receiver(),
                SymbolChainElement::Connector(Connector::Attribute),
                SymbolChainElement::Symbol(Symbol::unresolved(name.clone())),
            ]);
            symbol_table.add_binding(key, definition_binding.clone());

            // Add '{ClassName}.{method_name}' binding to the parent symbol table
            if let Some(class_name) = get_containing_class_name(&node) {
                if let Some(parent_table) = symbol_table.parent.as_mut() {
                    let key = SymbolChain::new(vec![
                        SymbolChainElement::Symbol(Symbol::unresolved(class_name.clone())),
                        SymbolChainElement::Connector(Connector::Attribute),
                        SymbolChainElement::Symbol(Symbol::unresolved(name.clone()))
                    ]);
                    parent_table.add_binding(key, definition_binding.clone());
                }
            }
        } else {
            // Add function definition binding to the symbol table
            let key = SymbolChain::new(vec![
                SymbolChainElement::Symbol(Symbol::unresolved(name.clone()))
            ]);
            symbol_table.add_binding(key, definition_binding);
        }
    }

    // Process the function parameters
    process_parameters(&node, &mut child_symbol_table, &defs_table, &imports_table);

    // Process the function body
    if let Some(body_node) = node.field("body") {
        process_children(
            &body_node,
            &mut child_symbol_table,
            defs_table,
            imports_table,
        );
    }

    // Add the processed child table to the parent's children
    symbol_table.add_child(child_symbol_table);

    // TODO: We need to mark properties as getters (@property) or setters (@property_name.setter) to help with resolution
}

fn process_lambda_definition<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    // Create symbol table for the lambda scope
    let mut child_symbol_table = SymbolTable::from_parent(symbol_table, node_to_range(&node), ScopeType::Lambda);

    // Process the lambda parameters
    process_parameters(&node, &mut child_symbol_table, &defs_table, &imports_table);

    // Process the lambda body
    if let Some(body_node) = node.field("body") {
        process_children(
            &body_node,
            &mut child_symbol_table,
            defs_table,
            imports_table,
        );
    }

    // Add the processed child table to the parent's children
    symbol_table.add_child(child_symbol_table);
}

fn process_parameters<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    if let Some(parameters_node) = node.field("parameters") {
        let range = node_to_range(&node);

        for (index, parameter) in node.children().enumerate() {
            // def foo((x, y)) (deprecated in Python 3)
            if parameter.kind() == "tuple_pattern" {
                // TODO: Make a fake parameters node to re-use the logic below
                // let dummy_node = ...;
                // process_parameters(&dummy_node, symbol_table, defs_table, imports_table);
                continue;
            }

            if let Some(parameter_name) = get_parameter_name(&parameter) {
                // Handle first parameters in methods differently
                if index == 0
                    && let Some(parent_table) = symbol_table.parent.as_mut()
                {
                    if parent_table.scope_type == ScopeType::Class {
                        // A method is a function definition or a named lambda inside a class
                        if !(is_lambda_method(&node) || node.kind() == "function_definition") {
                            continue;
                        }

                        match get_method_type(node) {
                            Some(MethodType::Instance) | Some(MethodType::Property) => {
                                // Add 'self' binding to the function symbol table
                                let key = SymbolChain::new(vec![
                                    SymbolChainElement::Symbol(Symbol::unresolved(parameter_name.clone()))
                                ]);
                                let value = Binding::new(
                                    Some(PythonTargetResolution::PartialResolution(
                                        SymbolChain::new(vec![SymbolChainElement::Receiver()]),
                                    )),
                                    range,
                                    BindingType::Assignment,
                                );
                                symbol_table.add_binding(key, value);
                            }
                            Some(MethodType::Class) => {
                                // Add 'cls' binding to the function symbol table
                                if let Some(class_name) = get_containing_class_name(node) {
                                    let key = SymbolChain::new(vec![
                                        SymbolChainElement::Symbol(Symbol::unresolved(parameter_name.clone()))
                                    ]);
                                    let value = Binding::new(
                                        Some(PythonTargetResolution::PartialResolution(
                                            SymbolChain::new(vec![
                                                SymbolChainElement::Symbol(Symbol::unresolved(class_name.clone()))
                                            ]),
                                        )),
                                        range,
                                        BindingType::Assignment,
                                    );
                                    symbol_table.add_binding(key, value);
                                }
                            }
                            _ => {}
                        }

                        continue;
                    }
                }

                // We bind all other parameters to "dead ends" because we cannot
                // resolve them further without inspecting specific function calls
                let key = SymbolChain::new(vec![
                    SymbolChainElement::Symbol(Symbol::unresolved(parameter_name))
                ]);
                let value = Binding::dead_end(range);
                symbol_table.add_binding(key, value);
            }
        }

        // Run the parameters node through the normal processor to deal with default values.
        // - If, say, a function is called in a default value, that is in the scope of the
        //   parent symbol table, not the function's table
        if let Some(parent_table) = symbol_table.parent.as_mut() {
            process_node(&parameters_node, parent_table, defs_table, imports_table);
        }
    }
}

fn process_comprehension<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>
) {
    let mut comprehension_symbol_table = SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::Comprehension);

    let for_in_clauses = node.children().filter(|n| n.kind() == "for_in_clause");
    for for_in_clause in for_in_clauses {
        // We process these the same way we process for loops, and with the same limitations (see
        // process_for_loop for more information)
        if let Some(left_node) = for_in_clause.field("left") {
            let targets = process_for_loop_targets(&left_node);
            process_node(&left_node, &mut comprehension_symbol_table, defs_table, imports_table);

            if let Some(right_node) = node.field("right") {
                for target in targets {
                    // TODO: Technically, this binding cannot be accessed outside the comprehension scope. But other bindings
                    // in this scope (i.e. via the walrus operator) CAN be accessed. By default, during reference resolution,
                    // we treat all bindings in the comprehension scope as accessible. But we should change this so that for-in 
                    // targets are INACCESSIBLE.

                    let location = node_to_range(&right_node);
                    let binding = Binding::dead_end(location);
                    comprehension_symbol_table.add_binding(target, binding);
                }
                process_node(&right_node, &mut comprehension_symbol_table, defs_table, imports_table);
            }
        }
    }

    let if_clauses = node.children().filter(|n| n.kind() == "if_clause");
    for if_clause in if_clauses {
        process_node(&if_clause, &mut comprehension_symbol_table, defs_table, imports_table);
    }

    if let Some(body) = node.field("body") {
        process_node(&body, &mut comprehension_symbol_table, defs_table, imports_table);
    }
}

fn process_if_statement<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>
) {
    if let Some(condition) = node.field("condition") {
        process_node(&condition, symbol_table, defs_table, imports_table);
    }
    
    if let Some(block) = node.field("consequence") {
        let mut child_symbol_table = SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::If);
        process_node(&block, &mut child_symbol_table, defs_table, imports_table);
        symbol_table.add_child(child_symbol_table);
    }

    for alt_node in node.field_children("alternative") {
        process_node(&alt_node, symbol_table, defs_table, imports_table);
    }
}

fn process_elif_clause<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>
) {
    if let Some(condition) = node.field("condition") {
        process_node(&condition, symbol_table, defs_table, imports_table);
    }

    if let Some(block) = node.field("consequence") {
        let mut child_symbol_table = SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::Elif);
        process_node(&block, &mut child_symbol_table, defs_table, imports_table);
        symbol_table.add_child(child_symbol_table);
    }
}

fn process_else_clause<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>
) {
    if let Some(block) = node.field("body") {
        let mut child_symbol_table = SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::Else);
        process_node(&block, &mut child_symbol_table, defs_table, imports_table);
        symbol_table.add_child(child_symbol_table);
    }
}

fn process_for_loop<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>
) {
    // For loops aren't isolating scopes, meaning names defined in the scope can be accessed
    // by the parent scope. We treat loops as their own scopes because the bindings are *conditional,*
    // and we need a way to distinguish between ambiguous bindings and definite bindings. By conditional,
    // we mean that if the iterator is empty, the bindings will not execute, and we only know if the 
    // iterator is empty at runtime.

    let mut child_symbol_table = SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::For);

    if let Some(left_node) = node.field("left") {
        let targets = process_for_loop_targets(&left_node);
        process_node(&left_node, symbol_table, defs_table, imports_table);

        if let Some(right_node) = node.field("right") {
            for target in targets {
                // Binding takes effect once the for block starts, not before
                let location = node_to_range(&right_node);
                let binding = Binding::dead_end(location);
                child_symbol_table.add_binding(target, binding);
                
                // We are marking the loop targets as dead ends for simplicity. In reality,
                // `for target in stuff` -> `target = stuff.__iter__().__next__()`, but we are
                // ignoring dunder methods for now
            }
            process_node(&right_node, symbol_table, defs_table, imports_table);
        }
    }

    if let Some(body_node) = node.field("body") {
        process_node(&body_node, &mut child_symbol_table, defs_table, imports_table);
    }
    
    // TODO: Else blocks execute only if the loop wasn't broken by a `break` statement. We should
    // find `break` statements in the loop body and treat all the code underneath the break as 
    // conditional, and this else block as conditional.
    if let Some(else_node) = node.field("alternative") {
        process_children(&else_node, symbol_table, defs_table, imports_table);
    }

    symbol_table.add_child(child_symbol_table);
}

fn process_for_loop_targets<'a>(node: &Node<'a, StrDoc<SupportLang>>) -> Vec<SymbolChain> {
    let mut symbol_chains = Vec::new();

    fn process_recursive<'a>(
        node: &Node<'a, StrDoc<SupportLang>>,
        symbol_chains: &mut Vec<SymbolChain>
    ) {
        match node.kind() {
            Borrowed("identifier") => symbol_chains.push(SymbolChain::new(vec![
                    SymbolChainElement::Symbol(Symbol::unresolved(node.text().to_string()))
                ])),
            Borrowed("pattern_list") | Borrowed("list_pattern") | Borrowed("list_splat_pattern") | Borrowed("tuple_pattern") => {
                for child in node.children() {
                    process_recursive(&child, symbol_chains);
                }
            }
            _ => {}
        }
    }

    process_recursive(node, &mut symbol_chains);
    symbol_chains
}

fn process_while_loop<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    if let Some(condition) = node.field("condition") {
        process_node(&condition, symbol_table, defs_table, imports_table);
    }
    
    if let Some(block) = node.field("body") {
        let mut child_symbol_table = SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::If);
        process_node(&block, &mut child_symbol_table, defs_table, imports_table);
        symbol_table.add_child(child_symbol_table);
    }
}

fn process_try_statement<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    // TODO: This treats the entire try block as a conditional scope, and the except blocks as separate
    // conditional scopes. This isn't exactly correct. Technically, *some* of the try block could execute
    // before an exception is raised, in which case some bindings in the try block would take effect in the
    // same scope as the bindings made in the except block. For simplicity, we currently assume no overlap,
    // but we should handle this properly in the future.

    // Handle try and else blocks
    if let Some(body) = node.field("body") {
        let mut try_symbol_table = SymbolTable::from_parent(symbol_table, node_to_range(&body), ScopeType::Try);
        process_node(&body, &mut try_symbol_table, defs_table, imports_table);

        // else block executes if the try block does not raise an exception, so we include it in the try 
        // block scope
        let else_clauses = node.children().filter(|n| n.kind() == "else_clause");
        for else_clause in else_clauses { // Should never be more than one else clause
            process_node(&else_clause, &mut try_symbol_table, defs_table, imports_table);
        }
        symbol_table.add_child(try_symbol_table);
    }

    // Handle except blocks
    for child in node.children() {
        match child.kind() {
            Borrowed("except_clause") | Borrowed("except_group_clause") => {
                let mut except_symbol_table = SymbolTable::from_parent(symbol_table, node_to_range(&child), ScopeType::Except);

                // Handle as-pattern aliasing
                let as_pattern_nodes = child.children().filter(|n| n.kind() == "as_pattern");
                for as_pattern_node in as_pattern_nodes { // Should never be more than one as pattern
                    if let Some(alias) = as_pattern_node.field("alias") {
                        if let Some(alias) = parse_symbol_chain(&alias) {
                            match child.kind() {
                                Borrowed("except_clause") => {
                                    if let Some(value_node) = as_pattern_node.child(0) && value_node.kind() != "as_pattern_target" {
                                        let value = if let Some(mut value_chain) = parse_symbol_chain(&value_node) {
                                            value_chain.symbols.push(SymbolChainElement::Connector(Connector::Call)); // `except ExceptionType as e` -> `e = ExceptionType()`
                                            Some(PythonTargetResolution::PartialResolution(value_chain))
                                        } else {
                                            None
                                        };

                                        let binding = Binding::new(value, node_to_range(&as_pattern_node), BindingType::Assignment);
                                        except_symbol_table.add_binding(alias, binding);

                                    }       
                                }
                                Borrowed("except_group_clause") => {
                                    // Caught exception is always an `ExceptionGroup` instance, which is a built-in, so we 
                                    // just mark the alias as a dead-end
                                    let binding = Binding::dead_end(node_to_range(&as_pattern_node));
                                    except_symbol_table.add_binding(alias, binding);
                                }
                                _ => {}
                            }
                        }
                    }
                }

                process_node(&child, &mut except_symbol_table, defs_table, imports_table);
                symbol_table.add_child(except_symbol_table);
            }
            Borrowed("else_clause") => {
                // Don't process the node, already handled above
            }
            _ => {
                // Handles finally_clause, etc. These run no matter what, so they're processed in the parent scope.
                process_node(&child, symbol_table, defs_table, imports_table);
            }
        }
    }
}

fn process_conditional_expression<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    let has_walrus_operator = |node: &Node<'a, StrDoc<SupportLang>>| {
        node.dfs().any(|child| child.kind() == "named_expression")
    };
    let left_branch = node.child(0);
    let right_branch = node.child(2);
    
    // We create separate scopes for branches if either has an assignment (via a walrus operator)
    let needs_branch_scopes = left_branch.as_ref().map_or(false, |n| has_walrus_operator(&n)) 
        || right_branch.as_ref().map_or(false, |n| has_walrus_operator(&n));
    
    if needs_branch_scopes {
        // Process left branch with its own scope
        if let Some(left) = left_branch {
            let mut if_scope = SymbolTable::from_parent(
                symbol_table, 
                node_to_range(&left), 
                ScopeType::If
            );
            process_node(&left, &mut if_scope, defs_table, imports_table);
            symbol_table.add_child(if_scope);
        }
        
        // Process right branch with its own scope
        if let Some(right) = right_branch {
            let mut else_scope = SymbolTable::from_parent(
                symbol_table, 
                node_to_range(&right), 
                ScopeType::Else
            );
            process_node(&right, &mut else_scope, defs_table, imports_table);
            symbol_table.add_child(else_scope);
        }
    } else {
        // Process branches without creating new scopes
        if let Some(left) = left_branch {
            process_node(&left, symbol_table, defs_table, imports_table);
        }
        if let Some(right) = right_branch {
            process_node(&right, symbol_table, defs_table, imports_table);
        }
    }
    
    // Always process the condition in the current scope (even if there's a walrus operator)
    if let Some(condition) = node.child(1) {
        process_node(&condition, symbol_table, defs_table, imports_table);
    }
}

fn process_import_statement<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    for child in node.children() {
        match child.kind() {
            Borrowed("dotted_name") | Borrowed("aliased_import") => {
                let range = node_to_range(&child);
                if let Some(imported_symbol_info) = imports_table.get(&range) {
                    if let Some(ref identifier) = imported_symbol_info.identifier {
                        let name = identifier.alias.clone().unwrap_or(identifier.name.clone());
                        let key = SymbolChain::new(vec![SymbolChainElement::Symbol(Symbol::unresolved(name.clone()))]);
                        let binding = Binding::new(
                            Some(PythonTargetResolution::ImportedSymbol(imported_symbol_info.clone())),
                            range,
                            BindingType::Assignment,
                        );
                        symbol_table.add_binding(key, binding);
                    }
                }
            }
            _ => {}
        }
    }
}

fn process_assignment<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    // Process the RHS of the assignment
    let mut values: Vec<Option<SymbolChain>> = Vec::new();
    if let Some(right_node) = node.field("right") {
        match right_node.kind() {
            Borrowed("assignment") => { // x = y = z = 10
                // We treat the target of the nested assignment as the value of this assignment
                if let Some(right_node_target) = right_node.field("left") {
                    values.extend(process_assignment_targets(&right_node_target, symbol_table));
                }
            }
            // TODO: Handle walrus operator (x = (y := ...))
            Borrowed("expression_list") => { // ... = 10, 20
                for child in right_node.children() {
                    let symbol_chain= parse_symbol_chain(&child);
                    values.push(symbol_chain);
                }
            }
            // TODO: Handle data structures like lists and tuples
            // TODO: Handle conditional expressions (you need to make process_assignment_values recursive)
            _ => {
                let symbol_chain = parse_symbol_chain(&right_node);
                values.push(symbol_chain);
            }
        }
        process_node(&right_node, symbol_table, defs_table, imports_table);
    }

    // Process the LHS of the assignment
    if let Some(left_node) = node.field("left") {
        let targets = process_assignment_targets(&left_node, symbol_table);
        
        if targets.len() != values.len() {
            for target in targets {
                if let Some(target) = target {
                    let binding = Binding::dead_end(node_to_range(&node));
                    symbol_table.add_binding(target, binding);
                }
            }
        } else {
            for (target, value) in targets.into_iter().zip(values) {
                if let Some(target) = target {
                    let binding = if let Some(value) = value {
                        Binding::new(Some(PythonTargetResolution::PartialResolution(value)), node_to_range(node), BindingType::Assignment)
                    } else {
                        Binding::dead_end(node_to_range(&node))
                    };
                    symbol_table.add_binding(target, binding);
                }
            }
        }

        process_node(&left_node, symbol_table, defs_table, imports_table);
    }
}

fn process_assignment_targets<'a>(
    node: &Node<'a, StrDoc<SupportLang>>, 
    symbol_table: &mut SymbolTable, 
) -> Vec<Option<SymbolChain>> {
    fn process_recursive<'a>(
        node: &Node<'a, StrDoc<SupportLang>>,
        root_node: &Node<'a, StrDoc<SupportLang>>,
        symbol_chains: &mut Vec<Option<SymbolChain>>,
        symbol_table: &mut SymbolTable,
        should_append: bool
    ) {
        match node.kind() {
            // x, y = ...
            Borrowed("pattern_list") => {
                for child in node.children() {
                    process_recursive(&child, root_node, symbol_chains, symbol_table, true);
                }
            }
            // *rest = ..., (x, y) = ..., [x, y] = ...
            Borrowed("list_splat_pattern") | Borrowed("tuple_pattern") | Borrowed("list_pattern") => {
                // TODO: We ignore these assignments, for now, by treating them as dead-end bindings

                for child in node.children() {
                    process_recursive(&child, root_node, symbol_chains, symbol_table, false);
                }

                symbol_chains.push(None);
            }
            // Identifiers, attributes, indexes, etc.
            _ => {
                let symbol_chain = parse_symbol_chain(node);
                
                if should_append {
                    symbol_chains.push(symbol_chain);
                } else if let Some(symbol_chain) = symbol_chain {
                    let binding = Binding::dead_end(node_to_range(&root_node));
                    symbol_table.add_binding(symbol_chain, binding);
                }
            }
        }
    }

    let mut symbol_chains = Vec::new();
    process_recursive(node, node, &mut symbol_chains, symbol_table, true);

    symbol_chains

}

fn process_augmented_assignment<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    // TODO: Every augmented assignment is really a shorthand for a dunder method call:
    // - x += y -> x.__iadd__(y)
    // - x *= y -> x.__imul__(y)
    // - etc.
    // We should unroll these into their long form and process them like method calls. For now,
    // though, we are ignoring dunder methods.
   
    if let Some(left_node) = node.field("left") {
        if let Some(left) = parse_symbol_chain(&left_node) {
            let binding = Binding::dead_end(node_to_range(&node));
            symbol_table.add_binding(left, binding);
        }
    }

    process_children(node, symbol_table, defs_table, imports_table);
}

fn process_type_alias_statement<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    // Extract and process the identifier from the type alias
    if let Some(left_node) = node.child(0) {
        if let Some(child_node) = left_node.child(0) {
            let identifier = match child_node.kind() {
                Borrowed("identifier") => parse_symbol_chain(&child_node),
                Borrowed("generic_type") => {
                    child_node
                        .child(0)
                        .filter(|n| n.kind() == "identifier")
                        .and_then(|n| parse_symbol_chain(&n))
                }
                _ => None,
            };

            if let Some(identifier) = identifier {
                let location = node_to_range(node);
                let binding = Binding::dead_end(location);
                symbol_table.add_binding(identifier, binding);
            }
        }
    }
    
    process_children(node, symbol_table, defs_table, imports_table);
}

fn process_named_expression<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    if let Some(name_node) = node.field("name") {
        if let Some(name) = parse_symbol_chain(&name_node) {
            let location = node_to_range(&node);
            
            let binding = match node.field("value").and_then(|n| parse_symbol_chain(&n)) {
                Some(value) => Binding::new(
                    Some(PythonTargetResolution::PartialResolution(value)),
                    location,
                    BindingType::Assignment,
                ),
                None => Binding::dead_end(location),
            };
            
            symbol_table.add_binding(name, binding);
        }
    }
    
    process_children(&node, symbol_table, defs_table, imports_table);
}

fn process_with_item<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    if let Some(as_pattern_node) = node.field("value") && as_pattern_node.kind() == "as_pattern" {
        if let Some(alias_node) = as_pattern_node.field("alias") {
            let targets = process_assignment_targets(&alias_node, symbol_table);
            if targets.len() > 1 { // Shouldn't be possible (e.g. `with expr as x, y`), mark targets as dead-ends
                for target in targets {
                    if let Some(target) = target {
                        let binding = Binding::dead_end(node_to_range(&as_pattern_node));
                        symbol_table.add_binding(target, binding);
                    }
                }
            } else if let Some(target) = targets.first() {
                if let Some(target) = target {
                    if let Some(value_node) = as_pattern_node.child(0) && value_node.kind() != "as_pattern_target" {
                        let binding = if let Some(value) = parse_symbol_chain(&value_node) {
                            Binding::new(Some(PythonTargetResolution::PartialResolution(value)), node_to_range(&as_pattern_node), BindingType::Assignment)
                        } else { // Value couldn't be parsed, target is a dead-end
                            Binding::dead_end(node_to_range(&as_pattern_node))
                        };
                        symbol_table.add_binding(target.clone(), binding);
                    } else { // No value, target is a dead-end
                        let binding = Binding::dead_end(node_to_range(&as_pattern_node));
                        symbol_table.add_binding(target.clone(), binding);
                    }
                }
            }
        }
    }

    process_children(node, symbol_table, defs_table, imports_table);
}

fn process_deletion<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) {
    // Unrolls deletion targets into symbol chains
    fn process_recursive<'a>(
        node: &Node<'a, StrDoc<SupportLang>>,
        targets: &mut Vec<SymbolChain>
    ) {
        match node.kind() {
            Borrowed("tuple") | Borrowed("list") | Borrowed("expression_list") => {
                for child in node.children() {
                    process_recursive(&child, targets);
                }
            }
            _ => if let Some(target) = parse_symbol_chain(&node) {
                targets.push(target);
            }
        }
    }

    if let Some(child) = node.child(0) {
        let mut targets = Vec::new();
        process_recursive(&child, &mut targets);
        
        for target in targets {
            let binding = Binding::deletion(node_to_range(&node));
            symbol_table.add_binding(target, binding);
        }
    }

    process_children(node, symbol_table, defs_table, imports_table);
}

/// Utilities

fn build_definition_lookup_table(
    definitions: Vec<PythonDefinitionInfo>,
) -> HashMap<Range, PythonDefinitionInfo> {
    definitions
        .into_iter()
        .map(|definition| {
            let range = definition.fqn.parts.last().unwrap().range;
            (range, definition)
        })
        .collect()
}

fn build_imported_symbol_lookup_table(
    imported_symbols: Vec<PythonImportedSymbolInfo>,
) -> HashMap<Range, PythonImportedSymbolInfo> {
    imported_symbols
        .into_iter()
        .map(|symbol| {
            let range = symbol.range.clone();
            (range, symbol)
        })
        .collect()
}

fn get_parameter_name<'a>(node: &Node<'a, StrDoc<SupportLang>>) -> Option<String> {
    match node.kind() {
        // def foo(x)
        Borrowed("identifier") => Some(node.text().to_string()),
        // def foo(x=10), def foo(*args), def foo(**kwargs)
        Borrowed("default_parameter")
        | Borrowed("list_splat_pattern")
        | Borrowed("dictionary_splat_pattern") => {
            if let Some(identifier_node) = node.field("identifier") {
                Some(identifier_node.text().to_string())
            } else {
                None
            }
        }
        // def foo(x: int), def foo(x: int = 10), def foo(*args: int), def foo(**kwargs: Any)
        Borrowed("typed_parameter") | Borrowed("typed_default_parameter") => {
            if let Some(child) = node.child(0) {
                get_parameter_name(&child)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn get_method_type<'a>(node: &Node<'a, StrDoc<SupportLang>>) -> Option<MethodType> {
    // Only use this for nodes confirmed to be methods

    // TODO: We need to check for shadowing of a built-in decorator (e.g. re-assigning `classmethod = foo`)
    // - Will require resolution of the decorator reference, which isn't the job of the symbol table builder
    // - Very unlikely that shadowing would happen in the real world, so this is low priority

    match node.kind() {
        Borrowed("function_definition") => {
            if let Some(parent_node) = node.parent() {
                if parent_node.kind() == "decorated_definition" {
                    for child in parent_node.children() {
                        if child.kind() == "decorator" {
                            let decorator_name = child.text().trim_start_matches("@").to_string();
                            match decorator_name.as_str() {
                                "classmethod" => return Some(MethodType::Class),
                                "property" => return Some(MethodType::Property),
                                "staticmethod" => return Some(MethodType::Static),
                                _ => continue
                            }
                        }
                    }

                    return Some(MethodType::Instance);
                }
            }

            Some(MethodType::Instance)
        }
        Borrowed("lambda") => {
            if let Some(parent) = node.parent() {
                if let Some(grandparent) = parent.parent() {
                    if grandparent.kind() == "call" {
                        if let Some(function) = grandparent.field("function") {
                            if function.kind() == "identifier" {
                                let function_name = function.text().to_string();
                                match function_name.as_str() {
                                    "classmethod" => return Some(MethodType::Class),
                                    "staticmethod" => return Some(MethodType::Static),
                                    "property" => return Some(MethodType::Property),
                                    _ => return None
                                }
                            } else {
                                return None
                            }
                        } else {
                            return None
                        }
                    }
                }
            }

            Some(MethodType::Instance)
        }
        _ => None
    }
}

fn get_containing_class_name<'a>(node: &Node<'a, StrDoc<SupportLang>>) -> Option<String> {
    let mut current = Some(node.clone());
    
    while let Some(node) = current {
        if node.kind() == "class_definition" {
            if let Some(name_node) = node.field("name") {
                return Some(name_node.text().to_string());
            }
        }
        current = node.parent();
    }

    None
}

fn parse_symbol_chain<'a>(node: &Node<'a, StrDoc<SupportLang>>) -> Option<SymbolChain> {
    let mut symbol_chain = Vec::new();
    
    fn parse_recursive<'a>(
        node: &Node<'a, StrDoc<SupportLang>>, 
        symbol_chain: &mut Vec<SymbolChainElement>
    ) -> Result<(), ()> {
        // We are ignoring nodes that can be represented as function calls. For example, binary
        // operations like x + y are really dunder method calls, i.e. x.__add__(y). We will handle
        // this in the future.

        match node.kind() {
            Borrowed("identifier") => {
                symbol_chain.push(SymbolChainElement::Symbol(Symbol::unresolved(node.text().to_string())));
                Ok(())
            }
            Borrowed("attribute") => {
                if let Some(object) = node.field("object") {
                    parse_recursive(&object, symbol_chain)?;
                    if let Some(attribute) = node.field("attribute") {
                        symbol_chain.push(SymbolChainElement::Connector(Connector::Attribute));
                        parse_recursive(&attribute, symbol_chain)?;
                    }
                }
                Ok(())
            }
            Borrowed("call") => {
                if let Some(function) = node.field("function") {
                    let _ = parse_recursive(&function, symbol_chain)?;
                    symbol_chain.push(SymbolChainElement::Connector(Connector::Call));
                }
                Ok(())
            }
            Borrowed("subscript") => {
                if let Some(value) = node.field("value") {
                    parse_recursive(&value, symbol_chain)?;
                    symbol_chain.push(SymbolChainElement::Connector(Connector::Index));
                }
                Ok(())
            }
            Borrowed("parenthesized_expression") => {
                for (index, child) in node.children().enumerate() {
                    if index >= 1 {
                        return Err(())
                    }

                    parse_recursive(&child, symbol_chain);
                }
                Ok(())
            }
            _ => Err(())
        }
    }
    
    match parse_recursive(node, &mut symbol_chain) {
        Ok(()) => Some(SymbolChain::new(symbol_chain)),
        Err(()) => None
    }
}
// TODO: Check if parse_recursive returns an Err (and just audit this whole function)

fn is_lambda_method<'a>(node: &Node<'a, StrDoc<SupportLang>>) -> bool {
    // TODO: This handles the `x = lambda` case, which is the most common. It does *not* handle 
    // the following cases:
    // - `x = (lambda)`
    // - `x, y = lambda, lambda`
    // - `x, y = (lambda), (lambda)`
    // - `x, y = (lambda, lambda)`
    // - `x = staticmethod(lambda)`

    if node.kind() == "lambda" {
        if let Some(parent) = node.parent() {
            if parent.kind() == "assignment" {
                if let Some(left) = parent.field("left") {
                    return left.kind() == "identifier";
                }
            }
        }
    }

    false
}
