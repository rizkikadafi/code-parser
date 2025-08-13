use std::borrow::Cow::Borrowed;
use std::collections::HashMap;

use crate::python::symbol_table::utils::*;
use crate::python::types::{
    Binding, BindingType, Connector, Identifier, MethodType, ParsedExpression,
    PythonDefinitionInfo, PythonImportedSymbolInfo, PythonTargetResolution, ScopeType, Symbol,
    SymbolChain, SymbolTable,
};
use crate::utils::{Range, node_to_range};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;

// Main

pub fn build_symbol_table(
    ast: &AstGrep<StrDoc<SupportLang>>,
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
        fqn: None,
        references: Vec::new()
    };
    visit_children(&root, &mut root_table, &defs_table, &imports_table);

    root_table
}

// Processors

fn visit_children<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let mut parent_bindings = Vec::new();
    for child in node.children() {
        parent_bindings.extend(visit_node(&child, symbol_table, defs_table, imports_table));
    }

    parent_bindings
}

fn visit_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let parent_bindings = match node.kind() {
        // Import statements
        Borrowed("import_statement")
        | Borrowed("import_from_statement")
        | Borrowed("future_import_statement") => {
            visit_import_statement(node, symbol_table, imports_table)
        }

        // Isolated scopes
        Borrowed("class_definition") => {
            visit_class_definition(node, symbol_table, defs_table, imports_table)
        }
        Borrowed("function_definition") => {
            visit_function_definition(node, symbol_table, defs_table, imports_table)
        }
        Borrowed("lambda") => {
            visit_lambda_definition(node, symbol_table, defs_table, imports_table)
        }

        // Semi-isolated scopes
        Borrowed("list_comprehension")
        | Borrowed("set_comprehension")
        | Borrowed("dictionary_comprehension")
        | Borrowed("generator_expression") => {
            visit_comprehension(node, symbol_table, defs_table, imports_table)
        }

        // Non-isolated scopes
        Borrowed("if_statement") => {
            visit_if_statement(node, symbol_table, defs_table, imports_table)
        }
        Borrowed("elif_clause") => visit_elif_clause(node, symbol_table, defs_table, imports_table),
        Borrowed("else_clause") => visit_else_clause(node, symbol_table, defs_table, imports_table),
        Borrowed("for_statement") => visit_for_loop(node, symbol_table, defs_table, imports_table),
        Borrowed("while_statement") => {
            visit_while_loop(node, symbol_table, defs_table, imports_table)
        }
        Borrowed("try_statement") => {
            visit_try_statement(node, symbol_table, defs_table, imports_table)
        }
        Borrowed("except_clause") | Borrowed("except_group_clause") => {
            visit_except_clause(node, symbol_table, defs_table, imports_table)
        }
        Borrowed("case_clause") => visit_case_clause(node, symbol_table, defs_table, imports_table), // match expr: case x: ...
        Borrowed("conditional_expression") => {
            visit_conditional_expression(node, symbol_table, defs_table, imports_table)
        } // x if condition else y

        // Assignments
        Borrowed("assignment") => visit_assignment(node, symbol_table, defs_table, imports_table), // x = y
        Borrowed("augmented_assignment") => {
            visit_augmented_assignment(node, symbol_table, defs_table, imports_table)
        } // x += y
        Borrowed("type_alias_statement") => {
            visit_type_alias_statement(node, symbol_table, defs_table, imports_table)
        } // type x = tuple[float, float]
        Borrowed("named_expression") => {
            visit_named_expression(node, symbol_table, defs_table, imports_table)
        } // x := y
        Borrowed("with_item") => visit_with_item(node, symbol_table, defs_table, imports_table), // with x as y

        // Deletions
        Borrowed("delete_statement") => {
            visit_deletion(node, symbol_table, defs_table, imports_table)
        } // del x

        // Calls
        Borrowed("call") => visit_call(node, symbol_table, defs_table, imports_table),

        // TODO: Handle global and nonlocal keywords
        _ => visit_children(node, symbol_table, defs_table, imports_table),
    };

    // If we're in a class, we propagate bindings up the tree
    if symbol_table.scope_type == ScopeType::Class {
        return parent_bindings;
    }

    Vec::new()
}

/// Processes a class definition (class MyClass: ...).
/// Binds the class name to its definition, and binds the 'self' receiver to the definition.
fn visit_class_definition<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    // Parent bindings to propagate up
    let mut parent_bindings = Vec::new();

    if let Some(name_node) = node.field("name") {
        let class_name = name_node.text().to_string();
        let name_range = node_to_range(&name_node);
        let definition_info = defs_table.get(&name_range);
        let definition_binding = Binding::new(
            definition_info.map(|def_info| PythonTargetResolution::Definition(def_info.clone())),
            name_range,
            BindingType::Assignment,
        );

        // Create symbol table for the class scope
        let fqn = definition_info.and_then(|def_info| Some(def_info.fqn.clone()));
        let mut class_symbol_table = SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::Class, fqn);

        // Bind the class name to the class definition
        let key = SymbolChain::new(vec![Symbol::Identifier(Identifier::unresolved(
            class_name.clone(),
        ))]);
        symbol_table.add_binding(key, definition_binding.clone());

        // Bind the receiver symbol ('self') to the class definition
        let key = SymbolChain::new(vec![Symbol::Receiver()]);
        class_symbol_table.add_binding(key, definition_binding.clone());

        // Process the class scope
        let child_bindings = visit_children(node, &mut class_symbol_table, defs_table, imports_table);

        // Add child bindings to class scope and parent scope
        for (symbol_chain, binding) in child_bindings {
            // Add 'self.{symbol_chain}' binding to the class symbol table
            let self_symbol_chain = SymbolChain::new(
                vec![Symbol::Receiver(), Symbol::Connector(Connector::Attribute)]
                    .into_iter()
                    .chain(symbol_chain.symbols.clone())
                    .collect::<Vec<_>>(),
            );
            class_symbol_table.add_binding(self_symbol_chain, binding.clone());

            // Add '{ClassName}.{method_name}' binding to the parent symbol table
            let class_symbol_chain = SymbolChain::new(
                vec![
                    Symbol::Identifier(Identifier::unresolved(class_name.clone())),
                    Symbol::Connector(Connector::Attribute),
                ]
                .into_iter()
                .chain(symbol_chain.symbols)
                .collect::<Vec<_>>(),
            );
            symbol_table.add_binding(class_symbol_chain.clone(), binding.clone());
            parent_bindings.push((class_symbol_chain.clone(), binding.clone())); // We want to propagate these up the tree
        }

        // Add the processed child table to the parent's children
        symbol_table.add_child(class_symbol_table);
    }

    parent_bindings
}

