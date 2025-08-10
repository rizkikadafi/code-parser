use crate::fqn::Fqn;
use crate::ruby::definitions::{RubyDefinitionsMap, create_definition_from_fqn};
use crate::ruby::imports::{RubyImportedSymbolInfo, detect_import_call};
use crate::ruby::symbols::{SymbolTable, SymbolValue, LocalVarInfo};
use crate::ruby::types::{RubyFqn, RubyFqnPart, RubyFqnPartType, RubyNodeFqnMap, node_types};
use crate::references::{ReferenceInfo, ReferenceTarget};
use crate::ruby::references::{RubyTargetResolution, RubyReferenceType};
use crate::utils::{Range, node_to_range};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;
use smallvec::{SmallVec, smallvec};
use std::sync::Arc;

/// Use SmallVec for scope stack since Ruby nesting is typically shallow (usually < 8 levels)
type ScopeStack = SmallVec<[RubyFqnPart; 8]>;

/// Efficiently create a mutable copy of the scope stack
/// Avoids allocation if the scope is empty
fn create_fqn_parts_from_scope(current_scope: &ScopeStack) -> ScopeStack {
    if current_scope.is_empty() {
        smallvec![]
    } else {
        current_scope.clone()
    }
}

/// Stack entry for iterative traversal
struct StackEntry<'a> {
    node: Node<'a, StrDoc<SupportLang>>,
    scope_depth: usize,
    is_exiting: bool, // is true when we're exiting the node
}

/// Index a node by its range for efficient lookup
fn index_node<'a>(node: Node<'a, StrDoc<SupportLang>>, node_index_map: &mut NodeIndexMap<'a>) {
    let node_range = node_to_range(&node);
    node_index_map.insert(node_range, node);
}

/// Store an FQN mapping for a node and create a definition if applicable
fn store_fqn_mapping<'a>(
    definition_node: Node<'a, StrDoc<SupportLang>>,
    name_node: Node<'a, StrDoc<SupportLang>>,
    fqn_parts: SmallVec<[RubyFqnPart; 8]>,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
) {
    let node_range = node_to_range(&definition_node);

    // Create a definition if this FQN part represents a definition
    if let Some(last_part) = fqn_parts.last() {
        let fqn = RubyFqn::new(fqn_parts.clone());
        if let Some(definition) = create_definition_from_fqn(
            last_part.node_type,
            last_part.node_name.clone(),
            fqn,
            node_range,
        ) {
            definitions_map.insert(node_range, definition);
        }
    }

    node_fqn_map.insert(node_range, (name_node, Arc::new(fqn_parts)));
}

/// Store an FQN mapping and add to symbol table
fn store_fqn_mapping_and_symbol<'a>(
    definition_node: Node<'a, StrDoc<SupportLang>>,
    name_node: Node<'a, StrDoc<SupportLang>>,
    fqn_parts: SmallVec<[RubyFqnPart; 8]>,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
    symbol_table: &mut SymbolTable,
) {
    let node_range = node_to_range(&definition_node);

    // Create a definition if this FQN part represents a definition
    if let Some(last_part) = fqn_parts.last() {
        let fqn = RubyFqn::new(fqn_parts.clone());
        if let Some(definition) = create_definition_from_fqn(
            last_part.node_type,
            last_part.node_name.clone(),
            fqn.clone(),
            node_range,
        ) {
            definitions_map.insert(node_range, definition.clone());
            
            // Add to symbol table
            symbol_table.insert_definition(definition);
        }
    }

    node_fqn_map.insert(node_range, (name_node, Arc::new(fqn_parts)));
}

/// Collect method parameters and add them to symbol table
fn collect_method_parameters(params_node: Node<StrDoc<SupportLang>>, symbol_table: &mut SymbolTable) {
    for param in params_node.children() {
        if param.kind().as_ref() == node_types::IDENTIFIER {
            let param_name = param.text().into_owned();
            let local_var = LocalVarInfo {
                name: param_name.clone(),
                candidate_types: smallvec![],
                range: node_to_range(&param),
            };
            symbol_table.insert_local(param_name, local_var);
        }
    }
}

/// Process identifier nodes for reference resolution
fn process_identifier_node_with_symbols<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    symbol_table: &SymbolTable,
    resolved_references: &mut Vec<RubyReferenceInfo>,
) {
    let identifier_name = node.text().into_owned();
    
    // Skip if this identifier is not a bare call (has a receiver or is LHS of assignment)
    if !is_bare_call_identifier(node) {
        return;
    }
    
    // Try to resolve in symbol table
    if let Some(symbol_value) = symbol_table.lookup(&identifier_name) {
        let target_resolution = match symbol_value {
            SymbolValue::Definition(def) => RubyTargetResolution::Definition(def.clone()),
            SymbolValue::LocalVar(local_var) => {
                // Create a minimal expression for local variable reference
                let symbol = crate::ruby::references::RubyAnnotatedSymbol {
                    symbol: local_var.name.clone(),
                    symbol_type: crate::ruby::references::RubySymbolType::Identifier,
                };
                RubyTargetResolution::PartialResolution(smallvec![symbol])
            },
        };
        
        let reference = ReferenceInfo::new(
            identifier_name,
            node_to_range(node),
            ReferenceTarget::Resolved(target_resolution),
            RubyReferenceType::Call,
            None,
            Some(fqn_from_ruby_string(&current_scope.iter().map(|part| part.node_name.clone()).collect::<Vec<_>>().join("::"))),
        );
        
        resolved_references.push(reference);
    }
}

/// Check if an identifier is a bare method call
fn is_bare_call_identifier(node: &Node<StrDoc<SupportLang>>) -> bool {
    // Check if this identifier has a receiver (not a bare call)
    if let Some(parent) = node.parent() {
        match parent.kind().as_ref() {
            // Skip if it's the receiver in a call
            node_types::CALL => {
                if let Some(receiver_field) = parent.field(node_types::RECEIVER) {
                    if receiver_field.range() == node.range() {
                        return false;
                    }
                }
            }
            // Skip if it's the left side of an assignment
            node_types::ASSIGNMENT => {
                if let Some(left_field) = parent.field("left") {
                    if left_field.range() == node.range() {
                        return false;
                    }
                }
            }
            // Skip method names, parameter names, etc.
            node_types::METHOD | node_types::SINGLETON_METHOD => return false,
            _ => {}
        }
    }
    true
}

