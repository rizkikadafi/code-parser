use ast_grep_core::{Doc, Node};
use ast_grep_language::{Language, SupportLang};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Chunk {
    pub file_path: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub start_row: usize,
    pub end_row: usize,
}

impl Chunk {
    pub fn content<'a>(&self, source_code: &'a str) -> &'a str {
        &source_code[self.start_byte..self.end_byte]
    }
}

#[derive(Debug, Clone)]
pub struct SplitPoint {
    position: usize,
    row: usize,
}

#[derive(Debug)]
pub enum ChunkError {
    ParseError(String),
    IoError(std::io::Error),
    NoSuitableSplitPoints,
    ParseFailed,
    UnsupportedLanguage(String),
}

impl From<std::io::Error> for ChunkError {
    fn from(error: std::io::Error) -> Self {
        ChunkError::IoError(error)
    }
}

impl std::fmt::Display for ChunkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChunkError::ParseError(e) => write!(f, "Parse error: {}", e),
            ChunkError::IoError(e) => write!(f, "IO error: {}", e),
            ChunkError::NoSuitableSplitPoints => {
                write!(
                    f,
                    "No suitable split points found for code chunk exceeding max size"
                )
            }
            ChunkError::ParseFailed => write!(f, "Failed to parse source code"),
            ChunkError::UnsupportedLanguage(lang) => write!(f, "Unsupported language: {}", lang),
        }
    }
}

impl std::error::Error for ChunkError {}

pub struct CodeChunker {
    max_chunk_size: usize,
}

impl CodeChunker {
    pub fn new(max_chunk_size: usize) -> Self {
        Self { max_chunk_size }
    }

    pub fn chunk_file(&self, file_path: &str) -> Result<Vec<Chunk>, ChunkError> {
        let source_code = fs::read_to_string(file_path)?;
        self.chunk_string(&source_code, file_path)
    }

    pub fn chunk_string(
        &self,
        source_code: &str,
        file_path: &str,
    ) -> Result<Vec<Chunk>, ChunkError> {
        if source_code.is_empty() {
            return Ok(vec![]);
        }

        let path = Path::new(file_path);
        let supported_lang = SupportLang::from_path(path)
            .ok_or_else(|| ChunkError::UnsupportedLanguage(file_path.to_string()))?;

        let ast_grep = supported_lang.ast_grep(source_code);
        let root = ast_grep.root();

        self.chunk_ast_grep(root, source_code, file_path)
    }

    fn chunk_ast_grep<D>(
        &self,
        root: Node<D>,
        source_code: &str,
        file_path: &str,
    ) -> Result<Vec<Chunk>, ChunkError>
    where
        D: Doc,
    {
        let split_points = self.find_split_points_ast_grep(&root);

        let mut chunks = Vec::new();
        let mut start_split = SplitPoint {
            position: 0,
            row: 1,
        };
        let mut last_split = SplitPoint {
            position: 0,
            row: 1,
        };

        for split in split_points {
            let chunk_size = split.position - start_split.position;

            if chunk_size > self.max_chunk_size {
                if start_split.position == last_split.position {
                    return Err(ChunkError::NoSuitableSplitPoints);
                }

                let chunk = Chunk {
                    file_path: file_path.to_string(),
                    start_byte: start_split.position,
                    end_byte: last_split.position,
                    start_row: start_split.row,
                    end_row: last_split.row,
                };

                chunks.push(chunk);

                start_split = last_split;
            }

            last_split = split;
        }

        if start_split.position < source_code.len() {
            let chunk_size = source_code.len() - start_split.position;
            if chunk_size > self.max_chunk_size {
                return Err(ChunkError::NoSuitableSplitPoints);
            }

            let last_chunk = Chunk {
                file_path: file_path.to_string(),
                start_byte: start_split.position,
                end_byte: source_code.len(),
                start_row: start_split.row,
                end_row: root.end_pos().line(),
            };

            chunks.push(last_chunk);
        }

        Ok(chunks)
    }

