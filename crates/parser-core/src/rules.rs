//! Rule loading and management system for ast-grep
//!
//! This module provides a high-level interface for loading and executing ast-grep rules
//! against source code. It bridges the gap between raw ast-grep functionality and
//! application-specific needs by:
//!
//! - Managing rule collections for different programming languages
//! - Providing structured access to match results and captured variables
//! - Offering both high-level (serializable) and low-level (raw AST node) APIs
//! - Supporting advanced pattern matching with metavariables ($A, $$$B, etc.)

use crate::{
    parser::SupportedLanguage,
    utils::{Position, Range},
    Result,
};
use ast_grep_config::{CombinedScan, RuleConfig};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{
    meta_var::{MetaVarEnv, MetaVariable},
    AstGrep, Node,
};
use ast_grep_language::SupportLang;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Type of metavariable capture used in ast-grep patterns
///
/// Metavariables allow patterns to capture and reuse parts of the matched code:
/// - `$A` captures a single AST node (like a variable name or expression)
/// - `$$$A` captures multiple consecutive nodes (like function parameters)
/// - Transformed variables result from applying transformations to captured content
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureType {
    /// Single capture like `$A` - captures one AST node
    /// Example: In pattern `function $NAME() {}`, $NAME captures the function name
    Single,

    /// Multi capture like `$$$A` - captures sequences of nodes
    /// Example: In pattern `foo($$$ARGS)`, $ARGS captures all function arguments
    Multi,

    /// Transformed variable - result of applying transformations to other captures
    /// Example: Converting captured text to uppercase or applying other modifications
    Transformed,
}

/// Information about a single AST node captured during pattern matching
///
/// This provides both the textual content and precise location information
/// for each captured variable.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvNode {
    /// The actual text content of the captured node
    /// Example: For `$A` matching `userName`, text would be "userName"
    pub text: String,

    /// Position range (start_line, start_col, end_line, end_col) - 0-indexed
    /// Useful for generating precise error messages or IDE integrations
    pub range: (usize, usize, usize, usize),

    /// Byte offset range within the source file
    /// More efficient for programmatic text manipulation than line/column
    pub byte_offset: (usize, usize),

    /// How this variable was captured (single node, multiple nodes, or transformed)
    pub capture_type: CaptureType,
}

/// Complete information about a pattern match found by a rule
///
/// This is the data structure returned when rules successfully match code.
/// It contains everything needed to understand what was found and where, plus
/// all the captured variables that can be used for analysis.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchInfo {
    /// ID of the rule that produced this match (for filtering/grouping results)
    pub rule_id: String,

    /// Location of the entire match in the source code
    pub range: Range,

    /// The complete text that was matched by the pattern
    /// Example: For pattern `class $NAME {}`, might be "class MyClass {}"
    pub matched: String,

    /// Source file path where this match was found (if available)
    pub file: Option<String>,

    /// Programming language that was parsed to find this match
    pub language: Option<String>,

    /// Dictionary of all variables captured by the pattern
    /// Key: variable name (e.g., "NAME"), Value: details about what was captured
    pub env: HashMap<String, EnvNode>,
}

/// Raw AST node information alongside MatchInfo for advanced use cases
///
/// While MatchInfo provides serializable, language-agnostic information,
/// MatchWithNodes gives direct access to the underlying tree-sitter AST nodes.
/// This is useful for:
/// - Advanced analysis requiring tree-sitter's full API
/// - Performance-critical code that needs to avoid text conversion
/// - Complex transformations that need to understand AST structure
pub struct MatchWithNodes<'t> {
    /// The high-level, serializable match information
    pub match_info: MatchInfo,

    /// Direct access to the tree-sitter AST node for the main match
    /// Provides full tree-sitter functionality (traversal, syntax info, etc.)
    pub raw_node: Node<'t, StrDoc<SupportLang>>,

    /// Raw AST nodes for single-captured variables ($A, $B, etc.)
    /// Key: variable name, Value: the actual AST node that was captured
    pub env_nodes: HashMap<String, Node<'t, StrDoc<SupportLang>>>,

    /// Raw AST nodes for multi-captured variables ($$$A, $$$B, etc.)
    /// Key: variable name, Value: sequence of AST nodes that were captured
    pub multi_env_nodes: HashMap<String, Vec<Node<'t, StrDoc<SupportLang>>>>,
}

