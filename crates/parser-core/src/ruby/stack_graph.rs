use crate::utils::Range;
use rustc_hash::FxHashMap;
use smallvec::{SmallVec, smallvec};
use std::collections::VecDeque;

/// A symbol in the Ruby stack graph (like variable names, method names, etc.)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Symbol(pub String);

impl Symbol {
    pub fn new(name: String) -> Self {
        Symbol(name)
    }
    
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Node ID uniquely identifies a node in the stack graph
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeId(pub u32);

impl NodeId {
    pub fn root() -> Self {
        NodeId(0)
    }
    
    pub fn new(id: u32) -> Self {
        NodeId(id)
    }
}

/// Different types of nodes in our Ruby stack graph
#[derive(Debug, Clone, PartialEq)]
pub enum StackGraphNode {
    /// The root node that allows crossing between scopes
    Root,
    /// Pushes a symbol onto the symbol stack (for references)
    PushSymbol {
        symbol: Symbol,
        is_reference: bool,
    },
    /// Pops a symbol from the symbol stack (for definitions)
    PopSymbol {
        symbol: Symbol, 
        is_definition: bool,
    },
    /// Pushes a scoped symbol (for method calls on receivers)
    PushScopedSymbol {
        symbol: Symbol,
        scope: NodeId,
        is_reference: bool,
    },
    /// Pops a scoped symbol (for method definitions in classes)
    PopScopedSymbol {
        symbol: Symbol,
        is_definition: bool,
    },
    /// Defines a scope (for classes, modules, methods)
    Scope {
        is_exported: bool,
    },
    /// Drops all scopes (for leaving lexical scopes)
    DropScopes,
}

/// An edge connecting two nodes in the stack graph
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    pub source: NodeId,
    pub sink: NodeId,
    pub precedence: i32,
}

/// Symbol and scope stack state during path traversal
#[derive(Debug, Clone, PartialEq)]
pub struct StackState {
    pub symbol_stack: SmallVec<[Symbol; 8]>,
    pub scope_stack: SmallVec<[NodeId; 8]>,
}

impl StackState {
    pub fn new() -> Self {
        Self {
            symbol_stack: smallvec![],
            scope_stack: smallvec![],
        }
    }
    
    pub fn is_empty(&self) -> bool {
        self.symbol_stack.is_empty() && self.scope_stack.is_empty()
    }
}

/// A partial path represents a segment of a name binding path
#[derive(Debug, Clone)]
pub struct PartialPath {
    pub start_node: NodeId,
    pub end_node: NodeId,
    pub precondition: StackState,
    pub postcondition: StackState,
    pub edges: Vec<Edge>,
}

impl PartialPath {
    pub fn new(start_node: NodeId, end_node: NodeId) -> Self {
        Self {
            start_node,
            end_node,
            precondition: StackState::new(),
            postcondition: StackState::new(),
            edges: Vec::new(),
        }
    }
    
    /// Check if this path starts at a reference (empty precondition)
    pub fn starts_at_reference(&self, graph: &RubyStackGraph) -> bool {
        if let Some(node) = graph.nodes.get(&self.start_node) {
            matches!(node, StackGraphNode::PushSymbol { is_reference: true, .. } | 
                           StackGraphNode::PushScopedSymbol { is_reference: true, .. })
                && self.precondition.is_empty()
        } else {
            false
        }
    }
    
    /// Check if this path ends at a definition (empty postcondition)
    pub fn ends_at_definition(&self, graph: &RubyStackGraph) -> bool {
        if let Some(node) = graph.nodes.get(&self.end_node) {
            matches!(node, StackGraphNode::PopSymbol { is_definition: true, .. } | 
                           StackGraphNode::PopScopedSymbol { is_definition: true, .. })
                && self.postcondition.is_empty()
        } else {
            false
        }
    }
    
    /// Check if this is a complete name binding path
    pub fn is_complete(&self, graph: &RubyStackGraph) -> bool {
        // A complete path starts at a reference with empty precondition
        // and ends at a definition with empty postcondition
        self.is_reference_to_definition_path(graph)
    }
    
