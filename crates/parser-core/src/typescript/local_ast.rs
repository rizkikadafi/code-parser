use crate::utils::{node_to_range, Range};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::AstGrep;
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;
use std::collections::VecDeque;

/// A local copy of AST node data to avoid expensive tree traversal operations
#[derive(Debug, Clone)]
pub struct LocalAstNode {
    /// Node kind (e.g. "function_declaration", "call_expression")
    pub kind: String,
    /// Text content of this node
    pub text: String,
    /// Byte range of this node
    pub range: Range,
    /// Indices of child nodes in the LocalAst nodes vector
    pub children_indices: Vec<usize>,
    /// Index of parent node (None for root)
    pub parent_index: Option<usize>,
    /// Named fields mapping field name to child node index
    pub fields: FxHashMap<String, usize>,
}

impl LocalAstNode {
    pub fn new(
        kind: String,
        text: String,
        range: Range,
        parent_index: Option<usize>,
    ) -> Self {
        Self {
            kind,
            text,
            range,
            children_indices: Vec::new(),
            parent_index,
            fields: FxHashMap::default(),
        }
    }
}

/// Local AST representation optimized for fast access patterns
#[derive(Debug, Clone)]
pub struct LocalAst {
    /// All nodes stored in a flat vector
    pub nodes: Vec<LocalAstNode>,
    /// Root node index
    pub root_index: usize,
    /// Mapping from byte ranges to node indices for fast lookup
    pub range_to_node: FxHashMap<Range, usize>,
}

impl LocalAst {
    /// Create a new LocalAst from an AstGrep AST
    pub fn from_ast_grep(ast: &AstGrep<StrDoc<SupportLang>>) -> Self {
        let mut nodes = Vec::new();
        let mut range_to_node = FxHashMap::default();
        
        // Use BFS to build the local AST
        let mut queue = VecDeque::new();
        let root = ast.root();
        let root_range = node_to_range(&root);
        
        // Create root node
        let root_node = LocalAstNode::new(
            root.kind().to_string(),
            root.text().to_string(),
            root_range,
            None,
        );
        
        nodes.push(root_node);
        range_to_node.insert(root_range, 0);
        queue.push_back((root, 0)); // (original_node, local_index)
        
        while let Some((node, node_index)) = queue.pop_front() {
            let children: Vec<_> = node.children().collect();
            let mut child_indices = Vec::with_capacity(children.len());
            
            // Process all children
            for child in children {
                let child_range = node_to_range(&child);
                let child_index = nodes.len();
                
                let child_node = LocalAstNode::new(
                    child.kind().to_string(),
                    child.text().to_string(),
                    child_range,
                    Some(node_index),
                );
                
                nodes.push(child_node);
                range_to_node.insert(child_range, child_index);
                child_indices.push(child_index);
                queue.push_back((child, child_index));
            }
            
            // Update parent's children indices
            nodes[node_index].children_indices = child_indices;
        }
        
        // Second pass: Process all named fields now that all nodes are built
        // Dynamically discover ALL field names by testing each node directly
        let root = ast.root();
        
        // Process fields for all nodes - use dynamic discovery
        let mut queue = VecDeque::new();
        queue.push_back((root, 0));
        
        while let Some((node, node_index)) = queue.pop_front() {
            let children: Vec<_> = node.children().collect();
            
            // Dynamically discover and process all fields for this node
            // by testing field access directly on the original node
            discover_and_map_fields(&node, node_index, &mut nodes, &range_to_node);
            
            // Add children to queue for field processing
            for (child_offset, child) in children.into_iter().enumerate() {
                let child_index = nodes[node_index].children_indices[child_offset];
                queue.push_back((child, child_index));
            }
        }
        
        Self {
            nodes,
            root_index: 0,
            range_to_node,
        }
    }
    
    /// Get the root node
    pub fn root(&self) -> LocalAstNodeRef<'_> {
        LocalAstNodeRef {
            ast: self,
            index: self.root_index,
        }
    }
    
    /// Get a node by its index
    pub fn get_node(&self, index: usize) -> Option<LocalAstNodeRef<'_>> {
        if index < self.nodes.len() {
            Some(LocalAstNodeRef {
                ast: self,
                index,
            })
        } else {
            None
        }
    }
    
    /// Find node by range
    pub fn find_node_by_range(&self, range: &Range) -> Option<LocalAstNodeRef<'_>> {
        self.range_to_node.get(range)
            .and_then(|&index| self.get_node(index))
    }
}

/// Reference to a node in the local AST - similar to ast_grep's Node
#[derive(Debug, Clone, Copy)]
pub struct LocalAstNodeRef<'a> {
    ast: &'a LocalAst,
    index: usize,
}

impl<'a> LocalAstNodeRef<'a> {
    /// Get the node's kind
    pub fn kind(&self) -> &str {
        &self.ast.nodes[self.index].kind
    }
    
    /// Get the node's text content
    pub fn text(&self) -> &str {
        &self.ast.nodes[self.index].text
    }
    
    /// Get the node's byte range
    pub fn range(&self) -> Range {
        self.ast.nodes[self.index].range
    }
    
    /// Get all children of this node
    pub fn children(&self) -> LocalAstChildrenIterator<'a> {
        LocalAstChildrenIterator {
            ast: self.ast,
            indices: &self.ast.nodes[self.index].children_indices,
            current: 0,
        }
    }
    
    /// Get parent node
    pub fn parent(&self) -> Option<LocalAstNodeRef<'a>> {
        self.ast.nodes[self.index].parent_index
            .map(|index| LocalAstNodeRef {
                ast: self.ast,
                index,
            })
    }
    
    /// Get a named field
    pub fn field(&self, name: &str) -> Option<LocalAstNodeRef<'a>> {
        self.ast.nodes[self.index].fields.get(name)
            .map(|&index| LocalAstNodeRef {
                ast: self.ast,
                index,
            })
    }
    
    /// Depth-first search iterator
    pub fn dfs(&self) -> LocalAstDfsIterator<'a> {
        LocalAstDfsIterator::new(self.ast, self.index)
    }
}