impl MatchInfo {
    /// Get details about a specific captured variable
    /// Returns None if the variable wasn't captured in this match
    pub fn get_env(&self, name: &str) -> Option<&EnvNode> {
        self.env.get(name)
    }

    /// Check if a specific variable was captured in this match
    /// Useful for conditional logic based on what the pattern captured
    pub fn has_env(&self, name: &str) -> bool {
        self.env.contains_key(name)
    }

    /// Get names of all variables captured in this match
    /// Useful for debugging or dynamic processing of captured variables
    pub fn env_names(&self) -> Vec<&str> {
        self.env.keys().map(|s| s.as_str()).collect()
    }

    /// Calculate how many lines this match spans
    /// Useful for metrics or filtering matches by size
    pub fn line_span(&self) -> usize {
        self.range.line_span()
    }

    /// Calculate the byte length of the matched text
    /// Useful for performance analysis or memory allocation
    pub fn byte_length(&self) -> usize {
        self.range.byte_length()
    }
}

/// Combined rule manager that handles rule loading and execution for a specific language
///
/// This is the main entry point for using ast-grep rules. It:
/// - Loads all available rules for a programming language
/// - Pre-compiles them into an combined scanner for reuse
/// - Provides methods to run rules against source code and get structured results
///
/// The manager is designed to be created once per language and reused across
/// multiple files/code snippets.
pub struct RuleManager {
    /// The programming language this manager handles
    pub language: SupportedLanguage,

    /// Pre-compiled rule scanner for pattern matching
    /// This avoids re-compiling rules on every execution
    combined_scan: CombinedScan<'static, SupportLang>,

    /// Reference to the loaded rules (useful for debugging and introspection)
    rules: Vec<&'static RuleConfig<SupportLang>>,
}

impl RuleManager {
    /// Create a new rule manager for a specific programming language
    ///
    /// This loads all available rules for the language and compiles them into
    /// an efficient scanner. Panics if no rules are available for the language,
    /// since that would make the manager useless.
    ///
    /// ## Arguments
    /// * `language` - The programming language to load rules for
    ///
    /// ## Panics
    /// Panics if no rules are available for the specified language
    pub fn new(language: SupportedLanguage) -> Self {
        let rules = Self::load_rules_for_language(language);
        if rules.is_empty() {
            panic!("No rules available for language: {:?}", language);
        }

        // Pre-compile rules into a combined scanner for efficiency
        let combined_scan = CombinedScan::new(rules.clone());

        Self {
            language,
            combined_scan,
            rules,
        }
    }

    /// Load all rules defined for a specific programming language
    ///
    /// Currently supports Ruby with plans to expand to other languages.
    /// Rules are loaded from language-specific modules that define patterns
    /// for common code structures (classes, methods, etc.).
    fn load_rules_for_language(
        language: SupportedLanguage,
    ) -> Vec<&'static RuleConfig<SupportLang>> {
        match language {
            SupportedLanguage::Ruby => {
                // Load Ruby-specific rules (class definitions, method definitions, etc.)
                let ruby_rules = &*crate::ruby::ruby_ast::RULES_CONFIG;
                ruby_rules.iter().collect()
            }
        }
    }

    /// Get read-only access to all loaded rules
    /// Useful for debugging, rule introspection
    pub fn rules(&self) -> &[&'static RuleConfig<SupportLang>] {
        &self.rules
    }

    /// Execute rules and return both high-level info and raw AST nodes
    ///
    /// This provides the same functionality as execute_rules() but also returns
    /// direct access to the underlying tree-sitter AST nodes. Use this when you need:
    /// - Fine-grained control over AST traversal
    /// - Access to tree-sitter's advanced features
    /// - Maximum performance for complex analysis
    ///
    /// # Arguments
    /// * `ast` - The parsed AST to search within  
    /// * `file_path` - Optional file path for context in results
    ///
    /// # Returns
    /// Vector of MatchWithNodes structs with both high-level and low-level data
    pub fn execute_rules<'t>(
        &self,
        ast: &'t AstGrep<StrDoc<SupportLang>>,
        file_path: Option<&str>,
    ) -> Result<Vec<MatchWithNodes<'t>>> {
        // Execute the pre-compiled scanner against the AST
        let scan_result = self.combined_scan.scan(ast, false);
        let mut results = Vec::new();

        // Process each rule's matches
        for (rule, matches) in scan_result.matches {
            for m in matches {
                // Extract position and range information
                let range = m.range();
                let start_pos = m.start_pos();
                let end_pos = m.end_pos();
                let node = m.get_node();

                // Convert ast-grep's environment to our structured format
                let (env, env_nodes, multi_env_nodes) = env_to_map_with_nodes(m.get_env());

                // Build high-level match information
                let match_info = MatchInfo {
                    rule_id: rule.id.clone(),
                    range: Range::new(
                        Position::new(start_pos.line(), start_pos.column(node)),
                        Position::new(end_pos.line(), end_pos.column(node)),
                        (range.start, range.end),
                    ),
                    matched: m.text().to_string(),
                    file: file_path.map(String::from),
                    language: Some(format!("{:?}", m.lang())),
                    env,
                };

                // Combine high-level and low-level data
                results.push(MatchWithNodes {
                    match_info,
                    raw_node: node.clone(),
                    env_nodes,
                    multi_env_nodes,
                });
            }
        }

        Ok(results)
    }
}

