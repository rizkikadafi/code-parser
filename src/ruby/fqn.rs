use ast_grep_core::{Node, StrDoc};
use ast_grep_language::SupportLang;

/// Extracts the fully qualified name (FQN) for a Ruby node by walking up the AST and collecting ancestor names.
pub fn extract_ruby_fqn<'a>(
    node: &'a Node<'a, StrDoc<SupportLang>>,
) -> Vec<Node<'a, StrDoc<SupportLang>>> {
    let mut fqn_parts = Vec::new();
    let mut current = Some(node.clone());

    // Add the node itself if it's a relevant name (identifier/constant)
    // This ensures CONSTANTS or variable identifiers passed directly are included.
    if node.is_named() && node.kind() != "block" && node.kind() != "body_statement" {
        fqn_parts.push(node.clone());
    }

    // Walk parents
    while let Some(n) = current.and_then(|c| c.parent()) {
        // Start from parent
        match &*n.kind() {
            // Ruby class/module names
            "class" | "module" => {
                if let Some(name_node) = n.field("name") {
                    // Avoid adding the same node twice if the input was the name node
                    if name_node.node_id() != node.node_id() {
                        fqn_parts.push(name_node);
                    }
                }
            }
            // Singleton method (e.g., def self.foo)
            "singleton_method" => {
                if let Some(name_node) = n.field("name") {
                    // Avoid adding the same node twice
                    if name_node.node_id() != node.node_id() {
                        fqn_parts.push(name_node);
                    }
                }
                // Always add the receiver (e.g., self or class/module)
                if let Some(object_node) = n.field("object") {
                    // Avoid adding 'self' directly to the FQN parts
                    if object_node.kind() != "self" {
                        // Check receiver is not the input node itself (e.g. if input was ClassName in def ClassName.method)
                        if object_node.node_id() != node.node_id() {
                            fqn_parts.push(object_node);
                        }
                    }
                }
            }
            // Instance method
            "method" => {
                if let Some(name_node) = n.field("name") {
                    // Avoid adding the same node twice
                    if name_node.node_id() != node.node_id() {
                        fqn_parts.push(name_node);
                    }
                }
            }
            _ => {}
        }
        current = Some(n);
    }
    fqn_parts.reverse();
    return fqn_parts;
}

/// Extracts the FQN containing only the enclosing module/class names and the node itself if it's an identifier/constant.
/// Walks up the AST collecting module/class ancestors.
pub fn extract_enclosing_module_or_class_fqn<'a>(
    node: &'a Node<'a, StrDoc<SupportLang>>,
) -> Vec<Node<'a, StrDoc<SupportLang>>> {
    let mut fqn_parts = Vec::new();
    let mut current = Some(node.clone());
    let is_ident_or_const = node.kind() == "identifier" || node.kind() == "constant";

    // Add the node itself if it's the identifier/constant we care about
    if is_ident_or_const {
        fqn_parts.push(node.clone());
    }

    // Walk parents
    while let Some(n) = current.and_then(|c| c.parent()) {
        match &*n.kind() {
            // Only collect class/module names
            "class" | "module" => {
                if let Some(name_node) = n.field("name") {
                    fqn_parts.push(name_node);
                }
            }
            // Explicitly ignore methods here
            // "singleton_method" | "method" => { }
            _ => {}
        }
        current = Some(n);
    }
    fqn_parts.reverse();
    fqn_parts
}

/// Extracts the FQN from a Ruby method call node (e.g., receiver.method or Class::method).
/// It tries to resolve the receiver chain and appends the method name.
pub fn extract_fqn_from_call_node<'a>(
    node: &'a Node<'a, StrDoc<SupportLang>>,
) -> Option<Vec<String>> {
    // Ensure the node is a 'call' or 'command_call' (common for calls without explicit parens)
    if !["call", "command_call"].contains(&&*node.kind()) {
        // It might also be a bare method call identified by a rule, check for method identifier
        if node.is_named_leaf()
            && node
                .parent()
                .map_or(false, |p| ["call", "command_call"].contains(&&*p.kind()))
        {
            // If it's just the method identifier leaf, we can't get the receiver easily here.
            // Let the caller handle this or return None. For now, return None.
            return None;
        } else if node.kind() == "identifier" || node.kind() == "constant" {
            // It could be a simple method call like `method_name(...)` matched by a rule.
            // FQN is just the method name in the current scope (which extract_ruby_fqn handles better).
            // Or it could be a Class/Module name.
            // Let's return None here and rely on the caller/definition lookup later.
            return None;
        }
        // If not a call node or related, return None
        return None;
    }

    let mut fqn_parts = Vec::new();

    // Extract method name
    let method_name_node = node.field("method").or_else(|| node.field("message")); // tree-sitter-ruby uses 'message' sometimes
    let method_name = match method_name_node {
        Some(m) => m.text().to_string(),
        None => return None, // Cannot determine method name
    };

    // Flag to track if scope resolution handled the entire receiver base
    let mut receiver_handled_by_scope_res = false;

    // Extract receiver parts
    let mut current_receiver = node.field("receiver").or_else(|| node.field("object")); // tree-sitter-ruby uses 'object' for `.` calls

    while let Some(receiver_node) = current_receiver {
        match &*receiver_node.kind() {
            "scope_resolution" => {
                // Handles ::
                let mut scope_parts = Vec::new();
                let mut current_scope = Some(receiver_node);
                while let Some(scope_node) = current_scope {
                    if scope_node.kind() == "scope_resolution" {
                        if let Some(name) = scope_node.field("name") {
                            scope_parts.push(name.text().to_string());
                        }
                        current_scope = scope_node.field("scope");
                    } else {
                        // Reached the base of the scope (e.g., the leftmost constant)
                        scope_parts.push(scope_node.text().to_string());
                        break;
                    }
                }
                scope_parts.reverse();
                fqn_parts.extend(scope_parts);
                current_receiver = None; // Stop receiver traversal
                receiver_handled_by_scope_res = true; // Mark receiver as handled
            }
            "call" | "command_call" => {
                // Nested calls like a.b.c
                // Recursively extract FQN for the nested receiver call
                if let Some(mut nested_fqn) = extract_fqn_from_call_node(&receiver_node) {
                    // Prepend the receiver's FQN parts instead of extending and reversing later
                    nested_fqn.reverse(); // Reverse the nested FQN parts first to get correct order
                    fqn_parts.extend(nested_fqn);
                    current_receiver = None; // Stop receiver traversal
                } else {
                    // Could not resolve nested call, maybe just take its text?
                    // This might be overly simplistic - consider just stopping or logging
                    fqn_parts.push(receiver_node.text().to_string());
                    current_receiver = None; // Stop
                }
            }
            "identifier" | "constant" | "self" => {
                fqn_parts.push(receiver_node.text().to_string());
                current_receiver = None; // Stop at simple identifier/constant/self
            }
            // Add other node kinds as necessary (e.g., array access, complex expressions?)
            _ => {
                // Fallback: use the text of the receiver node if its kind is unhandled
                fqn_parts.push(receiver_node.text().to_string());
                current_receiver = None;
            }
        }
    }

    // If fqn_parts is empty, it might be an implicit self call.
    // We could try adding 'self' or resolving via extract_ruby_fqn, but let's keep it simple for now.

    // Only reverse if the receiver wasn't fully handled by scope_resolution
    if !receiver_handled_by_scope_res {
        fqn_parts.reverse(); // Reverse the receiver parts collected so far (e.g., from nested calls)
    }
    fqn_parts.push(method_name); // Add the actual method name at the end

    Some(fqn_parts)
}