/// Create an FQN part with the entire definition range
fn create_fqn_part(
    fqn_part_type: RubyFqnPartType,
    name: String,
    definition_node: &Node<StrDoc<SupportLang>>,
) -> RubyFqnPart {
    RubyFqnPart::new(fqn_part_type, name, node_to_range(definition_node))
}

/// Result of processing a node
struct FQNResult {
    creates_scope: bool,
    new_scope_part: Option<RubyFqnPart>,
}

impl FQNResult {
    fn no_scope() -> Self {
        Self {
            creates_scope: false,
            new_scope_part: None,
        }
    }

    fn with_scope(scope_part: RubyFqnPart) -> Self {
        Self {
            creates_scope: true,
            new_scope_part: Some(scope_part),
        }
    }
}

/// Captured callsite during FQN traversal to enable single-pass reference resolution
pub struct RubyCallsiteCapture<'a> {
    pub call_node: Node<'a, StrDoc<SupportLang>>,
    pub method_node: Node<'a, StrDoc<SupportLang>>,
    pub scope_snapshot: SmallVec<[RubyFqnPart; 8]>,
}

pub type RubyReferenceInfo = ReferenceInfo<RubyTargetResolution, RubyReferenceType>;

/// Optimized FQN computation that only captures CALL nodes, not IDENTIFIER nodes
fn compute_fqns_and_index_optimized<'a>(
    root: Node<'a, StrDoc<SupportLang>>,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    node_index_map: &mut NodeIndexMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
    discovered_imports: &mut Vec<RubyImportedSymbolInfo>,
    mut captured_calls: Option<&mut Vec<RubyCallsiteCapture<'a>>>,
) {
    let mut current_scope: ScopeStack = smallvec![];

    // Use SmallVec for the traversal stack - most Ruby files don't have deep nesting
    let mut stack: SmallVec<[StackEntry; 64]> = smallvec![StackEntry {
        node: root,
        scope_depth: 0,
        is_exiting: false,
    }];

    while let Some(entry) = stack.pop() {
        let StackEntry {
            node,
            scope_depth,
            is_exiting,
        } = entry;

        if is_exiting {
            // Restore scope when exiting a node that created a new scope
            current_scope.truncate(scope_depth);
            continue;
        }

        // Index all nodes by range for efficient lookup
        index_node(node.clone(), node_index_map);

        // Optimized callsite capture - avoid unnecessary clones
        if let Some(calls) = captured_calls.as_deref_mut() {
            let node_kind = node.kind();
            let node_kind_str = node_kind.as_ref();
            
            if node_kind_str == node_types::CALL {
                if let Some(method_node) = node.field("method") {
                    calls.push(RubyCallsiteCapture {
                        call_node: node.clone(),
                        method_node,
                        scope_snapshot: current_scope.clone(),
                    });
                }
            } else if node_kind_str == node_types::IDENTIFIER {
                // Only capture identifiers that look like bare method calls
                if is_potential_bare_call(&node) {
                    calls.push(RubyCallsiteCapture {
                        call_node: node.clone(),
                        method_node: node.clone(),
                        scope_snapshot: current_scope.clone(),
                    });
                }
            }
        }

        // Process the node and determine if it creates a new scope (basic version)
        let result = process_node_basic(
            &node,
            &current_scope,
            node_fqn_map,
            definitions_map,
            discovered_imports,
        );

        // If this node creates a new scope, push an exit marker first
        if result.creates_scope {
            stack.push(StackEntry {
                node: node.clone(),
                scope_depth: current_scope.len(), // Store current depth for restoration
                is_exiting: true,
            });
        }

        // Optimized children collection - avoid intermediate vector
        let children_count = node.children().count();
        stack.reserve(children_count);

        // Push children in reverse order for correct left-to-right traversal
        for child in node.children().collect::<SmallVec<[_; 8]>>().into_iter().rev() {
            stack.push(StackEntry {
                node: child,
                scope_depth: current_scope.len(),
                is_exiting: false,
            });
        }

        // Update current scope if this node creates a new scope
        if result.creates_scope {
            if let Some(scope_part) = result.new_scope_part {
                current_scope.push(scope_part);
            }
        }
    }
}

/// Basic node processing for FQN traversal (without symbol table overhead)
fn process_node_basic<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
    discovered_imports: &mut Vec<RubyImportedSymbolInfo>,
) -> FQNResult {
    let node_kind = node.kind();
    let kind_str = node_kind.as_ref();

    match kind_str {
        node_types::CLASS
        | node_types::MODULE
        | node_types::METHOD
        | node_types::SINGLETON_METHOD => {
            process_class_module_method_node_basic(node, current_scope, node_fqn_map, definitions_map)
        }
        node_types::ASSIGNMENT => {
            process_assignment_node_basic(node, current_scope, node_fqn_map, definitions_map)
        }
        node_types::CALL => {
            process_call_node_basic(
                node,
                current_scope,
                node_fqn_map,
                definitions_map,
                discovered_imports,
            )
        }
        node_types::IDENTIFIER => FQNResult::no_scope(),
        node_types::DO_BLOCK | node_types::BLOCK => {
            process_block_node_basic(node, current_scope, node_fqn_map, definitions_map)
        }
        _ => FQNResult::no_scope(),
    }
}

/// Process a single node with symbol table and reference resolution
fn process_node_with_symbols<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
    discovered_imports: &mut Vec<RubyImportedSymbolInfo>,
    symbol_table: &mut SymbolTable,
    resolved_references: &mut Vec<RubyReferenceInfo>,
) -> FQNResult {
    let node_kind = node.kind();
    let kind_str = node_kind.as_ref();

    match kind_str {
        node_types::CLASS
        | node_types::MODULE
        | node_types::METHOD
        | node_types::SINGLETON_METHOD => {
            process_class_module_method_node_with_symbols(
                node, current_scope, node_fqn_map, definitions_map, symbol_table
            )
        }
        node_types::ASSIGNMENT => {
            process_assignment_node_with_symbols(
                node, current_scope, node_fqn_map, definitions_map, symbol_table
            )
        }
        node_types::CALL => {
            process_call_node_with_symbols(
                node,
                current_scope,
                node_fqn_map,
                definitions_map,
                discovered_imports,
                symbol_table,
                resolved_references,
            )
        }
        node_types::IDENTIFIER => {
            process_identifier_node_with_symbols(
                node, current_scope, symbol_table, resolved_references
            );
            FQNResult::no_scope()
        }
        node_types::DO_BLOCK | node_types::BLOCK => {
            process_block_node_with_symbols(
                node, current_scope, node_fqn_map, definitions_map, symbol_table
            )
        }
        _ => FQNResult::no_scope(),
    }
}