/// Convenience function to execute rules against an AST
pub fn run_rules<'t>(
    ast: &'t AstGrep<StrDoc<SupportLang>>,
    file_path: Option<&str>,
    manager: &RuleManager,
) -> Vec<MatchWithNodes<'t>> {
    manager.execute_rules(ast, file_path).unwrap_or_else(|e| {
        tracing::error!("Failed to execute rules: {}", e);
        Vec::new()
    })
}

/// Convert ast-grep's internal MetaVarEnv to our structured format
///
/// This bridges the gap between ast-grep's internal representation and our
/// application-specific data structures. It extracts both high-level information
/// (text, positions) and provides access to raw AST nodes for advanced use cases.
///
/// Returns a tuple of:
/// 1. HashMap<String, EnvNode> - High-level variable information
/// 2. HashMap<String, Node> - Raw nodes for single captures  
/// 3. HashMap<String, Vec<Node>> - Raw nodes for multi-captures
///
/// Note that this logic has been largely borrowed from
/// https://github.com/ast-grep/ast-grep.github.io/blob/main/src/utils.rs
fn env_to_map_with_nodes<'t>(
    env: &MetaVarEnv<'t, StrDoc<SupportLang>>,
) -> (
    HashMap<String, EnvNode>,
    HashMap<String, Node<'t, StrDoc<SupportLang>>>,
    HashMap<String, Vec<Node<'t, StrDoc<SupportLang>>>>,
) {
    let mut map = HashMap::new();
    let mut node_map = HashMap::new();
    let mut multi_node_map = HashMap::new();

    // Process each variable captured by the pattern
    for id in env.get_matched_variables() {
        match id {
            // Handle single captures like $A, $B
            MetaVariable::Capture(name, _) => {
                if let Some(node) = env.get_match(&name) {
                    // Extract position and range information
                    let node_range = node.range();
                    let range = (
                        node.start_pos().line(),
                        node.start_pos().column(node),
                        node.end_pos().line(),
                        node.end_pos().column(node),
                    );

                    // Store high-level information
                    map.insert(
                        name.clone(),
                        EnvNode {
                            text: node.text().to_string(),
                            range,
                            byte_offset: (node_range.start, node_range.end),
                            capture_type: CaptureType::Single,
                        },
                    );

                    // Store raw AST node for advanced use cases
                    node_map.insert(name.clone(), node.clone());
                } else if let Some(bytes) = env.get_transformed(&name) {
                    // Handle transformed variables (result of applying transformations)
                    // Note: we currently don't use transformed variables
                    map.insert(
                        name.clone(),
                        EnvNode {
                            text: bytes.iter().map(|b| *b as char).collect(),
                            range: (0, 0, 0, 0), // Transformed variables don't have source positions
                            byte_offset: (0, 0),
                            capture_type: CaptureType::Transformed,
                        },
                    );
                    // No raw node available for transformed variables
                }
            }
            // Handle multi-captures like $$$A
            MetaVariable::MultiCapture(name) => {
                let nodes = env.get_multiple_matches(&name);
                let (Some(first), Some(last)) = (nodes.first(), nodes.last()) else {
                    continue;
                };

                // Calculate range spanning all captured nodes
                let start = first.start_pos();
                let end = last.end_pos();
                let start_byte = first.range().start;
                let end_byte = last.range().end;

                // Combine text from all captured nodes
                let text = nodes.iter().map(|n| n.text()).collect();

                map.insert(
                    name.clone(),
                    EnvNode {
                        text,
                        range: (
                            start.line(),
                            start.column(first),
                            end.line(),
                            end.column(last),
                        ),
                        byte_offset: (start_byte, end_byte),
                        capture_type: CaptureType::Multi,
                    },
                );

                // Store all raw nodes in the sequence
                multi_node_map.insert(name.clone(), nodes);
            }
            // Ignore anonymous variables (ones that don't capture anything)
            _ => continue,
        }
    }

    (map, node_map, multi_node_map)
}

