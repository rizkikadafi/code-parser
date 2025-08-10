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
}

// Your main spatial data structure
// pub type SpatialIndex = HashMap<String, ByteRangeSpatialIndex>; // path -> spatial index

