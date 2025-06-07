use crate::fqn::{Fqn, FQNPart, ByteRange};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use std::collections::HashMap;
use std::sync::Arc;

/// Ruby-specific metadata for FQN parts
/// Contains information about the AST node that created this FQN part
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RubyFqnMetadata {
    /// The AST node kind (e.g., "class", "module", "method", "singleton_method")
    pub ast_node_kind: String,
    /// The byte range of the original node
    pub byte_range: ByteRange,
    /// Whether this is a scope-creating definition (class, module)
    pub creates_scope: bool,
}

impl RubyFqnMetadata {
    pub fn new(ast_node_kind: String, byte_range: ByteRange) -> Self {
        let creates_scope = matches!(ast_node_kind.as_str(), "class" | "module");
        Self {
            ast_node_kind,
            byte_range,
            creates_scope,
        }
    }
}

/// Ruby-specific FQN part with metadata
pub type RubyFqnPart = FQNPart<String, RubyFqnMetadata>;

/// Ruby-specific FQN with rich metadata
pub type RubyFqn = Fqn<RubyFqnPart>;

/// Ruby-specific helper functions for FQN operations
/// Since we can't implement methods on the generic Fqn type from another module,
/// we provide helper functions for Ruby-specific operations

/// Returns the FQN as a string, joined by '::' (Ruby-specific)
pub fn fqn_to_ruby_string(fqn: &Fqn<String>) -> String {
    fqn.parts.join("::")
}

/// Returns the Ruby FQN with metadata as a string, joined by '::'
pub fn ruby_fqn_to_string(fqn: &RubyFqn) -> String {
    fqn.parts.iter().map(|part| &part.node_name).cloned().collect::<Vec<_>>().join("::")
}

/// Create an FQN from a Ruby-style string like "Module::Class::method"
pub fn fqn_from_ruby_string(fqn_str: &str) -> Fqn<String> {
    let parts = fqn_str.split("::").map(|s| s.to_string()).collect();
    Fqn::new(parts)
}

/// Legacy string-based FQN map (for backwards compatibility)
pub type NodeFqnMap<'a> = HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>;
pub type NodeIndexMap<'a> = HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>;

/// Enhanced Ruby FQN map with metadata for each part
pub type RubyNodeFqnMap<'a> = HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<RubyFqnPart>>)>;

/// FQN indexing and computation functionality for Ruby
/// This handles the core logic for building FQN maps from AST traversal

/// Returns a tuple of (ruby_node_fqn_map, node_index_map) where:
/// - ruby_node_fqn_map: Maps byte ranges to (Node, FQN parts with metadata)
/// - node_index_map: Maps byte ranges to Nodes for efficient lookup
pub fn build_fqn_and_node_indices<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> (
    RubyNodeFqnMap<'a>, // ruby_node_fqn_map with metadata
    NodeIndexMap<'a>, // node_index_map
) {
    let mut node_fqn_map = HashMap::new();
    let mut node_index_map = HashMap::new();
    let mut initial_scope: Vec<RubyFqnPart> = Vec::new(); // Start with empty scope

    compute_fqns_and_index_recursive(
        ast.root(),
        &mut initial_scope,
        &mut node_fqn_map,
        &mut node_index_map,
    );

    (node_fqn_map, node_index_map)
}