/// Processes a function definition (def foo(): ...).
/// - Binds the function name to its definition in the parent scope.
/// - Special handling for functions defined inside classes (i.e. methods).
/// - Binds parameter names to dead-ends within the function scope.
/// - TODO: Special handling for property methods (@property, @property.setter). These
///   aren't called like normal methods (e.g. `obj.property` instead of `obj.property()`).
fn visit_function_definition<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    // Bindings to be made in the parent scope
    let mut parent_bindings = Vec::new();

    if let Some(name_node) = node.field("name") {
        let name = name_node.text().to_string();
        let name_range = node_to_range(&name_node);
        let definition_info = defs_table.get(&name_range);
        let definition_binding = Binding::new(
            definition_info.map(|def_info| PythonTargetResolution::Definition(def_info.clone())),
            name_range,
            BindingType::Assignment,
        );

        // Create symbol table for the function scope
        let fqn = definition_info.and_then(|def_info| Some(def_info.fqn.clone()));
        let mut function_symbol_table = SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::Function, fqn);

        // Add function definition binding to the symbol table
        let symbol_chain = SymbolChain::new(vec![Symbol::Identifier(Identifier::unresolved(
            name.clone(),
        ))]);
        if symbol_table.scope_type != ScopeType::Class {
            symbol_table.add_binding(symbol_chain.clone(), definition_binding.clone());
        }
        parent_bindings.push((symbol_chain.clone(), definition_binding.clone()));

        // Process the function parameters
        visit_parameters(node, &mut function_symbol_table);

        // Default values are technically declared outside the scope of the function body, so
        // we run the parameters through the normal processor to deal with them
        if let Some(parameters_node) = node.field("parameters") {
            visit_node(&parameters_node, symbol_table, defs_table, imports_table);
        }

        // Process the function body
        if let Some(body_node) = node.field("body") {
            visit_children(
                &body_node,
                &mut function_symbol_table,
                defs_table,
                imports_table,
            );
        }

        // Add the processed child table to the parent's children
        symbol_table.add_child(function_symbol_table);
    }

    parent_bindings
}

/// Processes lambda definitions (lambda x: ...).
/// - Binds parameter names to dead-ends within the lambda scope.
/// - Special handling for method lambdas happens in visit_assignment.
fn visit_lambda_definition<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let parent_bindings = Vec::new();

    // Create symbol table for the lambda scope
    let mut lambda_symbol_table =
        SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::Lambda, None);

    // Process the lambda parameters
    visit_parameters(node, &mut lambda_symbol_table);

    // Default values are technically declared outside the scope of the function body, so
    // we run the parameters through the normal processor to deal with them
    if let Some(parameters_node) = node.field("parameters") {
        visit_node(&parameters_node, symbol_table, defs_table, imports_table);
    }

    // Process the lambda body
    if let Some(body_node) = node.field("body") {
        visit_children(
            &body_node,
            &mut lambda_symbol_table,
            defs_table,
            imports_table,
        );
    }

    // Add the processed child table to the parent's children
    symbol_table.add_child(lambda_symbol_table);

    parent_bindings
}

/// Processes function parameters.
/// - Binds parameter names to dead-ends because their values are ambiguous until runtime.
/// - The exception is implicit parameters in instance and class methods, like 'self' and 'cls'.
///   We bind these to the class definition or receiver.
/// - TODO: Handle the tuple pattern parameters (def foo((x, y)): ...)
///   - Low priority since these were deprecated in Python 3
fn visit_parameters<'a>(node: &Node<'a, StrDoc<SupportLang>>, symbol_table: &mut SymbolTable) {
    if let Some(parameters_node) = node.field("parameters") {
        let range = node_to_range(node);

        for (index, parameter) in parameters_node.children().enumerate() {
            if parameter.kind() == "tuple_pattern" {
                // def foo((x, y)) (deprecated in Python 3)
                continue;
            }

            if let Some(parameter_name) = get_parameter_name(&parameter) {
                // Handle implicit parameters in class methods
                if index == 0
                    && let Some(parent_table) = symbol_table.parent.as_ref()
                    && parent_table.scope_type == ScopeType::Class
                {
                    // A method is a function definition or a named lambda inside a class
                    if !(is_lambda_method(node) || node.kind() == "function_definition") {
                        continue;
                    }

                    match get_method_type(node) {
                        Some(MethodType::Instance) | Some(MethodType::Property) => {
                            // Add 'self' binding to the function symbol table
                            let key = SymbolChain::new(vec![Symbol::Identifier(
                                Identifier::unresolved(parameter_name.clone()),
                            )]);
                            let value = Binding::new(
                                Some(PythonTargetResolution::PartialResolution(SymbolChain::new(
                                    vec![Symbol::Receiver()],
                                ))),
                                range,
                                BindingType::Assignment,
                            );
                            symbol_table.add_binding(key, value);
                        }
                        Some(MethodType::Class) => {
                            // Add 'cls' binding to the function symbol table
                            if let Some(class_name) = get_containing_class_name(node) {
                                let key = SymbolChain::new(vec![Symbol::Identifier(
                                    Identifier::unresolved(parameter_name.clone()),
                                )]);
                                let value = Binding::new(
                                    Some(PythonTargetResolution::PartialResolution(
                                        SymbolChain::new(vec![Symbol::Identifier(
                                            Identifier::unresolved(class_name.clone()),
                                        )]),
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

                // We bind all other parameters to "dead ends" because we cannot
                // resolve them further without inspecting specific function calls
                // and/or making assumptions about runtime behavior
                let key = SymbolChain::new(vec![Symbol::Identifier(Identifier::unresolved(
                    parameter_name,
                ))]);
                let value = Binding::dead_end(range);
                symbol_table.add_binding(key, value);
            }
        }
    }
}

/// Processes a list/set/dictionary comprehension or generator expression.
/// - Binds the iteration target to a dead end.
/// - TODO: Iteration target bindings should be marked as "isolated" or "local" to indicate that
///   they cannot be accessed outside the comprehension scope.
fn visit_comprehension<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let parent_bindings = Vec::new();

    let mut comprehension_symbol_table =
        SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::Comprehension, None);

    for for_in_clause in node.children().filter(|n| n.kind() == "for_in_clause") {
        // We process these the same way we process for loops, and with the same limitations (see
        // visit_for_loop for more information)

        // left_node == `x` in `for x in stuff`
        if let Some(left_node) = for_in_clause.field("left") {
            let targets = parse_for_loop_targets(&left_node);
            visit_node(
                &left_node,
                &mut comprehension_symbol_table,
                defs_table,
                imports_table,
            );

            // right_node == `stuff` in `for x in stuff`
            if let Some(right_node) = for_in_clause.field("right") {
                // Bind each iteration target to a dead-end (holdover until we handle dunder methods, like `__iter__` and `__next__`)
                for target in targets {
                    let location = node_to_range(&right_node);
                    let binding = Binding::dead_end(location);
                    comprehension_symbol_table.add_binding(target, binding);
                }

                visit_node(
                    &right_node,
                    &mut comprehension_symbol_table,
                    defs_table,
                    imports_table,
                );
            }
        }
    }

    // No need to create a separate scope, since if the condition is false, the comprehension never executes,
    // and if it's true at least once, the comprehension will execute –– therefore this is on the same branch
    // as the comprehension scope
    for if_clause in node.children().filter(|n| n.kind() == "if_clause") {
        visit_node(
            &if_clause,
            &mut comprehension_symbol_table,
            defs_table,
            imports_table,
        );
    }

    if let Some(body) = node.field("body") {
        visit_node(
            &body,
            &mut comprehension_symbol_table,
            defs_table,
            imports_table,
        );
    }

    symbol_table.add_child(comprehension_symbol_table);

    parent_bindings
}

/// Processes an if block.
/// - Creates a new symbol table for the if statement body (block).
fn visit_if_statement<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    // We cannot propagate conditional bindings up the tree
    let mut parent_bindings = Vec::new();

    // Process the condition outside the scope of the if block
    if let Some(condition) = node.field("condition") {
        parent_bindings.extend(visit_node(
            &condition,
            symbol_table,
            defs_table,
            imports_table,
        ));
    }

    if let Some(block) = node.field("consequence") {
        let mut if_symbol_table =
            SymbolTable::from_parent(symbol_table, node_to_range(&block), ScopeType::If, None);
        visit_node(&block, &mut if_symbol_table, defs_table, imports_table);
        symbol_table.add_child(if_symbol_table);
    }

    // Handles elif and else clauses
    for alt_node in node.field_children("alternative") {
        visit_node(&alt_node, symbol_table, defs_table, imports_table);
    }

    parent_bindings
}

/// Processes an elif block.
/// - Creates a new symbol table for the elif statement body.
fn visit_elif_clause<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let parent_bindings = Vec::new();

    let mut elif_symbol_table =
        SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::Elif, None);

    // Process the condition inside the scope of the elif block
    if let Some(condition) = node.field("condition") {
        visit_node(
            &condition,
            &mut elif_symbol_table,
            defs_table,
            imports_table,
        );
    }

    if let Some(block) = node.field("consequence") {
        visit_node(&block, &mut elif_symbol_table, defs_table, imports_table);
    }

    symbol_table.add_child(elif_symbol_table);

    parent_bindings
}

/// Processes an else block.
fn visit_else_clause<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let parent_bindings = Vec::new();

    if let Some(block) = node.field("body") {
        let mut else_symbol_table =
            SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::Else, None);
        visit_node(&block, &mut else_symbol_table, defs_table, imports_table);
        symbol_table.add_child(else_symbol_table);
    }

    parent_bindings
}