/// Filter matches to only those produced by a specific rule
///
/// Useful when you're only interested in results from one particular rule,
/// or when conducting rule-specific analysis.
pub fn filter_matches_by_rule_id<'a, 't>(
    matches: &'a [MatchWithNodes<'t>],
    rule_id: &str,
) -> Vec<&'a MatchWithNodes<'t>> {
    matches
        .iter()
        .filter(|m| m.match_info.rule_id == rule_id)
        .collect()
}

/// Group matches by the rule that produced them
pub fn group_matches_by_rule_id<'a, 't>(
    matches: &'a [MatchWithNodes<'t>],
) -> HashMap<String, Vec<&'a MatchWithNodes<'t>>> {
    let mut grouped = HashMap::new();
    for m in matches {
        grouped
            .entry(m.match_info.rule_id.clone())
            .or_insert_with(Vec::new)
            .push(m);
    }
    grouped
}

/// Extract all captured variables from a set of matches
pub fn extract_all_env_vars(matches: &[MatchInfo]) -> Vec<(String, String)> {
    let mut vars = Vec::new();
    for m in matches {
        for (var_name, env_node) in &m.env {
            vars.push((var_name.clone(), env_node.text.clone()));
        }
    }
    vars
}

#[cfg(test)]
mod tests {
    use super::*;
    use ast_grep_language::LanguageExt;

    #[test]
    fn test_env_node_creation() {
        let env_node = EnvNode {
            text: "test".to_string(),
            range: (1, 0, 1, 4),
            byte_offset: (0, 4),
            capture_type: CaptureType::Single,
        };
        assert_eq!(env_node.text, "test");
    }

    #[test]
    fn test_match_info_creation() {
        let match_info = MatchInfo {
            rule_id: "test-rule".to_string(),
            range: Range::new(Position::new(1, 0), Position::new(1, 4), (0, 4)),
            matched: "test".to_string(),
            file: None,
            language: Some("Ruby".to_string()),
            env: HashMap::new(),
        };

        assert_eq!(match_info.rule_id, "test-rule");
        assert_eq!(match_info.matched, "test");
        assert_eq!(match_info.line_span(), 1);
        assert_eq!(match_info.byte_length(), 4);
    }

    #[test]
    fn test_rule_manager_creation() {
        let manager = RuleManager::new(SupportedLanguage::Ruby);
        assert_eq!(manager.language, SupportedLanguage::Ruby);
        assert!(!manager.rules().is_empty());
    }

