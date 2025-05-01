use crate::rules::{MatchInfo, Position, Range};
use ast_grep_core::{AstGrep, Node, StrDoc};
use ast_grep_language::SupportLang;
use std::cmp::Ordering;
use std::collections::HashMap;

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