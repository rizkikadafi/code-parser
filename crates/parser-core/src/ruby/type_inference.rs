use ast_grep_core::Node;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;
use smallvec::{SmallVec, smallvec};

use crate::ruby::types::node_types;
use crate::utils::{Position, node_to_range};

/// Type alias for a set of candidate class names (fully qualified like `A::B::C`).
pub type TypeSet = SmallVec<[String; 2]>;

/// Simple flow-sensitive type environment for variables within a single method.
#[derive(Default, Debug, Clone)]
pub struct TypeEnv {
    /// Map variable name (e.g., "worker", "@helper") to candidate class names
    vars: FxHashMap<String, TypeSet>,
}

impl TypeEnv {
    pub fn get(&self, name: &str) -> TypeSet {
        self.vars.get(name).cloned().unwrap_or_else(SmallVec::new)
    }

    pub fn set(&mut self, name: String, types: TypeSet) {
        self.vars.insert(name, types);
    }

    pub fn union_into(&mut self, name: String, more_types: TypeSet) {
        let entry = self.vars.entry(name).or_default();
        for t in more_types {
            if !entry.contains(&t) {
                entry.push(t);
            }
        }
    }
}

/// Infer possible receiver types for a call's receiver within the enclosing method context.
///
/// Phase A/B quick implementation:
/// - Flow-sensitive linear scan within method: build env by processing assignments in source order
/// - Recognize `ClassChain.new` as producing instance of that class
/// - Propagate through simple copies and arrays (union of element types)
/// - Seed env with instance variable assignments from `initialize` of the same class when available
pub fn infer_receiver_candidate_types(
    call_node: &Node<StrDoc<SupportLang>>,
    receiver_node: &Node<StrDoc<SupportLang>>,
    current_class_node: Option<&Node<StrDoc<SupportLang>>>,
) -> TypeSet {
    // Identify the enclosing method for the call.
    let enclosing_method = find_enclosing_node_of_kind(call_node, node_types::METHOD);
    let mut env = TypeEnv::default();

    // Seed env with instance variables from initialize (Phase A)
    if let Some(class_node) = current_class_node {
        seed_from_initialize_in_class(class_node, &mut env);
    }

    // If we could not find an enclosing method, fall back to only initialize seeding.
    let Some(method_node) = enclosing_method else {
        return infer_types_from_receiver_with_env(receiver_node, &env);
    };

    let call_pos = node_to_range(call_node).start;

    // Collect all assignment nodes within this method, with their start positions.
    let mut assignments: SmallVec<
        [(
            Node<StrDoc<SupportLang>>,
            Node<StrDoc<SupportLang>>,
            Node<StrDoc<SupportLang>>,
        ); 8],
    > = smallvec![];
    // tuple: (assignment_node, left_node, right_node)
    let mut stack: SmallVec<[Node<StrDoc<SupportLang>>; 32]> = smallvec![method_node.clone()];
    while let Some(node) = stack.pop() {
        if node.kind().as_ref() == node_types::ASSIGNMENT {
            if let Some((left, right)) = assignment_lhs_rhs(&node) {
                let assign_start = node_to_range(&node).start;
                if position_before(&assign_start, &call_pos) {
                    assignments.push((node.clone(), left, right));
                }
            }
        }
        for child in node.children() {
            stack.push(child);
        }
    }

    // Sort assignments by source order just in case traversal wasn't ordered
    assignments.sort_by(|(a, _, _), (b, _, _)| {
        let pa = node_to_range(a).start;
        let pb = node_to_range(b).start;
        if pa.line != pb.line {
            pa.line.cmp(&pb.line)
        } else {
            pa.column.cmp(&pb.column)
        }
    });

    // Build the environment by processing assignments in order
    for (_assign, left, right) in assignments {
        if let Some(var_name) = identifier_like_name(&left) {
            let types = infer_types_from_expression(&right, &env);
            env.set(var_name, types);
        }
    }

    // Finally infer the receiver type using the built env
    infer_types_from_receiver_with_env(receiver_node, &env)
}

/// Optimized caches to reuse computed seeds and assignment lists during type inference across many callsites
pub struct InferenceCaches<'a> {
    class_seed_env_by_range: FxHashMap<(usize, usize), TypeEnv>,
    method_assignments_by_range: FxHashMap<
        (usize, usize),
        SmallVec<
            [(
                Position,
                Node<'a, StrDoc<SupportLang>>,
                Node<'a, StrDoc<SupportLang>>,
            ); 32],
        >,
    >,
    receiver_type_cache: FxHashMap<(usize, usize), TypeSet>,
}

impl<'a> Default for InferenceCaches<'a> {
    fn default() -> Self {
        Self {
            class_seed_env_by_range: FxHashMap::default(),
            method_assignments_by_range: FxHashMap::default(),
            receiver_type_cache: FxHashMap::default(),
        }
    }
}

