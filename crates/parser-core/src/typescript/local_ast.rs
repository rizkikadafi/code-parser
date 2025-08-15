use crate::utils::{Range, node_to_range};
use ast_grep_core::AstGrep;
use ast_grep_core::Node;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;
use std::collections::VecDeque;
use std::rc::Rc;

/// A local copy of AST node data to avoid expensive tree traversal operations
#[derive(Clone)]
pub struct LocalAstNode<'a> {
    /// Node kind (reference-counted string)
    pub kind: Rc<str>,
    /// Byte range of this node (used for lazy text access)
    pub range: Range,
    /// Indices of child nodes in the LocalAst nodes vector
    pub children_indices: Vec<usize>,
    /// Index of parent node (None for root)
    pub parent_index: Option<usize>,
    /// Original node
    pub node: Node<'a, StrDoc<SupportLang>>,
}

impl<'a> LocalAstNode<'a> {
    pub fn new(
        kind: Rc<str>,
        range: Range,
        parent_index: Option<usize>,
        node: Node<'a, StrDoc<SupportLang>>,
    ) -> Self {
        Self {
            kind,
            range,
            children_indices: Vec::new(),
            parent_index,
            node,
        }
    }
}

/// Local AST representation optimized for fast access patterns
#[derive(Clone)]
pub struct LocalAst<'a> {
    /// All nodes stored in a flat vector
    pub nodes: Vec<LocalAstNode<'a>>,
    /// Root node index
    pub root_index: usize,
    /// Mapping from byte ranges to node indices for fast lookup
    pub range_to_node: FxHashMap<Range, usize>,
    /// Source text for lazy text access
    pub source_text: String,
    /// String interner for kinds
    pub kind_interner: FxHashMap<String, Rc<str>>,
}

impl<'a> LocalAst<'a> {
    /// Create a new LocalAst from an AstGrep AST
    pub fn from_ast_grep(ast: &'a AstGrep<StrDoc<SupportLang>>) -> Self {
        let mut nodes = Vec::new();
        let mut range_to_node = FxHashMap::default();

        // Store source text once for lazy access
        let source_text = ast.root().text().to_string();

        // Use BFS to build the local AST
        let mut queue = VecDeque::new();
        let root = ast.root();
        let root_range = node_to_range(&root);

        // Create string interner for kinds
        let mut kind_interner = FxHashMap::default();
        
        // Intern root kind
        let root_kind = Self::intern_kind(&mut kind_interner, &root.kind());
        
        // Create root node
        let root_node = LocalAstNode::new(root_kind, root_range, None, root.clone());

        nodes.push(root_node);
        range_to_node.insert(root_range, 0);
        queue.push_back((root.clone(), 0)); // (original_node, local_index)

        while let Some((node, node_index)) = queue.pop_front() {
            let mut child_indices = Vec::new();

            // Process all children
            for child in node.children() {
                let child_range = node_to_range(&child);
                let child_index = nodes.len();
                
                // Intern child kind
                let child_kind = Self::intern_kind(&mut kind_interner, &child.kind());

                let child_node = LocalAstNode::new(
                    child_kind,
                    child_range,
                    Some(node_index),
                    child.clone(),
                );

                nodes.push(child_node);
                range_to_node.insert(child_range, child_index);
                child_indices.push(child_index);
                queue.push_back((child.clone(), child_index));
            }

            // Update parent's children indices
            nodes[node_index].children_indices = child_indices;
        }

        Self {
            nodes,
            root_index: 0,
            range_to_node,
            source_text,
            kind_interner,
        }
    }

    pub fn count_nodes(&self) -> usize {
        self.nodes.len()
    }

    /// Intern a string kind using Rc<str> for automatic cleanup
    fn intern_kind(interner: &mut FxHashMap<String, Rc<str>>, kind: &str) -> Rc<str> {
        if let Some(interned) = interner.get(kind) {
            Rc::clone(interned)
        } else {
            let rc_str: Rc<str> = kind.to_string().into();
            interner.insert(kind.to_string(), Rc::clone(&rc_str));
            rc_str
        }
    }

    /// Get the root node
    pub fn root(&self) -> LocalAstNodeRef<'a, '_> {
        LocalAstNodeRef {
            ast: self,
            index: self.root_index,
        }
    }

    /// Get a node by its index
    pub fn get_node(&self, index: usize) -> Option<LocalAstNodeRef<'a, '_>> {
        if index < self.nodes.len() {
            Some(LocalAstNodeRef { ast: self, index })
        } else {
            None
        }
    }

    /// Find node by range
    pub fn find_node_by_range(&self, range: &Range) -> Option<LocalAstNodeRef<'a, '_>> {
        self.range_to_node
            .get(range)
            .and_then(|&index| self.get_node(index))
    }
}