fn process_class_module_method_node_basic<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
) -> FQNResult {
    let Some(name_node) = node.field("name") else {
        return FQNResult::no_scope();
    };

    let node_kind = node.kind();
    let name = name_node.text().into_owned();
    let mut fqn_parts = create_fqn_parts_from_scope(current_scope);

    let fqn_part_type = match node_kind.as_ref() {
        node_types::CLASS => RubyFqnPartType::Class,
        node_types::MODULE => RubyFqnPartType::Module,
        node_types::METHOD => RubyFqnPartType::Method,
        node_types::SINGLETON_METHOD => RubyFqnPartType::SingletonMethod,
        _ => RubyFqnPartType::Unknown,
    };

    if node_kind.as_ref() == node_types::SINGLETON_METHOD {
        if let Some(object_node) = node.field("object") {
            if object_node.kind() != node_types::SELF {
                let receiver_part = create_fqn_part(
                    RubyFqnPartType::Receiver,
                    object_node.text().into_owned(),
                    &object_node,
                );
                fqn_parts.push(receiver_part);
            }
        }
    }

    let fqn_part = create_fqn_part(fqn_part_type, name.clone(), node);
    
    let creates_scope = matches!(
        node_kind.as_ref(),
        node_types::CLASS | node_types::MODULE | node_types::METHOD | node_types::SINGLETON_METHOD
    );

    if creates_scope {
        fqn_parts.push(fqn_part.clone());
        store_fqn_mapping(
            node.clone(),
            name_node,
            fqn_parts,
            node_fqn_map,
            definitions_map,
        );
        FQNResult::with_scope(fqn_part)
    } else {
        fqn_parts.push(fqn_part);
        store_fqn_mapping(
            node.clone(),
            name_node,
            fqn_parts,
            node_fqn_map,
            definitions_map,
        );
        FQNResult::no_scope()
    }
}

fn process_assignment_node_basic<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
) -> FQNResult {
    let Some(left_node) = node.field("left") else {
        return FQNResult::no_scope();
    };
    let Some(right_node) = node.field("right") else {
        return FQNResult::no_scope();
    };

    let left_kind = left_node.kind();
    let left_kind_str = left_kind.as_ref();

    match left_kind_str {
        node_types::CONSTANT => process_constant_assignment_basic(
            &left_node,
            &right_node,
            current_scope,
            node_fqn_map,
            definitions_map,
        ),
        node_types::IDENTIFIER | node_types::INSTANCE_VARIABLE | node_types::CLASS_VARIABLE => {
            process_variable_assignment_basic(
                &left_node,
                &right_node,
                current_scope,
                node_fqn_map,
                definitions_map,
            )
        }
        _ => FQNResult::no_scope(),
    }
}

fn process_constant_assignment_basic<'a>(
    left_node: &Node<'a, StrDoc<SupportLang>>,
    right_node: &Node<StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
) -> FQNResult {
    let name = left_node.text().into_owned();
    let mut fqn_parts = create_fqn_parts_from_scope(current_scope);

    let fqn_part_type = if is_lambda_assignment(right_node) {
        RubyFqnPartType::Lambda
    } else if is_proc_assignment(right_node) {
        RubyFqnPartType::Proc
    } else {
        RubyFqnPartType::Constant
    };

    let assignment_node = left_node.parent().expect("Assignment should have parent");
    let fqn_part = create_fqn_part(fqn_part_type, name, &assignment_node);

    fqn_parts.push(fqn_part);
    store_fqn_mapping(
        assignment_node,
        left_node.clone(),
        fqn_parts,
        node_fqn_map,
        definitions_map,
    );

    FQNResult::no_scope()
}

fn process_variable_assignment_basic<'a>(
    left_node: &Node<'a, StrDoc<SupportLang>>,
    right_node: &Node<StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
) -> FQNResult {
    // Only handle lambda and proc assignments for FQN purposes
    if !is_lambda_assignment(right_node) && !is_proc_assignment(right_node) {
        return FQNResult::no_scope();
    }

    let name = left_node.text().into_owned();
    let mut fqn_parts = create_fqn_parts_from_scope(current_scope);

    let fqn_part_type = if is_lambda_assignment(right_node) {
        RubyFqnPartType::Lambda
    } else {
        RubyFqnPartType::Proc
    };

    let assignment_node = left_node.parent().expect("Assignment should have parent");
    let fqn_part = create_fqn_part(fqn_part_type, name, &assignment_node);

    fqn_parts.push(fqn_part);
    store_fqn_mapping(
        assignment_node,
        left_node.clone(),
        fqn_parts,
        node_fqn_map,
        definitions_map,
    );

    FQNResult::no_scope()
}

fn process_call_node_basic<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
    discovered_imports: &mut Vec<RubyImportedSymbolInfo>,
) -> FQNResult {
    // First, check if this is an import call
    if let Some(import_info) = detect_import_call(node, current_scope) {
        discovered_imports.push(import_info);
    }
    
    let Some(method_node) = node.field("method") else {
        return FQNResult::no_scope();
    };

    // Handle standalone Proc.new calls for FQN creation
    if method_node.text() == "new" {
        if let Some(receiver) = node.field("receiver") {
            if receiver.kind().as_ref() == node_types::CONSTANT && receiver.text() == "Proc" {
                // Only capture truly standalone Proc.new calls
                if is_standalone_proc_new(node) {
                    let mut fqn_parts = create_fqn_parts_from_scope(current_scope);
                    let fqn_part = create_fqn_part(RubyFqnPartType::Proc, "Proc.new".to_string(), node);

                    fqn_parts.push(fqn_part);
                    store_fqn_mapping(
                        node.clone(),
                        method_node,
                        fqn_parts,
                        node_fqn_map,
                        definitions_map,
                    );
                }
            }
        }
    }

    FQNResult::no_scope()
}

fn process_block_node_basic<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
) -> FQNResult {
    // Only handle blocks with parameters that aren't lambda blocks
    if node.field("parameters").is_none() || is_lambda_block(node) {
        return FQNResult::no_scope();
    }

    let mut fqn_parts = create_fqn_parts_from_scope(current_scope);
    let fqn_part = create_fqn_part(RubyFqnPartType::Block, "block".to_string(), node);

    fqn_parts.push(fqn_part);
    let node_clone = node.clone();
    store_fqn_mapping(
        node_clone,
        node.clone(),
        fqn_parts,
        node_fqn_map,
        definitions_map,
    );

    FQNResult::no_scope()
}