impl<'a> InferenceCaches<'a> {
    /// Create caches with pre-allocated capacity for better performance
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            class_seed_env_by_range: FxHashMap::with_capacity_and_hasher(capacity, Default::default()),
            method_assignments_by_range: FxHashMap::with_capacity_and_hasher(capacity, Default::default()),
            receiver_type_cache: FxHashMap::with_capacity_and_hasher(capacity * 2, Default::default()),
        }
    }
}

/// Cached variant: avoids rescanning the class and method for every callsite
pub fn infer_receiver_candidate_types_with_caches<'a>(
    call_node: &Node<'a, StrDoc<SupportLang>>,
    receiver_node: &Node<'a, StrDoc<SupportLang>>,
    current_class_node: Option<&Node<'a, StrDoc<SupportLang>>>,
    caches: &mut InferenceCaches<'a>,
) -> TypeSet {
    // Check receiver cache first
    let receiver_range = node_to_range(receiver_node).byte_offset;
    if let Some(cached_types) = caches.receiver_type_cache.get(&receiver_range) {
        return cached_types.clone();
    }

    // Identify the enclosing method for the call.
    let enclosing_method = find_enclosing_node_of_kind(call_node, node_types::METHOD);
    let mut env = TypeEnv::default();

    // Seed env from initialize only once per class
    if let Some(class_node) = current_class_node {
        let class_range = node_to_range(class_node).byte_offset;
        if let Some(seed) = caches.class_seed_env_by_range.get(&class_range) {
            env = seed.clone();
        } else {
            let mut seeded = TypeEnv::default();
            seed_from_initialize_in_class(class_node, &mut seeded);
            caches
                .class_seed_env_by_range
                .insert(class_range, seeded.clone());
            env = seeded;
        }
    }

    let Some(method_node) = enclosing_method else {
        let result = infer_types_from_receiver_with_env(receiver_node, &env);
        caches.receiver_type_cache.insert(receiver_range, result.clone());
        return result;
    };

    // Fetch or compute ordered assignments for the method
    let method_range = node_to_range(&method_node).byte_offset;
    let assignments = caches
        .method_assignments_by_range
        .entry(method_range)
        .or_insert_with(|| collect_ordered_method_assignments(&method_node));

    let call_pos = node_to_range(call_node).start;
    // Apply assignments up to call position - optimize by breaking early
    for (pos, left, right) in assignments.iter() {
        if position_before(pos, &call_pos) {
            if let Some(var_name) = identifier_like_name(left) {
                let types = infer_types_from_expression(right, &env);
                env.set(var_name, types);
            }
        } else {
            break;
        }
    }

    let result = infer_types_from_receiver_with_env(receiver_node, &env);
    caches.receiver_type_cache.insert(receiver_range, result.clone());
    result
}

fn collect_ordered_method_assignments<'a>(
    method_node: &Node<'a, StrDoc<SupportLang>>,
) -> SmallVec<
    [(
        Position,
        Node<'a, StrDoc<SupportLang>>,
        Node<'a, StrDoc<SupportLang>>,
    ); 32],
> {
    let mut assignments: SmallVec<
        [(
            Position,
            Node<'a, StrDoc<SupportLang>>,
            Node<'a, StrDoc<SupportLang>>,
        ); 32],
    > = smallvec![];
    let mut stack: SmallVec<[Node<'a, StrDoc<SupportLang>>; 32]> = smallvec![method_node.clone()];
    while let Some(node) = stack.pop() {
        if node.kind().as_ref() == node_types::ASSIGNMENT {
            if let Some((left, right)) = assignment_lhs_rhs(&node) {
                let assign_start = node_to_range(&node).start;
                assignments.push((assign_start, left, right));
            }
        }
        for child in node.children() {
            stack.push(child);
        }
    }
    assignments.sort_by(|(pa, _, _), (pb, _, _)| {
        if pa.line != pb.line {
            pa.line.cmp(&pb.line)
        } else {
            pa.column.cmp(&pb.column)
        }
    });
    assignments
}

fn infer_types_from_receiver_with_env(
    receiver_node: &Node<StrDoc<SupportLang>>,
    env: &TypeEnv,
) -> TypeSet {
    match receiver_node.kind().as_ref() {
        // x.method
        node_types::IDENTIFIER => env.get(&receiver_node.text()),
        // @x.method or @@x.method
        node_types::INSTANCE_VARIABLE | node_types::CLASS_VARIABLE => {
            env.get(&receiver_node.text())
        }
        // For call receivers, we don't infer types here (handled elsewhere)
        _ => SmallVec::new(),
    }
}

fn assignment_lhs_rhs<'a>(
    assign_node: &Node<'a, StrDoc<SupportLang>>,
) -> Option<(Node<'a, StrDoc<SupportLang>>, Node<'a, StrDoc<SupportLang>>)> {
    // Tree-sitter-ruby assignment is typically: (assignment left: <expr> right: <expr>)
    if let (Some(left), Some(right)) = (assign_node.field("left"), assign_node.field("right")) {
        return Some((left, right));
    }
    // Fallback: first named child as left, last named child as right
    let mut named: SmallVec<[Node<StrDoc<SupportLang>>; 4]> = smallvec![];
    for ch in assign_node.children() {
        if ch.is_named() {
            named.push(ch);
        }
    }
    if named.len() >= 2 {
        return Some((named[0].clone(), named[named.len() - 1].clone()));
    }
    None
}