/// Recursive function to compute FQNs with metadata and build node index
/// This is the core traversal algorithm that builds the FQN map by walking the AST
fn compute_fqns_and_index_recursive<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut Vec<RubyFqnPart>, // Mutable scope stack with metadata
    node_fqn_map: &mut HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<RubyFqnPart>>)>,
    node_index_map: &mut HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    // 1. Index all nodes by byte range
    let node_range = (node.range().start, node.range().end);
    node_index_map.insert(node_range, node.clone());

    let node_kind = node.kind();
    let mut is_new_scope = false;
    let mut new_scope_part: Option<RubyFqnPart> = None;

    // 2. Check if node is a definition and compute its FQN with metadata
    if ["class", "module", "method", "singleton_method"].contains(&&*node_kind) {
        if let Some(name_node) = node.field("name") {
            let name = name_node.text().to_string();
            let mut fqn_parts = current_scope.clone(); // Start with current scope

            // Create metadata for this definition
            let metadata = RubyFqnMetadata::new(
                node_kind.to_string(),
                (name_node.range().start, name_node.range().end),
            );

            // Determine the definition type for the FQN part
            let definition_type = match node_kind.as_ref() {
                "class" => "Class",
                "module" => "Module", 
                "method" => "Method",
                "singleton_method" => "SingletonMethod",
                _ => "Unknown",
            };

            // Handle scope for class/module
            if node_kind == "class" || node_kind == "module" {
                is_new_scope = true;
                new_scope_part = Some(RubyFqnPart::with_metadata(
                    definition_type.to_string(),
                    name.clone(),
                    metadata.clone(),
                ));
            }

            // Handle receiver for singleton_method
            if node_kind == "singleton_method" {
                if let Some(object_node) = node.field("object") {
                    if object_node.kind() != "self" {
                        // Add receiver as a scope part (could be a class or variable)
                        let receiver_metadata = RubyFqnMetadata::new(
                            object_node.kind().to_string(),
                            (object_node.range().start, object_node.range().end),
                        );
                        fqn_parts.push(RubyFqnPart::with_metadata(
                            "Receiver".to_string(),
                            object_node.text().to_string(),
                            receiver_metadata,
                        ));
                    }
                }
            }

            // Add the definition's own name as final part
            fqn_parts.push(RubyFqnPart::with_metadata(
                definition_type.to_string(),
                name,
                metadata,
            ));

            // Store the enhanced FQN keyed by the name node's range
            let name_range = (name_node.range().start, name_node.range().end);
            node_fqn_map.insert(name_range, (name_node.clone(), Arc::new(fqn_parts)));
        }
    }

    // 3. Push new scope part BEFORE recursing children
    if is_new_scope {
        if let Some(scope_part) = new_scope_part {
            current_scope.push(scope_part);
        }
    }

    // 4. Recurse into children
    for child in node.children() {
        compute_fqns_and_index_recursive(child, current_scope, node_fqn_map, node_index_map);
    }

    // 5. Pop scope part AFTER recursing children
    if is_new_scope {
        current_scope.pop();
    }
}

/// Utility function to find FQN for a definition by looking up its name node in the FQN map
/// This combines the lookup logic that was previously split across multiple functions
pub fn find_fqn_for_node(
    byte_range: ByteRange,
    node_fqn_map: &HashMap<ByteRange, (Node<StrDoc<SupportLang>>, Arc<Vec<String>>)>,
) -> Option<Fqn<String>> {
    node_fqn_map.get(&byte_range).map(|(_name_node, fqn_parts_arc)| Fqn {
        parts: Arc::clone(fqn_parts_arc),
    })
}