    /// Check if this path represents a complete reference-to-definition binding
    pub fn is_reference_to_definition_path(&self, graph: &RubyStackGraph) -> bool {
        let starts_at_ref = if let Some(start_node) = graph.nodes.get(&self.start_node) {
            matches!(start_node, StackGraphNode::PushSymbol { is_reference: true, .. } | 
                                 StackGraphNode::PushScopedSymbol { is_reference: true, .. })
        } else {
            false
        };
        
        let ends_at_def = if let Some(end_node) = graph.nodes.get(&self.end_node) {
            matches!(end_node, StackGraphNode::PopSymbol { is_definition: true, .. } | 
                               StackGraphNode::PopScopedSymbol { is_definition: true, .. })
        } else {
            false
        };
        
        starts_at_ref && ends_at_def && self.precondition.is_empty() && self.postcondition.is_empty()
    }
}

/// Result of path resolution
#[derive(Debug, Clone)]
pub enum PathResolutionResult {
    /// Successfully resolved to one or more definitions
    Resolved(Vec<NodeId>),
    /// No path found
    Unresolved,
    /// Multiple ambiguous paths found
    Ambiguous(Vec<NodeId>),
}

/// Error during path traversal
#[derive(Debug)]
pub enum PathError {
    SymbolStackEmpty,
    SymbolMismatch,
    ScopeStackEmpty,
    InvalidNode(NodeId),
}

/// The main Ruby stack graph structure
#[derive(Debug)]
pub struct RubyStackGraph {
    pub nodes: FxHashMap<NodeId, StackGraphNode>,
    pub edges: FxHashMap<NodeId, Vec<Edge>>,
    pub source_info: FxHashMap<NodeId, Range>,
    next_id: u32,
}

impl RubyStackGraph {
    pub fn new() -> Self {
        let mut graph = Self {
            nodes: FxHashMap::default(),
            edges: FxHashMap::default(),
            source_info: FxHashMap::default(),
            next_id: 1, // Start at 1, reserve 0 for root
        };
        
        // Add the root node
        graph.nodes.insert(NodeId::root(), StackGraphNode::Root);
        graph
    }
    
    /// Add a new node to the graph
    pub fn add_node(&mut self, node: StackGraphNode, range: Option<Range>) -> NodeId {
        let id = NodeId::new(self.next_id);
        self.next_id += 1;
        
        self.nodes.insert(id, node);
        if let Some(range) = range {
            self.source_info.insert(id, range);
        }
        
        id
    }
    
    /// Add an edge between two nodes
    pub fn add_edge(&mut self, source: NodeId, sink: NodeId, precedence: i32) {
        let edge = Edge { source, sink, precedence };
        self.edges.entry(source).or_insert_with(Vec::new).push(edge);
    }
    
    /// Get outgoing edges from a node
    pub fn outgoing_edges(&self, node: NodeId) -> &[Edge] {
        self.edges.get(&node).map_or(&[], |edges| edges)
    }
    
    /// Apply a node's effects to the stack state
    pub fn apply_node_effects(&self, node_id: NodeId, state: &mut StackState) -> Result<(), PathError> {
        let node = self.nodes.get(&node_id).ok_or(PathError::InvalidNode(node_id))?;
        
        match node {
            StackGraphNode::Root => {
                // Root node doesn't modify stacks
            }
            StackGraphNode::PushSymbol { symbol, .. } => {
                state.symbol_stack.push(symbol.clone());
            }
            StackGraphNode::PopSymbol { symbol, .. } => {
                let popped = state.symbol_stack.pop().ok_or(PathError::SymbolStackEmpty)?;
                if popped != *symbol {
                    return Err(PathError::SymbolMismatch);
                }
            }
            StackGraphNode::PushScopedSymbol { symbol, scope, .. } => {
                state.symbol_stack.push(symbol.clone());
                state.scope_stack.push(*scope);
            }
            StackGraphNode::PopScopedSymbol { symbol, .. } => {
                let popped_symbol = state.symbol_stack.pop().ok_or(PathError::SymbolStackEmpty)?;
                if popped_symbol != *symbol {
                    return Err(PathError::SymbolMismatch);
                }
                state.scope_stack.pop().ok_or(PathError::ScopeStackEmpty)?;
            }
            StackGraphNode::Scope { .. } => {
                // Scope nodes don't modify stacks directly
            }
            StackGraphNode::DropScopes => {
                state.scope_stack.clear();
            }
        }
        
        Ok(())
    }
    