/// Processes a for loop.
/// - Notably, if the iterable is empty, the loop won't execute and none of the bindings will take effect.
///   Therefore, we treat this as a non-isolated (conditional) scope.
/// - We bind iteration targets to dead ends (until dunder methods, like `__iter__`, are handled).
/// - TODO: Find `break` statements in the loop body and treat all the code underneath as conditional
fn visit_for_loop<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let mut parent_bindings = Vec::new();

    let mut loop_symbol_table =
        SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::For, None);

    if let Some(left_node) = node.field("left") {
        // `x` in `for x in stuff`
        let targets = parse_for_loop_targets(&left_node);
        if let Some(right_node) = node.field("right") {
            // `stuff` in `for x in stuff`
            for target in targets {
                let location = node_to_range(&right_node);
                let binding = Binding::dead_end(location);
                loop_symbol_table.add_binding(target, binding);

                // Iteration targets are marked as dead ends as a holdover until dunder methods are
                // handled. Technically, `for target in stuff` -> `target = stuff.__iter__().__next__()`.
            }

            // Iteration target processed in the loop scope, since if the iterable is empty, then
            // the target never resolves
            visit_node(
                &left_node,
                &mut loop_symbol_table,
                defs_table,
                imports_table,
            );

            // Iterable processed in the parent scope since it's not conditional
            parent_bindings.extend(visit_node(
                &right_node,
                symbol_table,
                defs_table,
                imports_table,
            ));
        }
    }

    if let Some(body_node) = node.field("body") {
        visit_node(
            &body_node,
            &mut loop_symbol_table,
            defs_table,
            imports_table,
        );
    }

    symbol_table.add_child(loop_symbol_table);

    // Else blocks execute if the loop doesn't break (or if the loop never executes at all)
    if let Some(else_node) = node.field("alternative") {
        parent_bindings.extend(visit_children(
            &else_node,
            symbol_table,
            defs_table,
            imports_table,
        ));
    }

    parent_bindings
}

/// Processes a while loop.
fn visit_while_loop<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let mut parent_bindings = Vec::new();

    if let Some(condition) = node.field("condition") {
        parent_bindings.extend(visit_node(
            &condition,
            symbol_table,
            defs_table,
            imports_table,
        ));
    }

    if let Some(block) = node.field("body") {
        let mut while_symbol_table =
            SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::While, None);
        visit_node(&block, &mut while_symbol_table, defs_table, imports_table);
        symbol_table.add_child(while_symbol_table);
    }

    // Else blocks execute if the loop doesn't break (or if the loop never executes at all)
    if let Some(else_node) = node.field("alternative") {
        parent_bindings.extend(visit_children(
            &else_node,
            symbol_table,
            defs_table,
            imports_table,
        ));
    }

    parent_bindings
}

/// Processes a try block.
/// - Creates a new symbol table for the `try` block (`except`, `except*`, and `finally`
///   blocks are processed separately)
/// - Also processes the else block, if it exists, in the same scope as the try block
/// - TODO: try and except blocks are not always separate scopes. Technically, *some* of the try
///   block coulud execute before an exception is raised, in which case *some* bindings in the try
///   block would take effect in the same scope as the bindings made in the except block. We should
///   treat each line in the try block as a control flow branch.
fn visit_try_statement<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let parent_bindings = Vec::new();

    // Handle try and else blocks
    if let Some(body) = node.field("body") {
        let mut try_symbol_table =
            SymbolTable::from_parent(symbol_table, node_to_range(&body), ScopeType::Try, None);
        visit_node(&body, &mut try_symbol_table, defs_table, imports_table);

        // else block executes if the try block does not raise an exception, so we include it in the try
        // block scope
        for else_clause in node.children().filter(|n| n.kind() == "else_clause") {
            visit_node(
                &else_clause,
                &mut try_symbol_table,
                defs_table,
                imports_table,
            );
        }
        symbol_table.add_child(try_symbol_table);
    }

    // Handles `except`, `except*`, and `finally` clauses
    for child in node.children().filter(|n| {
        ["except_clause", "except_group_clause", "finally_clause"].contains(&n.kind().as_ref())
    }) {
        visit_node(&child, symbol_table, defs_table, imports_table);
    }

    parent_bindings
}