fn process_class_module_method_node_with_symbols<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
    symbol_table: &mut SymbolTable,
) -> FQNResult {
    let Some(name_node) = node.field("name") else {
        return FQNResult::no_scope();
    };

    let node_kind = node.kind();
    let name = name_node.text().into_owned();
    let mut fqn_parts = create_fqn_parts_from_scope(current_scope);

    let fqn_part_type = match node_kind.as_ref() {
        node_types::CLASS => RubyFqnPartType::Class,
        node_types::MODULE => RubyFqnPartType::Module,
        node_types::METHOD => RubyFqnPartType::Method,
        node_types::SINGLETON_METHOD => RubyFqnPartType::SingletonMethod,
        _ => RubyFqnPartType::Unknown,
    };

    if node_kind.as_ref() == node_types::SINGLETON_METHOD {
        if let Some(object_node) = node.field("object") {
            if object_node.kind() != node_types::SELF {
                let receiver_part = create_fqn_part(
                    RubyFqnPartType::Receiver,
                    object_node.text().into_owned(),
                    &object_node,
                );
                fqn_parts.push(receiver_part);
            }
        }
    }

    let fqn_part = create_fqn_part(fqn_part_type, name.clone(), node);
    
    // Add method parameters to symbol table if this is a method
    if matches!(node_kind.as_ref(), node_types::METHOD | node_types::SINGLETON_METHOD) {
        if let Some(params_node) = node.field("parameters") {
            collect_method_parameters(params_node, symbol_table);
        }
    }

    let creates_scope = matches!(
        node_kind.as_ref(),
        node_types::CLASS | node_types::MODULE | node_types::METHOD | node_types::SINGLETON_METHOD
    );

    if creates_scope {
        fqn_parts.push(fqn_part.clone());
        store_fqn_mapping_and_symbol(
            node.clone(),
            name_node,
            fqn_parts,
            node_fqn_map,
            definitions_map,
            symbol_table,
        );
        FQNResult::with_scope(fqn_part)
    } else {
        fqn_parts.push(fqn_part);
        store_fqn_mapping_and_symbol(
            node.clone(),
            name_node,
            fqn_parts,
            node_fqn_map,
            definitions_map,
            symbol_table,
        );
        FQNResult::no_scope()
    }
}

fn process_assignment_node_with_symbols<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
    symbol_table: &mut SymbolTable,
) -> FQNResult {
    let Some(left_node) = node.field("left") else {
        return FQNResult::no_scope();
    };
    let Some(right_node) = node.field("right") else {
        return FQNResult::no_scope();
    };

    let left_kind = left_node.kind();
    let left_kind_str = left_kind.as_ref();

    match left_kind_str {
        node_types::CONSTANT => process_constant_assignment_with_symbols(
            &left_node,
            &right_node,
            current_scope,
            node_fqn_map,
            definitions_map,
            symbol_table,
        ),
        node_types::IDENTIFIER | node_types::INSTANCE_VARIABLE | node_types::CLASS_VARIABLE => {
            process_variable_assignment_with_symbols(
                &left_node,
                &right_node,
                current_scope,
                node_fqn_map,
                definitions_map,
                symbol_table,
            )
        }
        _ => FQNResult::no_scope(),
    }
}

fn process_constant_assignment_with_symbols<'a>(
    left_node: &Node<'a, StrDoc<SupportLang>>,
    right_node: &Node<StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
    symbol_table: &mut SymbolTable,
) -> FQNResult {
    let name = left_node.text().into_owned();
    let mut fqn_parts = create_fqn_parts_from_scope(current_scope);

    // Determine the type based on the right-hand side
    let fqn_part_type = if is_lambda_assignment(right_node) {
        RubyFqnPartType::Lambda
    } else if is_proc_assignment(right_node) {
        RubyFqnPartType::Proc
    } else {
        RubyFqnPartType::Constant
    };

    let assignment_node = left_node.parent().expect("Assignment should have parent");
    let fqn_part = create_fqn_part(fqn_part_type, name, &assignment_node);

    fqn_parts.push(fqn_part);
    store_fqn_mapping_and_symbol(
        assignment_node,
        left_node.clone(),
        fqn_parts,
        node_fqn_map,
        definitions_map,
        symbol_table,
    );

    FQNResult::no_scope()
}

fn process_variable_assignment_with_symbols<'a>(
    left_node: &Node<'a, StrDoc<SupportLang>>,
    right_node: &Node<StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
    symbol_table: &mut SymbolTable,
) -> FQNResult {
    let name = left_node.text().into_owned();
    
    // For regular local variable assignments, add to symbol table
    if left_node.kind().as_ref() == node_types::IDENTIFIER {
        let candidate_types = infer_variable_type_from_rhs(right_node);
        let local_var = LocalVarInfo {
            name: name.clone(),
            candidate_types,
            range: node_to_range(left_node),
        };
        symbol_table.insert_local(name.clone(), local_var);
    }
    
    // For lambda and proc assignments, also create FQN definitions
    if is_lambda_assignment(right_node) || is_proc_assignment(right_node) {
        let mut fqn_parts = create_fqn_parts_from_scope(current_scope);

        let fqn_part_type = if is_lambda_assignment(right_node) {
            RubyFqnPartType::Lambda
        } else {
            RubyFqnPartType::Proc
        };

        let assignment_node = left_node.parent().expect("Assignment should have parent");
        let fqn_part = create_fqn_part(fqn_part_type, name, &assignment_node);

        fqn_parts.push(fqn_part);
        store_fqn_mapping_and_symbol(
            assignment_node,
            left_node.clone(),
            fqn_parts,
            node_fqn_map,
            definitions_map,
            symbol_table,
        );
    }

    FQNResult::no_scope()
}

/// Infer candidate types from right-hand side of assignment
fn infer_variable_type_from_rhs(right_node: &Node<StrDoc<SupportLang>>) -> SmallVec<[String; 2]> {
    match right_node.kind().as_ref() {
        node_types::CALL => {
            if let Some(method) = right_node.field("method") {
                if method.text() == "new" {
                    if let Some(receiver) = right_node.field(node_types::RECEIVER) {
                        return smallvec![receiver.text().into_owned()];
                    }
                }
            }
            smallvec![]
        }
        node_types::CONSTANT => smallvec![right_node.text().into_owned()],
        _ => smallvec![]
    }
}