/// Enhanced utility function to find Ruby FQN with metadata
pub fn find_ruby_fqn_for_node(
    byte_range: ByteRange,
    ruby_node_fqn_map: &HashMap<ByteRange, (Node<StrDoc<SupportLang>>, Arc<Vec<RubyFqnPart>>)>,
) -> Option<RubyFqn> {
    ruby_node_fqn_map.get(&byte_range).map(|(_name_node, fqn_parts_arc)| RubyFqn {
        parts: Arc::clone(fqn_parts_arc),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};

    #[test]
    fn test_ruby_fqn_string_operations() {
        let fqn = fqn_from_ruby_string("AuthenticationService::CredentialsChecker::initialize");
        
        assert_eq!(fqn.len(), 3);
        assert_eq!(fqn.parts[0], "AuthenticationService");
        assert_eq!(fqn.parts[1], "CredentialsChecker");
        assert_eq!(fqn.parts[2], "initialize");
        assert_eq!(fqn_to_ruby_string(&fqn), "AuthenticationService::CredentialsChecker::initialize");
    }

    #[test]
    fn test_ruby_fqn_computation_with_sample_code() {
        let ruby_code = r#"
module AuthenticationService
  class CredentialsChecker
    def initialize(user, password)
      @user = user
      @password = password
    end

    def self.authenticate(email, password)
      # Authentication logic
    end
  end

  module Utilities
    class Audit
      def self.log_event(message)
        puts message
      end
    end
  end
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(ruby_code, Some("test.rb")).unwrap();
        let (ruby_node_fqn_map, _node_index_map) = build_fqn_and_node_indices(&parse_result.ast);

        // Verify we have FQN mappings with metadata
        assert!(!ruby_node_fqn_map.is_empty(), "Should have FQN mappings");

        // Find some expected FQNs and check metadata
        let mut found_fqns = Vec::new();
        for (_range, (_node, fqn_parts)) in &ruby_node_fqn_map {
            let ruby_fqn = RubyFqn::new((**fqn_parts).clone());
            let fqn_string = ruby_fqn_to_string(&ruby_fqn);
            found_fqns.push(fqn_string.clone());
            
            // Check that each part has metadata
            for part in ruby_fqn.parts.iter() {
                assert!(part.metadata.is_some(), "Each FQN part should have metadata");
                let metadata = part.metadata.as_ref().unwrap();
                assert!(!metadata.ast_node_kind.is_empty(), "Should have AST node kind");
            }
        }

        // Check for expected FQNs
        assert!(
            found_fqns.iter().any(|fqn| fqn == "AuthenticationService"),
            "Should find AuthenticationService"
        );
        assert!(
            found_fqns.iter().any(|fqn| fqn == "AuthenticationService::CredentialsChecker"),
            "Should find AuthenticationService::CredentialsChecker"
        );
        assert!(
            found_fqns.iter().any(|fqn| fqn == "AuthenticationService::CredentialsChecker::initialize"),
            "Should find AuthenticationService::CredentialsChecker::initialize"
        );

        println!("Found Ruby FQNs with metadata: {:?}", found_fqns);
    }

    #[test]
    fn test_ruby_fqn_metadata_types() {
        // Test that the metadata types are properly defined and work
        let metadata = RubyFqnMetadata::new("class".to_string(), (10, 20));
        assert_eq!(metadata.ast_node_kind, "class");
        assert_eq!(metadata.byte_range, (10, 20));
        assert!(metadata.creates_scope);

        let method_metadata = RubyFqnMetadata::new("method".to_string(), (30, 40));
        assert_eq!(method_metadata.ast_node_kind, "method");
        assert!(!method_metadata.creates_scope);

        // Test RubyFqnPart creation
        let part = RubyFqnPart::with_metadata(
            "Class".to_string(),
            "MyClass".to_string(),
            metadata.clone(),
        );
        assert_eq!(part.node_type, "Class");
        assert_eq!(part.node_name, "MyClass");
        assert_eq!(part.metadata, Some(metadata));
    }

    #[test]
    fn test_ruby_fqn_with_metadata() {
        // Test creating a Ruby FQN with metadata
        let class_metadata = RubyFqnMetadata::new("class".to_string(), (10, 20));
        let method_metadata = RubyFqnMetadata::new("method".to_string(), (30, 40));

        let parts = vec![
            RubyFqnPart::with_metadata("Class".to_string(), "MyClass".to_string(), class_metadata),
            RubyFqnPart::with_metadata("Method".to_string(), "my_method".to_string(), method_metadata),
        ];

        let ruby_fqn = RubyFqn::new(parts);
        assert_eq!(ruby_fqn.len(), 2);
        assert_eq!(ruby_fqn_to_string(&ruby_fqn), "MyClass::my_method");

        // Test accessing metadata
        assert_eq!(ruby_fqn.parts[0].metadata.as_ref().unwrap().ast_node_kind, "class");
        assert!(ruby_fqn.parts[0].metadata.as_ref().unwrap().creates_scope);
        assert_eq!(ruby_fqn.parts[1].metadata.as_ref().unwrap().ast_node_kind, "method");
        assert!(!ruby_fqn.parts[1].metadata.as_ref().unwrap().creates_scope);
    }

    #[test]
    fn test_enhanced_fqn_maps_with_metadata() {
        let ruby_code = r#"
module TestModule
  class TestClass
    def test_method
    end
  end
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(ruby_code, Some("test.rb")).unwrap();
        
        // Test enhanced version
        let (ruby_node_fqn_map, _) = build_fqn_and_node_indices(&parse_result.ast);
        
        // Should find definitions
        assert!(!ruby_node_fqn_map.is_empty(), "Enhanced version should find definitions");
        
        // Enhanced version should have metadata
        for (_range, (_node, fqn_parts)) in &ruby_node_fqn_map {
            for part in fqn_parts.iter() {
                assert!(part.metadata.is_some(), "Enhanced FQN parts should have metadata");
                let metadata = part.metadata.as_ref().unwrap();
                assert!(!metadata.ast_node_kind.is_empty(), "Should have AST node kind");
                
                // Verify metadata content based on part type
                match part.node_type.as_str() {
                    "Module" => assert!(metadata.creates_scope, "Modules should create scope"),
                    "Class" => assert!(metadata.creates_scope, "Classes should create scope"),
                    "Method" => assert!(!metadata.creates_scope, "Methods should not create scope"),
                    _ => {} // Other types are acceptable
                }
            }
        }
        
        println!("Enhanced FQN map has {} entries", ruby_node_fqn_map.len());
        
        // Verify we can convert to string representations
        for (_range, (_node, fqn_parts)) in &ruby_node_fqn_map {
            let ruby_fqn = RubyFqn::new((**fqn_parts).clone());
            let fqn_string = ruby_fqn_to_string(&ruby_fqn);
            assert!(!fqn_string.is_empty(), "FQN string should not be empty");
            println!("Found FQN with metadata: {}", fqn_string);
        }
    }
} 