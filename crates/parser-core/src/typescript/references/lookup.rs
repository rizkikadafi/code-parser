use crate::typescript::types::HasRange;
use crate::utils::Range;
use rust_lapper::{Interval, Lapper};

pub struct ByteRangeSpatialIndex<T: HasRange + Clone + Eq + Send + Sync> {
    lapper: Lapper<u64, T>,
}

impl<T: HasRange + Clone + Eq + Send + Sync> ByteRangeSpatialIndex<T> {
    pub fn new(items: Vec<(Range, T)>) -> Self {
        let intervals: Vec<Interval<u64, T>> = items
            .into_iter()
            .map(|(range, symbol)| Interval {
                start: range.byte_offset.0 as u64,
                stop: range.byte_offset.1 as u64,
                val: symbol,
            })
            .collect();

        Self {
            lapper: Lapper::new(intervals),
        }
    }

    // Find the nearest symbol that contains the given range
    pub fn find_containing(&self, start: u64, end: u64) -> Option<&T> {
        self.lapper
            .find(start, end)
            .map(|interval| &interval.val)
            .find(|item| {
                let item_range = item.range();
                // The item contains the given range if:
                // 1. It's not the same range (to avoid self-containment)
                // 2. The item starts before or at the given start
                // 3. The item ends after or at the given end
                !(item_range.byte_offset.0 == start as usize
                    && item_range.byte_offset.1 == end as usize)
                    && item_range.byte_offset.0 <= start as usize
                    && item_range.byte_offset.1 >= end as usize
            })
    }

    // Find all symbols contained within a given range
    pub fn find_contained(&self, start: u64, end: u64) -> Vec<&T> {
        self.lapper
            .find(start, end)
            .map(|interval| &interval.val)
            .filter(|item| {
                let item_range = item.range();
                !(item_range.byte_offset.0 == start as usize
                    && item_range.byte_offset.1 == end as usize)
            })
            .collect()
    }

    // Find all symbols that contain the given range
    pub fn find_all_containing(&self, start: u64, end: u64) -> Vec<&T> {
        self.lapper
            .find(start, end)
            .map(|interval| &interval.val)
            .filter(|item| {
                let item_range = item.range();
                let item_start = item_range.byte_offset.0 as u64;
                let item_end = item_range.byte_offset.1 as u64;

                // The item contains the given range if:
                // 1. It's not the exact same range (to avoid self-containment)
                // 2. The item starts before or at the given start
                // 3. The item ends after or at the given end
                // 4. The item is strictly larger (not equal in both start and end)
                !(item_start == start && item_end == end) && item_start <= start && item_end >= end
            })
            .collect()
    }

    // Find the most immediate parent (smallest containing symbol)
    pub fn find_immediate_parent(&self, start: u64, end: u64) -> Option<&T> {
        self.find_all_containing(start, end)
            .into_iter()
            .min_by_key(|item| {
                let range = item.range();
                range.byte_offset.1 - range.byte_offset.0
            })
    }

    pub fn find_immediate_children(&self, start: u64, end: u64) -> Vec<&T> {
        self.lapper
            .find(start, end)
            .map(|interval| &interval.val)
            .filter(|item| {
                let item_range = item.range();
                let item_start = item_range.byte_offset.0 as u64;
                let item_end = item_range.byte_offset.1 as u64;

                // Item must be contained within the given range (not equal)
                item_start >= start && item_end <= end && !(item_start == start && item_end == end)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typescript::types::HasRange;
    use crate::utils::{Position, Range};

    #[derive(Clone, Eq, PartialEq)]
    struct TestItem {
        range: Range,
        name: String,
    }

    impl HasRange for TestItem {
        fn range(&self) -> Range {
            self.range
        }
    }

    fn make_range(start: u64, end: u64) -> Range {
        Range {
            start: Position { line: 0, column: 0 },
            end: Position { line: 0, column: 0 },
            byte_offset: (start as usize, end as usize),
        }
    }

    #[test]
    fn test_find_immediate_children() {
        let index = ByteRangeSpatialIndex::new(vec![
            (
                make_range(0, 100),
                TestItem {
                    range: make_range(0, 100),
                    name: "parent".to_string(),
                },
            ),
            (
                make_range(10, 30),
                TestItem {
                    range: make_range(10, 30),
                    name: "child1".to_string(),
                },
            ),
            (
                make_range(40, 60),
                TestItem {
                    range: make_range(40, 60),
                    name: "child2".to_string(),
                },
            ),
            (
                make_range(70, 90),
                TestItem {
                    range: make_range(70, 90),
                    name: "child3".to_string(),
                },
            ),
        ]);

        // Find children within the parent range
        let children = index.find_immediate_children(0, 100);
        assert_eq!(children.len(), 3);
        let names: Vec<&str> = children.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"child1"));
        assert!(names.contains(&"child2"));
        assert!(names.contains(&"child3"));

        // Find children within a smaller range
        let children = index.find_immediate_children(5, 35);
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].name, "child1");

        // No children when range is too small
        let children = index.find_immediate_children(15, 25);
        assert_eq!(children.len(), 0);
    }
}