    /// Find all partial paths starting from the given nodes
    pub fn find_partial_paths(&self, start_nodes: &[NodeId]) -> Vec<PartialPath> {
        let mut all_paths = Vec::new();
        
        for &start_node in start_nodes {
            self.find_paths_from_node(start_node, &mut all_paths);
        }
        
        all_paths
    }
    
    /// Find paths from a specific node using bidirectional search through scopes
    fn find_paths_from_node(&self, start_node: NodeId, all_paths: &mut Vec<PartialPath>) {
        let mut work_queue = VecDeque::new();
        let mut visited = std::collections::HashSet::new();
        
        // Start with the reference node
        work_queue.push_back((start_node, start_node, StackState::new(), Vec::new()));
        
        while let Some((path_start, current_node, mut state, edges)) = work_queue.pop_front() {
            // Avoid infinite loops
            let state_key = (current_node, state.symbol_stack.clone(), state.scope_stack.clone());
            if visited.contains(&state_key) || edges.len() > 20 {
                continue;
            }
            visited.insert(state_key);
            
            // Apply this node's effects to the state
            let _pre_state = state.clone();
            if self.apply_node_effects(current_node, &mut state).is_ok() {
                // Create a partial path for this segment
                let partial_path = PartialPath {
                    start_node: path_start,
                    end_node: current_node,
                    precondition: StackState::new(), // Always start with empty state
                    postcondition: state.clone(),
                    edges: edges.clone(),
                };
                
                all_paths.push(partial_path);
                
                // Continue exploring from this node
                if state.symbol_stack.len() < 10 && state.scope_stack.len() < 10 {
                    // Follow direct edges
                    for edge in self.outgoing_edges(current_node) {
                        let mut new_edges = edges.clone();
                        new_edges.push(edge.clone());
                        work_queue.push_back((path_start, edge.sink, state.clone(), new_edges));
                    }
                    
                    // Special case: if we're at a reference in a scope, also explore definitions in the same scope
                    if self.is_reference_node(current_node) && !state.symbol_stack.is_empty() {
                        if let Some(target_symbol) = state.symbol_stack.last() {
                            self.find_definitions_in_reachable_scopes(
                                path_start,
                                current_node,
                                target_symbol,
                                &state,
                                &edges,
                                &mut work_queue,
                            );
                        }
                    }
                }
            }
        }
    }
    
    /// Find definitions that match the symbol in scopes reachable from the current context
    fn find_definitions_in_reachable_scopes(
        &self,
        path_start: NodeId,
        current_node: NodeId,
        target_symbol: &Symbol,
        current_state: &StackState,
        current_edges: &[Edge],
        work_queue: &mut VecDeque<(NodeId, NodeId, StackState, Vec<Edge>)>,
    ) {
        // Find all definition nodes that match our target symbol
        for (def_node_id, _def_node) in &self.nodes {
            if self.is_matching_definition(*def_node_id, target_symbol) {
                // Check if this definition is reachable from any scope we can access
                if self.can_reach_definition_from_reference(current_node, *def_node_id) {
                    // Create a path to this definition
                    let mut new_edges = current_edges.to_vec();
                    // Add a synthetic edge to represent scope traversal
                    new_edges.push(Edge {
                        source: current_node,
                        sink: *def_node_id,
                        precedence: 0,
                    });
                    
                    work_queue.push_back((path_start, *def_node_id, current_state.clone(), new_edges));
                }
            }
        }
    }
    
    /// Check if a node is a reference node
    fn is_reference_node(&self, node_id: NodeId) -> bool {
        if let Some(node) = self.nodes.get(&node_id) {
            matches!(node, 
                StackGraphNode::PushSymbol { is_reference: true, .. } |
                StackGraphNode::PushScopedSymbol { is_reference: true, .. }
            )
        } else {
            false
        }
    }
    
    /// Check if a definition node matches the target symbol
    fn is_matching_definition(&self, node_id: NodeId, target_symbol: &Symbol) -> bool {
        if let Some(node) = self.nodes.get(&node_id) {
            match node {
                StackGraphNode::PopSymbol { symbol, is_definition: true } |
                StackGraphNode::PopScopedSymbol { symbol, is_definition: true } => {
                    symbol == target_symbol
                }
                _ => false,
            }
        } else {
            false
        }
    }
    