/// Processes an except or exception group block.
/// - The exception types are bound to names in the case of`except x as y` patterns
fn visit_except_clause<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let parent_bindings = Vec::new();

    let mut except_symbol_table =
        SymbolTable::from_parent(symbol_table, node_to_range(node), ScopeType::Except, None);

    // Handle as-pattern aliasing
    for as_pattern in node.children().filter(|n| n.kind() == "as_pattern") {
        if let Some(alias_node) = as_pattern.field("alias")
            && let Some(alias_node) = alias_node.child(0)
            && let Some(alias) = parse_expression(&alias_node)
        {
            match node.kind() {
                Borrowed("except_clause") => {
                    if let Some(value_node) = as_pattern.child(0)
                        && value_node.kind() != "as_pattern_target"
                    {
                        let value = if let Some(mut value_chain) = parse_expression(&value_node) {
                            value_chain.symbols.push(Symbol::Connector(Connector::Call)); // `except ExceptionType as e` -> `e = ExceptionType()`
                            Some(PythonTargetResolution::PartialResolution(value_chain))
                        } else {
                            None
                        };

                        let binding = Binding::new(
                            value,
                            node_to_range(&as_pattern),
                            BindingType::Assignment,
                        );
                        except_symbol_table.add_binding(alias, binding);
                    }
                }
                Borrowed("except_group_clause") => {
                    // Caught exception is always an `ExceptionGroup` instance, which is a built-in, so we
                    // just mark the alias as a dead-end
                    let binding = Binding::dead_end(node_to_range(&as_pattern));
                    except_symbol_table.add_binding(alias, binding);
                }
                _ => {}
            }
        }
    }

    visit_children(node, &mut except_symbol_table, defs_table, imports_table);
    symbol_table.add_child(except_symbol_table);

    parent_bindings
}

/// Processes a case clause (inside a match statement).
/// - Creates a symbol table for the case block.
/// - TODO: Handle bindings for all the case patterns, e.g. for `match expr(): ...`:
///   - `case x` -> `x = expr()`
///   - `case [x, y]` -> `x = None, y = None`
///   - etc.
fn visit_case_clause<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let parent_bindings = Vec::new();

    // Check if we have exactly one pattern that is the wildcard "_"
    let mut case_patterns = node.children().filter(|n| n.kind() == "case_pattern");
    let scope_type = match (case_patterns.next(), case_patterns.next()) {
        (Some(first), None) if first.text() == "_" => ScopeType::DefaultCase,
        _ => ScopeType::Case,
    };

    let mut case_symbol_table =
        SymbolTable::from_parent(symbol_table, node_to_range(node), scope_type, None);
    for child in node.children() {
        match child.kind() {
            Borrowed("block") => {
                visit_node(&child, &mut case_symbol_table, defs_table, imports_table);
            }
            _ => {
                visit_node(&child, symbol_table, defs_table, imports_table);
            }
        }
    }

    symbol_table.add_child(case_symbol_table);

    parent_bindings
}

/// Processes a conditional expression (x if condition else y).
/// - Creates scopes (symbol tables) for the if and else expressions if either contains an assignment
///   (via a walrus operator). Otherwise, no new scopes are created.
fn visit_conditional_expression<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let mut parent_bindings = Vec::new();

    let has_walrus_operator = |node: &Node<'a, StrDoc<SupportLang>>| {
        node.dfs().any(|child| child.kind() == "named_expression")
    };
    let left_branch = node.child(0);
    let right_branch = node.child(4);

    // We create separate scopes for branches if either has an assignment (via a walrus operator)
    let needs_branch_scopes = left_branch.as_ref().is_some_and(has_walrus_operator)
        || right_branch.as_ref().is_some_and(has_walrus_operator);

    if needs_branch_scopes {
        // Process left branch with its own scope
        if let Some(left) = left_branch {
            let mut if_scope =
                SymbolTable::from_parent(symbol_table, node_to_range(&left), ScopeType::If, None);
            visit_node(&left, &mut if_scope, defs_table, imports_table);
            symbol_table.add_child(if_scope);
        }

        // Process right branch with its own scope
        if let Some(right) = right_branch {
            let mut else_scope =
                SymbolTable::from_parent(symbol_table, node_to_range(&right), ScopeType::Else, None);
            visit_node(&right, &mut else_scope, defs_table, imports_table);
            symbol_table.add_child(else_scope);
        }
    } else {
        // Process branches without creating new scopes
        if let Some(left) = left_branch {
            visit_node(&left, symbol_table, defs_table, imports_table);
        }
        if let Some(right) = right_branch {
            visit_node(&right, symbol_table, defs_table, imports_table);
        }
    }

    // Always process the condition in the current scope (even if it contains a walrus operator)
    if let Some(condition) = node.child(2) {
        parent_bindings.extend(visit_node(
            &condition,
            symbol_table,
            defs_table,
            imports_table,
        ));
    }

    parent_bindings
}

/// Processes an import statement.
/// - Binds the imported symbol name to its `ImportedSymbolInfo`.
fn visit_import_statement<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    // Parent bindings
    let mut parent_bindings = Vec::new();

    for child in node.children() {
        match child.kind() {
            Borrowed("dotted_name") | Borrowed("aliased_import") => {
                let range = node_to_range(&child);
                if let Some(imported_symbol_info) = imports_table.get(&range)
                    && let Some(ref identifier) = imported_symbol_info.identifier
                {
                    let name = identifier.alias.clone().unwrap_or(identifier.name.clone());
                    let key = SymbolChain::new(vec![Symbol::Identifier(Identifier::unresolved(
                        name.clone(),
                    ))]);
                    let binding = Binding::new(
                        Some(PythonTargetResolution::ImportedSymbol(
                            imported_symbol_info.clone(),
                        )),
                        range,
                        BindingType::Assignment,
                    );
                    symbol_table.add_binding(key.clone(), binding.clone());
                    parent_bindings.push((key.clone(), binding.clone()));
                }
            }
            _ => {}
        }
    }

    parent_bindings
}