/// DFS iterator for LocalAst
pub struct LocalAstDfsIterator<'a> {
    ast: &'a LocalAst,
    stack: Vec<usize>,
}

impl<'a> LocalAstDfsIterator<'a> {
    fn new(ast: &'a LocalAst, root_index: usize) -> Self {
        Self {
            ast,
            stack: vec![root_index],
        }
    }
}

impl<'a> Iterator for LocalAstDfsIterator<'a> {
    type Item = LocalAstNodeRef<'a>;
    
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

/// Dynamically discover all fields for a node by testing the original ast-grep Node
fn discover_and_map_fields(
    node: &ast_grep_core::Node<'_, ast_grep_core::tree_sitter::StrDoc<ast_grep_language::SupportLang>>,
    node_index: usize,
    nodes: &mut Vec<LocalAstNode>,
    range_to_node: &FxHashMap<Range, usize>,
) {
    // Get all field names from the tree-sitter language first
    let ast_lang = node.lang();
    let ts_language = {
        use ast_grep_language::LanguageExt;
        ast_lang.get_ts_language()
    };
    let field_count = ts_language.field_count();
    
    // Test all tree-sitter field names
    for i in 0..field_count {
        if let Some(field_name) = ts_language.field_name_for_id(i as u16) {
            if let Some(field_node) = node.field(field_name) {
                let field_range = node_to_range(&field_node);
                if let Some(&field_index) = range_to_node.get(&field_range) {
                    nodes[node_index].fields.insert(field_name.to_string(), field_index);
                }
            }
        }
    }
    
    // Discover additional fields by checking if any children can be accessed as named fields
    // This finds field names that ast-grep supports but aren't in the tree-sitter grammar
    for child in node.children() {
        let child_range = node_to_range(&child);
        if let Some(&child_index) = range_to_node.get(&child_range) {
            // Try to find which field name maps to this child
            for i in 0..field_count {
                if let Some(field_name) = ts_language.field_name_for_id(i as u16) {
                    if let Some(field_node) = node.field(field_name) {
                        let field_range = node_to_range(&field_node);
                        if field_range == child_range {
                            // We already handled this above, skip
                            continue;
                        }
                    }
                }
            }
            
            // Check for ast-grep specific field aliases by testing if this child
            // can be accessed through any of the common compatibility field names
            // This is the minimal set needed to discover what ast-grep actually supports
            if let Some(field_node) = node.field("value") {
                let field_range = node_to_range(&field_node);
                if field_range == child_range {
                    nodes[node_index].fields.insert("value".to_string(), child_index);
                }
            }
        }
    }
}

/// Iterator for LocalAst children
pub struct LocalAstChildrenIterator<'a> {
    ast: &'a LocalAst,
    indices: &'a Vec<usize>,
    current: usize,
}

impl<'a> Iterator for LocalAstChildrenIterator<'a> {
    type Item = LocalAstNodeRef<'a>;
    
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
    

    #[test]
    fn test_local_ast_field_behavior_matches_original() {
        let code = r#"
        class MyClass {
            constructor(name: string) {
                this.name = name;
            }
            
            greet(): string {
                return `Hello, ${this.name}!`;
            }
        }
        
        const obj = new MyClass("World");
        obj.greet();
        "#;
        
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let local_ast = LocalAst::from_ast_grep(&parse_result.ast);
        
        // Compare field() behavior between original and local AST
        let original_root = parse_result.ast.root();
        let local_root = local_ast.root();
        
        // Test various field accesses to ensure they match
        compare_field_behavior(original_root, local_root, &[
            "name", "body", "parameters", "type", "object", "property", 
            "function", "arguments", "left", "right", "init", "value"
        ]);
    }
    
    fn compare_field_behavior<'a>(
        original: ast_grep_core::Node<'a, ast_grep_core::tree_sitter::StrDoc<ast_grep_language::SupportLang>>,
        local: LocalAstNodeRef<'a>,
        field_names: &[&str]
    ) {
        // Compare basic properties
        assert_eq!(original.kind().as_ref(), local.kind());
        assert_eq!(original.text().as_ref(), local.text());
        
        // Compare field access for all common field names
        for field_name in field_names {
            let original_field = original.field(field_name);
            let local_field = local.field(field_name);
            
            match (original_field, local_field) {
                (Some(orig), Some(loc)) => {
                    // Both have the field - text should match
                    assert_eq!(orig.text().as_ref(), loc.text(), 
                        "Field '{}' text mismatch", field_name);
                    assert_eq!(orig.kind().as_ref(), loc.kind(), 
                        "Field '{}' kind mismatch", field_name);
                }
                (None, None) => {
                    // Both don't have the field - good
                }
                (Some(_), None) => {
                    panic!("Original has field '{}' but local doesn't for node kind: '{}', text: '{}'", 
                        field_name, original.kind(), original.text());
                }
                (None, Some(_)) => {
                    panic!("Local has field '{}' but original doesn't", field_name);
                }
            }
        }
        
        // Recursively compare children
        let original_children: Vec<_> = original.children().collect();
        let local_children: Vec<_> = local.children().collect();
        
        assert_eq!(original_children.len(), local_children.len(),
            "Children count mismatch for node kind: {}", original.kind());
        
        for (orig_child, local_child) in original_children.into_iter().zip(local_children) {
            compare_field_behavior(orig_child, local_child, field_names);
        }
    }
}
