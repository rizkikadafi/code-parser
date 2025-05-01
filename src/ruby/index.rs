use crate::rules::{MatchInfo, Position, Range};
use ast_grep_core::{AstGrep, Node, StrDoc};
use ast_grep_language::SupportLang;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::cell::RefCell;
use crate::ruby::assignment_tracer::Fqn;
use crate::ruby::ruby_ast::RubyMatchKind;

/// Helper function to compare two Positions.
/// Copied from assignment_tracer.rs - consider centralizing or re-exporting.
pub fn compare_positions(p1: &Position, p2: &Position) -> Ordering {
    p1.line
        .cmp(&p2.line)
        .then_with(|| p1.column.cmp(&p2.column))
}

/// Checks if a Position is within a Range.
/// Copied from assignment_tracer.rs - consider centralizing.
fn is_pos_in_range(pos: &Position, range: &Range) -> bool {
    let starts_before_or_eq = compare_positions(&range.start, pos) != Ordering::Greater;
    let ends_after_or_eq = compare_positions(&range.end, pos) != Ordering::Less;
    starts_before_or_eq && ends_after_or_eq
}

// --- AST Node Index --- ///

pub type ByteRange = (usize, usize);

/// Provides fast O(1) lookup of AST nodes by their byte range.
pub struct NodeIndex<'a>(HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>);

impl<'a> NodeIndex<'a> {
    /// Builds the index by performing a single DFS traversal of the AST.
    pub fn build(ast: &'a AstGrep<StrDoc<SupportLang>>) -> Self {
        let mut map = HashMap::new();
        for node in ast.root().dfs() {
            map.insert((node.range().start, node.range().end), node);
        }
        Self(map)
    }

    /// Gets a node by its exact byte range.
    #[inline]
    pub fn get(&self, range: ByteRange) -> Option<Node<'a, StrDoc<SupportLang>>> {
        self.0.get(&range).cloned()
    }
}

// --- Line-Based Match Index --- ///

/// Organizes matches by the lines they span for faster positional lookups.
pub struct LineMatchIndex<'a> {
    // Index: line number -> Vec of matches that include this line
    line_to_matches: Vec<Vec<&'a MatchInfo>>,
}

impl<'a> LineMatchIndex<'a> {
    /// Builds the index by iterating through matches once.
    pub fn build(matches: &'a [MatchInfo], total_lines: usize) -> Self {
        let mut line_to_matches: Vec<Vec<&'a MatchInfo>> = vec![Vec::new(); total_lines + 1]; // +1 for 1-based lines

        for m in matches {
            // Iterate through the lines this match spans (inclusive)
            for line in m.range.start.line..=m.range.end.line {
                if let Some(line_vec) = line_to_matches.get_mut(line) {
                    line_vec.push(m);
                }
                // Silently ignore matches reporting lines outside the file bounds
            }
        }
        Self { line_to_matches }
    }

    /// Finds the most specific (narrowest range) match containing the target position.
    /// Searches only matches overlapping the target position's line.
    pub fn find_most_specific(&self, target_pos: &Position) -> Option<&'a MatchInfo> {
        let target_line = target_pos.line;
        self.line_to_matches
            .get(target_line)? // Get matches on the target line
            .iter()
            .filter(|m| is_pos_in_range(target_pos, &m.range)) // Filter by exact range inclusion
            .min_by_key(|m| { // Find the smallest range
                let line_diff = m.range.end.line - m.range.start.line;
                let col_diff = if line_diff == 0 {
                    m.range.end.column.saturating_sub(m.range.start.column) // Use saturating_sub
                } else {
                    usize::MAX
                };
                (line_diff, col_diff)
            })
            .copied() // Dereference the & &'a MatchInfo
    }
}

// --- Assignment Binary Search --- ///

/// Finds the assignment whose end position is the latest one *before* `before_pos`.
/// Assumes `assignments` is sorted by `range.end`.
pub fn binary_search_assignment<'a>(
    assignments: &'a [&'a MatchInfo],
    before_pos: &Position,
) -> Option<&'a MatchInfo> {
    // Find the index of the first assignment whose end is NOT before `before_pos`.
    let partition_index = assignments.partition_point(|m| {
        compare_positions(&m.range.end, before_pos) == Ordering::Less
    });

    // If partition_index is 0, no assignment ends before `before_pos`.
    // Otherwise, the assignment we want is at partition_index - 1.
    if partition_index > 0 {
        assignments.get(partition_index - 1).copied()
    } else {
        None
    }
}

// --- Data Flow Graph --- ///

/// Represents a node in the data flow graph, typically corresponding to a MatchInfo.
pub type GraphNodeIndex = usize;

/// Represents the data flow relationship between matches.
pub struct FlowGraph<'a> {
    /// Maps the byte range of a match's *primary* node (e.g., the reference itself, the assignment target)
    /// to its index in the graph's node list.
    match_location_to_node_index: HashMap<ByteRange, GraphNodeIndex>,
    /// The original matches, indexed according to the graph.
    /// node_data[i] corresponds to the match for graph node index i.
    node_data: Vec<&'a MatchInfo>,
    /// Adjacency list: `edges[i]` contains the indices of nodes that node `i` flows into.
    /// (e.g., Reference node might flow into its Assignment node).
    edges: Vec<Vec<GraphNodeIndex>>,
    /// Cache for computed FQNs, especially for assignment origins.
    /// Indexed by GraphNodeIndex.
    fqn_cache: RefCell<Vec<Option<Fqn>>>,
    /// Provides AST node lookups by byte range.
    node_index: &'a NodeIndex<'a>,
}

