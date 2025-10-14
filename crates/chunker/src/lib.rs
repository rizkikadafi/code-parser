//! # Chunker
//!
//! A crate for intelligently chunking source code into semantic segments.
pub mod size_chunker;
pub mod sizers;
pub mod split_code_chunker;
pub mod types;

pub use size_chunker::SizeChunker;
pub use split_code_chunker::SplitCodeChunker;
pub use types::{Chunk, ChunkError, File, FileChunker, byte_to_line_number};