/// Processes an assignment statement (`x = ...`, `x, y = ...`, etc.).
/// - Binds targets to their corresponding values in the symbol table.
/// - Handles many special cases:
///   - Chained assignments `x = y = z = 10`
///   - Lambda assignments `x = lambda: pass`
///   - Class-level assignments `class MyClass: ... var = 0` -> `MyClass.var = 0, self.var = 0`
/// - TODO: Handle pattern-matching against data structures (e.g. `[x, y] = [1, 2], (x, y) = (1, 2)`)
/// - TODO: Handle conditional values (e.g. `x = y if condition else z`)
fn visit_assignment<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let mut parent_bindings = Vec::new();

    // Process the RHS of the assignment
    let mut values: Vec<ParsedExpression> = Vec::new();
    if let Some(right_node) = node.field("right") {
        match right_node.kind() {
            Borrowed("assignment") => {
                // x = y = z = 10
                // We treat the target of the nested assignment as the value of this assignment
                if let Some(right_node_target) = right_node.field("left") {
                    let symbol_chains = parse_assignment_targets(&right_node_target, symbol_table);
                    for symbol_chain in symbol_chains {
                        if let Some(symbol_chain) = symbol_chain {
                            values.push(ParsedExpression::SymbolChain(symbol_chain));
                        } else {
                            values.push(ParsedExpression::Ignored());
                        }
                    }
                }
            }
            Borrowed("expression_list") => {
                // x, y = 10, 20
                for child in right_node.children() {
                    let symbol_chain = if let Some(parse_result) = parse_expression(&child) {
                        ParsedExpression::SymbolChain(parse_result)
                    } else {
                        ParsedExpression::Ignored()
                    };
                    values.push(symbol_chain);
                }
            }
            Borrowed("list") | Borrowed("tuple") => {
                // [x, y] = [10, 20], (x, y) = (10, 20)
                values.push(ParsedExpression::Ignored());
            }
            _ => {
                if is_named_lambda(&right_node) {
                    values.push(ParsedExpression::Lambda());
                } else {
                    let symbol_chain = if let Some(parse_result) = parse_expression(&right_node) {
                        ParsedExpression::SymbolChain(parse_result)
                    } else {
                        ParsedExpression::Ignored()
                    };
                    values.push(symbol_chain);
                }
            }
        }
        parent_bindings.extend(visit_node(
            &right_node,
            symbol_table,
            defs_table,
            imports_table,
        ));
    }

    // Process the LHS of the assignment
    if let Some(left_node) = node.field("left") {
        let targets = parse_assignment_targets(&left_node, symbol_table);

        if targets.len() != values.len() {
            for target in targets.into_iter().flatten() {
                let binding = Binding::dead_end(node_to_range(node));
                symbol_table.add_binding(target.clone(), binding.clone());

                if target.is_identifier() {
                    parent_bindings.push((target, binding.clone()));
                }
            }
        } else {
            for (target, value) in targets.into_iter().zip(values) {
                if let Some(target) = target {
                    let binding = match value {
                        ParsedExpression::SymbolChain(symbol_chain) => Binding::new(
                            Some(PythonTargetResolution::PartialResolution(symbol_chain)),
                            node_to_range(node),
                            BindingType::Assignment,
                        ),
                        ParsedExpression::Lambda() => {
                            let name_range = node_to_range(&left_node);
                            if let Some(definition_info) = defs_table.get(&name_range) {
                                Binding::new(
                                    Some(PythonTargetResolution::Definition(
                                        definition_info.clone(),
                                    )),
                                    node_to_range(node),
                                    BindingType::Assignment,
                                )
                            } else {
                                Binding::dead_end(node_to_range(node))
                            }
                        }
                        ParsedExpression::Ignored() => Binding::dead_end(node_to_range(node)),
                    };
                    symbol_table.add_binding(target.clone(), binding.clone());

                    if target.is_identifier() {
                        parent_bindings.push((target, binding.clone()));
                    }
                }
            }
        }

        visit_node(&left_node, symbol_table, defs_table, imports_table);
    }

    parent_bindings
}

/// Processes an augmented assignment (x += y).
/// - Binds the target symbol chain to a dead end.
/// - TODO: Every augmented assignment is really shorthand for a dunder method call:
///   - `x += y` -> `x.__iadd__(y)`
///   - `x *= y` -> `x.__imul__(y)`
///   - etc.
fn visit_augmented_assignment<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let mut parent_bindings = Vec::new();

    if let Some(left_node) = node.field("left")
        && let Some(left) = parse_expression(&left_node)
    {
        let binding = Binding::dead_end(node_to_range(node));
        symbol_table.add_binding(left, binding);
    }

    parent_bindings.extend(visit_children(
        node,
        symbol_table,
        defs_table,
        imports_table,
    ));
    parent_bindings
}

/// Processes a type alias statement (type Point = [float, float]).
/// - We bind the type alias to a dead end, since it'll never be assigned to a callable.
fn visit_type_alias_statement<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let mut parent_bindings = Vec::new();

    // Extract and process the identifier from the type alias
    if let Some(left_node) = node.child(1)
        && let Some(target_node) = left_node.child(0)
    {
        let identifier = match target_node.kind() {
            Borrowed("identifier") => parse_expression(&target_node),
            Borrowed("generic_type") => target_node
                .child(0)
                .filter(|n| n.kind() == "identifier")
                .and_then(|n| parse_expression(&n)),
            _ => None,
        };

        if let Some(identifier) = identifier {
            let location = node_to_range(node);
            let binding = Binding::dead_end(location);
            symbol_table.add_binding(identifier.clone(), binding.clone());
            parent_bindings.push((identifier.clone(), binding.clone()));
        }
    }

    parent_bindings.extend(visit_children(
        node,
        symbol_table,
        defs_table,
        imports_table,
    ));
    parent_bindings
}

/// Processes a named expression (walrus operator, x := y).
/// - TODO: Handle bindings to lambdas.
fn visit_named_expression<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let mut parent_bindings = Vec::new();

    if let Some(name_node) = node.field("name")
        && let Some(name) = parse_expression(&name_node)
    {
        let location = node_to_range(node);
        let binding = match node.field("value").and_then(|n| parse_expression(&n)) {
            Some(value) => Binding::new(
                Some(PythonTargetResolution::PartialResolution(value)),
                location,
                BindingType::Assignment,
            ),
            None => Binding::dead_end(location),
        };

        symbol_table.add_binding(name.clone(), binding.clone());
        parent_bindings.push((name.clone(), binding.clone()));
    }

    parent_bindings.extend(visit_children(
        node,
        symbol_table,
        defs_table,
        imports_table,
    ));
    parent_bindings
}