    #[test]
    fn test_filter_matches_by_rule_id() {
        // Create actual parsed nodes for testing
        let test_code = "class Test1\nend\nclass Test2\nend";
        let ast = SupportedLanguage::Ruby
            .to_support_lang()
            .ast_grep(test_code);
        let test_node1 = ast.root().child(0).unwrap();
        let test_node2 = ast.root().child(1).unwrap();

        let matches = vec![
            MatchWithNodes {
                match_info: MatchInfo {
                    rule_id: "rule1".to_string(),
                    range: Range::new(Position::new(1, 0), Position::new(1, 4), (0, 4)),
                    matched: "test1".to_string(),
                    file: None,
                    language: None,
                    env: HashMap::new(),
                },
                raw_node: test_node1.clone(),
                env_nodes: HashMap::new(),
                multi_env_nodes: HashMap::new(),
            },
            MatchWithNodes {
                match_info: MatchInfo {
                    rule_id: "rule2".to_string(),
                    range: Range::new(Position::new(2, 0), Position::new(2, 4), (5, 9)),
                    matched: "test2".to_string(),
                    file: None,
                    language: None,
                    env: HashMap::new(),
                },
                raw_node: test_node2.clone(),
                env_nodes: HashMap::new(),
                multi_env_nodes: HashMap::new(),
            },
        ];

        let filtered = filter_matches_by_rule_id(&matches, "rule1");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].match_info.rule_id, "rule1");
    }

    #[test]
    fn test_ruby_rule_manager() {
        let manager = RuleManager::new(SupportedLanguage::Ruby);

        // Verify rules are loaded
        assert_eq!(manager.language, SupportedLanguage::Ruby);
        assert_eq!(manager.rules().len(), 1); // definitions only

        // Test rule execution
        let ruby_code = "class Test\n  def hello\n    puts 'world'\n  end\nend";
        let ast = SupportedLanguage::Ruby
            .to_support_lang()
            .ast_grep(ruby_code);
        let matches = manager.execute_rules(&ast, Some("test.rb")).unwrap();

        // Should find the class definition
        assert!(!matches.is_empty());
        println!("Found {} matches", matches.len());
        for m in &matches {
            println!(
                "  Rule: {}, Match: {}",
                m.match_info.rule_id,
                m.match_info.matched.trim()
            );
        }

        // Test rule execution with raw nodes
        let matches_with_nodes = manager.execute_rules(&ast, Some("test.rb")).unwrap();
        assert!(!matches_with_nodes.is_empty());

        for match_with_nodes in &matches_with_nodes {
            let raw_node = &match_with_nodes.raw_node;
            println!("Raw node kind: {}", raw_node.kind());
            println!("Raw node text: {}", raw_node.text());

            // Test access to environment variables' raw nodes (single captures)
            for (var_name, env_node) in &match_with_nodes.env_nodes {
                println!(
                    "Single capture '{}' raw node kind: {}",
                    var_name,
                    env_node.kind()
                );
            }

            // Test access to multi-captured variables' raw nodes (sequences)
            for (var_name, env_nodes) in &match_with_nodes.multi_env_nodes {
                println!(
                    "Multi capture '{}' has {} nodes:",
                    var_name,
                    env_nodes.len()
                );
                for (i, node) in env_nodes.iter().enumerate() {
                    println!(
                        "  [{}] kind: {}, text: {}",
                        i,
                        node.kind(),
                        node.text().trim()
                    );
                }
            }

            // Test access to capture type information from match_info
            for (var_name, env_node) in &match_with_nodes.match_info.env {
                println!(
                    "Variable '{}' capture type: {:?}",
                    var_name, env_node.capture_type
                );
            }
        }
    }

    #[test]
    fn test_ruby_rules_functionality() {
        let manager = RuleManager::new(SupportedLanguage::Ruby);

        // Verify rule IDs
        let rule_ids: Vec<_> = manager.rules().iter().map(|r| &r.id).collect();
        assert!(rule_ids.contains(&&"ruby-definitions".to_string()));
    }

    #[test]
    fn test_capture_types() {
        let manager = RuleManager::new(SupportedLanguage::Ruby);

        // Test Ruby code with class and method definitions
        let ruby_code = "class TestClass\n  def test_method\n    puts 'hello'\n  end\nend";
        let ast = SupportedLanguage::Ruby
            .to_support_lang()
            .ast_grep(ruby_code);

        let matches_with_nodes = manager.execute_rules(&ast, Some("test.rb")).unwrap();
        assert!(!matches_with_nodes.is_empty());

        // Verify capture types are correctly identified
        for match_with_nodes in &matches_with_nodes {
            for (var_name, env_node) in &match_with_nodes.match_info.env {
                match env_node.capture_type {
                    CaptureType::Single => {
                        println!("Single capture '{}': {}", var_name, env_node.text);
                        // Verify we have corresponding raw node
                        assert!(match_with_nodes.env_nodes.contains_key(var_name));
                    }
                    CaptureType::Multi => {
                        println!("Multi capture '{}': {}", var_name, env_node.text);
                        // Verify we have corresponding multi raw nodes
                        assert!(match_with_nodes.multi_env_nodes.contains_key(var_name));
                    }
                    CaptureType::Transformed => {
                        println!("Transformed capture '{}': {}", var_name, env_node.text);
                        // Transformed captures might not have raw nodes
                    }
                }
            }
        }
    }
}
