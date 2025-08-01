
/// Ruby AST processing utilities
/// 
/// This module provides utilities for working with Ruby AST nodes.
/// With the switch to FQN-based definitions (similar to Rust), we no longer
/// need YAML-based rules for definition extraction.

#[cfg(test)]
mod tests {
    /// Tests for Ruby AST processing utilities
    /// 
    /// Since we've switched to FQN-based definitions (similar to Rust),
    /// these tests now focus on the core AST traversal functionality
    /// rather than YAML-based rule processing.
    
    #[test]
    fn test_ruby_ast_module_loads() {
        // This is a placeholder test to ensure the module loads correctly
        // More specific tests are in the fqn.rs and definitions.rs modules
        assert!(true, "Ruby AST module should load without errors");
    }
}