/// Processes a with item (with x as y: ...).
/// - Binds targets to expressions in the `as` statements.
fn visit_with_item<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    let mut parent_bindings = Vec::new();

    if let Some(as_pattern) = node.field("value")
        && as_pattern.kind() == "as_pattern"
        && let Some(alias_node) = as_pattern.field("alias")
        && let Some(alias) = alias_node.child(0)
    {
        let targets = parse_assignment_targets(&alias, symbol_table);
        if targets.len() > 1 {
            // Invalid (e.g. `with expr as x, y`), therefore mark targets as dead ends
            for target in targets.into_iter().flatten() {
                let binding = Binding::dead_end(node_to_range(&as_pattern));
                symbol_table.add_binding(target.clone(), binding.clone());
                parent_bindings.push((target.clone(), binding.clone()));
            }
        } else if let Some(Some(target)) = targets.first() {
            if let Some(value_node) = as_pattern.child(0)
                && value_node.kind() != "as_pattern_target"
            {
                let binding = if let Some(value) = parse_expression(&value_node) {
                    // Bind target to value
                    Binding::new(
                        Some(PythonTargetResolution::PartialResolution(value)),
                        node_to_range(&as_pattern),
                        BindingType::Assignment,
                    )
                } else {
                    // Value couldn't be parsed, target is a dead-end
                    Binding::dead_end(node_to_range(&as_pattern))
                };
                symbol_table.add_binding(target.clone(), binding.clone());
                parent_bindings.push((target.clone(), binding.clone()));
            } else {
                // No value, target is a dead-end
                let binding = Binding::dead_end(node_to_range(&as_pattern));
                symbol_table.add_binding(target.clone(), binding.clone());
                parent_bindings.push((target.clone(), binding.clone()));
            }
        }
    }

    parent_bindings.extend(visit_children(
        node,
        symbol_table,
        defs_table,
        imports_table,
    ));
    parent_bindings
}

/// Processes a delete statement (del x).
/// - Binds symbol chains to dead ends.
fn visit_deletion<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    // Unrolls deletion targets into symbol chains
    fn visit_recursive<'a>(node: &Node<'a, StrDoc<SupportLang>>, targets: &mut Vec<SymbolChain>) {
        match node.kind() {
            Borrowed("tuple") | Borrowed("list") | Borrowed("expression_list") => {
                for child in node.children() {
                    visit_recursive(&child, targets);
                }
            }
            _ => {
                if let Some(target) = parse_expression(node) {
                    targets.push(target);
                }
            }
        }
    }

    let mut parent_bindings = Vec::new();

    if let Some(child) = node.child(1) {
        let mut targets = Vec::new();
        visit_recursive(&child, &mut targets);

        for target in targets {
            let binding = Binding::deletion(node_to_range(node));
            symbol_table.add_binding(target.clone(), binding.clone());
            parent_bindings.push((target.clone(), binding.clone()));
        }
    }

    parent_bindings.extend(visit_children(
        node,
        symbol_table,
        defs_table,
        imports_table,
    ));
    parent_bindings
}

