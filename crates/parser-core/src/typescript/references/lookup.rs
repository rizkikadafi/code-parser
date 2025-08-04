use crate::typescript::types::TypeScriptSymbol;
use crate::utils::Range;
use rust_lapper::{Interval, Lapper};

pub struct ByteRangeSpatialIndex {
    lapper: Lapper<u64, TypeScriptSymbol>,
}

impl ByteRangeSpatialIndex {
    pub fn new(symbols: Vec<(Range, TypeScriptSymbol)>) -> Self {
        let intervals: Vec<Interval<u64, TypeScriptSymbol>> = symbols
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
    pub fn find_containing(&self, start: u64, end: u64) -> Option<&TypeScriptSymbol> {
        self.lapper
            .find(start, end)
            .map(|interval| &interval.val)
            .find(|symbol| {
                !(symbol.range().byte_offset.0 == start as usize
                    && symbol.range().byte_offset.1 == end as usize)
            })
    }

    // Find all symbols contained within a given range
    pub fn find_contained(&self, start: u64, end: u64) -> Vec<&TypeScriptSymbol> {
        self.lapper
            .find(start, end)
            // .filter(|interval| interval.start >= start && interval.stop <= end)
            .map(|interval| &interval.val)
            .collect()
    }
}

// Your main spatial data structure
// pub type SpatialIndex = HashMap<String, ByteRangeSpatialIndex>; // path -> spatial index