fn identifier_like_name(node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    match node.kind().as_ref() {
        node_types::IDENTIFIER | node_types::INSTANCE_VARIABLE | node_types::CLASS_VARIABLE => {
            Some(node.text().into_owned())
        }
        _ => None,
    }
}

fn position_before(a: &Position, b: &Position) -> bool {
    a.line < b.line || (a.line == b.line && a.column < b.column)
}

fn infer_types_from_expression(expr: &Node<StrDoc<SupportLang>>, env: &TypeEnv) -> TypeSet {
    match expr.kind().as_ref() {
        // Class.new -> instance of Class
        node_types::CALL => infer_from_call(expr),
        // Copy from another variable
        node_types::IDENTIFIER | node_types::INSTANCE_VARIABLE | node_types::CLASS_VARIABLE => {
            env.get(&expr.text())
        }
        // Array literal -> union of element types
        node_types::ARRAY => infer_from_array(expr, env),
        _ => SmallVec::new(),
    }
}

fn infer_from_call(call: &Node<StrDoc<SupportLang>>) -> TypeSet {
    // We only handle `<ConstantChain>.new(...)`
    if let Some(method) = call.field("method") {
        if method.text().as_ref() == "new" {
            if let Some(receiver) = call.field(node_types::RECEIVER) {
                let recv_text = receiver.text();
                // Only accept constant chain receivers
                if looks_like_constant_chain_text(recv_text.as_ref()) {
                    return smallvec![recv_text.into_owned()];
                }
            }
        }
    }
    SmallVec::new()
}

fn infer_from_array(array_node: &Node<StrDoc<SupportLang>>, env: &TypeEnv) -> TypeSet {
    let mut out: TypeSet = SmallVec::new();
    for child in array_node.children() {
        let child_types = infer_types_from_expression(&child, env);
        for t in child_types {
            if !out.contains(&t) {
                out.push(t);
            }
        }
    }
    out
}

fn find_enclosing_node_of_kind<'a>(
    start: &Node<'a, StrDoc<SupportLang>>,
    kind: &str,
) -> Option<Node<'a, StrDoc<SupportLang>>> {
    let mut cur = start.parent();
    while let Some(node) = cur.clone() {
        if node.kind().as_ref() == kind {
            return cur;
        }
        cur = node.parent();
    }
    None
}

// Note: Root-wide search removed; we rely on the caller to provide the class node

fn seed_from_initialize_in_class(class_node: &Node<StrDoc<SupportLang>>, env: &mut TypeEnv) {
    let mut stack: SmallVec<[Node<StrDoc<SupportLang>>; 64]> = smallvec![class_node.clone()];
    while let Some(node) = stack.pop() {
        if node.kind().as_ref() == node_types::METHOD {
            if let Some(name_node) = node.field("name") {
                if name_node.text().as_ref() == "initialize" {
                    // Process assignments in initialize and seed env for instance variables
                    let mut inner_stack: SmallVec<[Node<StrDoc<SupportLang>>; 32]> =
                        smallvec![node.clone()];
                    while let Some(n) = inner_stack.pop() {
                        if n.kind().as_ref() == node_types::ASSIGNMENT {
                            if let Some((left, right)) = assignment_lhs_rhs(&n) {
                                if matches!(left.kind().as_ref(), node_types::INSTANCE_VARIABLE) {
                                    let types = infer_types_from_expression(&right, env);
                                    if !types.is_empty() {
                                        env.union_into(left.text().into_owned(), types);
                                    }
                                }
                            }
                        }
                        for c in n.children() {
                            inner_stack.push(c);
                        }
                    }
                }
            }
        }
        for c in node.children() {
            stack.push(c);
        }
    }
}

fn looks_like_constant_chain_text(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    for seg in text.split("::") {
        if seg.is_empty() {
            return false;
        }
        if !seg
            .chars()
            .next()
            .map(|c| c.is_ascii_uppercase())
            .unwrap_or(false)
        {
            return false;
        }
    }
    true
}
