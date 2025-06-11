use crate::utils::{Position, Range};
use ast_grep_core::Node;
use ast_grep_language::SupportLang;
use ast_grep_core::tree_sitter::StrDoc;
use std::cmp::Ordering;
use std::collections::HashMap;

// Import ByteRange type alias

/// Helper function to compare two Positions.
/// Copied from assignment_tracer.rs - consider centralizing or re-exporting.
pub fn compare_positions(p1: &Position, p2: &Position) -> Ordering {
    p1.line
        .cmp(&p2.line)
        .then_with(|| p1.column.cmp(&p2.column))
}

/// Checks if a Position is within a Range.
/// Copied from assignment_tracer.rs - consider centralizing.
pub fn is_pos_in_range(pos: &Position, range: &Range) -> bool {
    let starts_before_or_eq = compare_positions(&range.start, pos) != Ordering::Greater;
    let ends_after_or_eq = compare_positions(&range.end, pos) != Ordering::Less;
    starts_before_or_eq && ends_after_or_eq
}

// --- AST Node Index --- ///

pub type ByteRange = (usize, usize);

/// Provides fast O(1) lookup of AST nodes by their byte range.
/// Constructed from a reference to a pre-built HashMap.
#[derive(Clone, Copy)]
pub struct NodeIndex<'a>(pub &'a HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>);

impl<'a> NodeIndex<'a> {
    /// Creates a new NodeIndex view over a pre-populated map reference.
    pub fn new_ref(map: &'a HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>) -> Self {
        Self(map)
    }

    /// Gets a node by its exact byte range.
    #[inline]
    pub fn get(&self, range: ByteRange) -> Option<Node<'a, StrDoc<SupportLang>>> {
        // Access map via self.0
        self.0.get(&range).cloned()
    }
}