fn process_call_node_with_symbols<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
    discovered_imports: &mut Vec<RubyImportedSymbolInfo>,
    symbol_table: &SymbolTable,
    resolved_references: &mut Vec<RubyReferenceInfo>,
) -> FQNResult {
    // First, check if this is an import call
    if let Some(import_info) = detect_import_call(node, current_scope) {
        discovered_imports.push(import_info);
    }
    
    let Some(method_node) = node.field("method") else {
        return FQNResult::no_scope();
    };

    // Resolve call reference using symbol table
    resolve_call_reference_with_symbols(
        node, 
        &method_node, 
        current_scope, 
        symbol_table, 
        resolved_references
    );

    // Handle standalone Proc.new calls for FQN creation
    if method_node.text() == "new" {
        if let Some(receiver) = node.field("receiver") {
            if receiver.kind().as_ref() == node_types::CONSTANT && receiver.text() == "Proc" {
                // Only capture truly standalone Proc.new calls
                if is_standalone_proc_new(node) {
                    let mut fqn_parts = create_fqn_parts_from_scope(current_scope);
                    let fqn_part = create_fqn_part(RubyFqnPartType::Proc, "Proc.new".to_string(), node);

                    fqn_parts.push(fqn_part);
                    store_fqn_mapping(
                        node.clone(),
                        method_node,
                        fqn_parts,
                        node_fqn_map,
                        definitions_map,
                    );
                }
            }
        }
    }

    FQNResult::no_scope()
}

/// Check if an identifier could be a bare method call (more restrictive)
fn is_potential_bare_call(node: &Node<StrDoc<SupportLang>>) -> bool {
    if node.kind().as_ref() != node_types::IDENTIFIER {
        return false;
    }
    
    // Only consider identifiers that are directly in method bodies or at top level
    if let Some(parent) = node.parent() {
        let parent_kind = parent.kind();
        let pk = parent_kind.as_ref();
        
        // Skip identifiers that are clearly not method calls
        match pk {
            node_types::METHOD | node_types::ASSIGNMENT | node_types::CONSTANT => return false,
            node_types::CALL => {
                // Skip if this identifier is the method name in a call
                if let Some(method_field) = parent.field("method") {
                    if method_field.range() == node.range() {
                        return false;
                    }
                }
                // Skip if this identifier is the receiver in a call
                if let Some(receiver_field) = parent.field(node_types::RECEIVER) {
                    if receiver_field.range() == node.range() {
                        return false;
                    }
                }
            }
            // Skip arguments and collections
            node_types::ARGUMENT_LIST | node_types::ARGUMENTS => return false,
            node_types::HASH | node_types::ARRAY | node_types::PAIR => return false,
            _ => {}
        }
    }
    
    // Only consider identifiers that are in statement position
    let mut current = node.parent();
    while let Some(ancestor) = current {
        match ancestor.kind().as_ref() {
            // We're inside a method body - this could be a bare call
            node_types::METHOD | node_types::SINGLETON_METHOD => return true,
            // We're at top level - this could be a bare call
            node_types::PROGRAM => return true,
            // We're in a complex expression - probably not a bare call (use generic strings)
            "binary" | "unary" => return false,
            _ => current = ancestor.parent(),
        }
    }
    
    false
}

/// Check if this is a standalone Proc.new call
fn is_standalone_proc_new(node: &Node<StrDoc<SupportLang>>) -> bool {
    let mut current_parent = node.parent();
    while let Some(parent) = current_parent {
        match parent.kind().as_ref() {
            node_types::ASSIGNMENT => return false,
            node_types::HASH | node_types::ARRAY | node_types::ARGUMENT_LIST | node_types::PAIR => {
                return false;
            }
            node_types::BODY_STATEMENT | node_types::PROGRAM => break,
            _ => current_parent = parent.parent(),
        }
    }
    true
}

/// Resolve call reference using symbol table
fn resolve_call_reference_with_symbols<'a>(
    call_node: &Node<'a, StrDoc<SupportLang>>,
    method_node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    symbol_table: &SymbolTable,
    resolved_references: &mut Vec<RubyReferenceInfo>,
) {
    let method_name = method_node.text().into_owned();
    
    // For calls with no receiver, check if the method is defined in the symbol table
    if call_node.field(node_types::RECEIVER).is_none() {
        if let Some(symbol_value) = symbol_table.lookup(&method_name) {
            let target_resolution = match symbol_value {
                SymbolValue::Definition(def) => RubyTargetResolution::Definition(def.clone()),
                SymbolValue::LocalVar(local_var) => {
                    // Create a minimal expression for local variable reference
                    let symbol = crate::ruby::references::RubyAnnotatedSymbol {
                        symbol: local_var.name.clone(),
                        symbol_type: crate::ruby::references::RubySymbolType::Identifier,
                    };
                    RubyTargetResolution::PartialResolution(smallvec![symbol])
                },
            };
            
            let reference = ReferenceInfo::new(
                method_name,
                node_to_range(method_node),
                ReferenceTarget::Resolved(target_resolution),
                RubyReferenceType::Call,
                None,
                Some(fqn_from_ruby_string(&current_scope.iter().map(|part| part.node_name.clone()).collect::<Vec<_>>().join("::"))),
            );
            
            resolved_references.push(reference);
        } else {
            // Create unresolved reference
            let symbol = crate::ruby::references::RubyAnnotatedSymbol {
                symbol: method_name.clone(),
                symbol_type: crate::ruby::references::RubySymbolType::Method,
            };
            let _partial_resolution = RubyTargetResolution::PartialResolution(smallvec![symbol]);
            
            let reference = ReferenceInfo::new(
                method_name,
                node_to_range(method_node),
                ReferenceTarget::Unresolved(),
                RubyReferenceType::Call,
                None,
                Some(fqn_from_ruby_string(&current_scope.iter().map(|part| part.node_name.clone()).collect::<Vec<_>>().join("::"))),
            );
            
            resolved_references.push(reference);
        }
    }
}

fn process_block_node_with_symbols<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    definitions_map: &mut RubyDefinitionsMap,
    symbol_table: &mut SymbolTable,
) -> FQNResult {
    // Only handle blocks with parameters that aren't lambda blocks
    if node.field("parameters").is_none() || is_lambda_block(node) {
        return FQNResult::no_scope();
    }

    // Add block parameters to symbol table
    if let Some(params_node) = node.field("parameters") {
        collect_method_parameters(params_node, symbol_table);
    }

    let mut fqn_parts = create_fqn_parts_from_scope(current_scope);
    let fqn_part = create_fqn_part(RubyFqnPartType::Block, "block".to_string(), node);

    fqn_parts.push(fqn_part);
    let node_clone = node.clone();
    store_fqn_mapping_and_symbol(
        node_clone,
        node.clone(),
        fqn_parts,
        node_fqn_map,
        definitions_map,
        symbol_table,
    );

    FQNResult::no_scope()
}