    fn find_split_points_ast_grep<D>(&self, root: &Node<D>) -> Vec<SplitPoint>
    where
        D: Doc,
    {
        let mut split_points = Vec::new();

        for node in root.dfs() {
            let node_kind = node.kind();
            let kind_str = &*node_kind;

            match kind_str {
                // Top-level declarations
                "function_declaration"
                | "method_declaration"
                | "class_declaration"
                | "module_declaration"
                | "struct_type_declaration"
                | "interface_declaration"
                | "function_item"
                | "struct_item"
                | "impl_item"
                | "trait_item"
                | "enum_item"
                | "mod_item"
                | "type_item"
                | "const_item"
                | "static_item"
                | "function_definition"
                | "class_definition"
                | "method_definition"
                | "function"
                | "class"
                | "method"
                | "interface"
                | "namespace"
                | "module" => {
                    split_points.push(SplitPoint {
                        position: node.range().start,
                        row: node.start_pos().line(),
                    });
                    split_points.push(SplitPoint {
                        position: node.range().end,
                        row: node.end_pos().line(),
                    });
                }

                // Import/require statements
                "import_declaration" | "import_statement" | "require_statement"
                | "use_declaration" | "extern_crate_item" | "import" | "include" => {
                    // Good to split after imports section
                    split_points.push(SplitPoint {
                        position: node.range().end,
                        row: node.end_pos().line(),
                    });
                }

                // Variable and constant declarations
                "var_declaration"
                | "const_declaration"
                | "variable_declaration"
                | "let_declaration"
                | "variable_declarator" => {
                    split_points.push(SplitPoint {
                        position: node.range().end,
                        row: node.end_pos().line(),
                    });
                }

                // Control flow statements
                "if_statement" | "for_statement" | "while_statement" | "switch_statement"
                | "case_statement" | "do_statement" | "begin_block" | "if_expression"
                | "while_expression" | "for_expression" | "loop_expression"
                | "match_expression" | "try_statement" | "with_statement" | "foreach_statement" => {
                    split_points.push(SplitPoint {
                        position: node.range().end,
                        row: node.end_pos().line(),
                    });
                }

                // Comments often indicate logical breaks
                "comment" | "line_comment" | "block_comment" => {
                    split_points.push(SplitPoint {
                        position: node.range().start,
                        row: node.start_pos().line(),
                    });
                }

                // Basic statements
                "expression_statement" | "assignment_expression" | "return_statement" => {
                    split_points.push(SplitPoint {
                        position: node.range().end,
                        row: node.end_pos().line(),
                    });
                }

                _ => {
                    // Ignore anything else
                }
            }
        }

        split_points.sort_by_key(|sp| sp.position);

        split_points
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_CHUNK_SIZE: usize = 50;

    fn create_code_chunker() -> CodeChunker {
        CodeChunker {
            max_chunk_size: TEST_CHUNK_SIZE,
        }
    }

    fn assert_chunk_success(result: Result<Vec<Chunk>, ChunkError>, source_code: &str) {
        let chunks: Vec<Chunk> = match result {
            Ok(c) => c,
            Err(e) => {
                panic!("e = {}", e);
            }
        };

        assert!(!chunks.is_empty());

        let mut reconstructed = String::from("");

        for chunk in chunks {
            let content = chunk.content(source_code);
            assert!(
                (chunk.end_byte - chunk.start_byte) <= TEST_CHUNK_SIZE,
                "start_byte = {}, end_byte = {}, content = {}",
                chunk.start_byte,
                chunk.end_byte,
                content
            );

            reconstructed.push_str(content);
        }

        assert_eq!(reconstructed, source_code);
    }

    #[test]
    fn test_chunk_file_error() {
        let chunker = create_code_chunker();
        let result = chunker.chunk_file("does not exist");
        match result {
            Ok(..) => panic!("expected an error"),
            Err(e) => assert!(matches!(e, ChunkError::IoError(..))),
        }
    }

    #[test]
    fn test_chunk_string_too_large_chunk() {
        // Once we have a size-based chunker, we will be able to use that to break too large chunks
        let chunker = create_code_chunker();
        let source_code =
            "fn main() {\n    println!(\"Hell".to_owned() + &"o".repeat(100) + "\");\n}";
        let file_path = "large.rs";

        let result = chunker.chunk_string(&source_code, file_path);
        match result {
            Ok(..) => panic!("expected an error"),
            Err(e) => assert!(matches!(e, ChunkError::NoSuitableSplitPoints)),
        }
    }
    #[test]
    fn test_chunk_string_rust() {
        let chunker = create_code_chunker();
        let source_code = r#"
fn main() {
    println!("Hello, world!");
}
"#;
        let file_path = "main.rs";

        let result = chunker.chunk_string(source_code, file_path);
        assert_chunk_success(result, source_code);
    }

    #[test]
    fn test_chunk_string_ruby() {
        let chunker = create_code_chunker();
        let source_code = r#"
module Thing
  class Foo
    def bar
      puts("Hello, world!")
    end
  end
end
"#;
        let file_path = "main.rb";

        let result = chunker.chunk_string(source_code, file_path);
        assert_chunk_success(result, source_code);
    }

    #[test]
    fn test_chunk_string_python() {
        let chunker = create_code_chunker();
        let source_code = r#"
def main():
    print("Hello, World!")

if __name__ == "__main__":
    main()
"#;
        let file_path = "main.py";

        let result = chunker.chunk_string(source_code, file_path);
        assert_chunk_success(result, source_code);
    }
}