impl<'a> FlowGraph<'a> {
    /// Builds the data flow graph and associated indices.
    pub fn build(
        matches: &'a [MatchInfo],
        assignment_map: &HashMap<String, Vec<&'a MatchInfo>>,
        line_index: &'a LineMatchIndex<'a>,
        node_index: &'a NodeIndex<'a>,
    ) -> Self {
        let num_nodes = matches.len();
        let mut graph = Self {
            match_location_to_node_index: HashMap::with_capacity(num_nodes),
            node_data: Vec::with_capacity(num_nodes),
            edges: vec![vec![]; num_nodes],
            fqn_cache: RefCell::new(vec![None; num_nodes]),
            node_index,
        };

        // First pass: Populate node_data and the location map
        for (i, m) in matches.iter().enumerate() {
            graph.node_data.push(m);
            // Use the primary range of the match for indexing
            graph.match_location_to_node_index.insert(m.range.byte_offset, i);
        }

        // Second pass: Build edges
        for i in 0..num_nodes {
            let current_match = graph.node_data[i];
            let kind = RubyMatchKind::from_rule_id(&current_match.rule_id);

            match kind {
                RubyMatchKind::Reference => {
                    // Edge: Reference -> Assignment
                    let (var_name_opt, before_pos) = 
                        if let Some(receiver_node) = current_match.env.get("RECEIVER") {
                            (Some(receiver_node.text.clone()), &current_match.range.start)
                        } else if let Some(var_node) = current_match.env.get("VAR_REF") {
                            (Some(var_node.text.clone()), &current_match.range.start)
                        } else {
                            (None, &current_match.range.start)
                        };
                    
                    if let Some(var_name) = var_name_opt {
                         if let Some(assignment_match) = find_assignment_before_pos(assignment_map, &var_name, before_pos) {
                             if let Some(&target_node_index) = graph.match_location_to_node_index.get(&assignment_match.range.byte_offset) {
                                graph.edges[i].push(target_node_index);
                             }
                         }
                    }
                    // TODO: Handle edge for Call -> Receiver Assignment ?
                }
                RubyMatchKind::Assignment => {
                    // Edge: Assignment -> Value Match
                    if let Some(value_info) = current_match.env.get("ASSIGN_VALUE") {
                        let value_start_pos = Position {
                            line: value_info.range.0,
                            column: value_info.range.1,
                        };
                        if let Some(value_match) = line_index.find_most_specific(&value_start_pos) {
                            if let Some(&target_node_index) = graph.match_location_to_node_index.get(&value_match.range.byte_offset) {
                                graph.edges[i].push(target_node_index);
                            }
                        }
                    }
                }
                 // Other kinds (Definition, Other) generally don't have outgoing flow edges in this simple model
                _ => {}
            }
        }

        graph
    }

    /// Gets the MatchInfo for a given graph node index.
    #[inline]
    pub fn get_match_info(&self, index: GraphNodeIndex) -> Option<&'a MatchInfo> {
        self.node_data.get(index).copied()
    }
    
    /// Gets the graph node index corresponding to a match's byte range.
    #[inline]
    pub fn get_node_index_for_match(&self, match_info: &MatchInfo) -> Option<GraphNodeIndex> {
        self.match_location_to_node_index.get(&match_info.range.byte_offset).copied()
    }

    /// Gets the outgoing edges for a given node index.
    #[inline]
    pub fn get_edges(&self, index: GraphNodeIndex) -> Option<&[GraphNodeIndex]> {
        self.edges.get(index).map(|v| v.as_slice())
    }
    
    /// Computes or retrieves the cached FQN for an assignment node.
    pub fn get_cached_assignment_fqn(&self, assignment_node_index: GraphNodeIndex) -> Option<Fqn> {
        let mut cache = self.fqn_cache.borrow_mut();
        if let Some(cached) = cache.get(assignment_node_index).and_then(|o| o.as_ref()) {
            return Some(cached.clone()); // Clone the cached FQN (Arc clone is cheap)
        }

        // Not in cache, compute it
        let fqn = self.get_match_info(assignment_node_index)
            .and_then(|assignment_match| {
                // Use the internal node_index reference held by the graph
                get_assignment_value_origin_fqn(self.node_index, assignment_match)
            });

        // Store in cache before returning
        if let Some(fqn_ref) = fqn.as_ref() {
            if let Some(cache_slot) = cache.get_mut(assignment_node_index) {
                *cache_slot = Some(fqn_ref.clone());
            }
        }
        
        fqn
    }
}

// Need to move get_assignment_value_origin_fqn and find_assignment_before_pos
// potentially out of assignment_tracer.rs if they are only needed for graph building
// Or make them public temporarily.
use crate::ruby::assignment_tracer::{get_assignment_value_origin_fqn, find_assignment_before_pos}; 