// Bare-call detection moved to references phase; no longer needed here

/// Ruby-specific helper functions for FQN operations
/// Returns the FQN as a string, joined by '::' (Ruby-specific)
pub fn ruby_fqn_to_string(fqn: &RubyFqn) -> String {
    if fqn.parts.is_empty() {
        return String::new();
    }

    if fqn.parts.len() == 1 {
        let part = &fqn.parts[0];
        if part.node_type == RubyFqnPartType::SingletonMethod {
            let mut result = String::with_capacity(part.node_name.len() + 1);
            result.push('.');
            result.push_str(&part.node_name);
            result
        } else {
            part.node_name.clone()
        }
    } else {
        let mut total_capacity = 0;
        let mut singleton_methods = 0;

        for part in fqn.parts.iter() {
            total_capacity += part.node_name.len();
            if part.node_type == RubyFqnPartType::SingletonMethod {
                singleton_methods += 1;
            }
        }

        total_capacity += (fqn.parts.len() - 1) * 2; // "::" separators
        total_capacity += singleton_methods; // "." prefixes

        let mut result = String::with_capacity(total_capacity);

        for (i, part) in fqn.parts.iter().enumerate() {
            if i > 0 {
                result.push_str("::");
            }

            // singleton methods are prefixed with '.' to distinguish from instance methods
            if part.node_type == RubyFqnPartType::SingletonMethod {
                result.push('.');
            }
            result.push_str(&part.node_name);
        }

        result
    }
}

/// Create an FQN from a Ruby-style string like "Module::Class::method"
pub fn fqn_from_ruby_string(fqn_str: &str) -> Fqn<String> {
    let parts = fqn_str.split("::").map(|s| s.to_string()).collect();
    Fqn::new(parts)
}

pub type NodeIndexMap<'a> = FxHashMap<Range, Node<'a, StrDoc<SupportLang>>>;

/// FQN and reference analysis for Ruby using optimized approach
/// Returns a tuple of (ruby_node_fqn_map, node_index_map, definitions_map, discovered_imports, resolved_references) where:
/// - ruby_node_fqn_map: Maps byte ranges to (Node, FQN parts with metadata)
/// - node_index_map: Maps byte ranges to Nodes for efficient lookup  
/// - definitions_map: Maps byte ranges to definition info for all found definitions
/// - discovered_imports: Vector of discovered imports during traversal
/// - resolved_references: Vector of resolved references found during traversal
pub fn build_fqn_indices_and_resolve_references<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> (
    RubyNodeFqnMap<'a>,
    NodeIndexMap<'a>,
    RubyDefinitionsMap,
    Vec<RubyImportedSymbolInfo>,
    Vec<RubyReferenceInfo>,
) {
    // Use the existing optimized reference resolution from references.rs module
    crate::ruby::references::build_fqn_and_references(ast)
}

/// Legacy function for backward compatibility (FQN only, no references)
pub fn build_fqn_and_node_indices<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> (
    RubyNodeFqnMap<'a>,
    NodeIndexMap<'a>,
    RubyDefinitionsMap,
    Vec<RubyImportedSymbolInfo>,
) {
    let (node_fqn_map, node_index_map, definitions_map, discovered_imports, _) = 
        build_fqn_indices_and_resolve_references(ast);
    (node_fqn_map, node_index_map, definitions_map, discovered_imports)
}

/// Optimized FQN traversal that captures only CALL nodes (not IDENTIFIER nodes)
pub fn build_fqn_indices_and_callsites<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> (
    RubyNodeFqnMap<'a>,
    NodeIndexMap<'a>,
    RubyDefinitionsMap,
    Vec<RubyImportedSymbolInfo>,
    Vec<RubyCallsiteCapture<'a>>,
) {
    // Pre-allocate HashMaps with estimated capacity based on AST size
    let estimated_capacity = ast.root().children().count() * 3;
    let mut node_fqn_map =
        FxHashMap::with_capacity_and_hasher(estimated_capacity, Default::default());
    let mut node_index_map =
        FxHashMap::with_capacity_and_hasher(estimated_capacity, Default::default());
    let mut definitions_map =
        FxHashMap::with_capacity_and_hasher(estimated_capacity / 4, Default::default());
    let mut discovered_imports = Vec::new();
    let mut callsites: Vec<RubyCallsiteCapture<'_>> = Vec::new();

    // Use the optimized FQN traversal that only captures CALL nodes
    compute_fqns_and_index_optimized(
        ast.root(),
        &mut node_fqn_map,
        &mut node_index_map,
        &mut definitions_map,
        &mut discovered_imports,
        Some(&mut callsites),
    );

    (
        node_fqn_map,
        node_index_map,
        definitions_map,
        discovered_imports,
        callsites,
    )
}

/// Utility function to find FQN for a node by looking up its name node in the FQN map
/// This combines the lookup logic that was previously split across multiple functions
pub fn find_fqn_for_node<'a>(range: Range, node_fqn_map: &RubyNodeFqnMap<'a>) -> Option<RubyFqn> {
    node_fqn_map
        .get(&range)
        .map(|(_name_node, fqn_parts_arc)| RubyFqn {
            parts: Arc::clone(fqn_parts_arc),
        })
}

pub fn find_ruby_fqn_for_node<'a>(
    range: Range,
    ruby_node_fqn_map: &RubyNodeFqnMap<'a>,
) -> Option<RubyFqn> {
    ruby_node_fqn_map
        .get(&range)
        .map(|(_name_node, fqn_parts_arc)| RubyFqn {
            parts: Arc::clone(fqn_parts_arc),
        })
}

fn is_lambda_assignment(node: &Node<StrDoc<SupportLang>>) -> bool {
    if node.kind() == node_types::CALL {
        if let Some(method_node) = node.field(node_types::METHOD) {
            method_node.text() == "lambda"
        } else {
            false
        }
    } else {
        false
    }
}

fn is_proc_assignment(node: &Node<StrDoc<SupportLang>>) -> bool {
    if node.kind() == node_types::CALL {
        if let Some(method_node) = node.field(node_types::METHOD) {
            // Handle lowercase "proc" kernel method
            if method_node.text() == "proc" && node.field(node_types::RECEIVER).is_none() {
                return true;
            }

            // Handle "Proc.new" class method
            if let Some(receiver) = node.field(node_types::RECEIVER) {
                return receiver.kind() == node_types::CONSTANT
                    && receiver.text() == "Proc"
                    && method_node.text() == "new";
            }
        }
    }
    false
}

