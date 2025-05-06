use crate::ruby::fqn::{
    extract_enclosing_module_or_class_fqn, extract_fqn_from_call_node, extract_ruby_fqn,
};
use crate::ruby::indexing::{compare_positions, NodeIndex};
use crate::ruby::ruby_ast::RubyMatchKind;
use crate::rules::MatchInfo;
use crate::utils::Position;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub enum TraceReason {
    ReferenceSource,
    Assignment {
        variable_name: String,
    },
    FollowValue {
        value_text: String,
    },
    MethodCall {
        receiver: Option<String>,
        method_name: String,
    },
    DefinitionFound {
        name: String,
    },
    DeadEnd(String),
    Unhandled(String),
}

#[derive(Debug, Clone)]
pub struct TraceStep {
    pub match_info: MatchInfo, // The match relevant to this step
    pub reason: TraceReason,
}

pub type TraceResult = Vec<TraceStep>;

/// Represents a fully qualified name (FQN) for a variable or method in Ruby.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Fqn {
    pub parts: Arc<Vec<String>>,
}

impl Fqn {
    /// Returns the FQN as a string, joined by '::'.
    pub fn to_string(&self) -> String {
        self.parts.join("::")
    }
}

/// Builds a map from variable name to a list of assignment matches, sorted by end position.
pub fn build_assignment_map(matches: &[MatchInfo]) -> HashMap<String, Vec<&MatchInfo>> {
    let mut assignment_map: HashMap<String, Vec<&MatchInfo>> = HashMap::new();
    for m in matches {
        if RubyMatchKind::from_rule_id(&m.rule_id) == RubyMatchKind::Assignment {
            if let Some(target_node) = m.env.get("ASSIGN_TARGET") {
                let var_name = target_node.text.clone();
                assignment_map.entry(var_name).or_default().push(m);
            }
        }
    }
    for assignments in assignment_map.values_mut() {
        assignments.sort_by(|a, b| compare_positions(&a.range.end, &b.range.end));
    }
    assignment_map
}

// --- Assignment Binary Search --- ///

/// Finds the assignment whose end position is the latest one *before* `before_pos`.
/// Assumes `assignments` is sorted by `range.end`.
pub fn binary_search_assignment<'a>(
    assignments: &'a [&'a MatchInfo],
    before_pos: &Position,
) -> Option<&'a MatchInfo> {
    // Find the index of the first assignment whose end is NOT before `before_pos`.
    let partition_index = assignments
        .partition_point(|m| compare_positions(&m.range.end, before_pos) == Ordering::Less);

    // If partition_index is 0, no assignment ends before `before_pos`.
    // Otherwise, the assignment we want is at partition_index - 1.
    if partition_index > 0 {
        assignments.get(partition_index - 1).copied()
    } else {
        None
    }
}

/// Finds the most recent assignment for a variable using binary search.
/// Assumes the map's vectors are sorted by end position.
pub fn find_assignment_before_pos<'a>(
    assignment_map: &'a HashMap<String, Vec<&'a MatchInfo>>,
    variable_name: &str,
    before_pos: &Position,
) -> Option<&'a MatchInfo> {
    assignment_map
        .get(variable_name)
        .and_then(|assignments| binary_search_assignment(assignments, before_pos))
}

/// Extracts the fully qualified name (FQN) for the *origin* of the value being assigned
/// in an assignment MatchInfo. Uses NodeIndex for faster lookups.
pub fn get_assignment_value_origin_fqn<'a>(
    node_index: &'a NodeIndex<'a>,
    assignment: &MatchInfo,
) -> Option<Fqn> {
    let value_info = assignment.env.get("ASSIGN_VALUE")?;
    let value_byte_range = value_info.byte_offset;

    let value_node_opt = node_index.get(value_byte_range);
    let value_node = value_node_opt?;

    // Try to extract FQN assuming the value is a method call
    if let Some(call_fqn_parts) = extract_fqn_from_call_node(&value_node) {
        return Some(Fqn {
            parts: Arc::new(call_fqn_parts),
        });
    }

    // --- New Check: Handle Element Reference (e.g., hash/array access) ---
    if value_node.kind() == "element_reference" {
        if let Some(object_node) = value_node.field("object") {
            // If the base of the access is a simple identifier or constant (like `SERVICES`)
            if object_node.kind() == "identifier" || object_node.kind() == "constant" {
                // Use the new helper to get only the module/class scope
                let fqn_nodes = extract_enclosing_module_or_class_fqn(&object_node);
                if !fqn_nodes.is_empty() {
                    return Some(Fqn {
                        parts: Arc::new(fqn_nodes.iter().map(|n| n.text().to_string()).collect()),
                    });
                } else {
                    // Fallback if scope extraction fails: just use the object's name
                    return Some(Fqn {
                        parts: Arc::new(vec![object_node.text().to_string()]),
                    });
                }
            }
            // Potentially handle more complex objects later (e.g., nested calls `foo.bar[:baz]`)
        }
    }
    // --- End New Check ---

    // Fallback: If value is not a direct call node or recognized element reference,
    // try getting the FQN of the variable being assigned *to* using the original logic.
    let target_info = assignment.env.get("ASSIGN_TARGET")?;
    let target_byte_range = target_info.byte_offset;
    let target_node_opt = node_index.get(target_byte_range);

    let target_node = target_node_opt?;
    let target_fqn_nodes = extract_ruby_fqn(&target_node);

    if target_fqn_nodes.is_empty() {
        // Further fallback: just use the variable name text from the match environment
        Some(Fqn {
            parts: Arc::new(vec![target_info.text.clone()]),
        })
    } else {
        Some(Fqn {
            parts: Arc::new(
                target_fqn_nodes
                    .iter()
                    .map(|n| n.text().to_string())
                    .collect(),
            ),
        })
    }
}

impl TraceStep {
    /// If this TraceStep is an assignment, attempt to extract the FQN of the assigned value's origin using the NodeIndex.
    pub fn get_assignment_fqn(&self, node_index: &NodeIndex) -> Option<Fqn> {
        match &self.reason {
            TraceReason::Assignment { .. } => {
                get_assignment_value_origin_fqn(node_index, &self.match_info)
            }
            _ => None,
        }
    }
}