/// Processes a function call.
/// - Parses it and adds to the symbol table.
fn visit_call<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    symbol_table: &mut SymbolTable,
    defs_table: &HashMap<Range, PythonDefinitionInfo>,
    imports_table: &HashMap<Range, PythonImportedSymbolInfo>,
) -> Vec<(SymbolChain, Binding)> {
    if let Some(symbol_chain) = parse_expression(node) {
        let range = node_to_range(node);
        symbol_table.add_reference(symbol_chain, range);
    }

    visit_children(node, symbol_table, defs_table, imports_table)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ast_grep_core::AstGrep;
    use ast_grep_core::tree_sitter::StrDoc;
    use ast_grep_language::SupportLang;

    // Helper function to create an AST from Python code
    fn parse_python(code: &str) -> AstGrep<StrDoc<SupportLang>> {
        AstGrep::new(code, SupportLang::Python)
    }

    // Helper function to count total bindings in a table (including children)
    fn count_bindings(table: &SymbolTable) -> usize {
        let mut count = 0;
        for bindings in table.symbols.values() {
            count += bindings.len();
        }
        for child in &table.children {
            count += count_bindings(child);
        }
        count
    }

    #[test]
    fn test_empty_module() {
        println!("\n=== Testing Empty Module ===");
        let code = "";
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 0);
        assert_eq!(table.children.len(), 0);
        println!("✓ Empty module test passed");
    }

    #[test]
    fn test_simple_assignment() {
        println!("\n=== Testing Simple Assignment ===");
        let code = "x = 10\ny = 20";
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 2);
        assert_eq!(table.children.len(), 0);

        // Check that both x and y are in the symbol table
        let x_key = SymbolChain::new(vec![Symbol::Identifier(Identifier::unresolved(
            "x".to_string(),
        ))]);
        let y_key = SymbolChain::new(vec![Symbol::Identifier(Identifier::unresolved(
            "y".to_string(),
        ))]);

        println!(
            "Checking for 'x' in symbols: {}",
            table.symbols.contains_key(&x_key)
        );
        println!(
            "Checking for 'y' in symbols: {}",
            table.symbols.contains_key(&y_key)
        );

        assert!(table.symbols.contains_key(&x_key));
        assert!(table.symbols.contains_key(&y_key));
        println!("✓ Simple assignment test passed");
    }

    #[test]
    fn test_function_definition() {
        println!("\n=== Testing Function Definition ===");
        let code = r#"
def foo(x, y):
    z = x + y
    return z
"#;
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 1); // foo
        assert_eq!(table.children.len(), 1); // function scope

        // Check function scope
        let func_scope = &table.children[0];
        println!(
            "Function scope - type: {:?}, symbols: {}",
            func_scope.scope_type,
            func_scope.symbols.len()
        );
        assert_eq!(func_scope.scope_type, ScopeType::Function);
        assert_eq!(func_scope.symbols.len(), 3); // x, y, z parameters/locals
        println!("✓ Function definition test passed");
    }

    #[test]
    fn test_class_definition() {
        println!("\n=== Testing Class Definition ===");
        let code = r#"
class MyClass:
    def __init__(self):
        self.value = 10
"#;
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 2); // MyClass and MyClass.__init__
        assert_eq!(table.children.len(), 1); // class scope

        // Check class scope
        let class_scope = &table.children[0];
        println!(
            "Class scope - type: {:?}, children: {}",
            class_scope.scope_type,
            class_scope.children.len()
        );
        assert_eq!(class_scope.scope_type, ScopeType::Class);
        assert_eq!(class_scope.children.len(), 1); // __init__ method scope

        // Check method scope
        let method_scope = &class_scope.children[0];
        println!("Method scope - type: {:?}", method_scope.scope_type);
        assert_eq!(method_scope.scope_type, ScopeType::Function);
        println!("✓ Class definition test passed");
    }

    #[test]
    fn test_if_statement() {
        println!("\n=== Testing If Statement ===");
        let code = r#"
x = 10
if x > 5:
    y = 20
    z = 30
"#;
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 1); // x
        assert_eq!(table.children.len(), 1); // if scope

        // Check if scope
        let if_scope = &table.children[0];
        println!(
            "If scope - type: {:?}, symbols: {}",
            if_scope.scope_type,
            if_scope.symbols.len()
        );
        assert_eq!(if_scope.scope_type, ScopeType::If);
        assert_eq!(if_scope.symbols.len(), 2); // y, z
        println!("✓ If statement test passed");
    }

    #[test]
    fn test_if_elif_else() {
        println!("\n=== Testing If-Elif-Else ===");
        let code = r#"
x = 10
if x > 10:
    a = 1
elif x > 5:
    b = 2
else:
    c = 3
"#;
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 1); // x
        assert_eq!(table.children.len(), 3); // if, elif, else scopes

        // Check scope types
        println!("Child 0 scope type: {:?}", table.children[0].scope_type);
        println!("Child 1 scope type: {:?}", table.children[1].scope_type);
        println!("Child 2 scope type: {:?}", table.children[2].scope_type);

        assert_eq!(table.children[0].scope_type, ScopeType::If);
        assert_eq!(table.children[1].scope_type, ScopeType::Elif);
        assert_eq!(table.children[2].scope_type, ScopeType::Else);

        // Check symbols in each scope
        println!("If scope symbols: {}", table.children[0].symbols.len());
        println!("Elif scope symbols: {}", table.children[1].symbols.len());
        println!("Else scope symbols: {}", table.children[2].symbols.len());

        assert_eq!(table.children[0].symbols.len(), 1); // a
        assert_eq!(table.children[1].symbols.len(), 1); // b
        assert_eq!(table.children[2].symbols.len(), 1); // c
        println!("✓ If-elif-else test passed");
    }

    #[test]
    fn test_for_loop() {
        println!("\n=== Testing For Loop ===");
        let code = r#"
items = [1, 2, 3]
for item in items:
    x = item * 2
    y = x + 1
"#;
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 1); // items
        assert_eq!(table.children.len(), 1); // for scope

        // Check for scope
        let for_scope = &table.children[0];
        println!(
            "For scope - type: {:?}, symbols: {}",
            for_scope.scope_type,
            for_scope.symbols.len()
        );
        assert_eq!(for_scope.scope_type, ScopeType::For);
        assert_eq!(for_scope.symbols.len(), 3); // item, x, y
        println!("✓ For loop test passed");
    }

    #[test]
    fn test_while_loop() {
        println!("\n=== Testing While Loop ===");
        let code = r#"
i = 0
while i < 10:
    x = i * 2
    i += 1
"#;
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 1); // i
        assert_eq!(table.children.len(), 1); // while scope

        // Check while scope
        let while_scope = &table.children[0];
        println!(
            "While scope - type: {:?}, symbols: {}",
            while_scope.scope_type,
            while_scope.symbols.len()
        );
        assert_eq!(while_scope.scope_type, ScopeType::While);
        assert_eq!(while_scope.symbols.len(), 2); // x, i (from augmented assignment)
        println!("✓ While loop test passed");
    }

    #[test]
    fn test_try_except() {
        println!("\n=== Testing Try-Except ===");
        let code = r#"
try:
    x = 10
    y = x / 0
except ZeroDivisionError as e:
    z = str(e)
"#;
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 0);
        assert_eq!(table.children.len(), 2); // try and except scopes

        // Check try scope
        let try_scope = &table.children[0];
        println!(
            "Try scope - type: {:?}, symbols: {}",
            try_scope.scope_type,
            try_scope.symbols.len()
        );
        assert_eq!(try_scope.scope_type, ScopeType::Try);
        assert_eq!(try_scope.symbols.len(), 2); // x, y

        // Check except scope
        let except_scope = &table.children[1];
        println!(
            "Except scope - type: {:?}, symbols: {}",
            except_scope.scope_type,
            except_scope.symbols.len()
        );
        assert_eq!(except_scope.scope_type, ScopeType::Except);
        assert_eq!(except_scope.symbols.len(), 2); // e, z
        println!("✓ Try-except test passed");
    }

    #[test]
    fn test_lambda() {
        println!("\n=== Testing Lambda ===");
        let code = r#"
f = lambda x, y: x + y
result = f(10, 20)
"#;
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 2); // f, result
        assert_eq!(table.children.len(), 1); // lambda scope

        // Check lambda scope
        let lambda_scope = &table.children[0];
        println!(
            "Lambda scope - type: {:?}, symbols: {}",
            lambda_scope.scope_type,
            lambda_scope.symbols.len()
        );
        assert_eq!(lambda_scope.scope_type, ScopeType::Lambda);
        assert_eq!(lambda_scope.symbols.len(), 2); // x, y parameters
        println!("✓ Lambda test passed");
    }

    #[test]
    fn test_list_comprehension() {
        println!("\n=== Testing List Comprehension ===");
        let code = "[x * 2 for x in range(10) if x > 5]";
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 0);
        assert_eq!(table.children.len(), 1); // comprehension scope

        // Check comprehension scope
        let comp_scope = &table.children[0];
        println!(
            "Comprehension scope - type: {:?}, symbols: {}",
            comp_scope.scope_type,
            comp_scope.symbols.len()
        );
        assert_eq!(comp_scope.scope_type, ScopeType::Comprehension);
        assert_eq!(comp_scope.symbols.len(), 1); // x
        println!("✓ List comprehension test passed");
    }

    #[test]
    fn test_nested_functions() {
        println!("\n=== Testing Nested Functions ===");
        let code = r#"
def outer(x):
    y = x * 2
    def inner(z):
        return y + z
    return inner
"#;
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 1); // outer
        assert_eq!(table.children.len(), 1); // outer function scope

        // Check outer function scope
        let outer_scope = &table.children[0];
        println!(
            "Outer function scope - type: {:?}, symbols: {}, children: {}",
            outer_scope.scope_type,
            outer_scope.symbols.len(),
            outer_scope.children.len()
        );
        assert_eq!(outer_scope.scope_type, ScopeType::Function);
        assert_eq!(outer_scope.symbols.len(), 3); // x, y, inner
        assert_eq!(outer_scope.children.len(), 1); // inner function scope

        // Check inner function scope
        let inner_scope = &outer_scope.children[0];
        println!(
            "Inner function scope - type: {:?}, symbols: {}",
            inner_scope.scope_type,
            inner_scope.symbols.len()
        );
        assert_eq!(inner_scope.scope_type, ScopeType::Function);
        assert_eq!(inner_scope.symbols.len(), 1); // z
        println!("✓ Nested functions test passed");
    }

    #[test]
    fn test_method_bindings() {
        println!("\n=== Testing Method Bindings ===");
        let code = r#"
class MyClass:
    def method1(self):
        pass

    @classmethod
    def method2(cls):
        pass

    @staticmethod
    def method3():
        pass
    "#;
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        // Should have MyClass and the three methods as MyClass.method1, etc.
        assert_eq!(table.symbols.len(), 4); // MyClass, MyClass.method1, MyClass.method2, MyClass.method3
        assert_eq!(table.children.len(), 1); // class scope

        let class_scope = &table.children[0];
        println!(
            "Class scope - type: {:?}, symbols: {}, children: {}",
            class_scope.scope_type,
            class_scope.symbols.len(),
            class_scope.children.len()
        );
        assert_eq!(class_scope.scope_type, ScopeType::Class);
        // Should have self, self.method1, self.method2, self.method3
        assert_eq!(class_scope.symbols.len(), 4); // self, self.method1, self.method2, self.method3
        assert_eq!(class_scope.children.len(), 3); // three method scopes
        println!("✓ Method bindings test passed");
    }

    #[test]
    fn test_deletion() {
        println!("\n=== Testing Deletion ===");
        let code = r#"
x = 10
y = 20
del x
z = 30
del y, z
"#;
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        let total_bindings = count_bindings(&table);
        println!(
            "Module scope - symbols: {}, total bindings: {}",
            table.symbols.len(),
            total_bindings
        );

        assert_eq!(table.scope_type, ScopeType::Module);
        // x, y, z should each have two bindings (assignment and deletion)
        assert_eq!(table.symbols.len(), 3);
        assert_eq!(total_bindings, 6); // 3 assignments + 3 deletions
        println!("✓ Deletion test passed");
    }

    #[test]
    fn test_walrus_operator() {
        println!("\n=== Testing Walrus Operator ===");
        let code = r#"
if (x := 10) > 5:
    y = x * 2
"#;
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 1); // x (from walrus)
        assert_eq!(table.children.len(), 1); // if scope

        let if_scope = &table.children[0];
        println!(
            "If scope - type: {:?}, symbols: {}",
            if_scope.scope_type,
            if_scope.symbols.len()
        );
        assert_eq!(if_scope.scope_type, ScopeType::If);
        assert_eq!(if_scope.symbols.len(), 1); // y
        println!("✓ Walrus operator test passed");
    }

    #[test]
    fn test_with_statement() {
        println!("\n=== Testing With Statement ===");
        let code = r#"
with open('file.txt') as f:
    content = f.read()
"#;
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 2); // f, content
        assert_eq!(table.children.len(), 0); // with doesn't create a new scope
        println!("✓ With statement test passed");
    }

    #[test]
    fn test_match_statement() {
        println!("\n=== Testing Match Statement ===");
        let code = r#"
value = 10
match value:
    case 0:
        x = "zero"
    case 10:
        y = "ten"
    case _:
        z = "other"
"#;
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 1); // value
        assert_eq!(table.children.len(), 3); // three case scopes

        // Check case scopes
        println!(
            "Case 0 scope - type: {:?}, symbols: {}",
            table.children[0].scope_type,
            table.children[0].symbols.len()
        );
        assert_eq!(table.children[0].scope_type, ScopeType::Case);
        assert_eq!(table.children[0].symbols.len(), 1); // x

        println!(
            "Case 1 scope - type: {:?}, symbols: {}",
            table.children[1].scope_type,
            table.children[1].symbols.len()
        );
        assert_eq!(table.children[1].scope_type, ScopeType::Case);
        assert_eq!(table.children[1].symbols.len(), 1); // y

        println!(
            "Case 2 scope - type: {:?}, symbols: {}",
            table.children[2].scope_type,
            table.children[2].symbols.len()
        );
        assert_eq!(table.children[2].scope_type, ScopeType::DefaultCase);
        assert_eq!(table.children[2].symbols.len(), 1); // z
        println!("✓ Match statement test passed");
    }

    #[test]
    fn test_chained_assignment() {
        println!("\n=== Testing Chained Assignment ===");
        let code = "x = y = z = 10";
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        let total_bindings = count_bindings(&table);
        println!(
            "Module scope - symbols: {}, total bindings: {}",
            table.symbols.len(),
            total_bindings
        );

        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 3); // x, y, z
        assert_eq!(total_bindings, 3); // one binding for each
        println!("✓ Chained assignment test passed");
    }

    #[test]
    fn test_multiple_assignment() {
        println!("\n=== Testing Multiple Assignment ===");
        let code = "x, y = 1, 2";
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        let total_bindings = count_bindings(&table);
        println!(
            "Module scope - symbols: {}, total bindings: {}",
            table.symbols.len(),
            total_bindings
        );

        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 2); // x, y
        assert_eq!(total_bindings, 2);
        println!("✓ Multiple assignment test passed");
    }

    #[test]
    fn test_conditional_expression_with_walrus() {
        println!("\n=== Testing Conditional Expression with Walrus ===");
        let code = "result = (x := 10) if condition else (y := 20)";
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 1); // result
        assert_eq!(table.children.len(), 2); // if and else branches

        // Check if branch
        println!(
            "If branch scope - type: {:?}, symbols: {}",
            table.children[0].scope_type,
            table.children[0].symbols.len()
        );
        assert_eq!(table.children[0].scope_type, ScopeType::If);
        assert_eq!(table.children[0].symbols.len(), 1); // x

        // Check else branch
        println!(
            "Else branch scope - type: {:?}, symbols: {}",
            table.children[1].scope_type,
            table.children[1].symbols.len()
        );
        assert_eq!(table.children[1].scope_type, ScopeType::Else);
        assert_eq!(table.children[1].symbols.len(), 1); // y
        println!("✓ Conditional expression with walrus test passed");
    }

    #[test]
    fn test_generator_expression() {
        println!("\n=== Testing Generator Expression ===");
        let code = "(x * 2 for x in range(10))";
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        println!(
            "Module scope - symbols: {}, children: {}",
            table.symbols.len(),
            table.children.len()
        );
        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 0);
        assert_eq!(table.children.len(), 1); // generator scope

        let gen_scope = &table.children[0];
        println!(
            "Generator scope - type: {:?}, symbols: {}",
            gen_scope.scope_type,
            gen_scope.symbols.len()
        );
        assert_eq!(gen_scope.scope_type, ScopeType::Comprehension);
        assert_eq!(gen_scope.symbols.len(), 1); // x
        println!("✓ Generator expression test passed");
    }

    #[test]
    fn test_type_alias() {
        println!("\n=== Testing Type Alias ===");
        let code = "type Point = tuple[float, float]";
        println!("Code:\n{code}");

        let ast = parse_python(code);
        let table = build_symbol_table(&ast, vec![], vec![]);

        let total_bindings = count_bindings(&table);
        println!(
            "Module scope - symbols: {}, total bindings: {}",
            table.symbols.len(),
            total_bindings
        );

        assert_eq!(table.scope_type, ScopeType::Module);
        assert_eq!(table.symbols.len(), 1); // Point
        assert_eq!(total_bindings, 1);
        println!("✓ Type alias test passed");
    }
}