fn is_lambda_block(node: &Node<StrDoc<SupportLang>>) -> bool {
    // check if this block's parent is a lambda call
    if let Some(parent) = node.parent() {
        if parent.kind() == node_types::CALL {
            if let Some(method_node) = parent.field(node_types::METHOD) {
                return method_node.text() == "lambda";
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::utils::Position;

    #[test]
    fn test_ruby_fqn_string_operations() {
        let fqn = fqn_from_ruby_string("AuthenticationService::CredentialsChecker::initialize");

        assert_eq!(fqn.len(), 3);
        assert_eq!(fqn.parts[0], "AuthenticationService");
        assert_eq!(fqn.parts[1], "CredentialsChecker");
        assert_eq!(fqn.parts[2], "initialize");
    }

    #[test]
    fn test_ruby_fqn_computation_with_sample_code() {
        let ruby_code = r#"
module AuthenticationService
  class CredentialsChecker
    def initialize(user, password)
      @user = user
      @password = password
    end

    def self.authenticate(email, password)
      # Authentication logic
    end
  end

  module Utilities
    class Audit
      def self.log_event(message)
        puts message
      end
    end
  end
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(ruby_code, Some("test.rb")).unwrap();
        let (ruby_node_fqn_map, _node_index_map, _definitions_map, _) =
            build_fqn_and_node_indices(&parse_result.ast);

        // Verify we have FQN mappings with metadata
        assert!(!ruby_node_fqn_map.is_empty(), "Should have FQN mappings");

        // Find some expected FQNs and check metadata
        let mut found_fqns = Vec::new();
        for (_node, fqn_parts) in ruby_node_fqn_map.values() {
            let ruby_fqn = RubyFqn::new((**fqn_parts).clone());
            let fqn_string = ruby_fqn_to_string(&ruby_fqn);
            found_fqns.push(fqn_string.clone());

            // Check that each part has valid node type information
            for part in ruby_fqn.parts.iter() {
                assert!(
                    part.node_type != RubyFqnPartType::Unknown,
                    "Each FQN part should have a known node type"
                );
                assert!(
                    !part.node_name.is_empty(),
                    "Each FQN part should have a node name"
                );
            }
        }

        // Check for expected FQNs
        assert!(
            found_fqns.iter().any(|fqn| fqn == "AuthenticationService"),
            "Should find AuthenticationService"
        );
        assert!(
            found_fqns
                .iter()
                .any(|fqn| fqn == "AuthenticationService::CredentialsChecker"),
            "Should find AuthenticationService::CredentialsChecker"
        );
        assert!(
            found_fqns
                .iter()
                .any(|fqn| fqn == "AuthenticationService::CredentialsChecker::initialize"),
            "Should find AuthenticationService::CredentialsChecker::initialize"
        );

        println!("Found Ruby FQNs with metadata: {found_fqns:?}");
    }

    #[test]
    fn test_ruby_fqn_metadata_types() {
        // Test that the metadata types are properly defined and work
        let metadata = RubyFqnPart::new(
            RubyFqnPartType::Class,
            "MyClass".to_string(),
            Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
        );
        assert_eq!(metadata.node_type, RubyFqnPartType::Class);
        assert_eq!(
            metadata.range,
            Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20))
        );

        let method_metadata = RubyFqnPart::new(
            RubyFqnPartType::Method,
            "MyMethod".to_string(),
            Range::new(Position::new(30, 40), Position::new(30, 40), (30, 40)),
        );
        assert_eq!(method_metadata.node_type, RubyFqnPartType::Method);

        // Test RubyFqnPart creation
        let part = RubyFqnPart::new(
            RubyFqnPartType::Class,
            "MyClass".to_string(),
            Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
        );
        assert_eq!(part.node_type, RubyFqnPartType::Class);
        assert_eq!(part.node_name, "MyClass");
    }

    #[test]
    fn test_ruby_fqn_with_metadata() {
        // Test creating a Ruby FQN
        let parts = vec![
            RubyFqnPart::new(
                RubyFqnPartType::Class,
                "MyClass".to_string(),
                Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
            ),
            RubyFqnPart::new(
                RubyFqnPartType::Method,
                "my_method".to_string(),
                Range::new(Position::new(30, 40), Position::new(30, 40), (30, 40)),
            ),
        ];

        let ruby_fqn = RubyFqn::new(parts.into_iter().collect());
        assert_eq!(ruby_fqn.len(), 2);
        assert_eq!(ruby_fqn_to_string(&ruby_fqn), "MyClass::my_method");

        // Test accessing node types
        assert_eq!(ruby_fqn.parts[0].node_type, RubyFqnPartType::Class);
        assert_eq!(ruby_fqn.parts[1].node_type, RubyFqnPartType::Method);
    }

    #[test]
    fn test_enhanced_fqn_maps_with_metadata() {
        let ruby_code = r#"
module TestModule
  class TestClass
    def test_method
    end
  end
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(ruby_code, Some("test.rb")).unwrap();

        // Test enhanced version
        let (ruby_node_fqn_map, _, _, _) = build_fqn_and_node_indices(&parse_result.ast);

        // Should find FQN parts
        assert!(
            !ruby_node_fqn_map.is_empty(),
            "Enhanced version should find FQN parts"
        );

        // Enhanced version should have valid FQN part type information
        for (_node, fqn_parts) in ruby_node_fqn_map.values() {
            for part in fqn_parts.iter() {
                assert!(
                    part.node_type != RubyFqnPartType::Unknown,
                    "Enhanced FQN parts should have a known node type"
                );
                assert!(
                    !part.node_name.is_empty(),
                    "Enhanced FQN parts should have node name"
                );
            }
        }

        println!("Enhanced FQN map has {} entries", ruby_node_fqn_map.len());

        // Verify we can convert to string representations
        for (_node, fqn_parts) in ruby_node_fqn_map.values() {
            let ruby_fqn = RubyFqn::new((**fqn_parts).clone());
            let fqn_string = ruby_fqn_to_string(&ruby_fqn);
            assert!(!fqn_string.is_empty(), "FQN string should not be empty");
            println!("Found FQN with metadata: {fqn_string}");
        }
    }

    #[test]
    fn test_fqn_captures_whole_definition_range() {
        let ruby_code = r#"
module TestModule
  class TestClass
    def test_method(param)
      puts "hello"
    end
    
    def self.class_method
      puts "class method"
    end
    
    def receiver_obj.receiver_method
      puts "receiver method"
    end
  end
  
  # Constant assignments
  MY_CONSTANT = "regular constant"
  MY_PROC = proc do |x|
    x * 2
  end
  MY_LAMBDA = lambda do |x|
    x * 3
  end
  
  # Variable assignments (lambda/proc)
  lambda_var = lambda do |x|
    x * 2
  end
  
  proc_var = proc do |x|
    x * 4
  end
  
  # Instance variable assignments
  @lambda_instance_var = lambda do |x|
    x * 5
  end
  
  @proc_instance_var = proc do |x|
    x * 6
  end
  
  # Class variable assignments
  @@lambda_class_var = lambda do |x|
    x * 7
  end
  
  @@proc_class_var = proc do |x|
    x * 8
  end
  
  # Standalone Proc.new call
  Proc.new do |x|
    x * 9
  end
  
  # Block with parameters
  [1, 2, 3].each do |item|
    puts item
  end
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(ruby_code, Some("test.rb")).unwrap();
        let (ruby_node_fqn_map, _, _, _) = build_fqn_and_node_indices(&parse_result.ast);

        // Find all FQN entries and check their ranges
        let mut found_entries = Vec::new();
        for (range, (_node, fqn_parts)) in &ruby_node_fqn_map {
            let ruby_fqn = RubyFqn::new((**fqn_parts).clone());
            let fqn_string = ruby_fqn_to_string(&ruby_fqn);

            // Get the last part (the actual definition)
            if let Some(last_part) = ruby_fqn.parts.last() {
                found_entries.push((fqn_string.clone(), last_part.range, range));
            }
        }

        // Test that the ranges are correct (span multiple lines)
        let module_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule")
            .expect("Should find TestModule");

        assert!(
            module_entry.1.line_span() > 1,
            "Module range should span multiple lines, got {} lines. Range: {:?}",
            module_entry.1.line_span(),
            module_entry.1
        );

        let class_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::TestClass")
            .expect("Should find TestClass");

        assert!(
            class_entry.1.line_span() > 1,
            "Class range should span multiple lines, got {} lines. Range: {:?}",
            class_entry.1.line_span(),
            class_entry.1
        );

        let method_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::TestClass::test_method")
            .expect("Should find test_method");

        assert!(
            method_entry.1.line_span() > 1,
            "Method range should span multiple lines, got {} lines. Range: {:?}",
            method_entry.1.line_span(),
            method_entry.1
        );

        let singleton_method_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::TestClass::.class_method")
            .expect("Should find class_method");

        assert!(
            singleton_method_entry.1.line_span() > 1,
            "Singleton method range should span multiple lines, got {} lines. Range: {:?}",
            singleton_method_entry.1.line_span(),
            singleton_method_entry.1
        );

        let receiver_method_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::TestClass::receiver_obj::.receiver_method")
            .expect("Should find receiver_method");

        assert!(
            receiver_method_entry.1.line_span() > 1,
            "Receiver method range should span multiple lines, got {} lines. Range: {:?}",
            receiver_method_entry.1.line_span(),
            receiver_method_entry.1
        );

        let constant_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::MY_CONSTANT")
            .expect("Should find MY_CONSTANT");

        assert!(
            constant_entry.1.line_span() >= 1,
            "Constant range should span at least one line, got {} lines. Range: {:?}",
            constant_entry.1.line_span(),
            constant_entry.1
        );

        let proc_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::MY_PROC")
            .expect("Should find MY_PROC");

        assert!(
            proc_entry.1.line_span() > 1,
            "Proc constant range should span multiple lines, got {} lines. Range: {:?}",
            proc_entry.1.line_span(),
            proc_entry.1
        );

        let lambda_constant_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::MY_LAMBDA")
            .expect("Should find MY_LAMBDA");

        assert!(
            lambda_constant_entry.1.line_span() > 1,
            "Lambda constant range should span multiple lines, got {} lines. Range: {:?}",
            lambda_constant_entry.1.line_span(),
            lambda_constant_entry.1
        );

        let lambda_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::lambda_var")
            .expect("Should find lambda_var");

        assert!(
            lambda_entry.1.line_span() > 1,
            "Lambda variable range should span multiple lines, got {} lines. Range: {:?}",
            lambda_entry.1.line_span(),
            lambda_entry.1
        );

        let proc_var_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::proc_var")
            .expect("Should find proc_var");

        assert!(
            proc_var_entry.1.line_span() > 1,
            "Proc variable range should span multiple lines, got {} lines. Range: {:?}",
            proc_var_entry.1.line_span(),
            proc_var_entry.1
        );

        let lambda_instance_var_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::@lambda_instance_var")
            .expect("Should find @lambda_instance_var");

        assert!(
            lambda_instance_var_entry.1.line_span() > 1,
            "Lambda instance variable range should span multiple lines, got {} lines. Range: {:?}",
            lambda_instance_var_entry.1.line_span(),
            lambda_instance_var_entry.1
        );

        let proc_instance_var_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::@proc_instance_var")
            .expect("Should find @proc_instance_var");

        assert!(
            proc_instance_var_entry.1.line_span() > 1,
            "Proc instance variable range should span multiple lines, got {} lines. Range: {:?}",
            proc_instance_var_entry.1.line_span(),
            proc_instance_var_entry.1
        );

        let lambda_class_var_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::@@lambda_class_var")
            .expect("Should find @@lambda_class_var");

        assert!(
            lambda_class_var_entry.1.line_span() > 1,
            "Lambda class variable range should span multiple lines, got {} lines. Range: {:?}",
            lambda_class_var_entry.1.line_span(),
            lambda_class_var_entry.1
        );

        let proc_class_var_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::@@proc_class_var")
            .expect("Should find @@proc_class_var");

        assert!(
            proc_class_var_entry.1.line_span() > 1,
            "Proc class variable range should span multiple lines, got {} lines. Range: {:?}",
            proc_class_var_entry.1.line_span(),
            proc_class_var_entry.1
        );

        let standalone_proc_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::Proc.new")
            .expect("Should find standalone Proc.new");

        assert!(
            standalone_proc_entry.1.line_span() > 1,
            "Standalone Proc.new range should span multiple lines, got {} lines. Range: {:?}",
            standalone_proc_entry.1.line_span(),
            standalone_proc_entry.1
        );

        let block_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::block")
            .expect("Should find block");

        assert!(
            block_entry.1.line_span() > 1,
            "Block range should span multiple lines, got {} lines. Range: {:?}",
            block_entry.1.line_span(),
            block_entry.1
        );
    }
}