/// Reference to a node in the local AST - similar to ast_grep's Node
#[derive(Clone, Copy)]
pub struct LocalAstNodeRef<'a, 'b> {
    // 'a: lifetime tied to underlying parsed data inside LocalAst
    // 'b: lifetime of the borrow of the LocalAst instance
    ast: &'b LocalAst<'a>,
    index: usize,
}

impl<'a, 'b> LocalAstNodeRef<'a, 'b> {
    /// Get the node's kind
    pub fn kind(&self) -> &str {
        &self.ast.nodes[self.index].kind
    }

    /// Get the node's text content (lazy loaded from source)
    pub fn text(&self) -> &str {
        let range = &self.ast.nodes[self.index].range;
        &self.ast.source_text[range.byte_offset.0..range.byte_offset.1]
    }

    /// Get the node's byte range
    pub fn range(&self) -> Range {
        self.ast.nodes[self.index].range
    }

    /// Get all children of this node
    pub fn children(&self) -> LocalAstChildrenIterator<'a, 'b> {
        LocalAstChildrenIterator {
            ast: self.ast,
            indices: &self.ast.nodes[self.index].children_indices,
            current: 0,
        }
    }

    /// Get parent node
    pub fn parent(&self) -> Option<LocalAstNodeRef<'a, 'b>> {
        self.ast.nodes[self.index]
            .parent_index
            .map(|index| LocalAstNodeRef {
                ast: self.ast,
                index,
            })
    }

    /// Get a named field
    pub fn field(&self, name: &str) -> Option<LocalAstNodeRef<'a, 'b>> {
        self.ast.nodes[self.index]
            .node
            .field(name)
            .map(|field_node| {
                let field_range = node_to_range(&field_node);
                LocalAstNodeRef {
                    ast: self.ast,
                    index: *self.ast.range_to_node.get(&field_range).unwrap(),
                }
            })
    }

    /// Depth-first search iterator
    pub fn dfs(&self) -> LocalAstDfsIterator<'a, 'b> {
        LocalAstDfsIterator::new(self.ast, self.index)
    }
}

/// DFS iterator for LocalAst
pub struct LocalAstDfsIterator<'a, 'b> {
    ast: &'b LocalAst<'a>,
    stack: Vec<usize>,
}

impl<'a, 'b> LocalAstDfsIterator<'a, 'b> {
    fn new(ast: &'b LocalAst<'a>, root_index: usize) -> Self {
        Self {
            ast,
            stack: vec![root_index],
        }
    }
}

impl<'a, 'b> Iterator for LocalAstDfsIterator<'a, 'b> {
    type Item = LocalAstNodeRef<'a, 'b>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(index) = self.stack.pop() {
            // Add children to stack in reverse order for left-to-right traversal
            let children_indices = &self.ast.nodes[index].children_indices;
            for &child_index in children_indices.iter().rev() {
                self.stack.push(child_index);
            }

            Some(LocalAstNodeRef {
                ast: self.ast,
                index,
            })
        } else {
            None
        }
    }
}

/// Iterator for LocalAst children
pub struct LocalAstChildrenIterator<'a, 'b> {
    ast: &'b LocalAst<'a>,
    indices: &'b Vec<usize>,
    current: usize,
}

impl<'a, 'b> Iterator for LocalAstChildrenIterator<'a, 'b> {
    type Item = LocalAstNodeRef<'a, 'b>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.current < self.indices.len() {
            let index = self.indices[self.current];
            self.current += 1;
            Some(LocalAstNodeRef {
                ast: self.ast,
                index,
            })
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};

    #[test]
    fn test_local_ast_basic_functionality() {
        let code = r#"
        function hello(name: string) {
            return `Hello, ${name}!`;
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let local_ast = LocalAst::from_ast_grep(&parse_result.ast);

        let root = local_ast.root();
        assert_eq!(root.kind(), "program");

        // Test that we can traverse children
        let children: Vec<_> = root.children().collect();
        assert!(!children.is_empty());

        // Test DFS traversal
        let dfs_nodes: Vec<_> = root.dfs().collect();
        assert!(!dfs_nodes.is_empty());

        // Verify first few nodes are what we expect
        assert_eq!(dfs_nodes[0].kind(), "program");
    }

    #[test]
    fn test_local_ast_fields() {
        let code = r#"
        function greet(name: string): string {
            return "Hello";
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let local_ast = LocalAst::from_ast_grep(&parse_result.ast);

        // Find function declaration
        for node in local_ast.root().dfs() {
            if node.kind() == "function_declaration" {
                // Test named fields
                if let Some(name_field) = node.field("name") {
                    assert_eq!(name_field.text(), "greet");
                }
                break;
            }
        }
    }
}