    /// Check if a definition can be reached from a reference through shared scopes
    fn can_reach_definition_from_reference(&self, reference_node: NodeId, definition_node: NodeId) -> bool {
        // For now, use a simple heuristic: if both nodes are connected to the same scope
        let ref_scopes = self.find_connected_scopes(reference_node);
        let def_scopes = self.find_connected_scopes(definition_node);
        
        // Check if they share any scopes
        for ref_scope in &ref_scopes {
            if def_scopes.contains(ref_scope) {
                return true;
            }
        }
        
        false
    }
    
    /// Find all scopes that a node is connected to (directly or indirectly)
    fn find_connected_scopes(&self, node_id: NodeId) -> Vec<NodeId> {
        let mut scopes = Vec::new();
        let mut visited = std::collections::HashSet::new();
        let mut queue = VecDeque::new();
        
        queue.push_back(node_id);
        
        while let Some(current) = queue.pop_front() {
            if visited.contains(&current) {
                continue;
            }
            visited.insert(current);
            
            // Check if this node is a scope
            if let Some(node) = self.nodes.get(&current) {
                if matches!(node, StackGraphNode::Scope { .. }) {
                    scopes.push(current);
                }
            }
            
            // Follow incoming edges (scopes that connect to this node)
            for (source_node, edges) in &self.edges {
                for edge in edges {
                    if edge.sink == current {
                        queue.push_back(*source_node);
                    }
                }
            }
            
            // Follow outgoing edges
            if let Some(edges) = self.edges.get(&current) {
                for edge in edges {
                    queue.push_back(edge.sink);
                }
            }
        }
        
        scopes
    }
    
    /// Resolve a reference by finding complete paths to definitions
    pub fn resolve_reference(&self, reference_node: NodeId) -> PathResolutionResult {
        // println!("--- Resolving reference from {:?} ---", reference_node);
        let partial_paths = self.find_partial_paths(&[reference_node]);
        
        // println!("Found {} partial paths:", partial_paths.len());
        // for (i, path) in partial_paths.iter().enumerate() {
        //     println!("  Path {}: {:?} -> {:?}", i, path.start_node, path.end_node);
        //     println!("    Precondition: {:?}", path.precondition);
        //     println!("    Postcondition: {:?}", path.postcondition);
        //     println!("    Starts at reference: {}", path.starts_at_reference(self));
        //     println!("    Ends at definition: {}", path.ends_at_definition(self));
        //     println!("    Is complete: {}", path.is_complete(self));
        // }
        
        let complete_paths: Vec<_> = partial_paths
            .into_iter()
            .filter(|path| path.is_complete(self))
            .collect();
            
        // println!("Complete paths: {}", complete_paths.len());
            
        if complete_paths.is_empty() {
            PathResolutionResult::Unresolved
        } else if complete_paths.len() == 1 {
            PathResolutionResult::Resolved(vec![complete_paths[0].end_node])
        } else {
            let definitions: Vec<_> = complete_paths.iter().map(|p| p.end_node).collect();
            PathResolutionResult::Ambiguous(definitions)
        }
    }
}

impl Default for RubyStackGraph {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_stack_graph() {
        let mut graph = RubyStackGraph::new();
        
        // Create a simple reference -> definition path
        let symbol = Symbol::new("test".to_string());
        
        let push_node = graph.add_node(
            StackGraphNode::PushSymbol { 
                symbol: symbol.clone(), 
                is_reference: true 
            },
            None
        );
        
        let pop_node = graph.add_node(
            StackGraphNode::PopSymbol { 
                symbol: symbol.clone(), 
                is_definition: true 
            },
            None
        );
        
        graph.add_edge(push_node, pop_node, 0);
        
        // Test path resolution
        match graph.resolve_reference(push_node) {
            PathResolutionResult::Resolved(defs) => {
                assert_eq!(defs.len(), 1);
                assert_eq!(defs[0], pop_node);
            }
            _ => panic!("Expected resolved reference"),
        }
    }
    
    #[test]
    fn test_stack_state_operations() {
        let mut state = StackState::new();
        let symbol = Symbol::new("test".to_string());
        
        assert!(state.is_empty());
        
        state.symbol_stack.push(symbol.clone());
        assert!(!state.is_empty());
        
        let popped = state.symbol_stack.pop().unwrap();
        assert_eq!(popped, symbol);
        assert!(state.is_empty());
    }
}
