------ lib.rs ------
``````
//! GitLab Code Parser Core
//!
//! A foundational library for parsing and analyzing code across multiple programming languages
//! using `ast-grep` and `tree-sitter` for pattern matching and AST analysis.

pub mod analyzer;
pub mod csharp;
pub mod definitions;
pub mod fqn;
pub mod imports;
pub mod java;
pub mod kotlin;
pub mod parser;
pub mod python;
pub mod references;
pub mod ruby;
pub mod rules;
pub mod rust;
pub mod typescript;
pub mod utils;

// Re-export commonly used types
pub use analyzer::{AnalysisResult, Analyzer};
pub use ast_grep_language::{LanguageExt, SupportLang};
pub use definitions::DefinitionLookup;
pub use parser::{LanguageParser, ParseResult, SupportedLanguage};
pub use rules::{MatchInfo, RuleManager};
pub use utils::{Position, Range};

/// The main result type for parsing operations
pub type Result<T> = std::result::Result<T, Error>;

/// Core error types for the parser
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Parse error: {0}")]
    Parse(String),

    #[error("Rule loading error: {0}")]
    RuleLoading(String),

    #[error("Language not supported: {0}")]
    UnsupportedLanguage(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("TOML serialization error: {0}")]
    TomlSer(#[from] toml::ser::Error),

    #[error("TOML deserialization error: {0}")]
    TomlDe(#[from] toml::de::Error),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        parser::{GenericParser, detect_language_from_path},
        rules::{RuleManager, run_rules},
    };
    use rustc_hash::FxHashMap;

    #[test]
    fn test_library_exports() {
        // Test that main exports are available
        let _: SupportedLanguage = SupportedLanguage::Ruby;
        let _: Result<()> = Ok(());
    }

    #[test]
    fn test_complete_ruby_parsing_workflow() -> Result<()> {
        // 1. Create parser
        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);

        // 2. Sample Ruby code
        let ruby_code = r#"
class Calculator
  def initialize
    @value = 0
  end

  def add(number)
    @value += number
    self
  end

  def subtract(number)
    @value -= number
    self
  end

  def result
    @value
  end
end

module MathUtils
  def self.square(n)
    n * n
  end
end

calc = Calculator.new
result = calc.add(5).subtract(2).result
squared = MathUtils.square(result)
"#;

        // 4. Parse the code
        let parse_result = parser.parse(ruby_code, Some("calculator.rb"))?;

        // 5. Verify results
        assert_eq!(parse_result.language, SupportedLanguage::Ruby);
        assert_eq!(parse_result.file_path.as_deref(), Some("calculator.rb"));
        assert!(!parse_result.ast.root().text().is_empty());

        println!("Parse result:");
        println!("  Language: {}", parse_result.language);
        println!("  File: {:?}", parse_result.file_path);
        println!("  AST root node: {}", parse_result.ast.root().kind());

        Ok(())
    }

    #[test]
    fn test_rule_loading_and_execution() -> Result<()> {
        // 1. Test language detection
        let language = detect_language_from_path("test.rb")?;
        assert_eq!(language, SupportedLanguage::Ruby);

        // 2. Create rule manager (automatically loads rules)
        let rule_manager = RuleManager::new(language);
        println!("Successfully loaded embedded rules for {language}");

        // 3. Test rule execution
        if !rule_manager.rules().is_empty() {
            let ruby_code = "class Test\n  def hello\n    puts 'world'\n  end\nend";
            let ast = language.to_support_lang().ast_grep(ruby_code);
            let matches = run_rules(&ast, Some("test.rb"), &rule_manager);

            println!("  Found {} matches", matches.len());
            for (i, m) in matches.iter().take(5).enumerate() {
                println!(
                    "    Match {}: {} (rule: {})",
                    i + 1,
                    m.match_info.matched.trim(),
                    m.match_info.rule_id
                );
            }
        }

        Ok(())
    }

    #[test]
    fn test_cross_language_support() -> Result<()> {
        let languages = [("test.rb", SupportedLanguage::Ruby)];

        for (file_path, expected_lang) in languages {
            let detected = detect_language_from_path(file_path)?;
            assert_eq!(detected, expected_lang);

            // Test parser creation for each language
            let parser = GenericParser::default_for_language(expected_lang);
            assert_eq!(parser.language(), expected_lang);
        }

        Ok(())
    }

    #[test]
    fn test_error_handling() {
        // Test unsupported language
        assert!(detect_language_from_path("unknown.xyz").is_err());
    }

    #[test]
    fn test_utility_functions() {
        use crate::rules::{MatchWithNodes, filter_matches_by_rule_id};

        // Create actual parsed nodes for testing
        let test_code = "class Test1\nend\nclass Test2\nend";
        let ast = SupportedLanguage::Ruby
            .to_support_lang()
            .ast_grep(test_code);
        let test_node1 = ast.root().child(0).unwrap();
        let test_node2 = ast.root().child(1).unwrap();

        // Create some sample matches
        let matches = vec![
            MatchWithNodes {
                match_info: MatchInfo {
                    rule_id: "test-rule-1".to_string().into_boxed_str(),
                    range: Range::new(Position::new(1, 0), Position::new(1, 5), (0, 5)),
                    matched: "test1".to_string(),
                    file: Some("test.rb".to_string().into_boxed_str()),
                    language: Some("Ruby".to_string().into_boxed_str()),
                    meta_var_map: FxHashMap::default(),
                },
                raw_node: test_node1,
                env_nodes: FxHashMap::default(),
                multi_env_nodes: FxHashMap::default(),
            },
            MatchWithNodes {
                match_info: MatchInfo {
                    rule_id: "test-rule-2".to_string().into_boxed_str(),
                    range: Range::new(Position::new(2, 0), Position::new(2, 5), (6, 11)),
                    matched: "test2".to_string(),
                    file: Some("test.rb".to_string().into_boxed_str()),
                    language: Some("Ruby".to_string().into_boxed_str()),
                    meta_var_map: FxHashMap::default(),
                },
                raw_node: test_node2,
                env_nodes: FxHashMap::default(),
                multi_env_nodes: FxHashMap::default(),
            },
        ];

        // Test filtering
        let filtered = filter_matches_by_rule_id(&matches, "test-rule-1");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].match_info.rule_id.as_ref(), "test-rule-1");
    }
}

``````

------ fqn.rs ------
``````
use std::sync::Arc;

use crate::utils::Range;

/// Generic FQN Part that can be language-specific
/// This allows for future extensibility where different languages
/// might need different metadata for their FQN parts
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FQNPart<T = String, M = ()> {
    /// The node type (e.g., "Module", "Class", "Function", "Method", "Variable")
    pub node_type: T,
    /// The simple name of the segment, e.g., "MyClass", "calculate_sum"
    pub node_name: String,
    /// The range of the node in the source code
    pub range: Range,
    /// Optional language-specific metadata
    pub metadata: Option<M>,
}

impl<T, M> FQNPart<T, M> {
    /// Create a new FQN part with just node type and name
    pub fn new(node_type: T, node_name: String, range: Range) -> Self {
        Self {
            node_type,
            node_name,
            range,
            metadata: None,
        }
    }

    /// Create a new FQN part with metadata
    pub fn with_metadata(node_type: T, node_name: String, range: Range, metadata: M) -> Self {
        Self {
            node_type,
            node_name,
            range,
            metadata: Some(metadata),
        }
    }
}

impl Fqn<FQNPart<String>> {
    pub fn to_string(&self, separator: &str) -> String {
        self.parts
            .iter()
            .map(|part| part.node_name.clone())
            .collect::<Vec<_>>()
            .join(separator)
    }
}

/// Generic FQN (Fully Qualified Name) data structure
/// Currently optimized for performance using Arc<Vec<String>> pattern from old MR
/// but designed to be extensible for future FQNPart<T> usage
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Fqn<T = String> {
    pub parts: Arc<Vec<T>>,
}

impl<T> Fqn<T> {
    /// Creates a new FQN from a vector of parts
    pub fn new(parts: Vec<T>) -> Self {
        Self {
            parts: Arc::new(parts),
        }
    }

    /// Returns true if this is a top-level definition (no namespace)
    pub fn is_top_level(&self) -> bool {
        self.parts.len() == 1
    }

    /// Get the number of parts in this FQN
    pub fn len(&self) -> usize {
        self.parts.len()
    }

    /// Check if the FQN is empty
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::{Position, Range};

    #[test]
    fn test_fqn_creation_and_basic_operations() {
        // Test basic FQN creation
        let fqn = Fqn::new(vec![
            "Module".to_string(),
            "Class".to_string(),
            "method".to_string(),
        ]);

        assert_eq!(fqn.len(), 3);
        assert!(!fqn.is_empty());
        assert!(!fqn.is_top_level());

        let top_level_fqn = Fqn::new(vec!["TopLevelMethod".to_string()]);
        assert!(top_level_fqn.is_top_level());
    }

    #[test]
    fn test_fqn_part_creation() {
        let part: FQNPart<String, ()> = FQNPart::new(
            "Class".to_string(),
            "MyClass".to_string(),
            Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
        );

        assert_eq!(part.node_type, "Class");
        assert_eq!(part.node_name, "MyClass");
        assert!(part.metadata.is_none());

        // Test with String metadata
        let part_with_metadata = FQNPart::with_metadata(
            "Method".to_string(),
            "my_method".to_string(),
            Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
            "public".to_string(),
        );

        assert_eq!(part_with_metadata.node_type, "Method");
        assert_eq!(part_with_metadata.node_name, "my_method");
        assert_eq!(part_with_metadata.metadata, Some("public".to_string()));
    }

    #[test]
    fn test_generic_fqn_with_fqn_parts() {
        let parts = vec![
            FQNPart::new(
                "Module".to_string(),
                "MyModule".to_string(),
                Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
            ),
            FQNPart::new(
                "Class".to_string(),
                "MyClass".to_string(),
                Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
            ),
            FQNPart::new(
                "Method".to_string(),
                "my_method".to_string(),
                Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
            ),
        ];

        let fqn: Fqn<FQNPart> = Fqn::new(parts);

        assert_eq!(fqn.len(), 3);
        assert!(!fqn.is_top_level());
        assert_eq!(fqn.parts[0].node_type, "Module");
        assert_eq!(fqn.parts[1].node_name, "MyClass");
        assert_eq!(fqn.parts[2].node_type, "Method");
    }

    #[test]
    fn test_fqn_part_with_custom_metadata() {
        // Test with custom metadata types
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        struct CustomMetadata {
            visibility: String,
            is_static: bool,
        }

        let part_with_custom_metadata = FQNPart::with_metadata(
            "Method".to_string(),
            "my_method".to_string(),
            Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
            CustomMetadata {
                visibility: "public".to_string(),
                is_static: false,
            },
        );

        assert_eq!(part_with_custom_metadata.node_type, "Method");
        assert_eq!(part_with_custom_metadata.node_name, "my_method");
        assert!(part_with_custom_metadata.metadata.is_some());
        assert_eq!(
            part_with_custom_metadata.metadata.unwrap().visibility,
            "public"
        );
    }
}

``````

------ rules.rs ------
``````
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
    Result,
    parser::SupportedLanguage,
    utils::{Position, Range},
};
use ast_grep_config::{CombinedScan, RuleConfig};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{
    AstGrep, Node,
    meta_var::{MetaVarEnv, MetaVariable},
};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

use serde::{Deserialize, Serialize};

/// Type alias for variables mapping
type MetaVarMap = FxHashMap<String, MetaVarNode>;

/// Type alias for single captured AST nodes mapping  
type SingleNodeMap<'t> = FxHashMap<String, Node<'t, StrDoc<SupportLang>>>;

/// Type alias for multi-captured AST nodes mapping
type MultiNodeMap<'t> = FxHashMap<String, Vec<Node<'t, StrDoc<SupportLang>>>>;

/// Small vector for variables
type SmallMetaVarVec = SmallVec<[String; 4]>;

/// Type of metavariable capture used in ast-grep patterns
///
/// Metavariables allow patterns to capture and reuse parts of the matched code:
/// - `$A` captures a single AST node (like a variable name or expression)
/// - `$$$A` captures multiple consecutive nodes (like function parameters)
/// - Transformed variables result from applying transformations to captured content
///
/// See:
/// https://ast-grep.github.io/guide/pattern-syntax.html#meta-variable-capturing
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
pub struct MetaVarNode {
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
    pub rule_id: Box<str>,

    /// Location of the entire match in the source code
    pub range: Range,

    /// The complete text that was matched by the pattern
    /// Example: For pattern `class $NAME {}`, might be "class MyClass {}"
    pub matched: String,

    /// Source file path where this match was found (if available)
    pub file: Option<Box<str>>,

    /// Programming language that was parsed to find this match
    pub language: Option<Box<str>>,

    /// Dictionary of all variables captured by the pattern
    /// Key: variable name (e.g., "NAME"), Value: details about what was captured
    pub meta_var_map: MetaVarMap,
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
    pub env_nodes: SingleNodeMap<'t>,

    /// Raw AST nodes for multi-captured variables ($$$A, $$$B, etc.)
    /// Key: variable name, Value: sequence of AST nodes that were captured
    pub multi_env_nodes: MultiNodeMap<'t>,
}

impl MatchInfo {
    /// Get details about a specific captured variable
    /// Returns None if the variable wasn't captured in this match
    pub fn get_env(&self, name: &str) -> Option<&MetaVarNode> {
        self.meta_var_map.get(name)
    }

    /// Check if a specific variable was captured in this match
    /// Useful for conditional logic based on what the pattern captured
    pub fn has_env(&self, name: &str) -> bool {
        self.meta_var_map.contains_key(name)
    }

    /// Get names of all variables captured in this match
    /// Useful for debugging or dynamic processing of captured variables
    pub fn env_names(&self) -> SmallMetaVarVec {
        self.meta_var_map.keys().cloned().collect()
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
            panic!("No rules available for language: {language:?}");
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
            SupportedLanguage::CSharp => {
                let csharp_rules = &*crate::csharp::csharp_ast::RULES_CONFIG;
                csharp_rules.iter().collect()
            }
            SupportedLanguage::Python => {
                // Load Python-specific rules (class definitions, function definitions, etc.)
                let python_rules = &*crate::python::python_ast::RULES_CONFIG;
                python_rules.iter().collect()
            }
            SupportedLanguage::TypeScript => {
                let ts_rules = &*crate::typescript::typescript_ast::RULES_CONFIG;
                ts_rules.iter().collect()
            }
            SupportedLanguage::Kotlin => {
                let kotlin_rules = &*crate::kotlin::kotlin_ast::RULES_CONFIG;
                kotlin_rules.iter().collect()
            }
            SupportedLanguage::Java => {
                let java_rules = &*crate::java::java_ast::RULES_CONFIG;
                java_rules.iter().collect()
            }
            SupportedLanguage::Rust => {
                let rust_rules = &*crate::rust::rust_ast::RULES_CONFIG;
                rust_rules.iter().collect()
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

        // Pre-allocate with reasonable capacity based on rules
        let estimated_capacity = self.rules.len();
        let mut results = Vec::with_capacity(estimated_capacity);

        // Process each rule's matches
        for (rule, matches) in scan_result.matches {
            for m in matches {
                // Extract position and range information
                let range = m.range();
                let start_pos = m.start_pos();
                let end_pos = m.end_pos();
                let node = m.get_node();

                // Convert ast-grep's variables to our structured format
                let (env, env_nodes, multi_env_nodes) = env_to_map_with_nodes(m.get_env());

                // Build high-level match information
                let match_info = MatchInfo {
                    rule_id: rule.id.clone().into_boxed_str(),
                    range: Range::new(
                        Position::new(start_pos.line(), start_pos.column(node)),
                        Position::new(end_pos.line(), end_pos.column(node)),
                        (range.start, range.end),
                    ),
                    matched: m.text().to_string(),
                    file: file_path.map(|s| s.to_string().into_boxed_str()),
                    language: Some(format!("{:?}", m.lang()).into_boxed_str()),
                    meta_var_map: env,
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
/// 1. MetaVarMap - High-level variable information
/// 2. SingleNodeMap - Raw nodes for single captures  
/// 3. MultiNodeMap - Raw nodes for multi-captures
///
/// Note that this logic has been largely borrowed from
/// https://github.com/ast-grep/ast-grep.github.io/blob/main/src/utils.rs
fn env_to_map_with_nodes<'t>(
    env: &MetaVarEnv<'t, StrDoc<SupportLang>>,
) -> (MetaVarMap, SingleNodeMap<'t>, MultiNodeMap<'t>) {
    // Pre-allocate HashMaps with reasonable capacity
    let mut map = FxHashMap::with_capacity_and_hasher(8, Default::default());
    let mut node_map = FxHashMap::with_capacity_and_hasher(8, Default::default());
    let mut multi_node_map = FxHashMap::with_capacity_and_hasher(4, Default::default());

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
                        MetaVarNode {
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
                        MetaVarNode {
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

                // Optimize string concatenation by pre-calculating total length
                let total_len: usize = nodes.iter().map(|n| n.text().len()).sum();
                let mut text = String::with_capacity(total_len);
                for node in &nodes {
                    text.push_str(&node.text());
                }

                map.insert(
                    name.clone(),
                    MetaVarNode {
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
        .filter(|m| m.match_info.rule_id.as_ref() == rule_id)
        .collect()
}

/// Group matches by the rule that produced them
pub fn group_matches_by_rule_id<'a, 't>(
    matches: &'a [MatchWithNodes<'t>],
) -> FxHashMap<String, Vec<&'a MatchWithNodes<'t>>> {
    let mut grouped = FxHashMap::with_capacity_and_hasher(matches.len() / 2, Default::default());
    for m in matches {
        grouped
            .entry(m.match_info.rule_id.to_string())
            .or_insert_with(Vec::new)
            .push(m);
    }
    grouped
}

/// Extract all captured variables from a set of matches
pub fn extract_all_meta_vars(matches: &[MatchInfo]) -> Vec<(String, String)> {
    // Pre-allocate based on estimated variable count
    let estimated_vars = matches.len() * 2; // Estimate 2 variables per match
    let mut vars = Vec::with_capacity(estimated_vars);

    for m in matches {
        for (var_name, env_node) in &m.meta_var_map {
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
        let env_node = MetaVarNode {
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
            rule_id: "test-rule".to_string().into_boxed_str(),
            range: Range::new(Position::new(1, 0), Position::new(1, 4), (0, 4)),
            matched: "test".to_string(),
            file: None,
            language: None,
            meta_var_map: FxHashMap::default(),
        };

        assert_eq!(match_info.rule_id.as_ref(), "test-rule");
        assert_eq!(match_info.matched, "test");
        assert_eq!(match_info.line_span(), 1);
        assert_eq!(match_info.byte_length(), 4);
    }

    #[test]
    fn test_match_info_methods() {
        let mut env = FxHashMap::default();
        env.insert(
            "NAME".to_string(),
            MetaVarNode {
                text: "TestClass".to_string(),
                range: (0, 6, 0, 15),
                byte_offset: (6, 15),
                capture_type: CaptureType::Single,
            },
        );
        env.insert(
            "BODY".to_string(),
            MetaVarNode {
                text: "method body".to_string(),
                range: (1, 2, 3, 5),
                byte_offset: (20, 31),
                capture_type: CaptureType::Multi,
            },
        );

        let match_info = MatchInfo {
            rule_id: "test-rule".to_string().into_boxed_str(),
            range: Range::new(Position::new(0, 0), Position::new(4, 3), (0, 50)),
            matched: "class TestClass\n  method body\nend".to_string(),
            file: Some("test.rb".to_string().into_boxed_str()),
            language: Some("Ruby".to_string().into_boxed_str()),
            meta_var_map: env,
        };

        // Test get_env method
        assert!(match_info.get_env("NAME").is_some());
        assert_eq!(match_info.get_env("NAME").unwrap().text, "TestClass");
        assert!(match_info.get_env("NONEXISTENT").is_none());

        // Test has_env method
        assert!(match_info.has_env("NAME"));
        assert!(match_info.has_env("BODY"));
        assert!(!match_info.has_env("NONEXISTENT"));

        // Test env_names method
        let names = match_info.env_names();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"NAME".to_string()));
        assert!(names.contains(&"BODY".to_string()));

        // Test line_span and byte_length
        assert_eq!(match_info.line_span(), 5); // 0 to 4 inclusive
        assert_eq!(match_info.byte_length(), 50);
    }

    #[test]
    fn test_rule_manager_creation() {
        let manager = RuleManager::new(SupportedLanguage::Ruby);
        assert_eq!(manager.language, SupportedLanguage::Ruby);
        assert!(!manager.rules().is_empty());
    }

    #[test]
    fn test_run_rules_function() {
        let manager = RuleManager::new(SupportedLanguage::Ruby);
        let ruby_code = "class TestClass\n  def test_method\n    puts 'hello'\n  end\nend";
        let ast = SupportedLanguage::Ruby
            .to_support_lang()
            .ast_grep(ruby_code);

        let matches = run_rules(&ast, Some("test.rb"), &manager);
        assert!(!matches.is_empty());

        let matches_no_path = run_rules(&ast, None, &manager);
        assert!(!matches_no_path.is_empty());

        for m in &matches {
            assert_eq!(
                m.match_info.file,
                Some("test.rb".to_string().into_boxed_str())
            );
        }
        for m in &matches_no_path {
            assert_eq!(m.match_info.file, None);
        }
    }

    #[test]
    fn test_filter_matches_by_rule_id() {
        let test_code = "class Test1\nend\nclass Test2\nend";
        let ast = SupportedLanguage::Ruby
            .to_support_lang()
            .ast_grep(test_code);
        let test_node1 = ast.root().child(0).unwrap();
        let test_node2 = ast.root().child(1).unwrap();

        let matches = vec![
            MatchWithNodes {
                match_info: MatchInfo {
                    rule_id: "rule1".to_string().into_boxed_str(),
                    range: Range::new(Position::new(1, 0), Position::new(1, 4), (0, 4)),
                    matched: "test1".to_string(),
                    file: None,
                    language: None,
                    meta_var_map: FxHashMap::default(),
                },
                raw_node: test_node1.clone(),
                env_nodes: FxHashMap::default(),
                multi_env_nodes: FxHashMap::default(),
            },
            MatchWithNodes {
                match_info: MatchInfo {
                    rule_id: "rule2".to_string().into_boxed_str(),
                    range: Range::new(Position::new(2, 0), Position::new(2, 4), (5, 9)),
                    matched: "test2".to_string(),
                    file: None,
                    language: None,
                    meta_var_map: FxHashMap::default(),
                },
                raw_node: test_node2.clone(),
                env_nodes: FxHashMap::default(),
                multi_env_nodes: FxHashMap::default(),
            },
        ];

        let filtered = filter_matches_by_rule_id(&matches, "rule1");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].match_info.rule_id.as_ref(), "rule1");

        let empty_filtered = filter_matches_by_rule_id(&matches, "non-existent");
        assert_eq!(empty_filtered.len(), 0);
    }

    #[test]
    fn test_group_matches_by_rule_id() {
        let test_code = "class Test1\nend\nclass Test2\nend";
        let ast = SupportedLanguage::Ruby
            .to_support_lang()
            .ast_grep(test_code);
        let test_node1 = ast.root().child(0).unwrap();
        let test_node2 = ast.root().child(1).unwrap();

        let matches = vec![
            MatchWithNodes {
                match_info: MatchInfo {
                    rule_id: "rule1".to_string().into_boxed_str(),
                    range: Range::new(Position::new(1, 0), Position::new(1, 4), (0, 4)),
                    matched: "test1".to_string(),
                    file: None,
                    language: None,
                    meta_var_map: FxHashMap::default(),
                },
                raw_node: test_node1.clone(),
                env_nodes: FxHashMap::default(),
                multi_env_nodes: FxHashMap::default(),
            },
            MatchWithNodes {
                match_info: MatchInfo {
                    rule_id: "rule1".to_string().into_boxed_str(), // Same rule ID
                    range: Range::new(Position::new(2, 0), Position::new(2, 4), (5, 9)),
                    matched: "test2".to_string(),
                    file: None,
                    language: None,
                    meta_var_map: FxHashMap::default(),
                },
                raw_node: test_node2.clone(),
                env_nodes: FxHashMap::default(),
                multi_env_nodes: FxHashMap::default(),
            },
            MatchWithNodes {
                match_info: MatchInfo {
                    rule_id: "rule2".to_string().into_boxed_str(), // Different rule ID
                    range: Range::new(Position::new(3, 0), Position::new(3, 4), (10, 14)),
                    matched: "test3".to_string(),
                    file: None,
                    language: None,
                    meta_var_map: FxHashMap::default(),
                },
                raw_node: test_node1.clone(),
                env_nodes: FxHashMap::default(),
                multi_env_nodes: FxHashMap::default(),
            },
        ];

        let grouped = group_matches_by_rule_id(&matches);
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped.get("rule1").unwrap().len(), 2);
        assert_eq!(grouped.get("rule2").unwrap().len(), 1);

        let empty_grouped = group_matches_by_rule_id(&[]);
        assert!(empty_grouped.is_empty());
    }

    #[test]
    fn test_extract_all_meta_vars() {
        let mut env1 = FxHashMap::default();
        env1.insert(
            "NAME".to_string(),
            MetaVarNode {
                text: "TestClass".to_string(),
                range: (0, 6, 0, 15),
                byte_offset: (6, 15),
                capture_type: CaptureType::Single,
            },
        );

        let mut env2 = FxHashMap::default();
        env2.insert(
            "METHOD".to_string(),
            MetaVarNode {
                text: "test_method".to_string(),
                range: (1, 6, 1, 17),
                byte_offset: (20, 31),
                capture_type: CaptureType::Single,
            },
        );
        env2.insert(
            "BODY".to_string(),
            MetaVarNode {
                text: "puts 'hello'".to_string(),
                range: (2, 4, 2, 16),
                byte_offset: (35, 47),
                capture_type: CaptureType::Multi,
            },
        );

        let matches = vec![
            MatchInfo {
                rule_id: "rule1".to_string().into_boxed_str(),
                range: Range::new(Position::new(0, 0), Position::new(1, 3), (0, 20)),
                matched: "class TestClass".to_string(),
                file: None,
                language: None,
                meta_var_map: env1,
            },
            MatchInfo {
                rule_id: "rule2".to_string().into_boxed_str(),
                range: Range::new(Position::new(1, 0), Position::new(3, 5), (20, 50)),
                matched: "def test_method\n  puts 'hello'\nend".to_string(),
                file: None,
                language: None,
                meta_var_map: env2,
            },
        ];

        let vars = extract_all_meta_vars(&matches);
        assert_eq!(vars.len(), 3);

        // Check that all variables are present
        let var_names: Vec<_> = vars.iter().map(|(name, _)| name.as_str()).collect();
        assert!(var_names.contains(&"NAME"));
        assert!(var_names.contains(&"METHOD"));
        assert!(var_names.contains(&"BODY"));

        // Check specific values
        for (name, value) in &vars {
            match name.as_str() {
                "NAME" => assert_eq!(value, "TestClass"),
                "METHOD" => assert_eq!(value, "test_method"),
                "BODY" => assert_eq!(value, "puts 'hello'"),
                _ => panic!("Unexpected variable name: {name}"),
            }
        }

        // Test with empty matches
        let empty_vars = extract_all_meta_vars(&[]);
        assert!(empty_vars.is_empty());
    }

    #[test]
    fn test_ruby_rule_manager() {
        let manager = RuleManager::new(SupportedLanguage::Ruby);

        assert_eq!(manager.language, SupportedLanguage::Ruby);
        assert_eq!(manager.rules().len(), 1); // definitions only

        let ruby_code = "class Test\n  def hello\n    puts 'world'\n  end\nend";
        let ast = SupportedLanguage::Ruby
            .to_support_lang()
            .ast_grep(ruby_code);
        let matches = manager.execute_rules(&ast, Some("test.rb")).unwrap();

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

            // Test access to variables' raw nodes (single captures)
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
            for (var_name, env_node) in &match_with_nodes.match_info.meta_var_map {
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

        let rule_ids: Vec<_> = manager.rules().iter().map(|r| &r.id).collect();
        assert!(rule_ids.contains(&&"ruby-definitions".to_string()));
    }

    #[test]
    fn test_capture_types() {
        let manager = RuleManager::new(SupportedLanguage::Ruby);

        let ruby_code = "class TestClass\n  def test_method\n    puts 'hello'\n  end\nend";
        let ast = SupportedLanguage::Ruby
            .to_support_lang()
            .ast_grep(ruby_code);

        let matches_with_nodes = manager.execute_rules(&ast, Some("test.rb")).unwrap();
        assert!(!matches_with_nodes.is_empty());

        for match_with_nodes in &matches_with_nodes {
            for (var_name, env_node) in &match_with_nodes.match_info.meta_var_map {
                match env_node.capture_type {
                    CaptureType::Single => {
                        println!("Single capture '{}': {}", var_name, env_node.text);
                        assert!(match_with_nodes.env_nodes.contains_key(var_name));
                    }
                    CaptureType::Multi => {
                        println!("Multi capture '{}': {}", var_name, env_node.text);
                        assert!(match_with_nodes.multi_env_nodes.contains_key(var_name));
                    }
                    CaptureType::Transformed => {
                        println!("Transformed capture '{}': {}", var_name, env_node.text);
                    }
                }
            }
        }
    }

    #[test]
    fn test_capture_type_variants() {
        let single = CaptureType::Single;
        let multi = CaptureType::Multi;
        let transformed = CaptureType::Transformed;

        assert_eq!(format!("{single:?}"), "Single");
        assert_eq!(format!("{multi:?}"), "Multi");
        assert_eq!(format!("{transformed:?}"), "Transformed");

        let single_clone = single.clone();
        assert_eq!(single, single_clone);
    }

    #[test]
    fn test_match_with_nodes_structure() {
        let test_code = "class Test\nend";
        let ast = SupportedLanguage::Ruby
            .to_support_lang()
            .ast_grep(test_code);
        let test_node = ast.root().child(0).unwrap(); // This will be the class node, not program

        let mut env = FxHashMap::default();
        env.insert(
            "NAME".to_string(),
            MetaVarNode {
                text: "Test".to_string(),
                range: (0, 6, 0, 10),
                byte_offset: (6, 10),
                capture_type: CaptureType::Single,
            },
        );

        let mut env_nodes = FxHashMap::default();
        env_nodes.insert("NAME".to_string(), test_node.clone());

        let match_with_nodes = MatchWithNodes {
            match_info: MatchInfo {
                rule_id: "test-rule".to_string().into_boxed_str(),
                range: Range::new(Position::new(0, 0), Position::new(1, 3), (0, 13)),
                matched: test_code.to_string(),
                file: Some("test.rb".to_string().into_boxed_str()),
                language: Some("Ruby".to_string().into_boxed_str()),
                meta_var_map: env,
            },
            raw_node: test_node.clone(),
            env_nodes,
            multi_env_nodes: FxHashMap::default(),
        };

        assert_eq!(match_with_nodes.match_info.rule_id.as_ref(), "test-rule");
        assert_eq!(match_with_nodes.raw_node.kind(), "class");
        assert!(match_with_nodes.env_nodes.contains_key("NAME"));
        assert!(match_with_nodes.multi_env_nodes.is_empty());
    }

    #[test]
    fn test_rule_execution_error_handling() {
        let manager = RuleManager::new(SupportedLanguage::Ruby);

        let empty_ast = SupportedLanguage::Ruby.to_support_lang().ast_grep("");
        let matches = manager.execute_rules(&empty_ast, None);
        assert!(matches.is_ok());

        let simple_ast = SupportedLanguage::Ruby
            .to_support_lang()
            .ast_grep("puts 'hello'");
        let matches = manager.execute_rules(&simple_ast, Some("simple.rb"));
        assert!(matches.is_ok());
    }

    #[test]
    fn test_env_node_all_fields() {
        let env_node = MetaVarNode {
            text: "example_text".to_string(),
            range: (1, 5, 2, 10),
            byte_offset: (15, 27),
            capture_type: CaptureType::Multi,
        };

        assert_eq!(env_node.text, "example_text");
        assert_eq!(env_node.range, (1, 5, 2, 10));
        assert_eq!(env_node.byte_offset, (15, 27));
        assert_eq!(env_node.capture_type, CaptureType::Multi);
    }

    #[test]
    fn test_match_info_with_captures() {
        let mut env = FxHashMap::default();
        env.insert(
            "CLASS_NAME".to_string(),
            MetaVarNode {
                text: "MyClass".to_string(),
                range: (0, 6, 0, 13),
                byte_offset: (6, 13),
                capture_type: CaptureType::Single,
            },
        );
        env.insert(
            "METHODS".to_string(),
            MetaVarNode {
                text: "def foo; end\ndef bar; end".to_string(),
                range: (1, 2, 3, 5),
                byte_offset: (16, 41),
                capture_type: CaptureType::Multi,
            },
        );

        let match_info = MatchInfo {
            rule_id: "class-with-methods".to_string().into_boxed_str(),
            range: Range::new(Position::new(0, 0), Position::new(4, 3), (0, 44)),
            matched: "class MyClass\n  def foo; end\n  def bar; end\nend".to_string(),
            file: Some("my_class.rb".to_string().into_boxed_str()),
            language: Some("Ruby".to_string().into_boxed_str()),
            meta_var_map: env,
        };

        assert!(match_info.has_env("CLASS_NAME"));
        assert!(match_info.has_env("METHODS"));
        assert!(!match_info.has_env("NONEXISTENT"));

        let class_name = match_info.get_env("CLASS_NAME").unwrap();
        assert_eq!(class_name.text, "MyClass");
        assert_eq!(class_name.capture_type, CaptureType::Single);

        let methods = match_info.get_env("METHODS").unwrap();
        assert_eq!(methods.capture_type, CaptureType::Multi);

        let env_names = match_info.env_names();
        assert_eq!(env_names.len(), 2);
        assert!(env_names.contains(&"CLASS_NAME".to_string()));
        assert!(env_names.contains(&"METHODS".to_string()));

        assert_eq!(match_info.line_span(), 5);
        assert_eq!(match_info.byte_length(), 44);
    }

    #[test]
    fn test_rule_manager_edge_cases() {
        let manager = RuleManager::new(SupportedLanguage::Ruby);

        // Test with different types of Ruby code
        let test_cases = vec![
            ("", "empty.rb"),
            ("puts 'hello'", "simple.rb"),
            ("# just a comment", "comment.rb"),
            ("1 + 2", "expression.rb"),
        ];

        for (code, filename) in test_cases {
            let ast = SupportedLanguage::Ruby.to_support_lang().ast_grep(code);
            let result = manager.execute_rules(&ast, Some(filename));
            assert!(result.is_ok(), "Should handle code: {code}");

            let matches = result.unwrap();
            for m in &matches {
                assert_eq!(
                    m.match_info.file,
                    Some(filename.to_string().into_boxed_str())
                );
            }
        }
    }

    #[test]
    fn test_match_info_empty_env() {
        let match_info = MatchInfo {
            rule_id: "empty-env-rule".to_string().into_boxed_str(),
            range: Range::new(Position::new(0, 0), Position::new(0, 10), (0, 10)),
            matched: "simple code".to_string(),
            file: None,
            language: Some("Ruby".to_string().into_boxed_str()),
            meta_var_map: FxHashMap::default(),
        };

        assert!(match_info.env_names().is_empty());
        assert!(!match_info.has_env("anything"));
        assert!(match_info.get_env("anything").is_none());
        assert_eq!(match_info.line_span(), 1);
        assert_eq!(match_info.byte_length(), 10);
    }

    #[test]
    fn test_range_and_position_integration() {
        use crate::utils::{Position, Range};

        let start = Position::new(1, 5);
        let end = Position::new(3, 10);
        let range = Range::new(start, end, (15, 45));

        let match_info = MatchInfo {
            rule_id: "integration-test".to_string().into_boxed_str(),
            range,
            matched: "test\ncode\nhere".to_string(),
            file: Some("integration.rb".to_string().into_boxed_str()),
            language: Some("Ruby".to_string().into_boxed_str()),
            meta_var_map: FxHashMap::default(),
        };

        assert_eq!(match_info.line_span(), 3);
        assert_eq!(match_info.byte_length(), 30);
    }
}

``````

------ utils.rs ------
``````
//! Common utilities and types for the parser core

use ast_grep_core::Node;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_language::SupportLang;
use serde::{Deserialize, Serialize};

/// Represents a position in source code (line, column)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

impl Position {
    pub const fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }
}

/// Represents a range in source code (start and end positions)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Range {
    pub start: Position,
    pub end: Position,
    pub byte_offset: (usize, usize),
}

impl Range {
    pub const fn new(start: Position, end: Position, byte_offset: (usize, usize)) -> Self {
        Self {
            start,
            end,
            byte_offset,
        }
    }

    pub fn empty() -> Self {
        Self {
            start: Position::new(0, 0),
            end: Position::new(0, 0),
            byte_offset: (0, 0),
        }
    }

    /// Check if a position is within this range
    pub fn contains(&self, pos: &Position) -> bool {
        use std::cmp::Ordering;

        let starts_before_or_eq = match self.start.line.cmp(&pos.line) {
            Ordering::Less => true,
            Ordering::Equal => self.start.column <= pos.column,
            Ordering::Greater => false,
        };

        let ends_after_or_eq = match self.end.line.cmp(&pos.line) {
            Ordering::Greater => true,
            Ordering::Equal => self.end.column >= pos.column,
            Ordering::Less => false,
        };

        starts_before_or_eq && ends_after_or_eq
    }

    /// Get the size of the range in lines
    pub const fn line_span(&self) -> usize {
        self.end.line.saturating_sub(self.start.line) + 1
    }

    /// Get the byte length of the range
    pub const fn byte_length(&self) -> usize {
        self.byte_offset.1.saturating_sub(self.byte_offset.0)
    }
}

pub fn compare_positions(p1: &Position, p2: &Position) -> std::cmp::Ordering {
    p1.line
        .cmp(&p2.line)
        .then_with(|| p1.column.cmp(&p2.column))
}

/// Convert a tree-sitter node to a Range
pub fn node_to_range(node: &Node<StrDoc<SupportLang>>) -> Range {
    let start_pos = node.start_pos();
    let end_pos = node.end_pos();
    let byte_range = node.range();

    Range::new(
        Position::new(start_pos.line(), start_pos.column(node)),
        Position::new(end_pos.line(), end_pos.column(node)),
        (byte_range.start, byte_range.end),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_position_creation() {
        let pos = Position::new(5, 10);
        assert_eq!(pos.line, 5);
        assert_eq!(pos.column, 10);
    }

    #[test]
    fn test_range_contains() {
        let range = Range::new(Position::new(1, 0), Position::new(3, 10), (0, 50));

        assert!(range.contains(&Position::new(2, 5)));
        assert!(range.contains(&Position::new(1, 0)));
        assert!(range.contains(&Position::new(3, 10)));
        assert!(!range.contains(&Position::new(0, 5)));
        assert!(!range.contains(&Position::new(4, 0)));
    }

    #[test]
    fn test_range_metrics() {
        let range = Range::new(Position::new(1, 0), Position::new(3, 10), (0, 50));

        assert_eq!(range.line_span(), 3);
        assert_eq!(range.byte_length(), 50);
    }

    #[test]
    fn test_compare_positions() {
        let p1 = Position::new(1, 5);
        let p2 = Position::new(2, 3);
        let p3 = Position::new(1, 10);

        assert_eq!(compare_positions(&p1, &p2), std::cmp::Ordering::Less);
        assert_eq!(compare_positions(&p2, &p1), std::cmp::Ordering::Greater);
        assert_eq!(compare_positions(&p1, &p3), std::cmp::Ordering::Less);
        assert_eq!(compare_positions(&p1, &p1), std::cmp::Ordering::Equal);
    }

    #[test]
    fn test_range_contains_edge_cases() {
        let range = Range::new(Position::new(2, 5), Position::new(2, 15), (10, 20));

        // Test same line range
        assert!(range.contains(&Position::new(2, 5))); // start boundary
        assert!(range.contains(&Position::new(2, 10))); // middle
        assert!(range.contains(&Position::new(2, 15))); // end boundary
        assert!(!range.contains(&Position::new(2, 4))); // before start
        assert!(!range.contains(&Position::new(2, 16))); // after end
        assert!(!range.contains(&Position::new(1, 10))); // line before
        assert!(!range.contains(&Position::new(3, 10))); // line after
    }

    #[test]
    fn test_const_functions() {
        // Test that const functions work at compile time
        const POS: Position = Position::new(1, 2);
        const RANGE: Range = Range::new(POS, Position::new(3, 4), (0, 10));

        assert_eq!(POS.line, 1);
        assert_eq!(POS.column, 2);
        assert_eq!(RANGE.line_span(), 3);
        assert_eq!(RANGE.byte_length(), 10);
    }
}

``````

------ parser.rs ------
``````
//! Core parser traits and implementations

use crate::{Error, Result};
use ast_grep_config::{GlobalRules, RuleConfig, from_yaml_string};
use ast_grep_core::AstGrep;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_language::{LanguageExt, SupportLang};
use once_cell::sync::Lazy;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::borrow::Cow;
use std::fmt;

macro_rules! define_languages {
    (
        $(
            $variant:ident {
                name: $name:literal,
                extensions: [$($ext:literal),+],
                names: [$($lang_name:literal),+]
            }
        ),+ $(,)?
    ) => {
        /// Supported languages for parsing
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum SupportedLanguage {
            $($variant),+
        }

        $(
            paste::paste! {
                const [<$variant:upper _EXTENSIONS>]: &[&str] = &[$($ext),+];
            }
        )+

        impl SupportedLanguage {
            /// Convert to ast-grep's SupportLang
            pub fn to_support_lang(&self) -> SupportLang {
                match self {
                    $(SupportedLanguage::$variant => SupportLang::$variant),+
                }
            }

            pub const fn as_str(&self) -> &'static str {
                match self {
                    $(SupportedLanguage::$variant => $name),+
                }
            }

            pub const fn file_extensions(&self) -> &'static [&'static str] {
                match self {
                    $(SupportedLanguage::$variant => paste::paste! { [<$variant:upper _EXTENSIONS>] }),+
                }
            }
        }

        static EXTENSION_MAP: Lazy<FxHashMap<&'static str, SupportedLanguage>> = Lazy::new(|| {
            let mut map = FxHashMap::default();
            $(
                $(
                    map.insert($ext, SupportedLanguage::$variant);
                )+
            )+
            map
        });
        /// Detect language from a pre-computed file extension
        ///
        /// # Arguments
        /// * `extension` - The file extension without the dot (e.g., "rb", "py")
        ///
        /// # Example
        /// ```
        /// use parser_core::parser::detect_language_from_extension;
        /// let lang = detect_language_from_extension("rb").unwrap();
        /// ```
        pub fn detect_language_from_extension(extension: &str) -> Result<SupportedLanguage> {
            match extension {
                $($(
                    $ext => Ok(SupportedLanguage::$variant),
                )+)+
                _ => Err(Error::UnsupportedLanguage(format!(
                    "Unsupported file extension: {}",
                    extension
                ))),
            }
        }

        pub fn detect_language_from_path(file_path: &str) -> Result<SupportedLanguage> {
            let path = std::path::Path::new(file_path);
            let extension = path
                .extension()
                .and_then(|ext| ext.to_str())
                .ok_or_else(|| Error::UnsupportedLanguage("No file extension".to_string()))?;

            EXTENSION_MAP
                .get(extension)
                .copied()
                .ok_or_else(|| Error::UnsupportedLanguage(format!(
                    "Unsupported file extension: {}",
                    extension
                )))
        }

        pub fn get_supported_extensions() -> SmallVec<[&'static str; 11]> {
            let mut extensions = SmallVec::new();
            $(
                extensions.extend_from_slice(paste::paste! { [<$variant:upper _EXTENSIONS>] });
            )+
            extensions
        }
    };
}

define_languages! {
    Ruby {
        // string representation of the language
        name: "ruby",
        // file extensions that are associated with the language
        extensions: ["rb", "rbw", "rake", "gemspec"],
        // names that are associated with the language
        // eg. for typescript, we have both "typescript" and "javascript"
        // since the typescript parser can parse both javascript and typescript files
        names: ["ruby"]
    },
    Python {
        name: "python",
        extensions: ["py"],
        names: ["python"]
    },
    TypeScript {
        name: "typescript",
        extensions: ["js", "ts"],
        names: ["typescript", "javascript"]
    },
    Kotlin {
        name: "kotlin",
        extensions: ["kt", "kts"],
        names: ["kotlin"]
    },
    CSharp {
        name: "csharp",
        extensions: ["cs"],
        names: ["csharp"]
    },
    Java {
        name: "java",
        extensions: ["java"],
        names: ["java"]
    },
    Rust {
        name: "rust",
        extensions: ["rs"],
        names: ["rust"]
    }
}

impl fmt::Display for SupportedLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// Load rules from YAML string for a specific language
pub fn load_rules_from_yaml(yaml: &str, lang: SupportedLanguage) -> Vec<RuleConfig<SupportLang>> {
    let globals = GlobalRules::default();
    from_yaml_string::<SupportLang>(yaml, &globals)
        .expect("Failed to parse YAML rules")
        .into_iter()
        .filter(|rule| rule.language == lang.to_support_lang())
        .collect()
}

/// Result of parsing operations
#[derive(Clone)]
pub struct ParseResult<'a> {
    /// The language that was parsed
    pub language: SupportedLanguage,

    /// File path (if available)
    pub file_path: Option<Cow<'a, str>>,

    /// The AST grep instance for further rule matching
    pub ast: AstGrep<StrDoc<SupportLang>>,
}

impl<'a> ParseResult<'a> {
    /// Create a new ParseResult
    pub fn new(
        language: SupportedLanguage,
        file_path: Option<&'a str>,
        ast: AstGrep<StrDoc<SupportLang>>,
    ) -> Self {
        Self {
            language,
            file_path: file_path.map(Cow::Borrowed),
            ast,
        }
    }
}

/// Core trait for language parsers
pub trait LanguageParser {
    fn parse<'a>(&self, code: &str, file_path: Option<&'a str>) -> Result<ParseResult<'a>>;

    fn language(&self) -> SupportedLanguage;

    fn parse_ast(&self, code: &str) -> Result<AstGrep<StrDoc<SupportLang>>> {
        let ast = self.language().to_support_lang().ast_grep(code);

        if ast.root().text().is_empty() && !code.is_empty() {
            return Err(Error::Parse(
                "Failed to parse AST - empty result".to_string(),
            ));
        }

        Ok(ast)
    }
}

/// A generic parser implementation that can be configured for different languages
#[derive(Debug, Clone)]
pub struct GenericParser {
    language: SupportedLanguage,
}

impl GenericParser {
    pub const fn new(language: SupportedLanguage) -> Self {
        Self { language }
    }

    pub const fn default_for_language(language: SupportedLanguage) -> Self {
        Self::new(language)
    }

    pub const fn language(&self) -> SupportedLanguage {
        self.language
    }
}

impl LanguageParser for GenericParser {
    fn parse<'a>(&self, code: &str, file_path: Option<&'a str>) -> Result<ParseResult<'a>> {
        let ast = self.parse_ast(code)?;

        Ok(ParseResult::new(self.language, file_path, ast))
    }

    fn language(&self) -> SupportedLanguage {
        self.language
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_supported_language_conversion() {
        assert_eq!(SupportedLanguage::Ruby.as_str(), "ruby");
        assert_eq!(SupportedLanguage::Python.as_str(), "python");
    }

    #[test]
    fn test_all_ruby_file_extensions() {
        let extensions = SupportedLanguage::Ruby.file_extensions();
        assert!(extensions.contains(&"rb"));
        assert!(extensions.contains(&"rbw"));
        assert!(extensions.contains(&"rake"));
        assert!(extensions.contains(&"gemspec"));
        assert_eq!(extensions.len(), 4);
    }

    #[test]
    fn test_all_python_file_extensions() {
        let extensions = SupportedLanguage::Python.file_extensions();
        assert!(extensions.contains(&"py"));
        assert_eq!(extensions.len(), 1);
    }

    #[test]
    fn test_language_detection() {
        assert_eq!(
            detect_language_from_path("test.rb").unwrap(),
            SupportedLanguage::Ruby
        );
        assert_eq!(
            detect_language_from_path("test.py").unwrap(),
            SupportedLanguage::Python
        );
        assert!(detect_language_from_path("unknown.xyz").is_err());
    }

    #[test]
    fn test_detect_language_from_extension() {
        // Test the new optimized function
        assert_eq!(
            detect_language_from_extension("rb").unwrap(),
            SupportedLanguage::Ruby
        );
        assert_eq!(
            detect_language_from_extension("rbw").unwrap(),
            SupportedLanguage::Ruby
        );
        assert_eq!(
            detect_language_from_extension("rake").unwrap(),
            SupportedLanguage::Ruby
        );
        assert_eq!(
            detect_language_from_extension("gemspec").unwrap(),
            SupportedLanguage::Ruby
        );
        assert_eq!(
            detect_language_from_extension("py").unwrap(),
            SupportedLanguage::Python
        );

        // Test error case
        assert!(detect_language_from_extension("unknown").is_err());
        assert!(detect_language_from_extension("xyz").is_err());
        // Test that the result matches the path-based version
        assert_eq!(
            detect_language_from_extension("rb").unwrap(),
            detect_language_from_path("test.rb").unwrap()
        );
        assert_eq!(
            detect_language_from_extension("py").unwrap(),
            detect_language_from_path("test.py").unwrap()
        );
    }

    #[test]
    fn test_detect_language_consistency() {
        // Ensure both methods return the same results
        let test_files = vec![
            ("test.rb", "rb"),
            ("script.rbw", "rbw"),
            ("Rakefile.rake", "rake"),
            ("gem.gemspec", "gemspec"),
        ];

        for (file_path, extension) in test_files {
            let path_result = detect_language_from_path(file_path);
            let ext_result = detect_language_from_extension(extension);

            assert_eq!(
                path_result.unwrap(),
                ext_result.unwrap(),
                "Results should match for file: {file_path} with extension: {extension}"
            );
        }
    }

    #[test]
    fn test_parser_creation() {
        let parser = GenericParser::new(SupportedLanguage::Ruby);
        assert_eq!(parser.language(), SupportedLanguage::Ruby);
    }

    #[test]
    fn test_parse_simple_ruby() -> Result<()> {
        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let code = "class Test\n  def hello\n    puts 'world'\n  end\nend";
        let result = parser.parse(code, Some("test.rb"))?;

        assert_eq!(result.language, SupportedLanguage::Ruby);
        assert_eq!(result.file_path.as_deref(), Some("test.rb"));
        assert!(!result.ast.root().text().is_empty());

        Ok(())
    }

    #[test]
    fn test_parse_simple_python() -> Result<()> {
        let parser = GenericParser::default_for_language(SupportedLanguage::Python);
        let code = "class Test:\n  def hello(self):\n    print('world')\n";
        let result = parser.parse(code, Some("test.py"))?;

        assert_eq!(result.language, SupportedLanguage::Python);
        assert_eq!(result.file_path.as_deref(), Some("test.py"));
        assert!(!result.ast.root().text().is_empty());

        Ok(())
    }

    #[test]
    fn test_load_rules_from_yaml() {
        // Test that the function exists and can handle basic cases
        // The actual YAML format is complex, so we just test basic functionality
        let valid_yaml = r#"
id: test-rule
language: Ruby
rule:
  pattern: "puts $MSG"
"#;

        let result =
            std::panic::catch_unwind(|| load_rules_from_yaml(valid_yaml, SupportedLanguage::Ruby));
        assert!(result.is_ok(), "Function should not panic on input");

        // Test with completely invalid YAML - this should panic due to .expect()
        let invalid_yaml = "not: yaml: content: [unclosed";
        let result = std::panic::catch_unwind(|| {
            load_rules_from_yaml(invalid_yaml, SupportedLanguage::Ruby)
        });
        assert!(result.is_err(), "Function should panic on invalid YAML");
    }

    #[test]
    fn test_display_implementation() {
        assert_eq!(format!("{}", SupportedLanguage::Ruby), "ruby");
        assert_eq!(format!("{}", SupportedLanguage::Python), "python");
    }

    #[test]
    fn test_language_detection_edge_cases() {
        let result = detect_language_from_path("Gemfile");
        assert!(result.is_err());

        let result = detect_language_from_path("");
        assert!(result.is_err());

        let result = detect_language_from_path("test.");
        assert!(result.is_err());
    }

    #[test]
    fn test_default_for_language() {
        let parser1 = GenericParser::new(SupportedLanguage::Ruby);
        let parser2 = GenericParser::default_for_language(SupportedLanguage::Ruby);
        assert_eq!(parser1.language(), parser2.language());
    }

    #[test]
    fn test_parse_result_fields() -> Result<()> {
        let parser = GenericParser::new(SupportedLanguage::Ruby);
        let code = "puts 'hello'";
        let result = parser.parse(code, Some("test.rb"))?;

        assert_eq!(result.language, SupportedLanguage::Ruby);
        assert_eq!(result.file_path.as_deref(), Some("test.rb"));
        assert_eq!(result.ast.root().text(), code);

        // Test parse without file path
        let result_no_path = parser.parse(code, None)?;
        assert_eq!(result_no_path.file_path, None);

        Ok(())
    }

    #[test]
    fn test_parse_ast_error_handling() {
        let parser = GenericParser::new(SupportedLanguage::Ruby);

        // Test with empty code - this should be fine as empty AST is expected for empty input
        let result = parser.parse_ast("");
        assert!(result.is_ok());

        // Test normal parsing
        let valid_result = parser.parse_ast("class Test; end");
        assert!(valid_result.is_ok());
        assert!(!valid_result.unwrap().root().text().is_empty());

        // The error condition (empty AST with non-empty code) is very hard to trigger
        // with tree-sitter Ruby parser since it's robust
    }

    #[test]
    fn test_to_support_lang() {
        let ruby_lang = SupportedLanguage::Ruby.to_support_lang();
        assert_eq!(ruby_lang, SupportLang::Ruby);
        let python_lang = SupportedLanguage::Python.to_support_lang();
        assert_eq!(python_lang, SupportLang::Python);
    }

    #[test]
    fn test_parser_clone() {
        let parser = GenericParser::new(SupportedLanguage::Ruby);
        let cloned = parser.clone();
        assert_eq!(parser.language(), cloned.language());
    }

    #[test]
    fn test_parse_result_clone() {
        let parser = GenericParser::new(SupportedLanguage::Ruby);
        let code = "puts 'hello'";
        let result = parser.parse(code, Some("test.rb")).unwrap();

        let cloned = result.clone();
        assert_eq!(result.language, cloned.language);
        assert_eq!(result.file_path, cloned.file_path);
        assert_eq!(result.ast.root().text(), cloned.ast.root().text());
    }

    #[test]
    fn test_get_supported_extensions() {
        let extensions = get_supported_extensions();

        // NOTE: Make sure to also update the count in the macro when updating this test.
        assert_eq!(extensions.len(), 11);

        assert!(extensions.contains(&"rb"));
        assert!(extensions.contains(&"rbw"));
        assert!(extensions.contains(&"rake"));
        assert!(extensions.contains(&"gemspec"));
        assert!(extensions.contains(&"py"));
        assert!(extensions.contains(&"js"));
        assert!(extensions.contains(&"ts"));
        assert!(extensions.contains(&"kt"));
        assert!(extensions.contains(&"kts"));
        assert!(extensions.contains(&"cs"));
        assert!(extensions.contains(&"java"));
    }
}

``````

------ imports.rs ------
``````
//! Generic structures for representing imported symbols across languages
//!
//! This module provides generic data structures for representing imports found in source code.

use std::collections::HashMap;

use crate::AnalysisResult;
use crate::fqn::Fqn;
use crate::utils::Range;

#[derive(Debug, Clone, PartialEq)]
pub struct ImportIdentifier {
    /// Original name, e.g. "foo" in `from module import foo as bar`
    pub name: String,
    /// Alias, e.g. "bar" in `from module import foo as bar`
    pub alias: Option<String>,
}

/// Generic imported symbol information structure
///
/// This represents an imported symbol found in source code with its metadata.
/// It is generic over both the import type and the FQN type to allow
/// language-specific implementations while maintaing a common structure.
///
/// # Examples
///
/// ```rust
/// use parser_core::imports::ImportedSymbolInfo;
/// use parser_core::python::types::PythonFqn;
///
/// // For a language-specific import type
/// #[derive(Debug, Clone, PartialEq)]
/// enum PythonImportType {
///     Import,                    // import module
///     AliasedImport,             // import module as alias
///     FromImport,                // from module import symbol
///     AliasedFromImport,         // from module import symbol as alias
///     WildcardImport,            // from module import *
///     RelativeWildcardImport,    // from . import *
///     RelativeImport,            // from .. import symbol
///     AliasedRelativeImport,     // from .. import symbol as alias
///     FutureImport,              // from __future__ import symbol
///     AliasedFutureImport,       // from __future__ import symbol as alias
/// }
///
/// // Python-specific import with Python FQN
/// type PythonImportedSymbolInfo = ImportedSymbolInfo<PythonImportType, PythonFqn>;
/// ```
#[derive(Debug, Clone)]
pub struct ImportedSymbolInfo<ImportType, FqnType = Fqn<String>> {
    /// The type of import (regular, from, aliased, wildcard, etc.) - language-specific
    pub import_type: ImportType,
    /// The import path as specified in the source code
    /// e.g., "./my_module", "react", "../utils"
    pub import_path: String,
    /// Information about the imported identifier(s)
    /// None for side-effect imports like `import "./styles.css"`
    pub identifier: Option<ImportIdentifier>,
    /// Location of the enclosing import statement
    pub range: Range,
    /// Scope in which the import was made - language-specific
    pub scope: Option<FqnType>,
}

impl<ImportType, FqnType> ImportedSymbolInfo<ImportType, FqnType> {
    /// Create a new imported symbol info with the specified parameters
    pub fn new(
        import_type: ImportType,
        import_path: String,
        identifier: Option<ImportIdentifier>,
        range: Range,
        scope: Option<FqnType>,
    ) -> Self {
        Self {
            import_type,
            import_path,
            identifier,
            range,
            scope,
        }
    }
}

/// Trait for import types that can be converted to string representations
pub trait ImportTypeInfo {
    /// Get the string representation of this import type
    fn as_str(&self) -> &str;
}

/// Trait for common import lookup operations
///
/// This trait provides common operations for working with collections of imported symbols,
/// allowing for easy filtering and searching of imports by type, name, or source.
pub trait ImportLookup<FqnType, DefinitionType, ImportType> {
    /// Get imports of a specific type
    fn imports_of_type(
        &self,
        import_type: &ImportType,
    ) -> Vec<&ImportedSymbolInfo<ImportType, FqnType>>;

    /// Count imports by type
    fn count_imports_by_type(&self) -> HashMap<ImportType, usize>
    where
        ImportType: Clone + std::hash::Hash + Eq;
}

impl<FqnType, DefinitionType, ImportType> ImportLookup<FqnType, DefinitionType, ImportType>
    for AnalysisResult<FqnType, DefinitionType, ImportType>
where
    ImportType: PartialEq + Clone + std::hash::Hash + Eq,
{
    fn imports_of_type(
        &self,
        import_type: &ImportType,
    ) -> Vec<&ImportedSymbolInfo<ImportType, FqnType>> {
        self.imports
            .iter()
            .filter(|import| &import.import_type == import_type)
            .collect()
    }

    fn count_imports_by_type(&self) -> HashMap<ImportType, usize> {
        let mut counts = HashMap::new();
        for import in &self.imports {
            *counts.entry(import.import_type.clone()).or_insert(0) += 1;
        }
        counts
    }
}

``````

------ analyzer.rs ------
``````
//! Generic analyzer structures for representing code analysis results across languages
//!
//! This module provides generic data structures for analyzing source code and returning
//! results with definitions. It is designed to be language-agnostic while allowing for
//! language-specific extensions through generics.

use crate::definitions::DefinitionInfo;
use crate::imports::ImportedSymbolInfo;

/// Generic analyzer for extracting definitions from source code
///
/// This analyzer is generic over the definition type and FQN type to allow
/// language-specific implementations while maintaining a common interface.
pub struct Analyzer<FqnType, DefinitionType = (), ImportType = ()> {
    _phantom: std::marker::PhantomData<(FqnType, DefinitionType, ImportType)>,
}

/// Generic result of analyzing source code
///
/// Contains all definitions found during analysis with methods for filtering
/// and accessing the results.
pub struct AnalysisResult<FqnType, DefinitionType = (), ImportType = ()> {
    /// All definitions found in the code
    pub definitions: Vec<DefinitionInfo<DefinitionType, FqnType>>,
    /// All imported symbols found in the code
    pub imports: Vec<ImportedSymbolInfo<ImportType, FqnType>>,
}

impl<FqnType, DefinitionType, ImportType> Analyzer<DefinitionType, FqnType, ImportType> {
    /// Create a new analyzer
    pub fn new() -> Self {
        Self {
            _phantom: std::marker::PhantomData,
        }
    }
}

impl<FqnType, DefinitionType, ImportType> Default
    for Analyzer<FqnType, DefinitionType, ImportType>
{
    fn default() -> Self {
        Self::new()
    }
}

impl<FqnType, DefinitionType, ImportType> AnalysisResult<FqnType, DefinitionType, ImportType>
where
    DefinitionType: Clone + PartialEq + Eq + std::hash::Hash,
    ImportType: Clone + PartialEq + Eq + std::hash::Hash,
{
    /// Create a new analysis result
    pub fn new(
        definitions: Vec<DefinitionInfo<DefinitionType, FqnType>>,
        imports: Vec<ImportedSymbolInfo<ImportType, FqnType>>,
    ) -> Self {
        Self {
            definitions,
            imports,
        }
    }

    /// Get FQN strings for all definitions that have them
    /// Takes a function to convert FQN to string representation
    pub fn definition_fqn_strings<ToString>(&self, fqn_to_string: ToString) -> Vec<String>
    where
        ToString: Fn(&FqnType) -> String,
    {
        self.definitions
            .iter()
            .filter_map(|def| def.fqn.as_ref().map(&fqn_to_string))
            .collect()
    }
}

``````

------ rust/fqn.rs ------
``````
use crate::rust::types::{RustDefinitionType, RustFqn, RustFqnPart, RustNodeFqnMap};
use crate::utils::{Position, Range, node_to_range};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;

type ScopeStack = Vec<RustFqnPart>;

/// Returns the FQN with metadata as a string, joined by '::'
pub fn rust_fqn_to_string(fqn: &RustFqn) -> String {
    fqn.parts
        .iter()
        .map(|part| part.node_name.as_str())
        .collect::<Vec<_>>()
        .join("::")
}

/// Builds a map of node ranges to their corresponding AST nodes and FQN parts
pub fn build_rust_node_fqn_map<'a>(ast: &'a AstGrep<StrDoc<SupportLang>>) -> RustNodeFqnMap<'a> {
    let mut node_fqn_map = FxHashMap::default();
    let mut scope_stack = Vec::new();
    
    // Walk the AST and build FQN for each node
    walk_node(ast.root(), &mut scope_stack, &mut node_fqn_map);
    
    node_fqn_map
}

/// Find the FQN for a node at a specific range
pub fn find_rust_fqn_for_node(
    range: &Range,
    node_fqn_map: &RustNodeFqnMap,
) -> Option<RustFqn> {
    node_fqn_map.get(range).map(|(_, fqn)| fqn.clone())
}

/// Process a node and returns the FQN part if the node creates a scope
fn process_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
) -> Option<RustFqnPart> {
    let node_kind = node.kind();
    if node_kind == "mod_item" {
        // mod module_name { ... }
        if let Some(name_node) = node.field("name") {
            let name = name_node.text();
            Some(RustFqnPart::new(
                RustDefinitionType::Module,
                name.to_string(),
                node_to_range(&name_node),
            ))
        } else {
            None
        }
    } else if node_kind == "struct_item" {
        // struct StructName { ... }
        if let Some(name_node) = node.field("name") {
            let name = name_node.text();
            Some(RustFqnPart::new(
                RustDefinitionType::Struct,
                name.to_string(),
                node_to_range(&name_node),
            ))
        } else {
            None
        }
    } else if node_kind == "enum_item" {
        // enum EnumName { ... }
        if let Some(name_node) = node.field("name") {
            let name = name_node.text();
            Some(RustFqnPart::new(
                RustDefinitionType::Enum,
                name.to_string(),
                node_to_range(&name_node),
            ))
        } else {
            None
        }
    } else if node_kind == "union_item" {
        // union UnionName { ... }
        if let Some(name_node) = node.field("name") {
            let name = name_node.text();
            Some(RustFqnPart::new(
                RustDefinitionType::Union,
                name.to_string(),
                node_to_range(&name_node),
            ))
        } else {
            None
        }
    } else if node_kind == "trait_item" {
        // trait TraitName { ... }
        if let Some(name_node) = node.field("name") {
            let name = name_node.text();
            Some(RustFqnPart::new(
                RustDefinitionType::Trait,
                name.to_string(),
                node_to_range(&name_node),
            ))
        } else {
            None
        }
    } else if node_kind == "impl_item" {
        // impl Type { ... } or impl Trait for Type { ... }
        let impl_type = extract_impl_type(&node);
        impl_type.map(|type_name| RustFqnPart::new(
            RustDefinitionType::Struct, // Using Struct as a default for impl blocks
            format!("impl {}", type_name),
            node_to_range(&node),
        ))
    } else if node_kind == "function_item" {
        // fn function_name(...) { ... }
        if let Some(name_node) = node.field("name") {
            let name = name_node.text();
            let is_async = node.children().any(|child| child.kind() == "async");
            let is_const = node.children().any(|child| child.kind() == "const");
            let is_method = is_in_impl_scope(current_scope);
            
            
            let node_type = match (is_method, is_async, is_const) {
                (true, true, _) => RustDefinitionType::AsyncMethod,
                (true, false, _) => RustDefinitionType::Method,
                (false, true, _) => RustDefinitionType::AsyncFunction,
                (false, false, true) => RustDefinitionType::ConstFunction,
                (false, false, false) => RustDefinitionType::Function,
            };
            
            Some(RustFqnPart::new(
                node_type,
                name.to_string(),
                node_to_range(&name_node),
            ))
        } else {
            None
        }
    } else {
        None
    }
}

/// Extract the type name from an impl block
fn extract_impl_type<'a>(impl_node: &Node<'a, StrDoc<SupportLang>>) -> Option<String> {
    // First try to get the type from "type" field (impl Type)
    if let Some(type_node) = impl_node.field("type") {
        return Some(type_node.text().to_string());
    }
    
    // Then try to get from trait impl (impl Trait for Type)
    if let Some(trait_node) = impl_node.field("trait") {
        if let Some(type_node) = impl_node.field("type") {
            return Some(format!("{} for {}", trait_node.text(), type_node.text()));
        }
    }
    
    None
}

/// Check if the current scope is within an impl block
fn is_in_impl_scope(scope_stack: &ScopeStack) -> bool {
    scope_stack.iter().any(|part| part.node_name.starts_with("impl "))
}

/// Walk the AST and build FQN for each node
fn walk_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    node_fqn_map: &mut RustNodeFqnMap<'a>,
) {
    // Process the current node
    if let Some(fqn_part) = process_node(node.clone(), current_scope) {
        current_scope.push(fqn_part);
        
        // Store the FQN for this node
        let range = node_to_range(&node);
        let fqn = RustFqn::new(current_scope.clone());
        node_fqn_map.insert(range, (node.clone(), fqn));
    }
    
    // Recursively walk children
    for child in node.children() {
        walk_node(child, current_scope, node_fqn_map);
    }
    
    // Pop scope if we pushed one
    if process_node(node.clone(), current_scope).is_some() {
        current_scope.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};

    #[test]
    fn test_rust_fqn_simple_module() {
        let rust_code = r#"
mod utils {
    pub fn helper() {}
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);

        // Find the FQN for the helper function
        let helper_fqn = node_fqn_map.values()
            .find(|(_, fqn)| fqn.parts.last().map(|p| p.node_name.as_str()) == Some("helper"))
            .map(|(_, fqn)| fqn);

        assert!(helper_fqn.is_some());
        let fqn = helper_fqn.unwrap();
        assert_eq!(rust_fqn_to_string(fqn), "utils::helper");
    }

    #[test]
    fn test_rust_fqn_nested_modules() {
        let rust_code = r#"
mod outer {
    mod inner {
        pub struct Point {
            x: f64,
            y: f64,
        }
        
        impl Point {
            pub fn new(x: f64, y: f64) -> Self {
                Self { x, y }
            }
        }
    }
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);

        // Find the FQN for the Point struct
        let point_fqn = node_fqn_map.values()
            .find(|(_, fqn)| fqn.parts.last().map(|p| p.node_name.as_str()) == Some("Point"))
            .map(|(_, fqn)| fqn);

        assert!(point_fqn.is_some());
        let fqn = point_fqn.unwrap();
        assert_eq!(rust_fqn_to_string(fqn), "outer::inner::Point");

        // Find the FQN for the new method
        let new_fqn = node_fqn_map.values()
            .find(|(_, fqn)| fqn.parts.last().map(|p| p.node_name.as_str()) == Some("new"))
            .map(|(_, fqn)| fqn);

        assert!(new_fqn.is_some());
        let fqn = new_fqn.unwrap();
        assert_eq!(rust_fqn_to_string(fqn), "outer::inner::impl Point::new");
    }

    #[test]
    fn test_rust_fqn_trait_impl() {
        let rust_code = r#"
trait Display {
    fn fmt(&self) -> String;
}

struct Point {
    x: f64,
    y: f64,
}

impl Display for Point {
    fn fmt(&self) -> String {
        format!("({}, {})", self.x, self.y)
    }
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);

        // Find the FQN for the fmt method in the trait
        let trait_fmt_fqn = node_fqn_map.values()
            .find(|(_, fqn)| {
                fqn.parts.len() == 2 &&
                fqn.parts[0].node_name == "Display" &&
                fqn.parts[1].node_name == "fmt"
            })
            .map(|(_, fqn)| fqn);

        assert!(trait_fmt_fqn.is_some());
        let fqn = trait_fmt_fqn.unwrap();
        assert_eq!(rust_fqn_to_string(fqn), "Display::fmt");
    }

    #[test]
    fn test_rust_fqn_to_string() {
        let fqn = RustFqn::new(vec![
            RustFqnPart::new(
                RustDefinitionType::Module,
                "std".to_string(),
                Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
            ),
            RustFqnPart::new(
                RustDefinitionType::Module,
                "collections".to_string(),
                Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
            ),
            RustFqnPart::new(
                RustDefinitionType::Struct,
                "HashMap".to_string(),
                Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
            ),
        ]);

        assert_eq!(rust_fqn_to_string(&fqn), "std::collections::HashMap");
    }

    #[test]
    fn test_rust_fqn_complex_hierarchy() {
        let rust_code = r#"
pub mod app {
    pub mod models {
        pub struct User {
            id: u64,
            name: String,
        }
        
        impl User {
            pub fn new(id: u64, name: String) -> Self {
                Self { id, name }
            }
            
            pub async fn save(&self) -> Result<(), Error> {
                Ok(())
            }
        }
    }
    
    pub mod controllers {
        use super::models::User;
        
        pub struct UserController;
        
        impl UserController {
            pub async fn create_user(&self, name: String) -> User {
                User::new(1, name)
            }
        }
    }
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);

        // Test various FQNs
        let user_fqn = node_fqn_map.values()
            .find(|(_, fqn)| rust_fqn_to_string(fqn) == "app::models::User")
            .map(|(_, fqn)| fqn);
        assert!(user_fqn.is_some());

        let save_fqn = node_fqn_map.values()
            .find(|(_, fqn)| rust_fqn_to_string(fqn) == "app::models::impl User::save")
            .map(|(_, fqn)| fqn);
        assert!(save_fqn.is_some());

        let controller_fqn = node_fqn_map.values()
            .find(|(_, fqn)| rust_fqn_to_string(fqn) == "app::controllers::UserController")
            .map(|(_, fqn)| fqn);
        assert!(controller_fqn.is_some());
    }
}

``````

------ rust/mod.rs ------
``````
pub mod definitions;
pub mod fqn;
pub mod rust_ast;
pub mod types;

``````

------ java/fqn.rs ------
``````
use crate::{
    java::types::{JavaFqn, JavaFqnPart, JavaFqnPartType, JavaNodeFqnMap},
    utils::node_to_range,
};
use ast_grep_core::{AstGrep, Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;
use smallvec::{SmallVec, smallvec};
use std::sync::Arc;

mod node_types {
    pub const CLASS: &str = "class_declaration";
    pub const INTERFACE: &str = "interface_declaration";
    pub const ENUM: &str = "enum_declaration";
    pub const ENUM_CONSTANT: &str = "enum_constant";
    pub const RECORD: &str = "record_declaration";
    pub const ANNOTATION: &str = "annotation_type_declaration";
    pub const ANNOTATION_DECLARATION: &str = "annotation_type_element_declaration";
    pub const METHOD: &str = "method_declaration";
    pub const CONSTRUCTOR: &str = "constructor_declaration";
    pub const FORMAL_PARAMETER_LIST: &str = "formal_parameters";
    pub const PACKAGE: &str = "package_declaration";
    pub const SCOPED_IDENTIFIER: &str = "scoped_identifier";
    pub const FIELD_DECLARATION: &str = "field_declaration";
    pub const LOCAL_VARIABLE_DECLARATION: &str = "local_variable_declaration";
}

type ScopeStack = SmallVec<[JavaFqnPart; 8]>;

fn process_simple_node(
    node: &Node<StrDoc<SupportLang>>,
    node_type: JavaFqnPartType,
) -> Option<JavaFqnPart> {
    let identifier_node = node.field("name")?;
    let name = identifier_node.text().into_owned();

    Some(JavaFqnPart {
        node_type,
        node_name: name,
        range: node_to_range(node),
        metadata: None,
    })
}

fn process_formal_parameter_list_node(node: &Node<StrDoc<SupportLang>>) -> Option<JavaFqnPart> {
    let record_declaration = node.parent()?;

    if record_declaration.kind().as_ref() != node_types::RECORD {
        return None;
    }

    let record_name = record_declaration.field("name")?;
    let record_name_text = record_name.text().into_owned();

    Some(JavaFqnPart {
        node_type: JavaFqnPartType::Constructor,
        node_name: record_name_text,
        range: node_to_range(node),
        metadata: None,
    })
}

fn process_field_declaration_node(node: &Node<StrDoc<SupportLang>>) -> Option<JavaFqnPart> {
    let variable_declarator = node.field("declarator")?;
    let is_lambda = get_child_by_kind(variable_declarator.clone(), "lambda_expression").is_some();

    if !is_lambda {
        return None;
    }

    let lambda_expression = variable_declarator.field("name")?;
    let lambda_expression_text = lambda_expression.text().into_owned();

    Some(JavaFqnPart {
        node_type: JavaFqnPartType::Lambda,
        node_name: lambda_expression_text,
        range: node_to_range(node),
        metadata: None,
    })
}

fn process_local_variable_declaration_node(
    node: &Node<StrDoc<SupportLang>>,
) -> Option<JavaFqnPart> {
    let variable_declarator = node.field("declarator")?;
    let is_lambda = get_child_by_kind(variable_declarator.clone(), "lambda_expression").is_some();

    if !is_lambda {
        return None;
    }

    let lambda_expression = variable_declarator.field("name")?;
    let lambda_expression_text = lambda_expression.text().into_owned();

    Some(JavaFqnPart {
        node_type: JavaFqnPartType::Lambda,
        node_name: lambda_expression_text,
        range: node_to_range(node),
        metadata: None,
    })
}

fn process_node(node: &Node<StrDoc<SupportLang>>) -> Option<JavaFqnPart> {
    match node.kind().as_ref() {
        node_types::CLASS => process_simple_node(node, JavaFqnPartType::Class),
        node_types::INTERFACE => process_simple_node(node, JavaFqnPartType::Interface),
        node_types::ENUM => process_simple_node(node, JavaFqnPartType::Enum),
        node_types::ENUM_CONSTANT => process_simple_node(node, JavaFqnPartType::EnumConstant),
        node_types::RECORD => process_simple_node(node, JavaFqnPartType::Record),
        node_types::ANNOTATION => process_simple_node(node, JavaFqnPartType::Annotation),
        node_types::ANNOTATION_DECLARATION => {
            process_simple_node(node, JavaFqnPartType::Annotation)
        }
        node_types::METHOD => process_simple_node(node, JavaFqnPartType::Method),
        node_types::CONSTRUCTOR => process_simple_node(node, JavaFqnPartType::Constructor),
        node_types::FORMAL_PARAMETER_LIST => process_formal_parameter_list_node(node),
        node_types::FIELD_DECLARATION => process_field_declaration_node(node),
        node_types::LOCAL_VARIABLE_DECLARATION => process_local_variable_declaration_node(node),
        _ => None,
    }
}

pub fn build_fqn_index(ast: &AstGrep<StrDoc<SupportLang>>) -> JavaNodeFqnMap {
    let mut node_fqn_map: JavaNodeFqnMap =
        FxHashMap::with_capacity_and_hasher(128, Default::default());

    let mut current_scope: ScopeStack = smallvec![];

    if let Some(package_declaration) = get_child_by_kind(ast.root(), node_types::PACKAGE) {
        if let Some(package_name) =
            get_child_by_kind(package_declaration, node_types::SCOPED_IDENTIFIER)
        {
            current_scope.push(JavaFqnPart {
                node_type: JavaFqnPartType::Package,
                node_name: package_name.text().to_string(),
                range: node_to_range(&package_name),
                metadata: None,
            });
        }
    }

    let mut stack: Vec<Option<Node<StrDoc<SupportLang>>>> = Vec::with_capacity(128);
    stack.push(Some(ast.root()));

    while let Some(node_option) = stack.pop() {
        if let Some(node) = node_option {
            if let Some(fqn_part) = process_node(&node) {
                current_scope.push(fqn_part);
                stack.push(None);

                // add all children to the stack in reverse order
                push_children_reverse(&node, &mut stack);

                let range = node_to_range(&node);
                node_fqn_map.insert(range, (node, Arc::new(current_scope.clone())));
            } else {
                // add all children to the stack in reverse order
                push_children_reverse(&node, &mut stack);
            }
        } else {
            // pop the current scope
            current_scope.pop();
        }
    }

    node_fqn_map
}

// Helper function to get a child node by kind
fn get_child_by_kind<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    kind_name: &str,
) -> Option<Node<'a, StrDoc<SupportLang>>> {
    node.children()
        .find(|child| child.kind().as_ref() == kind_name)
}

/// Helper function to add children to stack in reverse order
fn push_children_reverse<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    stack: &mut Vec<Option<Node<'a, StrDoc<SupportLang>>>>,
) {
    let children: Vec<_> = node.children().collect();
    stack.reserve(children.len());
    for child in children.into_iter().rev() {
        stack.push(Some(child));
    }
}

/// Convert a Java FQN to its string representation
/// The parts are joined by '.' to form the full FQN string
pub fn java_fqn_to_string(fqn: &JavaFqn) -> String {
    fqn.iter()
        .map(|part| part.node_name.clone())
        .collect::<Vec<_>>()
        .join(".")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};

    #[test]
    fn test_java_code_outside_a_package() {
        let java_code = r#"
        public class MyClass {
            private int myField = 1;

            public void myMethod() {
                System.out.println("Hello, World!");
            }
        }

        public class Main {
            public static void main(String[] args) {
                MyClass obj = new MyClass();
                obj.myMethod();
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);

        let found_fqns = java_fqn_map_to_string(&java_node_fqn_map);
        assert_eq!(found_fqns.len(), 4);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.myMethod".to_string()));
        assert!(found_fqns.contains(&"Main".to_string()));
        assert!(found_fqns.contains(&"Main.main".to_string()));
    }

    #[test]
    fn test_java_code_in_a_package() {
        let java_code = r#"
        package com.example.test;

        public class MyClass {
            private int myField = 1;

            public MyClass() {
                // constructor
            }

            public void myMethod() {
                System.out.println("Hello, World!");
            }
        }

        public class Main {
            public static void main(String[] args) {
                MyClass obj = new MyClass();
                obj.myMethod();
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);

        let found_fqns = java_fqn_map_to_string(&java_node_fqn_map);
        assert_eq!(found_fqns.len(), 5);

        assert!(found_fqns.contains(&"com.example.test.MyClass".to_string()));
        assert!(found_fqns.contains(&"com.example.test.MyClass.MyClass".to_string()));
        assert!(found_fqns.contains(&"com.example.test.MyClass.myMethod".to_string()));
        assert!(found_fqns.contains(&"com.example.test.Main".to_string()));
        assert!(found_fqns.contains(&"com.example.test.Main.main".to_string()));
    }

    #[test]
    fn test_includes_declarations_inside_methods() {
        let java_code = r#"
        public class Main {
            public static void main(String[] args) {
                int myLocalVariable = 1;

                class LocalClass {
                    private int localClassField = 1;
                }

                System.out.println(myLocalVariable);
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);

        let found_fqns = java_fqn_map_to_string(&java_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"Main".to_string()));
        assert!(found_fqns.contains(&"Main.main".to_string()));
        assert!(found_fqns.contains(&"Main.main.LocalClass".to_string()));
    }

    #[test]
    fn test_nested_classes_are_included_in_fqn() {
        let java_code = r#"
        public class OuterClass {
            public class InnerClass {
                public void innerMethod() {
                    System.out.println("Hello from inner class!");
                }
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);

        let found_fqns = java_fqn_map_to_string(&java_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"OuterClass".to_string()));
        assert!(found_fqns.contains(&"OuterClass.InnerClass".to_string()));
        assert!(found_fqns.contains(&"OuterClass.InnerClass.innerMethod".to_string()));
    }

    #[test]
    fn test_interface_definitions_are_included_in_fqn() {
        let java_code = r#"
        public interface Repository<T> {
            T findById(String id);
            T save(T entity);
        }

        public class UserRepository implements Repository<User> {
            @Override
            public User findById(String id) {
                return new User(id);
            }

            @Override
            public User save(User entity) {
                return entity;
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);

        let found_fqns = java_fqn_map_to_string(&java_node_fqn_map);
        assert_eq!(found_fqns.len(), 6);

        assert!(found_fqns.contains(&"Repository".to_string()));
        assert!(found_fqns.contains(&"Repository.findById".to_string()));
        assert!(found_fqns.contains(&"Repository.save".to_string()));
        assert!(found_fqns.contains(&"UserRepository".to_string()));
        assert!(found_fqns.contains(&"UserRepository.findById".to_string()));
        assert!(found_fqns.contains(&"UserRepository.save".to_string()));
    }

    #[test]
    fn test_enum_definitions_are_included_in_fqn() {
        let java_code = r#"
        public enum Status {
            ACTIVE("active"),
            INACTIVE("inactive");

            private final String value;

            Status(String value) {
                this.value = value;
            }

            public String getValue() {
                return value;
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);

        let found_fqns = java_fqn_map_to_string(&java_node_fqn_map);
        assert_eq!(found_fqns.len(), 5);

        assert!(found_fqns.contains(&"Status".to_string()));
        assert!(found_fqns.contains(&"Status.ACTIVE".to_string()));
        assert!(found_fqns.contains(&"Status.INACTIVE".to_string()));
        assert!(found_fqns.contains(&"Status.Status".to_string()));
        assert!(found_fqns.contains(&"Status.getValue".to_string()));
    }

    #[test]
    fn test_record_definitions_are_included_in_fqn() {
        let java_code = r#"
        public record Person(String name, int age) {
            public Person {
                if (age < 0) {
                    throw new IllegalArgumentException("Age cannot be negative");
                }
            }

            public String getDisplayName() {
                return name + " (" + age + ")";
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);

        let found_fqns = java_fqn_map_to_string(&java_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"Person".to_string()));
        assert!(found_fqns.contains(&"Person.Person".to_string()));
        assert!(found_fqns.contains(&"Person.getDisplayName".to_string()));
    }

    #[test]
    fn test_annotation_definitions_are_included_in_fqn() {
        let java_code = r#"
        @Target(ElementType.TYPE)
        @Retention(RetentionPolicy.RUNTIME)
        public @interface MyAnnotation {
            String value() default "";
            int count() default 0;
        }

        @MyAnnotation(value = "test", count = 5)
        public class AnnotatedClass {
            public void myMethod() {
                System.out.println("Hello, World!");
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);

        let found_fqns = java_fqn_map_to_string(&java_node_fqn_map);
        assert_eq!(found_fqns.len(), 5);

        assert!(found_fqns.contains(&"MyAnnotation".to_string()));
        assert!(found_fqns.contains(&"MyAnnotation.value".to_string()));
        assert!(found_fqns.contains(&"MyAnnotation.count".to_string()));
        assert!(found_fqns.contains(&"AnnotatedClass".to_string()));
        assert!(found_fqns.contains(&"AnnotatedClass.myMethod".to_string()));
    }

    #[test]
    fn test_method_overloading_have_the_same_fqn() {
        let java_code = r#"
        public class MyClass {
            public void myMethod(int a) {
                System.out.println("int: " + a);
            }

            public void myMethod(String a) {
                System.out.println("String: " + a);
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);

        let found_fqns = java_fqn_map_to_string(&java_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.myMethod".to_string()));
    }

    #[test]
    fn test_constructors_are_included_in_fqn() {
        let java_code = r#"
        public class MyClass {
            private int value;

            public MyClass() {
                this.value = 0;
            }

            public MyClass(int value) {
                this.value = value;
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);

        let found_fqns = java_fqn_map_to_string(&java_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.MyClass".to_string()));
    }

    #[test]
    fn test_handles_class_with_modifiers() {
        let java_code = r#"
        public final class MyClass {
            private static final int MY_CONSTANT = 42;
            public String myField = "test";
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);

        let found_fqns = java_fqn_map_to_string(&java_node_fqn_map);
        assert_eq!(found_fqns.len(), 1);

        assert!(found_fqns.contains(&"MyClass".to_string()));
    }

    #[test]
    fn test_static_nested_classes_are_included_in_fqn() {
        let java_code = r#"
        public class OuterClass {
            public static class StaticInnerClass {
                public void staticInnerMethod() {
                    System.out.println("Hello from static inner class!");
                }
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);

        let found_fqns = java_fqn_map_to_string(&java_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"OuterClass".to_string()));
        assert!(found_fqns.contains(&"OuterClass.StaticInnerClass".to_string()));
        assert!(found_fqns.contains(&"OuterClass.StaticInnerClass.staticInnerMethod".to_string()));
    }

    #[test]
    fn test_abstract_classes_are_included_in_fqn() {
        let java_code = r#"
        public abstract class AbstractClass {
            protected abstract void abstractMethod();
            
            public void concreteMethod() {
                System.out.println("Concrete method");
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);

        let found_fqns = java_fqn_map_to_string(&java_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"AbstractClass".to_string()));
        assert!(found_fqns.contains(&"AbstractClass.abstractMethod".to_string()));
        assert!(found_fqns.contains(&"AbstractClass.concreteMethod".to_string()));
    }

    #[test]
    fn test_lambda_expressions_are_included_in_fqn() {
        let java_code = r#"
        public class Main {
            static Function<Void> STATIC_CALLABLE = () -> {};
            Runnable fieldCallable = () -> {};
            
            public void main() {
                BiFunction<Integer, String, Void> mainCallable = (i, s) -> {};
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);

        let found_fqns = java_fqn_map_to_string(&java_node_fqn_map);
        assert_eq!(found_fqns.len(), 5);

        assert!(found_fqns.contains(&"Main".to_string()));
        assert!(found_fqns.contains(&"Main.fieldCallable".to_string()));
        assert!(found_fqns.contains(&"Main.STATIC_CALLABLE".to_string()));
        assert!(found_fqns.contains(&"Main.main".to_string()));
        assert!(found_fqns.contains(&"Main.main.mainCallable".to_string()));
    }

    fn java_fqn_map_to_string(node_fqn_map: &JavaNodeFqnMap) -> Vec<String> {
        node_fqn_map
            .iter()
            .map(|(_, (_, fqn_part))| {
                fqn_part
                    .iter()
                    .map(|part| part.node_name.clone())
                    .collect::<Vec<_>>()
                    .join(".")
            })
            .collect()
    }
}

``````

------ java/mod.rs ------
``````
pub mod analyzer;
pub mod definitions;
pub mod fqn;
pub mod imports;
pub mod java_ast;
pub mod types;

``````

------ ruby/fqn.rs ------
``````
use crate::fqn::{FQNPart, Fqn};
use crate::ruby::types::{RubyFqnPartType, node_types};
use crate::utils::{Range, node_to_range};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use smallvec::{SmallVec, smallvec};
use std::collections::HashMap;
use std::sync::Arc;

/// Ruby-specific FQN part with metadata
pub type RubyFqnPart = FQNPart<RubyFqnPartType>;

/// Ruby-specific metadata for FQN parts
/// Contains information about the AST node that created this FQN part
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RubyFqn {
    /// Note: we use a SmallVec here because FQN parts shouldn't be too deep
    /// SmallVec will automatically spill over to the heap if it exceeds 8 elements
    /// https://crates.io/crates/smallvec
    pub parts: Arc<SmallVec<[RubyFqnPart; 8]>>,
}

impl RubyFqn {
    pub fn new(parts: SmallVec<[RubyFqnPart; 8]>) -> Self {
        Self {
            parts: Arc::new(parts),
        }
    }

    pub fn len(&self) -> usize {
        self.parts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }
}

/// Use SmallVec for scope stack since Ruby nesting is typically shallow (usually < 8 levels)
type ScopeStack = SmallVec<[RubyFqnPart; 8]>;

/// Stack entry for iterative traversal
struct StackEntry<'a> {
    node: Node<'a, StrDoc<SupportLang>>,
    scope_depth: usize,
    is_exiting: bool, // is true when we're exiting the node
}

/// Index a node by its range for efficient lookup
fn index_node<'a>(node: &Node<'a, StrDoc<SupportLang>>, node_index_map: &mut NodeIndexMap<'a>) {
    let node_range = node_to_range(node);
    node_index_map.insert(node_range, node.clone());
}

/// Store an FQN mapping for a node
fn store_fqn_mapping<'a>(
    name_node: Node<'a, StrDoc<SupportLang>>,
    fqn_parts: SmallVec<[RubyFqnPart; 8]>,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
) {
    let name_range = node_to_range(&name_node);
    node_fqn_map.insert(name_range, (name_node, Arc::new(fqn_parts)));
}

/// Create an FQN part with the entire definition range
fn create_fqn_part(
    fqn_part_type: RubyFqnPartType,
    name: String,
    definition_node: &Node<StrDoc<SupportLang>>,
) -> RubyFqnPart {
    RubyFqnPart::new(fqn_part_type, name, node_to_range(definition_node))
}

/// Result of processing a node
struct FQNResult {
    creates_scope: bool,
    new_scope_part: Option<RubyFqnPart>,
}

impl FQNResult {
    fn no_scope() -> Self {
        Self {
            creates_scope: false,
            new_scope_part: None,
        }
    }

    fn with_scope(scope_part: RubyFqnPart) -> Self {
        Self {
            creates_scope: true,
            new_scope_part: Some(scope_part),
        }
    }
}

fn compute_fqns_and_index_iterative<'a>(
    root: Node<'a, StrDoc<SupportLang>>,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
    node_index_map: &mut NodeIndexMap<'a>,
) {
    let mut current_scope: ScopeStack = smallvec![];

    // Use SmallVec for the traversal stack - most Ruby files don't have deep nesting
    let mut stack: SmallVec<[StackEntry; 32]> = smallvec![StackEntry {
        node: root,
        scope_depth: 0,
        is_exiting: false,
    }];

    while let Some(entry) = stack.pop() {
        let StackEntry {
            node,
            scope_depth,
            is_exiting,
        } = entry;

        if is_exiting {
            // Restore scope when exiting a node that created a new scope
            current_scope.truncate(scope_depth);
            continue;
        }

        // Index all nodes by range for efficient lookup
        index_node(&node, node_index_map);

        // Process the node and determine if it creates a new scope
        let result = process_node(&node, &current_scope, node_fqn_map);

        // If this node creates a new scope, push an exit marker first
        if result.creates_scope {
            stack.push(StackEntry {
                node: node.clone(),
                scope_depth: current_scope.len(), // Store current depth for restoration
                is_exiting: true,
            });
        }

        // Collect children and push to stack in reverse order for correct left-to-right traversal
        let children: Vec<_> = node.children().collect();

        // Helps to avoid reallocations
        stack.reserve(children.len());

        // Push children in reverse order
        for child in children.into_iter().rev() {
            stack.push(StackEntry {
                node: child,
                scope_depth: current_scope.len(),
                is_exiting: false,
            });
        }

        // Update current scope if this node creates a new scope
        if result.creates_scope {
            if let Some(scope_part) = result.new_scope_part {
                current_scope.push(scope_part);
            }
        }
    }
}

/// Process a single node and determine its FQN contribution
fn process_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
) -> FQNResult {
    let node_kind = node.kind();
    let kind_str = node_kind.as_ref(); // Cache the string reference

    match kind_str {
        node_types::CLASS
        | node_types::MODULE
        | node_types::METHOD
        | node_types::SINGLETON_METHOD => {
            process_class_module_method_node(node, current_scope, node_fqn_map)
        }
        node_types::ASSIGNMENT => process_assignment_node(node, current_scope, node_fqn_map),
        node_types::CALL => process_call_node(node, current_scope, node_fqn_map),
        node_types::DO_BLOCK | node_types::BLOCK => {
            process_block_node(node, current_scope, node_fqn_map)
        }
        _ => FQNResult::no_scope(),
    }
}

fn process_class_module_method_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
) -> FQNResult {
    let Some(name_node) = node.field("name") else {
        return FQNResult::no_scope();
    };

    let node_kind = node.kind();
    let name = name_node.text().into_owned();
    let mut fqn_parts = current_scope.clone();

    let fqn_part_type = match node_kind.as_ref() {
        node_types::CLASS => RubyFqnPartType::Class,
        node_types::MODULE => RubyFqnPartType::Module,
        node_types::METHOD => RubyFqnPartType::Method,
        node_types::SINGLETON_METHOD => RubyFqnPartType::SingletonMethod,
        _ => RubyFqnPartType::Unknown,
    };

    if node_kind.as_ref() == node_types::SINGLETON_METHOD {
        if let Some(object_node) = node.field("object") {
            if object_node.kind() != node_types::SELF {
                let receiver_part = create_fqn_part(
                    RubyFqnPartType::Receiver,
                    object_node.text().into_owned(),
                    &object_node,
                );
                fqn_parts.push(receiver_part);
            }
        }
    }

    let fqn_part = create_fqn_part(fqn_part_type, name.clone(), node);

    fqn_parts.push(fqn_part.clone());
    store_fqn_mapping(name_node, fqn_parts, node_fqn_map);

    // classes, modules, methods, and singleton methods create a new scope
    let creates_scope = matches!(
        node_kind.as_ref(),
        node_types::CLASS | node_types::MODULE | node_types::METHOD | node_types::SINGLETON_METHOD
    );

    if creates_scope {
        FQNResult::with_scope(fqn_part)
    } else {
        FQNResult::no_scope()
    }
}

fn process_assignment_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
) -> FQNResult {
    // Cache field lookups
    let Some(left_node) = node.field("left") else {
        return FQNResult::no_scope();
    };
    let Some(right_node) = node.field("right") else {
        return FQNResult::no_scope();
    };

    let left_kind = left_node.kind();
    let left_kind_str = left_kind.as_ref(); // Cache string reference

    match left_kind_str {
        node_types::CONSTANT => {
            process_constant_assignment(&left_node, &right_node, current_scope, node_fqn_map)
        }
        node_types::IDENTIFIER | node_types::INSTANCE_VARIABLE | node_types::CLASS_VARIABLE => {
            process_variable_assignment(&left_node, &right_node, current_scope, node_fqn_map)
        }
        _ => FQNResult::no_scope(),
    }
}

fn process_constant_assignment<'a>(
    left_node: &Node<'a, StrDoc<SupportLang>>,
    right_node: &Node<StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
) -> FQNResult {
    let name = left_node.text().into_owned();
    let mut fqn_parts = current_scope.clone();

    // Determine the type based on the right-hand side
    let fqn_part_type = if is_lambda_assignment(right_node) {
        RubyFqnPartType::Lambda
    } else if is_proc_assignment(right_node) {
        RubyFqnPartType::Proc
    } else {
        RubyFqnPartType::Constant
    };

    let assignment_node = left_node.parent().expect("Assignment should have parent");
    let fqn_part = create_fqn_part(fqn_part_type, name, &assignment_node);

    fqn_parts.push(fqn_part);
    store_fqn_mapping(left_node.clone(), fqn_parts, node_fqn_map);

    FQNResult::no_scope()
}

fn process_variable_assignment<'a>(
    left_node: &Node<'a, StrDoc<SupportLang>>,
    right_node: &Node<StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
) -> FQNResult {
    // note: we only handle lambda and proc assignments for now
    if !is_lambda_assignment(right_node) && !is_proc_assignment(right_node) {
        return FQNResult::no_scope();
    }

    let name = left_node.text().into_owned();
    let mut fqn_parts = current_scope.clone();

    let fqn_part_type = if is_lambda_assignment(right_node) {
        RubyFqnPartType::Lambda
    } else {
        RubyFqnPartType::Proc
    };

    let assignment_node = left_node.parent().expect("Assignment should have parent");
    let fqn_part = create_fqn_part(fqn_part_type, name, &assignment_node);

    fqn_parts.push(fqn_part);
    store_fqn_mapping(left_node.clone(), fqn_parts, node_fqn_map);

    FQNResult::no_scope()
}

fn process_call_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
) -> FQNResult {
    let Some(method_node) = node.field("method") else {
        return FQNResult::no_scope();
    };

    // Handle standalone Proc.new calls
    if method_node.text() != "new" {
        return FQNResult::no_scope();
    }

    let Some(receiver) = node.field("receiver") else {
        return FQNResult::no_scope();
    };

    if receiver.kind().as_ref() != node_types::CONSTANT || receiver.text() != "Proc" {
        return FQNResult::no_scope();
    }

    // Check if this Proc.new is part of an assignment (skip if it is)
    let is_part_of_assignment = node
        .parent()
        .map(|parent| {
            parent.kind().as_ref() == node_types::ASSIGNMENT
                && parent.field("right").map(|right| right.node_id()) == Some(node.node_id())
        })
        .unwrap_or(false);

    if is_part_of_assignment {
        return FQNResult::no_scope();
    }

    // Create standalone Proc.new FQN part using the entire call node
    let mut fqn_parts = current_scope.clone();
    let fqn_part = create_fqn_part(RubyFqnPartType::Proc, "Proc.new".to_string(), node);

    fqn_parts.push(fqn_part);
    store_fqn_mapping(method_node, fqn_parts, node_fqn_map);

    FQNResult::no_scope()
}

fn process_block_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    node_fqn_map: &mut RubyNodeFqnMap<'a>,
) -> FQNResult {
    // Only handle blocks with parameters that aren't lambda blocks
    if node.field("parameters").is_none() || is_lambda_block(node) {
        return FQNResult::no_scope();
    }

    let mut fqn_parts = current_scope.clone();
    let fqn_part = create_fqn_part(RubyFqnPartType::Block, "block".to_string(), node);

    fqn_parts.push(fqn_part);
    store_fqn_mapping(node.clone(), fqn_parts, node_fqn_map);

    FQNResult::no_scope()
}

/// Ruby-specific helper functions for FQN operations
/// Returns the FQN as a string, joined by '::' (Ruby-specific)
pub fn ruby_fqn_to_string(fqn: &RubyFqn) -> String {
    if fqn.parts.is_empty() {
        return String::new();
    }

    if fqn.parts.len() == 1 {
        let part = &fqn.parts[0];
        if part.node_type == RubyFqnPartType::SingletonMethod {
            let mut result = String::with_capacity(part.node_name.len() + 1);
            result.push('.');
            result.push_str(&part.node_name);
            result
        } else {
            part.node_name.clone()
        }
    } else {
        let mut total_capacity = 0;
        let mut singleton_methods = 0;

        for part in fqn.parts.iter() {
            total_capacity += part.node_name.len();
            if part.node_type == RubyFqnPartType::SingletonMethod {
                singleton_methods += 1;
            }
        }

        total_capacity += (fqn.parts.len() - 1) * 2; // "::" separators
        total_capacity += singleton_methods; // "." prefixes

        let mut result = String::with_capacity(total_capacity);

        for (i, part) in fqn.parts.iter().enumerate() {
            if i > 0 {
                result.push_str("::");
            }

            // singleton methods are prefixed with '.' to distinguish from instance methods
            if part.node_type == RubyFqnPartType::SingletonMethod {
                result.push('.');
            }
            result.push_str(&part.node_name);
        }

        result
    }
}

/// Create an FQN from a Ruby-style string like "Module::Class::method"
pub fn fqn_from_ruby_string(fqn_str: &str) -> Fqn<String> {
    let parts = fqn_str.split("::").map(|s| s.to_string()).collect();
    Fqn::new(parts)
}

pub type NodeIndexMap<'a> = HashMap<Range, Node<'a, StrDoc<SupportLang>>>;
pub type RubyNodeFqnMap<'a> = HashMap<
    Range,
    (
        Node<'a, StrDoc<SupportLang>>,
        Arc<SmallVec<[RubyFqnPart; 8]>>,
    ),
>;

/// FQN indexing and computation functionality for Ruby
/// This handles the core logic for building FQN maps from AST traversal
/// Returns a tuple of (ruby_node_fqn_map, node_index_map) where:
/// - ruby_node_fqn_map: Maps byte ranges to (Node, FQN parts with metadata)
/// - node_index_map: Maps byte ranges to Nodes for efficient lookup
pub fn build_fqn_and_node_indices<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> (RubyNodeFqnMap<'a>, NodeIndexMap<'a>) {
    // Pre-allocate HashMaps with estimated capacity based on AST size
    let estimated_capacity = ast.root().children().count() * 3;
    let mut node_fqn_map = HashMap::with_capacity(estimated_capacity);
    let mut node_index_map = HashMap::with_capacity(estimated_capacity);

    compute_fqns_and_index_iterative(ast.root(), &mut node_fqn_map, &mut node_index_map);

    (node_fqn_map, node_index_map)
}

/// Utility function to find FQN for a node by looking up its name node in the FQN map
/// This combines the lookup logic that was previously split across multiple functions
pub fn find_fqn_for_node<'a>(range: Range, node_fqn_map: &RubyNodeFqnMap<'a>) -> Option<RubyFqn> {
    node_fqn_map
        .get(&range)
        .map(|(_name_node, fqn_parts_arc)| RubyFqn {
            parts: Arc::clone(fqn_parts_arc),
        })
}

pub fn find_ruby_fqn_for_node<'a>(
    range: Range,
    ruby_node_fqn_map: &RubyNodeFqnMap<'a>,
) -> Option<RubyFqn> {
    ruby_node_fqn_map
        .get(&range)
        .map(|(_name_node, fqn_parts_arc)| RubyFqn {
            parts: Arc::clone(fqn_parts_arc),
        })
}

fn is_lambda_assignment(node: &Node<StrDoc<SupportLang>>) -> bool {
    if node.kind() == node_types::CALL {
        if let Some(method_node) = node.field(node_types::METHOD) {
            method_node.text() == "lambda"
        } else {
            false
        }
    } else {
        false
    }
}

fn is_proc_assignment(node: &Node<StrDoc<SupportLang>>) -> bool {
    if node.kind() == node_types::CALL {
        if let Some(method_node) = node.field(node_types::METHOD) {
            // Handle lowercase "proc" kernel method
            if method_node.text() == "proc" && node.field(node_types::RECEIVER).is_none() {
                return true;
            }

            // Handle "Proc.new" class method
            if let Some(receiver) = node.field(node_types::RECEIVER) {
                return receiver.kind() == node_types::CONSTANT
                    && receiver.text() == "Proc"
                    && method_node.text() == "new";
            }
        }
    }
    false
}

fn is_lambda_block(node: &Node<StrDoc<SupportLang>>) -> bool {
    // check if this block's parent is a lambda call
    if let Some(parent) = node.parent() {
        if parent.kind() == node_types::CALL {
            if let Some(method_node) = parent.field(node_types::METHOD) {
                return method_node.text() == "lambda";
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::utils::Position;

    #[test]
    fn test_ruby_fqn_string_operations() {
        let fqn = fqn_from_ruby_string("AuthenticationService::CredentialsChecker::initialize");

        assert_eq!(fqn.len(), 3);
        assert_eq!(fqn.parts[0], "AuthenticationService");
        assert_eq!(fqn.parts[1], "CredentialsChecker");
        assert_eq!(fqn.parts[2], "initialize");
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
        for (_node, fqn_parts) in ruby_node_fqn_map.values() {
            let ruby_fqn = RubyFqn::new((**fqn_parts).clone());
            let fqn_string = ruby_fqn_to_string(&ruby_fqn);
            found_fqns.push(fqn_string.clone());

            // Check that each part has valid node type information
            for part in ruby_fqn.parts.iter() {
                assert!(
                    part.node_type != RubyFqnPartType::Unknown,
                    "Each FQN part should have a known node type"
                );
                assert!(
                    !part.node_name.is_empty(),
                    "Each FQN part should have a node name"
                );
            }
        }

        // Check for expected FQNs
        assert!(
            found_fqns.iter().any(|fqn| fqn == "AuthenticationService"),
            "Should find AuthenticationService"
        );
        assert!(
            found_fqns
                .iter()
                .any(|fqn| fqn == "AuthenticationService::CredentialsChecker"),
            "Should find AuthenticationService::CredentialsChecker"
        );
        assert!(
            found_fqns
                .iter()
                .any(|fqn| fqn == "AuthenticationService::CredentialsChecker::initialize"),
            "Should find AuthenticationService::CredentialsChecker::initialize"
        );

        println!("Found Ruby FQNs with metadata: {found_fqns:?}");
    }

    #[test]
    fn test_ruby_fqn_metadata_types() {
        // Test that the metadata types are properly defined and work
        let metadata = RubyFqnPart::new(
            RubyFqnPartType::Class,
            "MyClass".to_string(),
            Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
        );
        assert_eq!(metadata.node_type, RubyFqnPartType::Class);
        assert_eq!(
            metadata.range,
            Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20))
        );

        let method_metadata = RubyFqnPart::new(
            RubyFqnPartType::Method,
            "MyMethod".to_string(),
            Range::new(Position::new(30, 40), Position::new(30, 40), (30, 40)),
        );
        assert_eq!(method_metadata.node_type, RubyFqnPartType::Method);

        // Test RubyFqnPart creation
        let part = RubyFqnPart::new(
            RubyFqnPartType::Class,
            "MyClass".to_string(),
            Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
        );
        assert_eq!(part.node_type, RubyFqnPartType::Class);
        assert_eq!(part.node_name, "MyClass");
    }

    #[test]
    fn test_ruby_fqn_with_metadata() {
        // Test creating a Ruby FQN
        let parts = vec![
            RubyFqnPart::new(
                RubyFqnPartType::Class,
                "MyClass".to_string(),
                Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
            ),
            RubyFqnPart::new(
                RubyFqnPartType::Method,
                "my_method".to_string(),
                Range::new(Position::new(30, 40), Position::new(30, 40), (30, 40)),
            ),
        ];

        let ruby_fqn = RubyFqn::new(parts.into_iter().collect());
        assert_eq!(ruby_fqn.len(), 2);
        assert_eq!(ruby_fqn_to_string(&ruby_fqn), "MyClass::my_method");

        // Test accessing node types
        assert_eq!(ruby_fqn.parts[0].node_type, RubyFqnPartType::Class);
        assert_eq!(ruby_fqn.parts[1].node_type, RubyFqnPartType::Method);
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

        // Should find FQN parts
        assert!(
            !ruby_node_fqn_map.is_empty(),
            "Enhanced version should find FQN parts"
        );

        // Enhanced version should have valid FQN part type information
        for (_node, fqn_parts) in ruby_node_fqn_map.values() {
            for part in fqn_parts.iter() {
                assert!(
                    part.node_type != RubyFqnPartType::Unknown,
                    "Enhanced FQN parts should have a known node type"
                );
                assert!(
                    !part.node_name.is_empty(),
                    "Enhanced FQN parts should have node name"
                );
            }
        }

        println!("Enhanced FQN map has {} entries", ruby_node_fqn_map.len());

        // Verify we can convert to string representations
        for (_node, fqn_parts) in ruby_node_fqn_map.values() {
            let ruby_fqn = RubyFqn::new((**fqn_parts).clone());
            let fqn_string = ruby_fqn_to_string(&ruby_fqn);
            assert!(!fqn_string.is_empty(), "FQN string should not be empty");
            println!("Found FQN with metadata: {fqn_string}");
        }
    }

    #[test]
    fn test_fqn_captures_whole_definition_range() {
        let ruby_code = r#"
module TestModule
  class TestClass
    def test_method(param)
      puts "hello"
    end
    
    def self.class_method
      puts "class method"
    end
    
    def receiver_obj.receiver_method
      puts "receiver method"
    end
  end
  
  # Constant assignments
  MY_CONSTANT = "regular constant"
  MY_PROC = proc do |x|
    x * 2
  end
  MY_LAMBDA = lambda do |x|
    x * 3
  end
  
  # Variable assignments (lambda/proc)
  lambda_var = lambda do |x|
    x * 2
  end
  
  proc_var = proc do |x|
    x * 4
  end
  
  # Instance variable assignments
  @lambda_instance_var = lambda do |x|
    x * 5
  end
  
  @proc_instance_var = proc do |x|
    x * 6
  end
  
  # Class variable assignments
  @@lambda_class_var = lambda do |x|
    x * 7
  end
  
  @@proc_class_var = proc do |x|
    x * 8
  end
  
  # Standalone Proc.new call
  Proc.new do |x|
    x * 9
  end
  
  # Block with parameters
  [1, 2, 3].each do |item|
    puts item
  end
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(ruby_code, Some("test.rb")).unwrap();
        let (ruby_node_fqn_map, _) = build_fqn_and_node_indices(&parse_result.ast);

        // Find all FQN entries and check their ranges
        let mut found_entries = Vec::new();
        for (range, (_node, fqn_parts)) in &ruby_node_fqn_map {
            let ruby_fqn = RubyFqn::new((**fqn_parts).clone());
            let fqn_string = ruby_fqn_to_string(&ruby_fqn);

            // Get the last part (the actual definition)
            if let Some(last_part) = ruby_fqn.parts.last() {
                found_entries.push((fqn_string.clone(), last_part.range, range));
            }
        }

        // Test that the ranges are correct (span multiple lines)
        let module_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule")
            .expect("Should find TestModule");

        assert!(
            module_entry.1.line_span() > 1,
            "Module range should span multiple lines, got {} lines. Range: {:?}",
            module_entry.1.line_span(),
            module_entry.1
        );

        let class_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::TestClass")
            .expect("Should find TestClass");

        assert!(
            class_entry.1.line_span() > 1,
            "Class range should span multiple lines, got {} lines. Range: {:?}",
            class_entry.1.line_span(),
            class_entry.1
        );

        let method_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::TestClass::test_method")
            .expect("Should find test_method");

        assert!(
            method_entry.1.line_span() > 1,
            "Method range should span multiple lines, got {} lines. Range: {:?}",
            method_entry.1.line_span(),
            method_entry.1
        );

        let singleton_method_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::TestClass::.class_method")
            .expect("Should find class_method");

        assert!(
            singleton_method_entry.1.line_span() > 1,
            "Singleton method range should span multiple lines, got {} lines. Range: {:?}",
            singleton_method_entry.1.line_span(),
            singleton_method_entry.1
        );

        let receiver_method_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::TestClass::receiver_obj::.receiver_method")
            .expect("Should find receiver_method");

        assert!(
            receiver_method_entry.1.line_span() > 1,
            "Receiver method range should span multiple lines, got {} lines. Range: {:?}",
            receiver_method_entry.1.line_span(),
            receiver_method_entry.1
        );

        let constant_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::MY_CONSTANT")
            .expect("Should find MY_CONSTANT");

        assert!(
            constant_entry.1.line_span() >= 1,
            "Constant range should span at least one line, got {} lines. Range: {:?}",
            constant_entry.1.line_span(),
            constant_entry.1
        );

        let proc_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::MY_PROC")
            .expect("Should find MY_PROC");

        assert!(
            proc_entry.1.line_span() > 1,
            "Proc constant range should span multiple lines, got {} lines. Range: {:?}",
            proc_entry.1.line_span(),
            proc_entry.1
        );

        let lambda_constant_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::MY_LAMBDA")
            .expect("Should find MY_LAMBDA");

        assert!(
            lambda_constant_entry.1.line_span() > 1,
            "Lambda constant range should span multiple lines, got {} lines. Range: {:?}",
            lambda_constant_entry.1.line_span(),
            lambda_constant_entry.1
        );

        let lambda_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::lambda_var")
            .expect("Should find lambda_var");

        assert!(
            lambda_entry.1.line_span() > 1,
            "Lambda variable range should span multiple lines, got {} lines. Range: {:?}",
            lambda_entry.1.line_span(),
            lambda_entry.1
        );

        let proc_var_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::proc_var")
            .expect("Should find proc_var");

        assert!(
            proc_var_entry.1.line_span() > 1,
            "Proc variable range should span multiple lines, got {} lines. Range: {:?}",
            proc_var_entry.1.line_span(),
            proc_var_entry.1
        );

        let lambda_instance_var_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::@lambda_instance_var")
            .expect("Should find @lambda_instance_var");

        assert!(
            lambda_instance_var_entry.1.line_span() > 1,
            "Lambda instance variable range should span multiple lines, got {} lines. Range: {:?}",
            lambda_instance_var_entry.1.line_span(),
            lambda_instance_var_entry.1
        );

        let proc_instance_var_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::@proc_instance_var")
            .expect("Should find @proc_instance_var");

        assert!(
            proc_instance_var_entry.1.line_span() > 1,
            "Proc instance variable range should span multiple lines, got {} lines. Range: {:?}",
            proc_instance_var_entry.1.line_span(),
            proc_instance_var_entry.1
        );

        let lambda_class_var_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::@@lambda_class_var")
            .expect("Should find @@lambda_class_var");

        assert!(
            lambda_class_var_entry.1.line_span() > 1,
            "Lambda class variable range should span multiple lines, got {} lines. Range: {:?}",
            lambda_class_var_entry.1.line_span(),
            lambda_class_var_entry.1
        );

        let proc_class_var_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::@@proc_class_var")
            .expect("Should find @@proc_class_var");

        assert!(
            proc_class_var_entry.1.line_span() > 1,
            "Proc class variable range should span multiple lines, got {} lines. Range: {:?}",
            proc_class_var_entry.1.line_span(),
            proc_class_var_entry.1
        );

        let standalone_proc_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::Proc.new")
            .expect("Should find standalone Proc.new");

        assert!(
            standalone_proc_entry.1.line_span() > 1,
            "Standalone Proc.new range should span multiple lines, got {} lines. Range: {:?}",
            standalone_proc_entry.1.line_span(),
            standalone_proc_entry.1
        );

        let block_entry = found_entries
            .iter()
            .find(|(fqn, _, _)| fqn == "TestModule::block")
            .expect("Should find block");

        assert!(
            block_entry.1.line_span() > 1,
            "Block range should span multiple lines, got {} lines. Range: {:?}",
            block_entry.1.line_span(),
            block_entry.1
        );
    }
}

``````

------ ruby/mod.rs ------
``````
pub mod analyzer;
pub mod definitions;
pub mod fqn;
pub mod ruby_ast;
pub mod types;

``````

------ python/fqn.rs ------
``````
use crate::python::types::{PythonDefinitionType, PythonFqn, PythonFqnPart, PythonNodeFqnMap};
use crate::utils::{Range, node_to_range};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;

type ScopeStack = Vec<PythonFqnPart>;

/// Returns the FQN with metadata as a string, joined by '.'
pub fn python_fqn_to_string(fqn: &PythonFqn) -> String {
    fqn.parts
        .iter()
        .map(|part| part.node_name.replace('.', "#"))
        .collect::<Vec<_>>()
        .join(".")
}

fn get_class_definition_type<'a>(node: &Node<'a, StrDoc<SupportLang>>) -> PythonDefinitionType {
    if has_decorators(node) {
        PythonDefinitionType::DecoratedClass
    } else {
        PythonDefinitionType::Class
    }
}

fn get_function_definition_type<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
) -> PythonDefinitionType {
    let is_async = node.children().any(|child| child.kind() == "async");
    let has_decorator = has_decorators(node);
    let is_method = is_in_class_scope(current_scope);

    match (is_method, is_async, has_decorator) {
        (true, true, true) => PythonDefinitionType::DecoratedAsyncMethod,
        (true, true, false) => PythonDefinitionType::AsyncMethod,
        (true, false, true) => PythonDefinitionType::DecoratedMethod,
        (true, false, false) => PythonDefinitionType::Method,
        (false, true, true) => PythonDefinitionType::DecoratedAsyncFunction,
        (false, true, false) => PythonDefinitionType::AsyncFunction,
        (false, false, true) => PythonDefinitionType::DecoratedFunction,
        (false, false, false) => PythonDefinitionType::Function,
    }
}

// Process a node and returns the FQN part if the node creates a scope
fn process_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    node_fqn_map: &mut FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, PythonFqn)>,
) -> Option<PythonFqnPart> {
    let node_kind = node.kind();
    if node_kind == "class_definition" {
        if let Some(name_node) = node.field("name") {
            let name = name_node.text().to_string();
            let range = node_to_range(&name_node);
            let definition_type = get_class_definition_type(&node);

            let mut fqn_parts = current_scope.clone();
            let fqn_part = PythonFqnPart::new(definition_type, name.clone(), range);
            fqn_parts.push(fqn_part.clone());
            node_fqn_map.insert(range, (name_node.clone(), PythonFqn::new(fqn_parts)));

            return Some(fqn_part);
        }
    } else if node_kind == "function_definition" {
        if let Some(name_node) = node.field("name") {
            let name = name_node.text().to_string();
            let range = node_to_range(&name_node);
            let definition_type = get_function_definition_type(&node, current_scope);

            let mut fqn_parts = current_scope.clone();
            let fqn_part =
                PythonFqnPart::new(definition_type, name.clone(), node_to_range(&name_node));
            fqn_parts.push(fqn_part.clone());
            node_fqn_map.insert(range, (name_node.clone(), PythonFqn::new(fqn_parts)));

            return Some(fqn_part);
        }
    } else if node_kind == "assignment" {
        if let (Some(left_node), Some(right_node)) = (node.field("left"), node.field("right")) {
            let left_kind = left_node.kind();
            if ["identifier", "attribute"].contains(&&*left_kind)
                && is_lambda_assignment(&right_node)
            {
                let name = if left_kind == "attribute" {
                    extract_attribute_path(&left_node)
                } else {
                    left_node.text().to_string()
                };
                let range = node_to_range(&left_node);
                let definition_type = PythonDefinitionType::Lambda;

                let mut fqn_parts = current_scope.clone();
                let fqn_part = PythonFqnPart::new(definition_type, name.clone(), range);
                fqn_parts.push(fqn_part.clone());
                node_fqn_map.insert(range, (node, PythonFqn::new(fqn_parts)));

                return Some(fqn_part);
            }
        }
    } else if [
        "import_statement",
        "import_from_statement",
        "future_import_statement",
    ]
    .contains(&&*node_kind)
    {
        let fqn_parts = current_scope.clone();
        node_fqn_map.insert(
            node_to_range(&node),
            (node.clone(), PythonFqn::new(fqn_parts)),
        );
    }

    None
}

/// Traverses AST and builds map of byte ranges to (Node, FQN)
pub fn build_fqn_index<'a>(ast: &'a AstGrep<StrDoc<SupportLang>>) -> PythonNodeFqnMap<'a> {
    let mut node_fqn_map = FxHashMap::with_capacity_and_hasher(128, Default::default());
    let mut current_scope: ScopeStack = vec![]; // Stack of FQN parts

    // Stack of nodes to process
    let mut stack: Vec<Option<Node<StrDoc<SupportLang>>>> = vec![];
    stack.push(Some(ast.root()));

    while let Some(node_option) = stack.pop() {
        if let Some(node) = node_option {
            let children: Vec<_> = node.children().collect();
            stack.reserve(children.len());

            if let Some(new_scope) = process_node(node, &mut current_scope, &mut node_fqn_map) {
                current_scope.push(new_scope);
                stack.push(None); // Sentinel indicating end of scope
            }

            for child in children.into_iter().rev() {
                stack.push(Some(child));
            }
        } else {
            current_scope.pop();
        }
    }

    node_fqn_map
}

/// Find Python FQN with metadata
pub fn find_python_fqn_for_node<'a>(
    range: Range,
    node_fqn_map: &PythonNodeFqnMap<'a>,
) -> Option<PythonFqn> {
    node_fqn_map.get(&range).map(|(_, fqn)| fqn.clone())
}

/// Helper function to check if we're in a class scope
fn is_in_class_scope(current_scope: &ScopeStack) -> bool {
    current_scope
        .last()
        .map(|part| {
            part.node_type == PythonDefinitionType::Class
                || part.node_type == PythonDefinitionType::DecoratedClass
        })
        .unwrap_or(false)
}

/// Helper function to check if a node has decorators
fn has_decorators(node: &Node<StrDoc<SupportLang>>) -> bool {
    if let Some(parent) = node.parent() {
        if parent.kind() == "decorated_definition" {
            return true;
        }
    }

    false
}

/// Check if a node represents a lambda function assignment
fn is_lambda_assignment(node: &Node<StrDoc<SupportLang>>) -> bool {
    let node_kind = node.kind();

    if node_kind == "call" {
        // Handles cases like my_var = (lambda x: x)(1)
        false
    } else if node_kind == "lambda" {
        true
    } else if node_kind == "parenthesized_expression" {
        // Handles cases like my_fn = (lambda x: x)
        if let Some(inner) = node.child(1) {
            is_lambda_assignment(&inner)
        } else {
            false
        }
    } else {
        false
    }
}

/// Extract attribute path (used for attributes in lambda assignments)
fn extract_attribute_path(node: &Node<StrDoc<SupportLang>>) -> String {
    let node_kind = node.kind();
    if node_kind == "attribute" {
        let mut parts = Vec::new();

        // Get the object part (left side of the dot)
        if let Some(object) = node.field("object") {
            parts.push(extract_attribute_path(&object));
        }

        // Get the attribute part (right side of the dot)
        if let Some(attribute) = node.field("attribute") {
            parts.push(attribute.text().to_string());
        }

        parts.join(".")
    } else {
        node.text().to_string()
    }
}

``````

------ python/mod.rs ------
``````
pub mod analyzer;
pub mod definitions;
pub mod fqn;
pub mod imports;
pub mod python_ast;
pub mod types;

``````

------ references.rs ------
``````
//! Generic structures for representing references across languages

use crate::definitions::DefinitionInfo;
use crate::fqn::Fqn;
use crate::imports::ImportedSymbolInfo;
use crate::utils::Range;

#[derive(Debug, Clone)]
pub enum ReferenceTarget<DefinitionType, ImportType, FqnType = Fqn<String>> {
    // Single, definitively resolved reference
    Resolved(TargetResolution<DefinitionType, ImportType, FqnType>),
    // Multiple possible targets (ambiguous reference)
    Ambiguous(Vec<TargetResolution<DefinitionType, ImportType, FqnType>>),
    // Could not be resolved at all (e.g. a global, namespace-defined, or built-in symbol)
    Unresolved(),
}

#[derive(Debug, Clone)]
pub enum TargetResolution<DefinitionType, ImportType, FqnType = Fqn<String>> {
    // Reference to a definition in the same file
    Definition(DefinitionInfo<DefinitionType, FqnType>),
    // Reference to an imported symbol
    Import(ImportedSymbolInfo<ImportType, FqnType>),
    // Partial resolution (for cross-file references)
    PartialResolution(Vec<PathSegment<DefinitionType, ImportType, FqnType>>),
}

#[derive(Debug, Clone)]
pub struct PathSegment<DefinitionType, ImportType, FqnType = Fqn<String>> {
    pub name: String,
    pub segment_type: SegmentType,
    pub target: Option<ReferenceTarget<DefinitionType, ImportType, FqnType>>,
}

#[derive(Debug, Clone)]
pub enum SegmentType {
    Identifier, // obj
    Attribute,  // obj.attr
    Method,     // obj.method()
    Index,      // obj[key]
    Call,       // obj()
}

/// Generic reference data structure
///
/// This represents a reference found in source code with its metadata.
///
/// # Examples
///
/// ```rust
/// use parser_core::references::ReferenceInfo;
/// use parser_core::python::types::{PythonFqn, PythonDefinitionType, PythonImportType};
///
/// // For a language-specific reference type
/// #[derive(Debug, Clone, PartialEq)]
/// enum PythonReferenceType {
///     Call,
/// }
///
/// // Python-specific reference
/// type PythonReferenceInfo = ReferenceInfo<PythonDefinitionType, PythonImportType, PythonReferenceType, PythonFqn, ()>;
/// ```
///
/// Note that DefinitionType, ImportType, ReferenceType, FqnType, and Metadata are all generic
/// type parameters.
#[derive(Debug, Clone)]
pub struct ReferenceInfo<
    DefinitionType,
    ImportType,
    ReferenceType,
    FqnType = Fqn<String>,
    Metadata = (),
> {
    // Name of the reference
    pub alias: String,
    // Location of the reference
    pub range: Range,
    // What's being referenced
    pub target: ReferenceTarget<DefinitionType, ImportType, FqnType>,
    // Language-specific reference type
    pub reference_type: ReferenceType,
    // Language-specific metadata (e.g. argument types)
    pub metadata: Option<Metadata>,
}

impl<DefinitionType, ImportType, ReferenceType, FqnType, Metadata>
    ReferenceInfo<DefinitionType, ImportType, ReferenceType, FqnType, Metadata>
{
    pub fn new(
        alias: String,
        range: Range,
        target: ReferenceTarget<DefinitionType, ImportType, FqnType>,
        reference_type: ReferenceType,
        metadata: Option<Metadata>,
    ) -> Self {
        Self {
            alias,
            range,
            target,
            reference_type,
            metadata,
        }
    }
}

``````

------ rust/types.rs ------
``````
use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;

use crate::definitions::{DefinitionInfo, DefinitionTypeInfo};
use crate::fqn::{FQNPart, Fqn};
use crate::utils::Range;

/// Rust-specific FQN part
pub type RustFqnPart = FQNPart<RustDefinitionType>;

/// Rust-specific FQN
pub type RustFqn = Fqn<RustFqnPart>;

/// Maps node ranges to their corresponding AST nodes and FQN parts
pub type RustNodeFqnMap<'a> = FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, RustFqn)>;

// Definition types

/// Represents a Rust definition found in the code
pub type RustDefinitionInfo = DefinitionInfo<RustDefinitionType, RustFqn>;

/// Types of definitions that can be found in Rust code
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum RustDefinitionType {
    Struct,
    Enum,
    Union,
    Trait,
    Function,
    ConstFunction,
    AsyncFunction,
    Method,
    AsyncMethod,
    Constant,
    Static,
    TypeAlias,
    Module,
    Macro,
    DeriveAttribute,
}

impl DefinitionTypeInfo for RustDefinitionType {
    /// Convert RustDefinitionType to its string representation
    fn as_str(&self) -> &str {
        match self {
            RustDefinitionType::Struct => "Struct",
            RustDefinitionType::Enum => "Enum",
            RustDefinitionType::Union => "Union",
            RustDefinitionType::Trait => "Trait",
            RustDefinitionType::Function => "Function",
            RustDefinitionType::ConstFunction => "ConstFunction",
            RustDefinitionType::AsyncFunction => "AsyncFunction",
            RustDefinitionType::Method => "Method",
            RustDefinitionType::AsyncMethod => "AsyncMethod",
            RustDefinitionType::Constant => "Constant",
            RustDefinitionType::Static => "Static",
            RustDefinitionType::TypeAlias => "TypeAlias",
            RustDefinitionType::Module => "Module",
            RustDefinitionType::Macro => "Macro",
            RustDefinitionType::DeriveAttribute => "DeriveAttribute",
        }
    }
}

``````

------ java/types.rs ------
``````
use rustc_hash::FxHashMap;
use std::sync::Arc;

use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use smallvec::SmallVec;

use crate::definitions::{DefinitionInfo, DefinitionTypeInfo};
use crate::fqn::FQNPart;
use crate::utils::Range;

// FQN types

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum JavaFqnPartType {
    Class,
    Interface,
    Enum,
    EnumConstant,
    Record,
    Annotation,
    AnnotationDeclaration,
    Method,
    Constructor,
    Lambda,
    Package,
}

/// Java-specific metadata for FQN parts (currently empty, placeholder for future use)
#[derive(Clone, Default, Debug, PartialEq, Eq, Hash)]
pub struct JavaFqnMetadata;

/// Java-specific FQN part with metadata
pub type JavaFqnPart = FQNPart<JavaFqnPartType, JavaFqnMetadata>;

/// Java-specific FQN with rich metadata
pub type JavaFqn = Arc<SmallVec<[JavaFqnPart; 8]>>;

/// Maps node ranges to their corresponding AST nodes and FQN parts
pub type JavaNodeFqnMap<'a> = FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, JavaFqn)>;

// Definition types

/// Represents a Java definition found in the code
/// This is now a type alias using the generic DefinitionInfo with Java-specific types
pub type JavaDefinitionInfo = DefinitionInfo<JavaDefinitionType, JavaFqn>;

/// Types of definitions that can be found in Java code
/// Limited to what is actually supported in the Java FQN implementation
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum JavaDefinitionType {
    Class,
    Interface,
    Enum,
    EnumConstant,
    Record,
    Annotation,
    AnnotationDeclaration,
    Method,
    Constructor,
    Lambda,
}

impl DefinitionTypeInfo for JavaDefinitionType {
    /// Convert JavaDefinitionType to its string representation
    fn as_str(&self) -> &str {
        match self {
            JavaDefinitionType::Class => "Class",
            JavaDefinitionType::Interface => "Interface",
            JavaDefinitionType::Enum => "Enum",
            JavaDefinitionType::EnumConstant => "EnumConstant",
            JavaDefinitionType::Record => "Record",
            JavaDefinitionType::Annotation => "Annotation",
            JavaDefinitionType::AnnotationDeclaration => "AnnotationDeclaration",
            JavaDefinitionType::Method => "Method",
            JavaDefinitionType::Constructor => "Constructor",
            JavaDefinitionType::Lambda => "Lambda",
        }
    }
}

``````

------ kotlin/fqn.rs ------
``````
use std::sync::Arc;

use ast_grep_core::{AstGrep, Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;
use smallvec::{SmallVec, smallvec};

use crate::kotlin::types::{KotlinFqn, KotlinFqnPart, KotlinFqnPartType, KotlinNodeFqnMap};
use crate::utils::{Range, node_to_range};

mod node_types {
    pub const CLASS: &str = "class_declaration";
    pub const OBJECT: &str = "object_declaration";
    pub const FUNCTION: &str = "function_declaration";
    pub const PROPERTY: &str = "property_declaration";
    pub const MULTI_VARIABLE_DECLARATION: &str = "multi_variable_declaration";
    pub const COMPANION_OBJECT: &str = "companion_object";
    pub const PACKAGE: &str = "package_header";
    pub const ENUM_ENTRY: &str = "enum_entry";
    pub const CLASS_PARAMETER: &str = "class_parameter";
    pub const PRIMARY_CONSTRUCTOR: &str = "primary_constructor";
    pub const SECONDARY_CONSTRUCTOR: &str = "secondary_constructor";
    pub const VARIABLE_DECLARATION: &str = "variable_declaration";
    pub const SIMPLE_IDENTIFIER: &str = "simple_identifier";
    pub const TYPE_IDENTIFIER: &str = "type_identifier";
    pub const IDENTIFIER: &str = "identifier";
    pub const LAMBDA_LITERAL: &str = "lambda_literal";
    pub const CALLABLE_REFERENCE: &str = "callable_reference";
    pub const ANONYMOUS_FUNCTION: &str = "anonymous_function";
}

const LAMBDA_TYPES: &[&str] = &[
    node_types::LAMBDA_LITERAL,
    node_types::ANONYMOUS_FUNCTION,
    node_types::CALLABLE_REFERENCE,
];

pub mod node_names {
    pub const COMPANION_OBJECT: &str = "Companion";
    pub const CONSTRUCTOR: &str = "<init>";
}

/// Use SmallVec for scope stack since Kotlin nesting is typically shallow
type ScopeStack = SmallVec<[KotlinFqnPart; 8]>;

fn get_node_name<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    node_type: &str,
    path_to_name_node: &str,
) -> String {
    match node_type {
        node_types::COMPANION_OBJECT => node_names::COMPANION_OBJECT.to_string(),
        node_types::PRIMARY_CONSTRUCTOR | node_types::SECONDARY_CONSTRUCTOR => {
            node_names::CONSTRUCTOR.to_string()
        }
        _ => get_child_by_kind(node, path_to_name_node)
            .map(|n| n.text().to_string())
            .unwrap_or_default(),
    }
}

fn process_simple_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    path_to_name_node: &str,
    node_type: KotlinFqnPartType,
    current_scope: &mut ScopeStack,
    node_fqn_map: &mut FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, Arc<ScopeStack>)>,
) -> Option<KotlinFqnPart> {
    let identifier_node = get_child_by_kind(node.clone(), path_to_name_node).unwrap();
    let range = node_to_range(&node);

    let mut fqn_parts = current_scope.clone();
    let fqn_part = KotlinFqnPart::new(node_type, identifier_node.text().to_string(), range);

    fqn_parts.push(fqn_part.clone());
    node_fqn_map.insert(range, (node, Arc::new(fqn_parts)));

    Some(fqn_part)
}

fn process_multi_variable_declaration_node<'a>(
    property_node: Node<'a, StrDoc<SupportLang>>,
    multi_declaration_node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    node_fqn_map: &mut FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, Arc<ScopeStack>)>,
) {
    let children = get_children_by_kind(multi_declaration_node, node_types::VARIABLE_DECLARATION);

    for child in children {
        let node_name = get_node_name(
            child.clone(),
            node_types::PROPERTY,
            node_types::SIMPLE_IDENTIFIER,
        );

        let fqn_part = KotlinFqnPart::new(
            KotlinFqnPartType::Property,
            node_name,
            node_to_range(&property_node),
        );

        let mut fqn_parts = current_scope.clone();
        fqn_parts.push(fqn_part);
        node_fqn_map.insert(node_to_range(&child), (child, Arc::new(fqn_parts.clone())));
    }
}

fn process_property_declaration_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    node_fqn_map: &mut FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, Arc<ScopeStack>)>,
) -> Option<KotlinFqnPart> {
    if let Some(multi_variable_declaration_node) =
        get_child_by_kind(node.clone(), node_types::MULTI_VARIABLE_DECLARATION)
    {
        process_multi_variable_declaration_node(
            node,
            multi_variable_declaration_node,
            current_scope,
            node_fqn_map,
        );

        return None;
    }

    if get_child_by_any_kind(node.clone(), LAMBDA_TYPES).is_some() {
        return process_simple_node(
            node,
            &format!(
                "{}, {}",
                node_types::VARIABLE_DECLARATION,
                node_types::SIMPLE_IDENTIFIER
            ),
            KotlinFqnPartType::Lambda,
            current_scope,
            node_fqn_map,
        );
    }

    process_simple_node(
        node,
        &format!(
            "{}, {}",
            node_types::VARIABLE_DECLARATION,
            node_types::SIMPLE_IDENTIFIER
        ),
        KotlinFqnPartType::Property,
        current_scope,
        node_fqn_map,
    );

    None
}

fn process_class_parameter_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    node_fqn_map: &mut FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, Arc<ScopeStack>)>,
) -> Option<KotlinFqnPart> {
    if get_child_by_any_kind(node.clone(), LAMBDA_TYPES).is_some() {
        return process_simple_node(
            node,
            node_types::SIMPLE_IDENTIFIER,
            KotlinFqnPartType::Lambda,
            current_scope,
            node_fqn_map,
        );
    }

    process_simple_node(
        node,
        node_types::SIMPLE_IDENTIFIER,
        KotlinFqnPartType::Property,
        current_scope,
        node_fqn_map,
    );

    None
}

fn process_named_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    node_name: &str,
    node_type: KotlinFqnPartType,
    current_scope: &mut ScopeStack,
    node_fqn_map: &mut FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, Arc<ScopeStack>)>,
) -> Option<KotlinFqnPart> {
    let mut fqn_parts = current_scope.clone();
    let fqn_part = KotlinFqnPart::new(node_type, node_name.to_string(), node_to_range(&node));

    fqn_parts.push(fqn_part.clone());
    node_fqn_map.insert(node_to_range(&node), (node, Arc::new(fqn_parts)));

    Some(fqn_part)
}

// Process a node and returns the FQN part if the node creates a scope
// Passes the current scope and the node_fqn_map because some node may create multiple fqn parts (ex: destructuring declarations)
fn process_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    node_fqn_map: &mut FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, Arc<ScopeStack>)>,
) -> Option<KotlinFqnPart> {
    match node.kind().as_ref() {
        node_types::CLASS => process_simple_node(
            node,
            node_types::TYPE_IDENTIFIER,
            KotlinFqnPartType::Class,
            current_scope,
            node_fqn_map,
        ),
        node_types::OBJECT => process_simple_node(
            node,
            node_types::TYPE_IDENTIFIER,
            KotlinFqnPartType::Object,
            current_scope,
            node_fqn_map,
        ),
        node_types::FUNCTION => process_simple_node(
            node,
            node_types::SIMPLE_IDENTIFIER,
            KotlinFqnPartType::Function,
            current_scope,
            node_fqn_map,
        ),
        node_types::CLASS_PARAMETER => {
            process_class_parameter_node(node, current_scope, node_fqn_map)
        }
        node_types::ENUM_ENTRY => {
            process_simple_node(
                node,
                node_types::SIMPLE_IDENTIFIER,
                KotlinFqnPartType::EnumEntry,
                current_scope,
                node_fqn_map,
            );
            None
        }
        node_types::PROPERTY => {
            process_property_declaration_node(node, current_scope, node_fqn_map)
        }
        node_types::COMPANION_OBJECT => process_named_node(
            node,
            node_names::COMPANION_OBJECT,
            KotlinFqnPartType::CompanionObject,
            current_scope,
            node_fqn_map,
        ),
        node_types::PRIMARY_CONSTRUCTOR => {
            process_named_node(
                node,
                node_names::CONSTRUCTOR,
                KotlinFqnPartType::Constructor,
                current_scope,
                node_fqn_map,
            );
            None
        }
        node_types::SECONDARY_CONSTRUCTOR => process_named_node(
            node,
            node_names::CONSTRUCTOR,
            KotlinFqnPartType::Constructor,
            current_scope,
            node_fqn_map,
        ),
        _ => None,
    }
}

/// Get a child node by following a path of node kinds
/// The path is specified as a comma-separated string of node kinds
fn get_child_by_kind<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    path_to_name_node: &str,
) -> Option<Node<'a, StrDoc<SupportLang>>> {
    let path_parts: Vec<&str> = path_to_name_node
        .split(',')
        .map(|part| part.trim())
        .collect();

    let mut current_node = Some(node);

    for part in path_parts {
        current_node = current_node?
            .children()
            .find(|child| child.kind().as_ref() == part);
    }

    current_node
}

fn get_child_by_any_kind<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    node_kinds: &[&str],
) -> Option<Node<'a, StrDoc<SupportLang>>> {
    node.children()
        .find(|child| node_kinds.contains(&child.kind().as_ref()))
}

fn get_children_by_kind<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    node_name: &str,
) -> Vec<Node<'a, StrDoc<SupportLang>>> {
    node.children()
        .filter(|child| child.kind().as_ref() == node_name)
        .collect()
}

/// Build FQN and node indices by traversing the AST
/// This function handles the core logic of building FQNs for all nodes in the AST
pub fn build_fqn_and_node_indices<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> KotlinNodeFqnMap<'a> {
    // a map of ranges to nodes with their fqns
    let mut node_fqn_map = FxHashMap::with_capacity_and_hasher(128, Default::default());

    // a stack of fqn parts for the current scope
    let mut current_scope: ScopeStack = smallvec![];

    if let Some(package_declaration) = get_child_by_kind(ast.root(), node_types::PACKAGE) {
        if let Some(package_name) = get_child_by_kind(package_declaration, node_types::IDENTIFIER) {
            current_scope.push(KotlinFqnPart::new(
                KotlinFqnPartType::Package,
                package_name.text().to_string(),
                node_to_range(&package_name),
            ));
        }
    }

    // a stack of nodes to process and their known fqn parts
    let mut stack: Vec<Option<Node<StrDoc<SupportLang>>>> = Vec::with_capacity(128);

    stack.push(Some(ast.root()));

    while let Some(node_option) = stack.pop() {
        if let Some(node) = node_option {
            let children: Vec<_> = node.children().collect();

            if let Some(new_scope) = process_node(node, &mut current_scope, &mut node_fqn_map) {
                current_scope.push(new_scope);
                stack.push(None);
            }

            push_children_reverse(children, &mut stack);
        } else {
            // None indicates the end of a scope
            current_scope.pop();
        }
    }

    node_fqn_map
}

/// Helper function to add children to stack in reverse order
fn push_children_reverse<'a>(
    children: Vec<Node<'a, StrDoc<SupportLang>>>,
    stack: &mut Vec<Option<Node<'a, StrDoc<SupportLang>>>>,
) {
    for child in children.into_iter().rev() {
        stack.push(Some(child));
    }
}

/// Find FQN for a node by looking up its range in the FQN map
pub fn find_kotlin_fqn_for_node<'a>(
    range: Range,
    node_fqn_map: &KotlinNodeFqnMap<'a>,
) -> Option<KotlinFqn> {
    node_fqn_map.get(&range).map(|(_, fqn)| fqn.clone())
}

/// Convert a Kotlin FQN to its string representation
/// The parts are joined by '.' to form the full FQN string
pub fn kotlin_fqn_to_string(fqn: &KotlinFqn) -> String {
    fqn.iter()
        .map(|part| part.node_name.clone())
        .collect::<Vec<_>>()
        .join(".")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};

    #[test]
    fn test_kotlin_code_outside_a_package() {
        let kotlin_code = r#"
        class MyClass {
            val myProperty = 1;

            fun myMethod() {
                println("Hello, World!")
            }
        }

        fun main() {
            MyClass().myMethod()
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 4);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.myProperty".to_string()));
        assert!(found_fqns.contains(&"MyClass.myMethod".to_string()));
        assert!(found_fqns.contains(&"main".to_string()));
    }

    #[test]
    fn test_kotlin_code_in_a_package() {
        let kotlin_code = r#"
        package com.example.test;

        const val MY_CONSTANT = 1;
        val myFileProperty = 2;

        class MyClass(
            val myConstructorProperty1: Int = 1,
            val myConstructorProperty2: Int
        ) {
            val myProperty = 1;

            fun myMethod() {
                println("Hello, World!")
            }
        }

        fun main() {
            MyClass().myMethod()
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 9);

        assert!(found_fqns.contains(&"com.example.test.MyClass".to_string()));
        assert!(found_fqns.contains(&"com.example.test.MyClass.<init>".to_string()));
        assert!(
            found_fqns.contains(&"com.example.test.MyClass.myConstructorProperty1".to_string())
        );
        assert!(
            found_fqns.contains(&"com.example.test.MyClass.myConstructorProperty2".to_string())
        );
        assert!(found_fqns.contains(&"com.example.test.MyClass.myProperty".to_string()));
        assert!(found_fqns.contains(&"com.example.test.MyClass.myMethod".to_string()));
        assert!(found_fqns.contains(&"com.example.test.main".to_string()));
        assert!(found_fqns.contains(&"com.example.test.MY_CONSTANT".to_string()));
        assert!(found_fqns.contains(&"com.example.test.myFileProperty".to_string()));
    }

    #[test]
    fn test_includes_declarations_inside_functions() {
        let kotlin_code = r#"
        fun main() {
            val myProperty = 1;

            fun myMethod() {
                val myMethodProperty = 1;
            }

            class MyClass {
                val myClassProperty = 1;
            }

            println(myProperty)
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 6);

        assert!(found_fqns.contains(&"main".to_string()));
        assert!(found_fqns.contains(&"main.myProperty".to_string()));
        assert!(found_fqns.contains(&"main.myMethod".to_string()));
        assert!(found_fqns.contains(&"main.myMethod.myMethodProperty".to_string()));
        assert!(found_fqns.contains(&"main.MyClass".to_string()));
        assert!(found_fqns.contains(&"main.MyClass.myClassProperty".to_string()));
    }

    #[test]
    fn test_nested_classes_are_included_in_fqn() {
        let kotlin_code = r#"
        class MyClass {
            class MyNestedClass {
                fun myMethod() {
                    println("Hello, World!")
                }
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.MyNestedClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.MyNestedClass.myMethod".to_string()));
    }

    #[test]
    fn test_companion_objects_are_included_in_fqn() {
        let kotlin_code = r#"
        class MyClass {
            companion object {
                fun myMethod() {
                    println("Hello, World!")
                }
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.Companion".to_string()));
        assert!(found_fqns.contains(&"MyClass.Companion.myMethod".to_string()));
    }

    #[test]
    fn test_operator_functions_are_included_in_fqn() {
        let kotlin_code = r#"
        class MyClass {
            operator fun plus(other: MyClass) = MyClass()
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 2);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.plus".to_string()));
    }

    #[test]
    fn test_function_overloading_have_the_same_fqn() {
        let kotlin_code = r#"
        class MyClass {
            fun myMethod(a: Int) = 1
            fun myMethod(a: String) = 2
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.myMethod".to_string()));
    }

    #[test]
    fn test_secondary_constructors_are_included_in_fqn() {
        let kotlin_code = r#"
        class MyClass {
            constructor(a: Int) = This()
            constructor(a: String) = This()
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.<init>".to_string()));
    }

    #[test]
    fn test_handles_class_with_modifiers() {
        let kotlin_code = r#"
        data class MyClass(
            val myProperty: Int
        )
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.myProperty".to_string()));
        assert!(found_fqns.contains(&"MyClass.<init>".to_string()));
    }

    #[test]
    fn test_interface_definitions_are_included_in_fqn() {
        let kotlin_code = r#"
        interface Repository<T> {
            fun findById(id: String): T
            fun save(entity: T): T
        }

        class UserRepository : Repository<User> {
            override fun findById(id: String): User {
                return User(id)
            }

            override fun save(entity: User): User {
                return entity
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 6);

        assert!(found_fqns.contains(&"Repository".to_string()));
        assert!(found_fqns.contains(&"Repository.findById".to_string()));
        assert!(found_fqns.contains(&"Repository.save".to_string()));
        assert!(found_fqns.contains(&"UserRepository".to_string()));
        assert!(found_fqns.contains(&"UserRepository.findById".to_string()));
        assert!(found_fqns.contains(&"UserRepository.save".to_string()));
    }

    #[test]
    fn object_declarations_are_included_in_fqn() {
        let kotlin_code = r#"
        object MyObject {
            fun myMethod() {
                println("Hello, World!")
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 2);

        assert!(found_fqns.contains(&"MyObject".to_string()));
        assert!(found_fqns.contains(&"MyObject.myMethod".to_string()));
    }

    #[test]
    fn annotation_classes_are_included_in_fqn() {
        let kotlin_code = r#"
        @Target(AnnotationTarget.CLASS)
        annotation class MyAnnotation(
            val myProperty: Int
        )

        @MyAnnotation(1)
        class MyClass {
            fun myMethod() {
                println("Hello, World!")
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 5);

        assert!(found_fqns.contains(&"MyAnnotation".to_string()));
        assert!(found_fqns.contains(&"MyAnnotation.myProperty".to_string()));
        assert!(found_fqns.contains(&"MyAnnotation.<init>".to_string()));
        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.myMethod".to_string()));
    }

    #[test]
    fn enum_entries_are_included_in_fqn() {
        let kotlin_code = r#"
        enum class MyEnum(val myProperty: Int) {
            ENTRY1(1),
            ENTRY2(2)
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 5);

        assert!(found_fqns.contains(&"MyEnum".to_string()));
        assert!(found_fqns.contains(&"MyEnum.<init>".to_string()));
        assert!(found_fqns.contains(&"MyEnum.myProperty".to_string()));
        assert!(found_fqns.contains(&"MyEnum.ENTRY1".to_string()));
        assert!(found_fqns.contains(&"MyEnum.ENTRY2".to_string()));
    }

    #[test]
    fn extension_properties_are_included_in_fqn() {
        let kotlin_code = r#"
        val String.count: Int
            get() = length
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 1);

        assert!(found_fqns.contains(&"count".to_string()));
    }

    #[test]
    fn extension_methods_are_included_in_fqn() {
        let kotlin_code = r#"
        fun String.capitalizeFirst(): String {
            return this.replaceFirstChar { it.uppercase() }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 1);

        assert!(found_fqns.contains(&"capitalizeFirst".to_string()));
    }

    #[test]
    fn destructuring_declarations_are_included_in_fqn() {
        let kotlin_code = r#"
        class MyClass {
            val (a, b) = Pair(1, 2)
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 3);

        assert!(found_fqns.contains(&"MyClass".to_string()));
        assert!(found_fqns.contains(&"MyClass.a".to_string()));
        assert!(found_fqns.contains(&"MyClass.b".to_string()));
    }

    #[test]
    fn test_lambda_declarations_are_included_in_fqn() {
        let kotlin_code = r#"
        val declaredLambda = { a, b -> 
            val result = a + b
            println(result)
        }
        val referencedLambda = ::println
        val anonymousFunction = fun (a: Int) { println(a) }

        data class LambdaAsClassParameter(
            val anonymousClassFunction: Int = {}
        )
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        let found_fqns = kotlin_fqn_map_to_string(&kotlin_node_fqn_map);
        assert_eq!(found_fqns.len(), 7);

        assert!(found_fqns.contains(&"declaredLambda".to_string()));
        assert!(found_fqns.contains(&"declaredLambda.result".to_string()));
        assert!(found_fqns.contains(&"referencedLambda".to_string()));
        assert!(found_fqns.contains(&"anonymousFunction".to_string()));
        assert!(found_fqns.contains(&"LambdaAsClassParameter".to_string()));
        assert!(found_fqns.contains(&"LambdaAsClassParameter.<init>".to_string()));
        assert!(found_fqns.contains(&"LambdaAsClassParameter.anonymousClassFunction".to_string()));
    }

    fn kotlin_fqn_map_to_string(node_fqn_map: &KotlinNodeFqnMap) -> Vec<String> {
        node_fqn_map
            .iter()
            .map(|(_, (_, fqn_part))| {
                fqn_part
                    .iter()
                    .map(|part| part.node_name.clone())
                    .collect::<Vec<_>>()
                    .join(".")
            })
            .collect()
    }
}

``````

------ kotlin/mod.rs ------
``````
pub mod analyzer;
pub mod definitions;
pub mod fqn;
pub mod imports;
pub mod kotlin_ast;
pub mod types;

``````

------ csharp/fqn.rs ------
``````
use crate::fqn::FQNPart;
use crate::utils::{Range, node_to_range};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;
use smallvec::{SmallVec, smallvec};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CSharpFqnPartType {
    Namespace,
    Class,
    InstanceMethod,
    StaticMethod,
    ExtensionMethod,
    Property,
    Field,
    Constructor,
    Finalizer,
    Delegate,
    Interface,
    Enum,
    Struct,
    Record,
    Lambda,
    Operator,
    Indexer,
    Event,
    AnonymousType,
}

pub type CSharpFqnPart = FQNPart<CSharpFqnPartType>;

pub type CSharpFqn = Arc<SmallVec<[CSharpFqnPart; 8]>>;

pub type CSharpNodeFqnMap<'a> = FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, CSharpFqn)>;

type ScopeStack = SmallVec<[CSharpFqnPart; 8]>;

/// Helper function to add children to stack in reverse order
fn push_children_reverse<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    stack: &mut Vec<Option<Node<'a, StrDoc<SupportLang>>>>,
) {
    let children: Vec<_> = node.children().collect();
    stack.reserve(children.len());
    for child in children.into_iter().rev() {
        stack.push(Some(child));
    }
}

// get the range of node identifier and build the fqn part
fn node_to_fqn_part(
    node: &Node<StrDoc<SupportLang>>,
    kind: &str,
) -> Option<(Range, CSharpFqnPart)> {
    match kind {
        "namespace_declaration" => process_simple_node(node, CSharpFqnPartType::Namespace),
        "class_declaration" => process_simple_node(node, CSharpFqnPartType::Class),
        "interface_declaration" => process_simple_node(node, CSharpFqnPartType::Interface),
        "enum_declaration" => process_simple_node(node, CSharpFqnPartType::Enum),
        "struct_declaration" => process_simple_node(node, CSharpFqnPartType::Struct),
        "record_declaration" => process_simple_node(node, CSharpFqnPartType::Record),
        "constructor_declaration" => process_simple_node(node, CSharpFqnPartType::Constructor),
        "destructor_declaration" => process_simple_node(node, CSharpFqnPartType::Finalizer),
        "delegate_declaration" => process_simple_node(node, CSharpFqnPartType::Delegate),
        "property_declaration" => process_simple_node(node, CSharpFqnPartType::Property),
        "method_declaration" => process_method_node(node),
        "variable_declarator" => process_variable_declarator_node(node),
        "operator_declaration" => process_operator_declaration_node(node),
        "indexer_declaration" => process_indexer_declaration_node(node),
        "event_field_declaration" => process_class_member_node(node, CSharpFqnPartType::Event),
        "field_declaration" => process_class_member_node(node, CSharpFqnPartType::Field),
        _ => None,
    }
}

fn process_simple_node(
    node: &Node<StrDoc<SupportLang>>,
    node_type: CSharpFqnPartType,
) -> Option<(Range, CSharpFqnPart)> {
    let identifier_node = node.field("name")?;
    let name = identifier_node.text().into_owned();
    Some((
        node_to_range(&identifier_node),
        CSharpFqnPart {
            node_type,
            node_name: name,
            range: node_to_range(node),
            metadata: None,
        },
    ))
}

fn process_operator_declaration_node(
    node: &Node<StrDoc<SupportLang>>,
) -> Option<(Range, CSharpFqnPart)> {
    let mut children = node.children();
    // The "operator" keyword has to exist.
    children.find(|c| c.kind() == "operator")?;

    // The operation name always follows the "operator" keyword.
    let identifier_node = children.next()?;

    let name = format!("operator{}", identifier_node.text());

    Some((
        node_to_range(node),
        CSharpFqnPart {
            node_type: CSharpFqnPartType::Operator,
            node_name: name,
            range: node_to_range(node),
            metadata: None,
        },
    ))
}

fn process_indexer_declaration_node(
    node: &Node<StrDoc<SupportLang>>,
) -> Option<(Range, CSharpFqnPart)> {
    let identifier_node = node
        .children()
        .find(|c| c.kind() == "bracketed_parameter_list")?;

    Some((
        node_to_range(&identifier_node),
        CSharpFqnPart {
            node_type: CSharpFqnPartType::Indexer,
            node_name: "indexer".to_string(),
            range: node_to_range(node),
            metadata: None,
        },
    ))
}

fn process_class_member_node(
    node: &Node<StrDoc<SupportLang>>,
    node_type: CSharpFqnPartType,
) -> Option<(Range, CSharpFqnPart)> {
    let variable_declaration_node = node
        .children()
        .find(|c| c.kind() == "variable_declaration")?;
    let variable_declarator_node = variable_declaration_node
        .children()
        .find(|c| c.kind() == "variable_declarator")?;
    let identifier_node = variable_declarator_node.field("name")?;
    let name = identifier_node.text().into_owned();

    Some((
        node_to_range(&identifier_node),
        CSharpFqnPart {
            node_type,
            node_name: name,
            range: node_to_range(node),
            metadata: None,
        },
    ))
}

fn process_variable_declarator_node(
    node: &Node<StrDoc<SupportLang>>,
) -> Option<(Range, CSharpFqnPart)> {
    let part_type = if node
        .children()
        .any(|child| child.kind() == "lambda_expression")
    {
        Some(CSharpFqnPartType::Lambda)
    } else if node
        .children()
        .any(|child| child.kind() == "anonymous_object_creation_expression")
    {
        Some(CSharpFqnPartType::AnonymousType)
    } else {
        None
    };

    if let Some(part_type) = part_type {
        let identifier_node = node.field("name")?;
        let name = identifier_node.text().into_owned();

        Some((
            node_to_range(&identifier_node),
            CSharpFqnPart {
                node_type: part_type,
                node_name: name,
                range: node_to_range(node),
                metadata: None,
            },
        ))
    } else {
        None
    }
}

fn process_method_node(node: &Node<StrDoc<SupportLang>>) -> Option<(Range, CSharpFqnPart)> {
    // Check if method has static modifier
    let has_static_modifier = node
        .children()
        .any(|child| child.kind() == "modifier" && child.text().as_ref() == "static");

    let identifier_node = node.field("name")?;

    let name = identifier_node.text().into_owned();

    let node_type = if has_static_modifier {
        let is_extension_method = node
            .field("parameters")
            .and_then(|param_list| param_list.children().find(|c| c.kind() == "parameter"))
            .is_some_and(|first_param| {
                first_param
                    .children()
                    .any(|child| child.kind() == "modifier" && child.text().as_ref() == "this")
            });

        if is_extension_method {
            CSharpFqnPartType::ExtensionMethod
        } else {
            CSharpFqnPartType::StaticMethod
        }
    } else {
        CSharpFqnPartType::InstanceMethod
    };

    Some((
        node_to_range(&identifier_node),
        CSharpFqnPart {
            node_type,
            node_name: name,
            range: node_to_range(node),
            metadata: None,
        },
    ))
}

fn process_node(node: &Node<StrDoc<SupportLang>>) -> Option<(Range, CSharpFqnPart)> {
    let node_kind = node.kind();
    let kind_str = node_kind.as_ref();
    node_to_fqn_part(node, kind_str)
}

pub fn build_fqn_index(ast: &AstGrep<StrDoc<SupportLang>>) -> CSharpNodeFqnMap {
    // a map of ranges to nodes with their fqns
    let mut node_fqn_map = FxHashMap::with_capacity_and_hasher(128, Default::default());

    // a stack of fqn parts for the current scope
    let mut current_scope: ScopeStack = smallvec![];

    // a stack of nodes to process and their known fqn parts
    let mut stack: Vec<Option<Node<StrDoc<SupportLang>>>> = Vec::with_capacity(128);

    // handle file scoped namespace declaration
    if let Some(file_namespace_node) = ast
        .root()
        .children()
        .find(|c| c.kind() == "file_scoped_namespace_declaration")
    {
        if let Some(namespace_name) = file_namespace_node.field("name") {
            current_scope.push(CSharpFqnPart::new(
                CSharpFqnPartType::Namespace,
                namespace_name.text().to_string(),
                node_to_range(&namespace_name),
            ));
        }
    }

    stack.push(Some(ast.root()));

    while let Some(node_option) = stack.pop() {
        if let Some(node) = node_option {
            if let Some((range, fqn_part)) = process_node(&node) {
                current_scope.push(fqn_part);

                // add a None to the stack to indicate the end of the scope
                stack.push(None);

                // add all children to the stack in reverse order
                push_children_reverse(&node, &mut stack);

                // add the fqn to the map
                node_fqn_map.insert(range, (node, Arc::new(current_scope.clone())));
            } else {
                // this node kind does not create a scope just add children to the stack in reverse order
                push_children_reverse(&node, &mut stack);
            }
        } else {
            // None indicates the end of a scope
            current_scope.pop();
        }
    }
    node_fqn_map
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        LanguageParser, SupportedLanguage,
        parser::GenericParser,
        utils::{Position, Range},
    };

    fn assert_fqn_range(
        code: &str,
        name: &str,
        expected_type: CSharpFqnPartType,
        expected_range: Range,
    ) {
        let parser = GenericParser::default_for_language(SupportedLanguage::CSharp);
        let ast = parser.parse(code, None).unwrap().ast;
        let fqn_index = build_fqn_index(&ast);

        println!("--- Testing for {name} ---");
        for (range, (node, fqn)) in &fqn_index {
            println!(
                "Found FQN: {:?}, range: {:?}, node kind: {}, node text: '{}'",
                fqn.iter().map(|p| &p.node_name).collect::<Vec<_>>(),
                range,
                node.kind(),
                node.text()
            );
        }

        let found_entry = fqn_index.iter().find(|(_, (_node, fqn))| {
            if let Some(part) = fqn.last() {
                part.node_name == name && part.node_type == expected_type
            } else {
                false
            }
        });

        match found_entry {
            Some((range, (_node, fqn))) => {
                assert_eq!(
                    *range, expected_range,
                    "Range mismatch for FQN of '{name}': {fqn:?}"
                );
            }
            None => {
                panic!("FQN part with name '{name}' and type {expected_type:?} not found in index.")
            }
        }
    }

    #[test]
    fn test_namespace_fqn() {
        let code = "namespace My.Test.App { }";
        assert_fqn_range(
            code,
            "My.Test.App",
            CSharpFqnPartType::Namespace,
            Range::new(Position::new(0, 10), Position::new(0, 21), (10, 21)),
        );
    }

    #[test]
    fn test_class_fqn() {
        let code = "class MyClass { }";
        assert_fqn_range(
            code,
            "MyClass",
            CSharpFqnPartType::Class,
            Range::new(Position::new(0, 6), Position::new(0, 13), (6, 13)),
        );
    }

    #[test]
    fn test_interface_fqn() {
        let code = "interface IMyInterface { }";
        assert_fqn_range(
            code,
            "IMyInterface",
            CSharpFqnPartType::Interface,
            Range::new(Position::new(0, 10), Position::new(0, 22), (10, 22)),
        );
    }

    #[test]
    fn test_enum_fqn() {
        let code = "enum MyEnum { One, Two }";
        assert_fqn_range(
            code,
            "MyEnum",
            CSharpFqnPartType::Enum,
            Range::new(Position::new(0, 5), Position::new(0, 11), (5, 11)),
        );
    }

    #[test]
    fn test_struct_fqn() {
        let code = "struct MyStruct { }";
        assert_fqn_range(
            code,
            "MyStruct",
            CSharpFqnPartType::Struct,
            Range::new(Position::new(0, 7), Position::new(0, 15), (7, 15)),
        );
    }

    #[test]
    fn test_record_fqn() {
        let code = "public record Person(string Name);";
        assert_fqn_range(
            code,
            "Person",
            CSharpFqnPartType::Record,
            Range::new(Position::new(0, 14), Position::new(0, 20), (14, 20)),
        );
    }

    #[test]
    fn test_constructor_fqn() {
        let code = "class MyClass { public MyClass() {} }";
        assert_fqn_range(
            code,
            "MyClass",
            CSharpFqnPartType::Constructor,
            Range::new(Position::new(0, 23), Position::new(0, 30), (23, 30)),
        );
    }

    #[test]
    fn test_finalizer_fqn() {
        let code = "class MyClass { ~MyClass() {} }";
        assert_fqn_range(
            code,
            "MyClass",
            CSharpFqnPartType::Finalizer,
            Range::new(Position::new(0, 17), Position::new(0, 24), (17, 24)),
        );
    }

    #[test]
    fn test_delegate_fqn() {
        let code = "public delegate void MyDelegate(int arg);";
        assert_fqn_range(
            code,
            "MyDelegate",
            CSharpFqnPartType::Delegate,
            Range::new(Position::new(0, 21), Position::new(0, 31), (21, 31)),
        );
    }

    #[test]
    fn test_property_fqn() {
        let code = "class C { public int MyProperty { get; set; } }";
        assert_fqn_range(
            code,
            "MyProperty",
            CSharpFqnPartType::Property,
            Range::new(Position::new(0, 21), Position::new(0, 31), (21, 31)),
        );
    }

    #[test]
    fn test_instancemethod_fqn() {
        let code = "class C { void MyMethod() {} }";
        assert_fqn_range(
            code,
            "MyMethod",
            CSharpFqnPartType::InstanceMethod,
            Range::new(Position::new(0, 15), Position::new(0, 23), (15, 23)),
        );
    }

    #[test]
    fn test_staticmethod_fqn() {
        let code = "class C { static void MyStaticMethod() {} }";
        assert_fqn_range(
            code,
            "MyStaticMethod",
            CSharpFqnPartType::StaticMethod,
            Range::new(Position::new(0, 22), Position::new(0, 36), (22, 36)),
        );
    }

    #[test]
    fn test_lambda_fqn() {
        let code = "class C { Action a = () => {}; }";
        assert_fqn_range(
            code,
            "a",
            CSharpFqnPartType::Lambda,
            Range::new(Position::new(0, 17), Position::new(0, 18), (17, 18)),
        );
    }

    #[test]
    fn test_operator_fqn() {
        let code = "class C { public static C operator+(C a, C b) => new C(); }";
        assert_fqn_range(
            code,
            "operator+",
            CSharpFqnPartType::Operator,
            Range::new(Position::new(0, 10), Position::new(0, 57), (10, 57)),
        );
    }

    #[test]
    fn test_indexer_fqn() {
        let code = "class C { public int this[int index] { get; set; } }";
        assert_fqn_range(
            code,
            "indexer",
            CSharpFqnPartType::Indexer,
            Range::new(Position::new(0, 25), Position::new(0, 36), (25, 36)),
        );
    }

    #[test]
    fn test_extensionmethod_fqn() {
        let code = "static class C { public static void MyExt(this int i) {} }";
        assert_fqn_range(
            code,
            "MyExt",
            CSharpFqnPartType::ExtensionMethod,
            Range::new(Position::new(0, 36), Position::new(0, 41), (36, 41)),
        );
    }

    #[test]
    fn test_event_fqn() {
        let code = "class C { public event System.Action MyEvent; }";
        assert_fqn_range(
            code,
            "MyEvent",
            CSharpFqnPartType::Event,
            Range::new(Position::new(0, 37), Position::new(0, 44), (37, 44)),
        );
    }

    #[test]
    fn test_field_fqn() {
        let code = "class C { public int myField; }";
        assert_fqn_range(
            code,
            "myField",
            CSharpFqnPartType::Field,
            Range::new(Position::new(0, 21), Position::new(0, 28), (21, 28)),
        );
    }

    #[test]
    fn test_anonymous_type_fqn() {
        let code = "class C { void M() { var an = new { a = 1 }; } }";
        assert_fqn_range(
            code,
            "an",
            CSharpFqnPartType::AnonymousType,
            Range::new(Position::new(0, 25), Position::new(0, 27), (25, 27)),
        );
    }

    #[test]
    fn test_nested_fqn() {
        let code = r#"
namespace N {
    class C {
        void M() { }
    }
}
        "#;
        let parser = GenericParser::default_for_language(SupportedLanguage::CSharp);
        let ast = parser.parse(code, None).unwrap().ast;
        let fqn_index = build_fqn_index(&ast);

        let method_entry = fqn_index
            .iter()
            .find(|(_, (_node, fqn))| {
                if let Some(part) = fqn.last() {
                    part.node_name == "M"
                } else {
                    false
                }
            })
            .expect("Could not find method M");

        let fqn = &method_entry.1.1;
        let fqn_parts: Vec<_> = fqn.iter().map(|p| p.node_name.as_str()).collect();
        assert_eq!(fqn_parts, vec!["N", "C", "M"]);
    }

    #[test]
    fn test_file_scoped_namespace_is_root_fqn() {
        let code = r#"
namespace MyFileScopedNamespace;

class MyClass {
    void MyMethod() {}
}
        "#;
        let parser = GenericParser::default_for_language(SupportedLanguage::CSharp);
        let ast = parser.parse(code, None).unwrap().ast;
        let fqn_index = build_fqn_index(&ast);

        assert!(
            !fqn_index.is_empty(),
            "FQN index should not be empty for the given code"
        );

        for (_node, fqn) in fqn_index.values() {
            assert!(!fqn.is_empty(), "FQN should not be empty");
            let first_part = fqn.first().unwrap();
            assert_eq!(first_part.node_name, "MyFileScopedNamespace");
            assert_eq!(first_part.node_type, CSharpFqnPartType::Namespace);
        }

        let method_entry = fqn_index
            .iter()
            .find(|(_, (_node, fqn))| fqn.last().is_some_and(|part| part.node_name == "MyMethod"))
            .expect("Could not find method MyMethod");

        let fqn = &method_entry.1.1;
        let fqn_parts: Vec<_> = fqn.iter().map(|p| p.node_name.as_str()).collect();
        assert_eq!(
            fqn_parts,
            vec!["MyFileScopedNamespace", "MyClass", "MyMethod"]
        );
    }
}

``````

------ csharp/mod.rs ------
``````
pub mod analyzer;
pub mod csharp_ast;
pub mod definitions;
pub mod fqn;

``````

------ ruby/types.rs ------
``````
//! Shared types for the Ruby parser
//!
//! This module defines the type hierarchy for Ruby language constructs that can appear
//! in Fully Qualified Names (FQNs).
//!
//! ## Type Hierarchy
//!
//! - `RubyFqnPartType`: Represents **any symbol** that can appear in an FQN path, including
//!   both definitions and contextual elements like constants, receivers, and blocks.
//!
//! - `RubyDefinitionType`: Represents **callable/definable** constructs that create new scopes
//!   or can be invoked. These are the primary targets for code analysis and indexing.

use crate::definitions::DefinitionTypeInfo;
use serde::{Deserialize, Serialize};

/// Macro to define the core Ruby definition types that can be called or invoked.
/// These represent the fundamental constructs that create new scopes or can be executed.
macro_rules! define_ruby_definition_types {
    ($(($variant:ident, $str_repr:literal, $meta_var:expr)),* $(,)?) => {
        /// Represents a **callable/definable** Ruby construct.
        ///
        /// These are the primary targets for code analysis because they:
        /// - Create new scopes (classes, modules)
        /// - Can be invoked/called (methods, lambdas, procs)
        /// - Represent reusable code units
        ///
        /// This is a **subset** of `RubyFqnPartType` - every definition type
        /// can appear in an FQN, but not every FQN part is a definition.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum RubyDefinitionType {
            $(
                #[doc = concat!("A Ruby ", $str_repr, " definition")]
                $variant,
            )*
        }

        impl DefinitionTypeInfo for RubyDefinitionType {
            fn as_str(&self) -> &str {
                match self {
                    $(RubyDefinitionType::$variant => $str_repr,)*
                }
            }
        }

        impl RubyDefinitionType {
            /// Get the meta variable name for simple definition types.
            ///
            /// Returns `None` for complex types (Lambda, Proc) that require
            /// special handling to determine their capture variable.
            pub fn as_meta_var(&self) -> Option<&'static str> {
                match self {
                    $(RubyDefinitionType::$variant => $meta_var,)*
                }
            }
        }
    };
}

/// Macro to define all possible FQN part types, including both definitions and contextual elements.
macro_rules! define_ruby_fqn_part_types {
    (
        // Definition types that map directly from RubyDefinitionType
        definitions: [$(($def_variant:ident, $def_str:literal)),* $(,)?],
        // Additional contextual types that can appear in FQNs but aren't definitions
        contextual: [$(($ctx_variant:ident, $ctx_str:literal)),* $(,)?]
    ) => {
        /// Represents **any symbol** that can be part of a Ruby FQN path.
        ///
        /// This includes:
        /// - **Definition types**: Callable/definable constructs (classes, methods, etc.)
        /// - **Contextual types**: Supporting elements that provide context in FQNs
        ///   - `Constant`: Named constants that aren't callable
        ///   - `Receiver`: Objects that receive method calls (e.g., `user` in `user.method`)
        ///   - `Block`: Anonymous code blocks
        ///   - `Unknown`: Fallback for unrecognized constructs
        ///
        /// This is a **superset** of `RubyDefinitionType` - it includes all definition
        /// types plus additional contextual elements needed for complete FQN representation.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum RubyFqnPartType {
            // Definition types (these map 1:1 with RubyDefinitionType)
            $(
                #[doc = concat!("A Ruby ", $def_str, " (definition type)")]
                $def_variant,
            )*
            // Contextual types (these provide additional FQN context)
            $(
                #[doc = concat!("A Ruby ", $ctx_str, " (contextual type)")]
                $ctx_variant,
            )*
        }

        impl RubyFqnPartType {
            pub fn as_str(&self) -> &'static str {
                match self {
                    $(RubyFqnPartType::$def_variant => $def_str,)*
                    $(RubyFqnPartType::$ctx_variant => $ctx_str,)*
                }
            }

            /// Check if this FQN part type represents a callable/definable construct.
            pub fn is_definition(&self) -> bool {
                matches!(self, $(RubyFqnPartType::$def_variant)|*)
            }
        }

        // Automatic conversion from definition types to FQN part types
        impl From<RubyDefinitionType> for RubyFqnPartType {
            fn from(def_type: RubyDefinitionType) -> Self {
                match def_type {
                    $(RubyDefinitionType::$def_variant => RubyFqnPartType::$def_variant,)*
                }
            }
        }

        // Fallible conversion from FQN part types to definition types
        impl TryFrom<RubyFqnPartType> for RubyDefinitionType {
            type Error = ();

            fn try_from(part_type: RubyFqnPartType) -> Result<Self, Self::Error> {
                match part_type {
                    $(RubyFqnPartType::$def_variant => Ok(RubyDefinitionType::$def_variant),)*
                    _ => Err(()), // Contextual types cannot be converted to definition types
                }
            }
        }
    };
}

/// Type-safe constants for capture variable names used in Ruby rule definitions
/// These can be found in the yaml rules for the ruby parser under
/// `gitlab-code-parser/crates/parser-core/src/ruby/rules/definitions.yaml`
pub mod definition_meta_vars {
    pub const CLASS_DEF_NAME: &str = "CLASS_DEF_NAME";
    pub const MODULE_DEF_NAME: &str = "MODULE_DEF_NAME";
    pub const METHOD_DEF_NAME: &str = "METHOD_DEF_NAME";
    pub const SINGLETON_METHOD_DEF_NAME: &str = "SINGLETON_METHOD_DEF_NAME";
    pub const LAMBDA_DEF: &str = "LAMBDA_DEF";
    pub const LAMBDA_CONSTANT_NAME: &str = "LAMBDA_CONSTANT_NAME";
    pub const LAMBDA_VARIABLE_NAME: &str = "LAMBDA_VARIABLE_NAME";
    pub const LAMBDA_INSTANCE_VAR: &str = "LAMBDA_INSTANCE_VAR";
    pub const LAMBDA_CLASS_VAR: &str = "LAMBDA_CLASS_VAR";
    pub const PROC_DEF: &str = "PROC_DEF";
    pub const PROC_ASSIGNMENT: &str = "PROC_ASSIGNMENT";
    pub const PROC_CONSTANT_NAME: &str = "PROC_CONSTANT_NAME";
    pub const PROC_VARIABLE_NAME: &str = "PROC_VARIABLE_NAME";
    pub const PROC_INSTANCE_VAR: &str = "PROC_INSTANCE_VAR";
    pub const PROC_CLASS_VAR: &str = "PROC_CLASS_VAR";
}

/// Ruby AST node type constants from tree-sitter-ruby
pub mod node_types {
    pub const CLASS: &str = "class";
    pub const MODULE: &str = "module";
    pub const METHOD: &str = "method";
    pub const SINGLETON_METHOD: &str = "singleton_method";
    pub const ASSIGNMENT: &str = "assignment";
    pub const CALL: &str = "call";
    pub const DO_BLOCK: &str = "do_block";
    pub const BLOCK: &str = "block";
    pub const CONSTANT: &str = "constant";
    pub const IDENTIFIER: &str = "identifier";
    pub const INSTANCE_VARIABLE: &str = "instance_variable";
    pub const CLASS_VARIABLE: &str = "class_variable";
    pub const SELF: &str = "self";
    pub const RECEIVER: &str = "receiver";
}

// Define the core definition types with their string representations and meta variables
define_ruby_definition_types! {
    (Class, "Class", Some(definition_meta_vars::CLASS_DEF_NAME)),
    (Module, "Module", Some(definition_meta_vars::MODULE_DEF_NAME)),
    (Method, "Method", Some(definition_meta_vars::METHOD_DEF_NAME)),
    (SingletonMethod, "SingletonMethod", Some(definition_meta_vars::SINGLETON_METHOD_DEF_NAME)),
    (Lambda, "Lambda", None), // Complex type - requires special handling
    (Proc, "Proc", None),     // Complex type - requires special handling
}

// Define all FQN part types, including both definitions and contextual elements
define_ruby_fqn_part_types! {
    definitions: [
        (Class, "Class"),
        (Module, "Module"),
        (Method, "Method"),
        (SingletonMethod, "SingletonMethod"),
        (Lambda, "Lambda"),
        (Proc, "Proc"),
    ],
    contextual: [
        (Constant, "Constant"),     // Named constants (MY_CONSTANT = "value")
        (Receiver, "Receiver"),     // Method call receivers (user.method -> "user")
        (Block, "Block"),           // Anonymous blocks ({ |x| x + 1 })
        (Unknown, "Unknown"),       // Fallback for unrecognized constructs
    ]
}

``````

------ definitions.rs ------
``````
//! Generic definition structures for representing code definitions across languages
//!
//! This module provides generic data structures for representing definitions found in source code.
//! It is designed to be language-agnostic while allowing for language-specific extensions through
//! generics and trait implementations.

use std::collections::HashMap;

use crate::AnalysisResult;
use crate::fqn::Fqn;
use crate::rules::MatchInfo;

/// Generic Definition Information structure
///
/// This represents a definition found in source code with its metadata.
/// It is generic over both the definition type and the FQN type to allow
/// language-specific implementations while maintaining a common structure.
///
/// # Examples
///
/// ```rust
/// use parser_core::definitions::DefinitionInfo;
/// use parser_core::fqn::Fqn;
///
/// // For a language-specific definition type
/// #[derive(Debug, Clone, PartialEq)]
/// enum RubyDefinitionType {
///     Class,
///     Module,
///     Method,
/// }
///
/// // Ruby-specific FQN type
/// type RubyFqn = Fqn<String>;
///
/// // Ruby-specific definition with Ruby FQN
/// type RubyDefinitionInfo = DefinitionInfo<RubyDefinitionType, RubyFqn>;
/// ```
#[derive(Debug, Clone)]
pub struct DefinitionInfo<DefinitionType, FqnType = Fqn<String>> {
    /// The type of definition (class, method, etc.) - language-specific
    pub definition_type: DefinitionType,
    /// The name of the definition
    pub name: String,
    /// The fully qualified name of the definition (language-specific)
    pub fqn: Option<FqnType>,
    /// The match information from the rule engine
    pub match_info: MatchInfo,
}

impl<DefinitionType, FqnType> DefinitionInfo<DefinitionType, FqnType> {
    /// Create a new definition info with the specified parameters
    pub fn new(
        definition_type: DefinitionType,
        name: String,
        fqn: Option<FqnType>,
        match_info: MatchInfo,
    ) -> Self {
        Self {
            definition_type,
            name,
            fqn,
            match_info,
        }
    }
}

/// Trait for definition types that can be converted to string representations
/// This enables generic processing of definitions across different languages
pub trait DefinitionTypeInfo {
    /// Get the string representation of this definition type
    fn as_str(&self) -> &str;
}

/// Trait for common definition lookup operations
///
/// This trait provides common operations for working with collections of definitions,
/// allowing for easy filtering and searching of definitions by type or name.
pub trait DefinitionLookup<FqnType, DefinitionType, ImportType> {
    /// Get definitions of a specific type
    fn definitions_of_type(
        &self,
        def_type: &DefinitionType,
    ) -> Vec<&DefinitionInfo<DefinitionType, FqnType>>;

    /// Get definitions by name (case-sensitive)
    fn definitions_by_name(&self, name: &str) -> Vec<&DefinitionInfo<DefinitionType, FqnType>>;

    /// Count definitions by type
    fn count_definitions_by_type(&self) -> HashMap<DefinitionType, usize>
    where
        DefinitionType: Clone + std::hash::Hash + Eq;

    /// Get all definition names
    fn definition_names(&self) -> Vec<&str>;

    /// Get all definitions with FQNs
    fn definitions_with_fqn(&self) -> Vec<&DefinitionInfo<DefinitionType, FqnType>>;
}

impl<FqnType, DefinitionType, ImportType> DefinitionLookup<FqnType, DefinitionType, ImportType>
    for AnalysisResult<FqnType, DefinitionType, ImportType>
where
    DefinitionType: PartialEq + Clone + std::hash::Hash + Eq,
{
    fn definitions_of_type(
        &self,
        def_type: &DefinitionType,
    ) -> Vec<&DefinitionInfo<DefinitionType, FqnType>> {
        self.definitions
            .iter()
            .filter(|def| &def.definition_type == def_type)
            .collect()
    }

    fn definitions_by_name(&self, name: &str) -> Vec<&DefinitionInfo<DefinitionType, FqnType>> {
        self.definitions
            .iter()
            .filter(|def| def.name == name)
            .collect()
    }

    fn count_definitions_by_type(&self) -> HashMap<DefinitionType, usize> {
        let mut counts = HashMap::new();
        for def in &self.definitions {
            *counts.entry(def.definition_type.clone()).or_insert(0) += 1;
        }
        counts
    }

    fn definition_names(&self) -> Vec<&str> {
        self.definitions
            .iter()
            .map(|def| def.name.as_str())
            .collect()
    }

    fn definitions_with_fqn(&self) -> Vec<&DefinitionInfo<DefinitionType, FqnType>> {
        self.definitions
            .iter()
            .filter(|def| def.fqn.is_some())
            .collect()
    }
}

``````

------ python/types.rs ------
``````
use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;

use crate::definitions::{DefinitionInfo, DefinitionTypeInfo};
use crate::fqn::{FQNPart, Fqn};
use crate::imports::{ImportTypeInfo, ImportedSymbolInfo};
use crate::utils::Range;

/// Python-specific FQN part
pub type PythonFqnPart = FQNPart<PythonDefinitionType>;

/// Python-specific FQN
pub type PythonFqn = Fqn<PythonFqnPart>;

/// Maps node ranges to their corresponding AST nodes and FQN parts
pub type PythonNodeFqnMap<'a> = FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, PythonFqn)>;

// Definition types

/// Represents a Python definition found in the code
pub type PythonDefinitionInfo = DefinitionInfo<PythonDefinitionType, PythonFqn>;

/// Types of definitions that can be found in Python code
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PythonDefinitionType {
    Class,
    DecoratedClass,
    Method,
    AsyncMethod,
    DecoratedMethod,
    DecoratedAsyncMethod,
    Function,
    AsyncFunction,
    DecoratedFunction,
    DecoratedAsyncFunction,
    Lambda,
}

impl DefinitionTypeInfo for PythonDefinitionType {
    /// Convert PythonDefinitionType to its string representation
    fn as_str(&self) -> &str {
        match self {
            PythonDefinitionType::Class => "Class",
            PythonDefinitionType::DecoratedClass => "DecoratedClass",
            PythonDefinitionType::Function => "Function",
            PythonDefinitionType::AsyncFunction => "AsyncFunction",
            PythonDefinitionType::DecoratedFunction => "DecoratedFunction",
            PythonDefinitionType::DecoratedAsyncFunction => "DecoratedAsyncFunction",
            PythonDefinitionType::Method => "Method",
            PythonDefinitionType::AsyncMethod => "AsyncMethod",
            PythonDefinitionType::DecoratedMethod => "DecoratedMethod",
            PythonDefinitionType::DecoratedAsyncMethod => "DecoratedAsyncMethod",
            PythonDefinitionType::Lambda => "Lambda",
        }
    }
}

// Import types

/// Represents a Python definition found in the code
pub type PythonImportedSymbolInfo = ImportedSymbolInfo<PythonImportType, PythonFqn>;

/// Types of imported symbols that can be found in Python code
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PythonImportType {
    Import,                 // import module
    AliasedImport,          // import module as alias
    FromImport,             // from module import symbol
    AliasedFromImport,      // from module import symbol as alias
    WildcardImport,         // from module import *
    RelativeWildcardImport, // from . import *
    RelativeImport,         // from . import symbol
    AliasedRelativeImport,  // from . import symbol as alias
    FutureImport,           // from __future__ import symbol
    AliasedFutureImport,    // from __future__ import symbol as alias
}

impl ImportTypeInfo for PythonImportType {
    fn as_str(&self) -> &str {
        match self {
            PythonImportType::Import => "Import",
            PythonImportType::AliasedImport => "AliasedImport",
            PythonImportType::FromImport => "FromImport",
            PythonImportType::AliasedFromImport => "AliasedFromImport",
            PythonImportType::WildcardImport => "WildcardImport",
            PythonImportType::RelativeWildcardImport => "RelativeWildcardImport",
            PythonImportType::RelativeImport => "RelativeImport",
            PythonImportType::AliasedRelativeImport => "AliasedRelativeImport",
            PythonImportType::FutureImport => "FutureImport",
            PythonImportType::AliasedFutureImport => "AliasedFutureImport",
        }
    }
}

``````

------ java/imports.rs ------
``````
use crate::{
    Position, Range,
    imports::{ImportIdentifier, ImportTypeInfo, ImportedSymbolInfo},
    java::{java_ast::JavaMatchKind, types::JavaFqn},
    rules::MatchWithNodes,
};
use rustc_hash::FxHashMap;

pub mod meta_vars {
    pub const IMPORT: &str = "IMPORT";
    pub const IMPORT_PATH: &str = "IMPORT_PATH";
    pub const STATIC_IMPORT: &str = "STATIC_IMPORT";
    pub const WILDCARD_IMPORT: &str = "WILDCARD_IMPORT";
}

#[derive(Debug)]
struct ImportedSymbolExtractor {
    import_type: JavaImportType,
    import_path: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<String>,
    identifier: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<ImportIdentifier>,
    env_node:
        fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<&crate::rules::MetaVarNode>,
}

pub type JavaImportedSymbolInfo = ImportedSymbolInfo<JavaImportType, JavaFqn>;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum JavaImportType {
    Import,
    WildcardImport,
    StaticImport,
}

impl ImportTypeInfo for JavaImportType {
    fn as_str(&self) -> &str {
        match self {
            JavaImportType::Import => "Import",
            JavaImportType::WildcardImport => "WildcardImport",
            JavaImportType::StaticImport => "StaticImport",
        }
    }
}

fn create_imported_symbol_extractors() -> Vec<ImportedSymbolExtractor> {
    vec![
        ImportedSymbolExtractor {
            import_type: JavaImportType::Import,
            import_path: |meta_vars| {
                meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| node.text.clone())
            },
            identifier: |meta_vars| {
                meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| ImportIdentifier {
                        name: node.text.clone(),
                        alias: None,
                    })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::IMPORT),
        },
        ImportedSymbolExtractor {
            import_type: JavaImportType::WildcardImport,
            import_path: |meta_vars| {
                meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| node.text.clone())
            },
            identifier: |_| {
                Some(ImportIdentifier {
                    name: "*".to_string(),
                    alias: None,
                })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::WILDCARD_IMPORT),
        },
        ImportedSymbolExtractor {
            import_type: JavaImportType::StaticImport,
            import_path: |meta_vars| {
                meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| node.text.clone())
            },
            identifier: |meta_vars| {
                meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| ImportIdentifier {
                        name: node.text.clone(),
                        alias: None,
                    })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::STATIC_IMPORT),
        },
    ]
}

pub fn find_imports(matches: &[MatchWithNodes]) -> Vec<JavaImportedSymbolInfo> {
    let mut imported_symbols = Vec::with_capacity(32); // We expect most of the files to have less than 32 imports.

    for match_item in matches {
        if JavaMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != JavaMatchKind::ImportedSymbol
        {
            continue;
        }

        if let Some(imported_symbol_info) = extract_imported_symbol_info(match_item) {
            imported_symbols.push(imported_symbol_info);
        }
    }

    imported_symbols
}

fn extract_imported_symbol_info(match_item: &MatchWithNodes) -> Option<JavaImportedSymbolInfo> {
    let env = &match_item.match_info.meta_var_map;

    for extractor in create_imported_symbol_extractors() {
        if let Some(env_node) = (extractor.env_node)(env) {
            let range = Range::new(
                Position::new(env_node.range.0, env_node.range.1),
                Position::new(env_node.range.2, env_node.range.3),
                env_node.byte_offset,
            );

            return Some(JavaImportedSymbolInfo {
                import_type: extractor.import_type,
                import_path: (extractor.import_path)(env).unwrap_or_else(|| "".to_string()),
                identifier: (extractor.identifier)(env),
                range,
                scope: None,
            });
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LanguageParser;
    use crate::parser::{GenericParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};

    /// Helper function to test import extraction with a code snippet
    fn test_import_extraction(
        code: &str,
        expected_imports: Vec<(JavaImportType, &str, ImportIdentifier)>, // (import_type, import_path, identifier)
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(code, Some("test.java")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Java);
        let matches = run_rules(&parse_result.ast, Some("test.java"), &rule_manager);

        let imported_symbols = find_imports(&matches);

        println!("Found {} imported symbols:", imported_symbols.len());
        for import in &imported_symbols {
            println!(
                "  {:?}: {} -> {}",
                import.import_type,
                import.import_path,
                import
                    .identifier
                    .as_ref()
                    .map(|id| format!("{id:?}"))
                    .unwrap_or_else(|| "None".to_string()),
            );
        }

        assert_eq!(
            imported_symbols.len(),
            expected_imports.len(),
            "Expected {} imported symbols, found {}",
            expected_imports.len(),
            imported_symbols.len()
        );

        for (expected_type, expected_path, expected_identifier) in expected_imports {
            let matching_imports: Vec<_> = imported_symbols
                .iter()
                .filter(|i| {
                    i.import_type == expected_type
                        && i.import_path == expected_path
                        && i.identifier == Some(expected_identifier.clone())
                })
                .collect();

            assert!(
                !matching_imports.is_empty(),
                "Could not find import: type={expected_type:?}, path={expected_path}, identifier={expected_identifier:?}"
            );

            println!(
                "Found: type={expected_type:?}, path={expected_path}, identifier={expected_identifier:?}"
            );
        }
        println!("✅ All assertions passed for: {description}\n");
    }

    #[test]
    fn test_regular_imports() {
        let code = r#"
        import java.util.List;
        import java.io;
        import code;
        "#;
        let expected_imports = vec![
            (
                JavaImportType::Import,
                "java.util.List",
                ImportIdentifier {
                    name: "java.util.List".to_string(),
                    alias: None,
                },
            ),
            (
                JavaImportType::Import,
                "java.io",
                ImportIdentifier {
                    name: "java.io".to_string(),
                    alias: None,
                },
            ),
            (
                JavaImportType::Import,
                "code",
                ImportIdentifier {
                    name: "code".to_string(),
                    alias: None,
                },
            ),
        ];

        test_import_extraction(code, expected_imports, "Regular imports");
    }

    #[test]
    fn test_wildcard_imports() {
        let code = r#"
        import java.io.*;
        import code.*;
        "#;
        let expected_imports = vec![
            (
                JavaImportType::WildcardImport,
                "java.io",
                ImportIdentifier {
                    name: "*".to_string(),
                    alias: None,
                },
            ),
            (
                JavaImportType::WildcardImport,
                "code",
                ImportIdentifier {
                    name: "*".to_string(),
                    alias: None,
                },
            ),
        ];

        test_import_extraction(code, expected_imports, "Wildcard imports");
    }

    #[test]
    fn test_static_imports() {
        let code = r#"
        import static java.util.Map.entry;
        import static java.lang.Math.PI;
        "#;
        let expected_imports = vec![
            (
                JavaImportType::StaticImport,
                "java.util.Map.entry",
                ImportIdentifier {
                    name: "java.util.Map.entry".to_string(),
                    alias: None,
                },
            ),
            (
                JavaImportType::StaticImport,
                "java.lang.Math.PI",
                ImportIdentifier {
                    name: "java.lang.Math.PI".to_string(),
                    alias: None,
                },
            ),
        ];

        test_import_extraction(code, expected_imports, "Static imports");
    }
}

``````

------ kotlin/types.rs ------
``````
use rustc_hash::FxHashMap;
use std::sync::Arc;

use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use smallvec::SmallVec;

use crate::definitions::{DefinitionInfo, DefinitionTypeInfo};
use crate::fqn::FQNPart;
use crate::utils::Range;

// FQN types

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum KotlinFqnPartType {
    Package,
    Class,
    Interface,
    Enum,
    EnumEntry,
    AnnotationClass,
    Function,
    Property,
    CompanionObject,
    Constructor,
    Object,
    Lambda,
}

/// Kotlin-specific FQN part with metadata
pub type KotlinFqnPart = FQNPart<KotlinFqnPartType>;

/// Kotlin-specific FQN with rich metadata
pub type KotlinFqn = Arc<SmallVec<[KotlinFqnPart; 8]>>;

/// Maps node ranges to their corresponding AST nodes and FQN parts
pub type KotlinNodeFqnMap<'a> = FxHashMap<Range, (Node<'a, StrDoc<SupportLang>>, KotlinFqn)>;

// Definition types

/// Represents a Kotlin definition found in the code
/// This is now a type alias using the generic DefinitionInfo with Kotlin-specific types
pub type KotlinDefinitionInfo = DefinitionInfo<KotlinDefinitionType, KotlinFqn>;

/// Types of definitions that can be found in Kotlin code
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum KotlinDefinitionType {
    Class,
    DataClass,
    ValueClass,
    Interface,
    Enum,
    EnumEntry,
    AnnotationClass,
    Function,
    Property,
    CompanionObject,
    Constructor,
    Object,
    Lambda,
}

impl DefinitionTypeInfo for KotlinDefinitionType {
    /// Convert KotlinDefinitionType to its string representation
    fn as_str(&self) -> &str {
        match self {
            KotlinDefinitionType::Class => "Class",
            KotlinDefinitionType::DataClass => "DataClass",
            KotlinDefinitionType::ValueClass => "ValueClass",
            KotlinDefinitionType::Interface => "Interface",
            KotlinDefinitionType::Enum => "Enum",
            KotlinDefinitionType::EnumEntry => "EnumEntry",
            KotlinDefinitionType::AnnotationClass => "AnnotationClass",
            KotlinDefinitionType::Function => "Function",
            KotlinDefinitionType::Property => "Property",
            KotlinDefinitionType::CompanionObject => "CompanionObject",
            KotlinDefinitionType::Constructor => "Constructor",
            KotlinDefinitionType::Object => "Object",
            KotlinDefinitionType::Lambda => "Lambda",
        }
    }
}

``````

------ rust/rust_ast.rs ------
``````
use crate::parser::{SupportedLanguage, load_rules_from_yaml};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use once_cell::sync::Lazy;
use rustc_hash::FxHashMap;

pub const DEFINITIONS_YAML: &str = include_str!("./rules/definitions.yaml");

pub static RUST_RULES: Lazy<String> =
    Lazy::new(|| DEFINITIONS_YAML.to_string());

pub static RULES_CONFIG: Lazy<Vec<RuleConfig<SupportLang>>> =
    Lazy::new(|| load_rules_from_yaml(&RUST_RULES, SupportedLanguage::Rust));

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum RustMatchKind {
    Definition,
    Other(String),
}

pub static RULE_ID_KIND_MAP: Lazy<FxHashMap<&'static str, RustMatchKind>> = Lazy::new(|| {
    let mut m = FxHashMap::default();
    m.insert("rust-definitions", RustMatchKind::Definition);
    m
});

impl RustMatchKind {
    pub fn from_rule_id(rule_id: &str) -> Self {
        RULE_ID_KIND_MAP
            .get(rule_id)
            .cloned()
            .unwrap_or_else(|| RustMatchKind::Other(rule_id.to_string()))
    }
}

``````

------ java/java_ast.rs ------
``````
use crate::parser::{SupportedLanguage, load_rules_from_yaml};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;
use std::sync::LazyLock;

pub const DEFINITIONS_YAML: &str = include_str!("./rules/definitions.yaml");
pub const IMPORTS_YAML: &str = include_str!("./rules/imports.yaml");

pub static JAVA_RULES: LazyLock<String> =
    LazyLock::new(|| format!("{DEFINITIONS_YAML}\n---\n{IMPORTS_YAML}"));

pub static RULES_CONFIG: LazyLock<Vec<RuleConfig<SupportLang>>> =
    LazyLock::new(|| load_rules_from_yaml(&JAVA_RULES, SupportedLanguage::Java));

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum JavaMatchKind {
    Definition,
    ImportedSymbol,
    Other(String),
}

pub static RULE_ID_KIND_MAP: LazyLock<FxHashMap<&'static str, JavaMatchKind>> =
    LazyLock::new(|| {
        let mut m = FxHashMap::default();
        m.insert("java-definitions", JavaMatchKind::Definition);
        m.insert("java-imports", JavaMatchKind::ImportedSymbol);
        m
    });

impl JavaMatchKind {
    pub fn from_rule_id(rule_id: &str) -> Self {
        RULE_ID_KIND_MAP
            .get(rule_id)
            .cloned()
            .unwrap_or_else(|| JavaMatchKind::Other(rule_id.to_string()))
    }
}

``````

------ java/analyzer.rs ------
``````
use crate::{
    AnalysisResult, Analyzer, ParseResult, Result,
    java::{
        definitions::find_definitions,
        fqn::{build_fqn_index, java_fqn_to_string},
        imports::{JavaImportType, find_imports},
        types::{JavaDefinitionType, JavaFqn},
    },
    rules::MatchWithNodes,
};

pub type JavaAnalyzer = Analyzer<JavaFqn, JavaDefinitionType, JavaImportType>;
pub type JavaAnalyzerResult = AnalysisResult<JavaFqn, JavaDefinitionType, JavaImportType>;

impl JavaAnalyzer {
    pub fn analyze(
        &self,
        matches: &[MatchWithNodes],
        parser_result: &ParseResult,
    ) -> Result<JavaAnalyzerResult> {
        let node_fqn_map = build_fqn_index(&parser_result.ast);
        let definitions = find_definitions(matches, &node_fqn_map);
        let imports = find_imports(matches);

        Ok(JavaAnalyzerResult::new(definitions, imports))
    }
}

impl JavaAnalyzerResult {
    pub fn java_definition_fqn_strings(&self) -> Vec<String> {
        self.definition_fqn_strings(java_fqn_to_string)
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        DefinitionLookup, LanguageParser, RuleManager, SupportedLanguage, imports::ImportLookup,
        parser::GenericParser, rules::run_rules,
    };

    use super::*;

    #[test]
    fn test_definition_grouping_and_filtering() {
        let analyzer = JavaAnalyzer::new();
        let fixture_path = "src/java/fixtures/ComprehensiveJavaDefinitions.java";
        let java_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read ComprehensiveJavaDefinitions.java fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(&java_code, Some(fixture_path)).unwrap();

        let rule_manager = RuleManager::new(SupportedLanguage::Java);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        let result = analyzer.analyze(&matches, &parse_result).unwrap();

        assert!(
            !result
                .definitions_of_type(&JavaDefinitionType::Class)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&JavaDefinitionType::Method)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&JavaDefinitionType::Constructor)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&JavaDefinitionType::Interface)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&JavaDefinitionType::Enum)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&JavaDefinitionType::EnumConstant)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&JavaDefinitionType::Record)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&JavaDefinitionType::Annotation)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&JavaDefinitionType::AnnotationDeclaration)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&JavaDefinitionType::Lambda)
                .is_empty()
        );

        assert!(!result.imports_of_type(&JavaImportType::Import).is_empty());

        assert!(
            !result
                .imports_of_type(&JavaImportType::WildcardImport)
                .is_empty()
        );

        assert!(
            !result
                .imports_of_type(&JavaImportType::StaticImport)
                .is_empty()
        );
    }

    #[test]
    fn test_comprehensive_definitions_fixture() {
        let analyzer = JavaAnalyzer::new();
        let fixture_path = "src/java/fixtures/ComprehensiveJavaDefinitions.java";
        let java_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read ComprehensiveJavaDefinitions.java fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(&java_code, Some(fixture_path)).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Java);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        let result = analyzer.analyze(&matches, &parse_result).unwrap();

        println!(
            "ComprehensiveJavaDefinitions.java analyzer counts: {:?}",
            result.count_definitions_by_type()
        );

        validate_import_exists(&result, "java.time.Clock", JavaImportType::StaticImport);
        validate_import_exists(&result, "java.net.http.HttpClient", JavaImportType::Import);
        validate_import_exists(
            &result,
            "java.util.logging.*",
            JavaImportType::WildcardImport,
        );

        validate_definition_exists(&result, "Disposable", JavaDefinitionType::Annotation);
        validate_definition_exists(&result, "value", JavaDefinitionType::AnnotationDeclaration);
        validate_definition_exists(&result, "count", JavaDefinitionType::AnnotationDeclaration);

        validate_definition_exists(&result, "Time", JavaDefinitionType::Class);

        validate_definition_exists(&result, "Project", JavaDefinitionType::Record);
        validate_definition_exists(&result, "Project", JavaDefinitionType::Constructor);
        validate_definition_exists(&result, "default", JavaDefinitionType::Method);
        validate_definition_exists(&result, "display", JavaDefinitionType::Method);

        validate_definition_exists(&result, "Constants", JavaDefinitionType::Class);

        validate_definition_exists(&result, "AccessResult", JavaDefinitionType::Enum);
        validate_definition_exists(&result, "UNKNOWN_PROJECT", JavaDefinitionType::EnumConstant);
        validate_definition_exists(&result, "ACCESS_EXPIRED", JavaDefinitionType::EnumConstant);
        validate_definition_exists(&result, "ACCESS_OK", JavaDefinitionType::EnumConstant);

        validate_definition_exists(
            &result,
            "IProjectAccessService",
            JavaDefinitionType::Interface,
        );
        validate_definition_exists(&result, "ProjectAccessService", JavaDefinitionType::Class);
        validate_definition_exists(&result, "validateAccess", JavaDefinitionType::Method);
        validate_definition_exists(&result, "revokeAccess", JavaDefinitionType::Method);

        validate_definition_exists(&result, "Person", JavaDefinitionType::Record);
        validate_definition_exists(&result, "getDisplayName", JavaDefinitionType::Method);

        validate_definition_exists(&result, "Main", JavaDefinitionType::Class);
        validate_definition_exists(&result, "printServiceUrl", JavaDefinitionType::Lambda);
        validate_definition_exists(&result, "main", JavaDefinitionType::Method);

        // Test for multiple definitions with the same name (constructors)
        validate_definition_exists_with_count(
            &result,
            "ProjectAccessService",
            JavaDefinitionType::Constructor,
            2,
        );
    }

    fn validate_definition_exists(
        result: &JavaAnalyzerResult,
        name: &str,
        expected_type: JavaDefinitionType,
    ) {
        let defs = result.definitions_by_name(name);

        assert!(!defs.is_empty(), "Should find {name} definition");
        let matching_defs: Vec<_> = defs
            .iter()
            .filter(|def| def.definition_type == expected_type)
            .collect();
        assert!(
            !matching_defs.is_empty(),
            "Definition type mismatch for {}, expected {:?}, but found types: {:?}",
            name,
            expected_type,
            defs.iter()
                .map(|def| def.definition_type)
                .collect::<Vec<_>>()
        );
    }

    fn validate_import_exists(
        result: &JavaAnalyzerResult,
        name: &str,
        expected_type: JavaImportType,
    ) {
        let imports = result.imports_of_type(&expected_type);

        assert!(!imports.is_empty(), "Should find {name} import");
        let matching_imports: Vec<_> = imports
            .iter()
            .filter(|import| import.import_type == expected_type)
            .collect();

        assert!(
            !matching_imports.is_empty(),
            "Import type mismatch for {}, expected {:?}, but found types: {:?}",
            name,
            expected_type,
            imports
                .iter()
                .map(|import| import.import_type)
                .collect::<Vec<_>>()
        );
    }

    fn validate_definition_exists_with_count(
        result: &JavaAnalyzerResult,
        name: &str,
        expected_type: JavaDefinitionType,
        expected_count: usize,
    ) {
        let defs = result.definitions_by_name(name);

        assert!(!defs.is_empty(), "Should find {name} definition");
        let matching_defs: Vec<_> = defs
            .iter()
            .filter(|def| def.definition_type == expected_type)
            .collect();
        assert!(
            !matching_defs.is_empty(),
            "Definition type mismatch for {}, expected {:?}, but found types: {:?}",
            name,
            expected_type,
            defs.iter()
                .map(|def| def.definition_type)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            matching_defs.len(),
            expected_count,
            "Should find exactly {expected_count} {name} definitions of type {expected_type:?}"
        );
    }
}

``````

------ ruby/ruby_ast.rs ------
``````
use crate::parser::{SupportedLanguage, load_rules_from_yaml};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use once_cell::sync::Lazy;
use rustc_hash::FxHashMap;

pub const DEFINITIONS_YAML: &str = include_str!("./rules/definitions.yaml");

pub static RUBY_RULES: Lazy<String> = Lazy::new(|| DEFINITIONS_YAML.to_string());

pub static RULES_CONFIG: Lazy<Vec<RuleConfig<SupportLang>>> =
    Lazy::new(|| load_rules_from_yaml(&RUBY_RULES, SupportedLanguage::Ruby));

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum RubyMatchKind {
    Definition,
    Other(String),
}

pub static RULE_ID_KIND_MAP: Lazy<FxHashMap<&'static str, RubyMatchKind>> = Lazy::new(|| {
    let mut m = FxHashMap::default();
    m.insert("ruby-definitions", RubyMatchKind::Definition);
    m
});

impl RubyMatchKind {
    pub fn from_rule_id(rule_id: &str) -> Self {
        RULE_ID_KIND_MAP
            .get(rule_id)
            .cloned()
            .unwrap_or_else(|| RubyMatchKind::Other(rule_id.to_string()))
    }
}

// validation that all rule IDs are captured correctly
#[cfg(test)]
mod compile_time_tests {
    use super::*;

    #[test]
    fn test_all_rule_ids_are_mapped() {
        // Force lazy initialization
        let rules = &*RULES_CONFIG;
        let kind_map = &*RULE_ID_KIND_MAP;

        for rule in rules {
            let rule_id = &rule.id;
            assert!(
                kind_map.contains_key(rule_id.as_str()),
                "Rule ID '{rule_id}' is not mapped in RULE_ID_KIND_MAP"
            );
        }
    }

    #[test]
    fn test_required_patterns_are_present() {
        use crate::ruby::types::definition_meta_vars::*;

        // Force lazy initialization
        let _rules = &*RULES_CONFIG;

        // Verify definitions YAML contains required patterns for basic definitions
        assert!(
            DEFINITIONS_YAML.contains(&format!("${CLASS_DEF_NAME}")),
            "CLASS_DEF_NAME pattern missing"
        );
        assert!(
            DEFINITIONS_YAML.contains(&format!("${MODULE_DEF_NAME}")),
            "MODULE_DEF_NAME pattern missing"
        );
        assert!(
            DEFINITIONS_YAML.contains(&format!("${METHOD_DEF_NAME}")),
            "METHOD_DEF_NAME pattern missing"
        );
        assert!(
            DEFINITIONS_YAML.contains(&format!("${SINGLETON_METHOD_DEF_NAME}")),
            "SINGLETON_METHOD_DEF_NAME pattern missing"
        );

        assert!(
            DEFINITIONS_YAML.contains(&format!("${LAMBDA_DEF}")),
            "LAMBDA_DEF pattern missing"
        );
        assert!(
            DEFINITIONS_YAML.contains(&format!("${PROC_DEF}")),
            "PROC_DEF pattern missing"
        );
    }

    #[test]
    fn test_rule_loading_works() {
        // Force lazy initialization and verify rules load successfully
        let rules = &*RULES_CONFIG;
        assert!(!rules.is_empty(), "No rules loaded");

        // Verify we have the expected rule
        let rule_ids: Vec<String> = rules.iter().map(|r| r.id.clone()).collect();
        assert!(rule_ids.contains(&"ruby-definitions".to_string()));
    }

    #[test]
    fn test_lazy_loading() {
        // Rules are loaded only when first accessed
        println!("Accessing RULES_CONFIG for the first time...");
        let rules = &*RULES_CONFIG;
        println!("Loaded {} rules", rules.len());

        for rule in rules {
            println!("  - Rule ID: {}", rule.id);
            println!("    Language: {:?}", rule.language);
            let kind = RubyMatchKind::from_rule_id(&rule.id);
            println!("    Kind: {kind:?}");
        }

        println!("Definitions YAML length: {} chars", DEFINITIONS_YAML.len());

        // Demonstrate that subsequent accesses use cached data
        println!("Accessing RULES_CONFIG again (should be instant)...");
        let rules_again = &*RULES_CONFIG;
        assert_eq!(rules.len(), rules_again.len());
        println!("Still {} rules (cached)", rules_again.len());
    }
}

``````

------ ruby/analyzer.rs ------
``````
use crate::ParseResult;
use crate::analyzer::{AnalysisResult, Analyzer};
use crate::ruby::definitions::find_definitions;
use crate::ruby::fqn::{RubyFqn, build_fqn_and_node_indices, ruby_fqn_to_string};
use crate::ruby::types::RubyDefinitionType;
use crate::rules::MatchWithNodes;

/// Type alias for Ruby-specific analyzer
pub type RubyAnalyzer = Analyzer<RubyFqn, RubyDefinitionType>;

/// Type alias for Ruby-specific analysis result
pub type RubyAnalysisResult = AnalysisResult<RubyFqn, RubyDefinitionType>;

impl RubyAnalyzer {
    /// Analyze Ruby code and extract definitions with FQN computation
    pub fn analyze(
        &self,
        matches: &[MatchWithNodes],
        parser_result: &ParseResult,
    ) -> crate::Result<RubyAnalysisResult> {
        let (ruby_node_fqn_map, _node_index_map) = build_fqn_and_node_indices(&parser_result.ast);
        let definitions = find_definitions(matches, &ruby_node_fqn_map);
        let imports = Vec::new(); // Implement find_imports

        Ok(RubyAnalysisResult::new(definitions, imports))
    }
}

impl RubyAnalysisResult {
    /// Get FQN strings for all definitions that have them
    pub fn ruby_definition_fqn_strings(&self) -> Vec<String> {
        self.definition_fqn_strings(ruby_fqn_to_string)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::DefinitionLookup;
    use crate::parser::SupportedLanguage;
    use crate::ruby::types::RubyDefinitionType;
    use crate::rules::{RuleManager, run_rules};
    use crate::{LanguageParser, parser::GenericParser};

    #[test]
    fn test_analyzer_creation() {
        let _analyzer = RubyAnalyzer::new();
    }

    #[test]
    fn test_analyze_simple_ruby_code() -> crate::Result<()> {
        let analyzer = RubyAnalyzer::new();
        let ruby_code = r#"
class Calculator
  attr_reader :value

  def initialize
    @value = 0
  end

  def add(number)
    @value += number
    self
  end

  def self.create
    new
  end
end

module MathUtils
  PI = 3.14159
  
  def self.square(n)
    n * n
  end
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(ruby_code, Some("calculator.rb"))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some("calculator.rb"), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Check that we found definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");

        // Check specific types
        let classes = result.definitions_of_type(&RubyDefinitionType::Class);
        let modules = result.definitions_of_type(&RubyDefinitionType::Module);
        let methods = result.definitions_of_type(&RubyDefinitionType::Method);
        let singleton_methods = result.definitions_of_type(&RubyDefinitionType::SingletonMethod);

        assert!(!classes.is_empty(), "Should find classes");
        assert!(!modules.is_empty(), "Should find modules");
        assert!(!methods.is_empty(), "Should find methods");
        assert!(
            !singleton_methods.is_empty(),
            "Should find singleton methods"
        );

        // Check specific names
        let calculator_class = result.definitions_by_name("Calculator");
        assert!(!calculator_class.is_empty(), "Should find Calculator class");

        let math_utils_module = result.definitions_by_name("MathUtils");
        assert!(
            !math_utils_module.is_empty(),
            "Should find MathUtils module"
        );

        // Check FQN functionality
        let fqn_strings = result.ruby_definition_fqn_strings();
        assert!(!fqn_strings.is_empty(), "Should have FQN strings");

        println!("Found FQN strings: {fqn_strings:?}");

        // Print results for debugging
        println!("Found {} definitions:", result.definitions.len());
        for def in &result.definitions {
            if let Some(fqn) = &def.fqn {
                println!(
                    "  {:?}: {} -> {} (line {})",
                    def.definition_type,
                    def.name,
                    ruby_fqn_to_string(fqn),
                    def.match_info.range.start.line
                );
            } else {
                println!(
                    "  {:?}: {} (line {})",
                    def.definition_type, def.name, def.match_info.range.start.line
                );
            }
        }

        let counts = result.count_definitions_by_type();
        println!("Counts by type: {counts:?}");

        Ok(())
    }

    #[test]
    fn test_analyzer_with_complex_ruby_code() -> crate::Result<()> {
        let analyzer = RubyAnalyzer::new();
        let ruby_code = r#"
module Authentication
  class User
    attr_accessor :name, :email
    
    ROLES = %w[admin user guest].freeze
    
    def initialize(name, email)
      @name = name
      @email = email
    end
    
    def admin?
      @role == :admin
    end
    
    def self.find_by_email(email)
      # Implementation
    end
    
    class << self
      def all_users
        # Implementation
      end
    end
  end
  
  module Validators
    EMAIL_REGEX = /\A[\w+\-.]+@[a-z\d\-]+(\.[a-z\d\-]+)*\.[a-z]+\z/i
    
    def self.valid_email?(email)
      EMAIL_REGEX.match?(email)
    end
  end
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(ruby_code, Some("user.rb"))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some("user.rb"), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Verify we found various types of definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");

        let counts = result.count_definitions_by_type();
        println!("Complex code counts: {counts:?}");

        // Should find nested structures - updated for callable-only design
        assert!(counts.get(&RubyDefinitionType::Module).unwrap_or(&0) >= &2);
        assert!(counts.get(&RubyDefinitionType::Class).unwrap_or(&0) >= &1);
        assert!(counts.get(&RubyDefinitionType::Method).unwrap_or(&0) >= &3);

        // Test FQN functionality with nested structures
        let definitions_with_fqn = result.definitions_with_fqn();
        assert!(
            !definitions_with_fqn.is_empty(),
            "Should have definitions with FQNs"
        );

        for def in &definitions_with_fqn {
            let fqn_string = ruby_fqn_to_string(def.fqn.as_ref().unwrap());
            println!("Definition with FQN: {} -> {}", def.name, fqn_string);
        }

        Ok(())
    }

    #[test]
    fn test_analysis_result_methods() -> crate::Result<()> {
        let analyzer = RubyAnalyzer::new();
        let ruby_code = r#"
class Test
  def method1; end
  def method2; end
end

class Test2
  def method1; end
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(ruby_code, Some("test.rb"))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Test definitions_by_name
        let method1_defs = result.definitions_by_name("method1");
        assert_eq!(method1_defs.len(), 2, "Should find 2 method1 definitions");

        let test_defs = result.definitions_by_name("Test");
        assert_eq!(test_defs.len(), 1, "Should find 1 Test class");

        // Test definition_names
        let names = result.definition_names();
        assert!(names.contains(&"Test"));
        assert!(names.contains(&"Test2"));
        assert!(names.contains(&"method1"));
        assert!(names.contains(&"method2"));

        // Test definitions_with_fqn
        let defs_with_fqn = result.definitions_with_fqn();
        assert!(
            !defs_with_fqn.is_empty(),
            "Should have definitions with FQNs"
        );

        // Test fqn_strings
        let fqn_strings = result.ruby_definition_fqn_strings();
        assert!(!fqn_strings.is_empty(), "Should have FQN strings");

        for fqn_string in &fqn_strings {
            assert!(!fqn_string.is_empty(), "FQN strings should not be empty");
        }

        Ok(())
    }

    #[test]
    fn test_error_handling() {
        use crate::parser::{GenericParser, LanguageParser};

        let analyzer = RubyAnalyzer::new();

        // Create a valid Ruby parse result
        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse("class Test; end", Some("test.rb")).unwrap();

        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result);
        assert!(result.is_ok(), "Should work with Ruby language");
    }

    #[test]
    fn test_analyzer_with_sample_rb_fixture() -> crate::Result<()> {
        let analyzer = RubyAnalyzer::new();
        let fixture_path = "src/ruby/fixtures/sample.rb";
        let ruby_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read sample.rb fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(&ruby_code, Some(fixture_path))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Verify we found definitions
        assert!(
            !result.definitions.is_empty(),
            "Should find definitions in sample.rb"
        );

        // Count by type
        let counts = result.count_definitions_by_type();
        println!("sample.rb analyzer counts: {counts:?}");

        // Test specific filtering
        let modules = result.definitions_of_type(&RubyDefinitionType::Module);
        let classes = result.definitions_of_type(&RubyDefinitionType::Class);
        let methods = result.definitions_of_type(&RubyDefinitionType::Method);
        let singleton_methods = result.definitions_of_type(&RubyDefinitionType::SingletonMethod);

        assert!(modules.len() >= 2, "Should find at least 2 modules");
        assert!(classes.len() >= 2, "Should find at least 2 classes");
        assert!(methods.len() >= 2, "Should find at least 2 methods");
        assert!(
            singleton_methods.len() >= 2,
            "Should find at least 2 singleton methods"
        );

        // Test name searching
        let auth_service_defs = result.definitions_by_name("AuthenticationService");
        assert!(
            !auth_service_defs.is_empty(),
            "Should find AuthenticationService"
        );

        let credentials_checker_defs = result.definitions_by_name("CredentialsChecker");
        assert!(
            !credentials_checker_defs.is_empty(),
            "Should find CredentialsChecker"
        );

        // Test definition names
        let names = result.definition_names();
        assert!(names.contains(&"AuthenticationService"));
        assert!(names.contains(&"CredentialsChecker"));
        assert!(names.contains(&"initialize"));
        assert!(names.contains(&"valid_password?"));

        // Test FQN functionality
        let definitions_with_fqn = result.definitions_with_fqn();
        assert!(
            !definitions_with_fqn.is_empty(),
            "Should have definitions with FQNs"
        );

        let fqn_strings = result.ruby_definition_fqn_strings();
        assert!(!fqn_strings.is_empty(), "Should have FQN strings");

        println!(
            "Found {} definitions in sample.rb",
            result.definitions.len()
        );
        for def in &result.definitions {
            if let Some(fqn) = &def.fqn {
                println!(
                    "  {:?}: {} -> {} (line {})",
                    def.definition_type,
                    def.name,
                    ruby_fqn_to_string(fqn),
                    def.match_info.range.start.line
                );
            } else {
                println!(
                    "  {:?}: {} (line {})",
                    def.definition_type, def.name, def.match_info.range.start.line
                );
            }
        }

        Ok(())
    }

    #[test]
    fn test_analyzer_with_monolith_sample_1_rb_fixture() -> crate::Result<()> {
        let analyzer = RubyAnalyzer::new();
        let fixture_path = "src/ruby/fixtures/monolith_sample_1.rb";
        let ruby_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read monolith_sample_1.rb fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(&ruby_code, Some(fixture_path))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Verify we found definitions
        assert!(
            !result.definitions.is_empty(),
            "Should find definitions in monolith_sample_1.rb"
        );

        // Count by type
        let counts = result.count_definitions_by_type();
        println!("monolith_sample_1.rb analyzer counts: {counts:?}");

        assert_eq!(
            counts.get(&RubyDefinitionType::Class).unwrap_or(&0),
            &1,
            "Should find exactly 1 class"
        );
        assert!(
            counts.get(&RubyDefinitionType::Method).unwrap_or(&0) >= &9,
            "Should find at least 9 methods"
        );

        // Test name searching
        let jwt_controller_defs = result.definitions_by_name("JwtController");
        assert_eq!(
            jwt_controller_defs.len(),
            1,
            "Should find exactly 1 JwtController"
        );

        // Verify specific method names
        let names = result.definition_names();
        let expected_methods = [
            "auth",
            "authenticate_project_or_user",
            "log_authentication_failed",
            "render_access_denied",
            "auth_params",
            "additional_params",
            "scopes_param",
            "auth_user",
            "bypass_admin_mode!",
        ];

        for method_name in &expected_methods {
            assert!(
                names.contains(method_name),
                "Should find {method_name} method"
            );
        }

        println!(
            "Found {} definitions in monolith_sample_1.rb",
            result.definitions.len()
        );

        Ok(())
    }

    #[test]
    fn test_analyzer_with_references_test_rails_rb_fixture() -> crate::Result<()> {
        let analyzer = RubyAnalyzer::new();
        let fixture_path = "src/ruby/fixtures/references_test_rails.rb";
        let ruby_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read references_test_rails.rb fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(&ruby_code, Some(fixture_path))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Verify we found definitions
        assert!(
            !result.definitions.is_empty(),
            "Should find definitions in references_test_rails.rb"
        );

        // Count by type
        let counts = result.count_definitions_by_type();
        println!("references_test_rails.rb analyzer counts: {counts:?}");

        // Should find multiple classes, modules, and methods
        assert!(
            counts.get(&RubyDefinitionType::Class).unwrap_or(&0) >= &3,
            "Should find at least 3 classes"
        );
        assert!(
            counts.get(&RubyDefinitionType::Module).unwrap_or(&0) >= &3,
            "Should find at least 3 modules"
        );
        assert!(
            counts.get(&RubyDefinitionType::Method).unwrap_or(&0) >= &4,
            "Should find at least 4 methods"
        );

        // Test specific definitions
        let names = result.definition_names();
        assert!(names.contains(&"ApplicationController"));
        assert!(names.contains(&"UsersController"));
        assert!(names.contains(&"User"));
        assert!(names.contains(&"ActionController"));
        assert!(names.contains(&"set_user"));
        assert!(names.contains(&"show"));
        assert!(names.contains(&"create"));

        println!(
            "Found {} definitions in references_test_rails.rb",
            result.definitions.len()
        );

        Ok(())
    }

    #[test]
    fn test_analyzer_with_references_test_tracing_rb_fixture() -> crate::Result<()> {
        let analyzer = RubyAnalyzer::new();
        let fixture_path = "src/ruby/fixtures/references_test_tracing.rb";
        let ruby_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read references_test_tracing.rb fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(&ruby_code, Some(fixture_path))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Verify we found definitions
        assert!(
            !result.definitions.is_empty(),
            "Should find definitions in references_test_tracing.rb"
        );

        // Count by type
        let counts = result.count_definitions_by_type();
        println!("references_test_tracing.rb analyzer counts: {counts:?}");

        assert!(
            counts.get(&RubyDefinitionType::Module).unwrap_or(&0) >= &2,
            "Should find at least 2 modules"
        );
        assert!(
            counts.get(&RubyDefinitionType::Class).unwrap_or(&0) >= &1,
            "Should find at least 1 class"
        );
        assert!(
            counts.get(&RubyDefinitionType::Method).unwrap_or(&0) >= &1,
            "Should find at least 1 method"
        );
        assert!(
            counts
                .get(&RubyDefinitionType::SingletonMethod)
                .unwrap_or(&0)
                >= &1,
            "Should find at least 1 singleton method"
        );

        // Test specific definitions
        let names = result.definition_names();
        assert!(names.contains(&"Service"));
        assert!(names.contains(&"Client"));
        assert!(names.contains(&"Runner"));
        assert!(names.contains(&"execute"));
        assert!(names.contains(&"build"));

        println!(
            "Found {} definitions in references_test_tracing.rb",
            result.definitions.len()
        );

        Ok(())
    }

    #[test]
    fn test_analyzer_comprehensive_fixture_coverage() -> crate::Result<()> {
        let analyzer = RubyAnalyzer::new();
        let fixtures = [
            "src/ruby/fixtures/sample.rb",
            "src/ruby/fixtures/monolith_sample_1.rb",
            "src/ruby/fixtures/references_test_rails.rb",
            "src/ruby/fixtures/references_test_tracing.rb",
        ];

        let mut total_definitions = 0;
        let mut total_counts = std::collections::HashMap::new();
        let mut all_definition_names = std::collections::HashSet::new();
        let mut all_fqn_strings = std::collections::HashSet::new();

        for fixture_path in &fixtures {
            let ruby_code = std::fs::read_to_string(fixture_path)
                .unwrap_or_else(|_| panic!("Should be able to read {fixture_path}"));

            let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
            let parse_result = parser.parse(&ruby_code, Some(fixture_path))?;
            let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
            let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);
            let result = analyzer.analyze(&matches, &parse_result)?;

            assert!(
                !result.definitions.is_empty(),
                "Should find definitions in {fixture_path}"
            );

            total_definitions += result.definitions.len();

            // Accumulate counts
            let counts = result.count_definitions_by_type();
            for (def_type, count) in counts {
                *total_counts.entry(def_type).or_insert(0) += count;
            }

            // Collect all definition names
            for name in result.definition_names() {
                all_definition_names.insert(name.to_string());
            }

            // Collect all FQN strings
            for fqn_string in result.ruby_definition_fqn_strings() {
                all_fqn_strings.insert(fqn_string);
            }

            println!("{}: {} definitions", fixture_path, result.definitions.len());
        }

        println!("Total definitions across all fixtures: {total_definitions}");
        println!("Total counts by type: {total_counts:?}");
        println!(
            "Total unique definition names: {}",
            all_definition_names.len()
        );
        println!("Total unique FQN strings: {}", all_fqn_strings.len());

        // Comprehensive assertions - updated for callable-only design
        assert!(
            total_definitions >= 30,
            "Should find at least 30 definitions across all fixtures"
        );
        assert!(
            total_counts.get(&RubyDefinitionType::Class).unwrap_or(&0) >= &5,
            "Should find at least 5 classes"
        );
        assert!(
            total_counts.get(&RubyDefinitionType::Module).unwrap_or(&0) >= &5,
            "Should find at least 5 modules"
        );
        assert!(
            total_counts.get(&RubyDefinitionType::Method).unwrap_or(&0) >= &10,
            "Should find at least 10 methods"
        );
        assert!(
            total_counts
                .get(&RubyDefinitionType::SingletonMethod)
                .unwrap_or(&0)
                >= &3,
            "Should find at least 3 singleton methods"
        );

        // Verify we found a good variety of definition names
        assert!(
            all_definition_names.len() >= 25,
            "Should find at least 25 unique definition names"
        );

        // Verify we have FQN strings
        assert!(!all_fqn_strings.is_empty(), "Should have FQN strings");

        // Test that key definitions are found across fixtures
        let key_definitions = [
            "AuthenticationService",
            "CredentialsChecker",
            "JwtController",
            "ApplicationController",
            "UsersController",
            "Service",
            "Client",
            "Runner",
        ];

        for key_def in &key_definitions {
            assert!(
                all_definition_names.contains(*key_def),
                "Should find key definition: {key_def}"
            );
        }

        Ok(())
    }

    #[test]
    fn test_analyzer_definition_filtering_and_grouping() -> crate::Result<()> {
        let analyzer = RubyAnalyzer::new();
        let fixture_path = "src/ruby/fixtures/sample.rb";
        let ruby_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read sample.rb fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(&ruby_code, Some(fixture_path))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Test definitions_of_type filtering
        let all_modules = result.definitions_of_type(&RubyDefinitionType::Module);
        let all_classes = result.definitions_of_type(&RubyDefinitionType::Class);
        let all_methods = result.definitions_of_type(&RubyDefinitionType::Method);

        // Each filtered group should only contain the specified type
        for module_def in &all_modules {
            assert_eq!(module_def.definition_type, RubyDefinitionType::Module);
        }
        for class_def in &all_classes {
            assert_eq!(class_def.definition_type, RubyDefinitionType::Class);
        }
        for method_def in &all_methods {
            assert_eq!(method_def.definition_type, RubyDefinitionType::Method);
        }

        // Test definitions_by_name filtering
        let auth_service_defs = result.definitions_by_name("AuthenticationService");
        for def in &auth_service_defs {
            assert_eq!(def.name, "AuthenticationService");
        }

        // Test count_definitions_by_type
        let counts = result.count_definitions_by_type();
        let manual_module_count = result
            .definitions
            .iter()
            .filter(|d| d.definition_type == RubyDefinitionType::Module)
            .count();
        assert_eq!(
            counts.get(&RubyDefinitionType::Module).unwrap_or(&0),
            &manual_module_count
        );

        // Test definition_names
        let names = result.definition_names();
        let manual_names: std::collections::HashSet<_> =
            result.definitions.iter().map(|d| d.name.as_str()).collect();
        let names_set: std::collections::HashSet<_> = names.into_iter().collect();
        assert_eq!(names_set, manual_names);

        // Test FQN functionality
        let definitions_with_fqn = result.definitions_with_fqn();
        let fqn_strings = result.ruby_definition_fqn_strings();

        assert_eq!(
            definitions_with_fqn.len(),
            fqn_strings.len(),
            "Number of definitions with FQN should match number of FQN strings"
        );

        println!("Filtering and grouping tests passed for sample.rb");

        Ok(())
    }

    #[test]
    fn test_analyzer_with_comprehensive_definitions_fixture() -> crate::Result<()> {
        let analyzer = RubyAnalyzer::new();
        let fixture_path = "src/ruby/fixtures/comprehensive_definitions.rb";
        let ruby_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read comprehensive_definitions.rb fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(&ruby_code, Some(fixture_path))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Verify we found definitions
        assert!(
            !result.definitions.is_empty(),
            "Should find definitions in comprehensive_definitions.rb"
        );

        // Count by type
        let counts = result.count_definitions_by_type();
        println!("comprehensive_definitions.rb analyzer counts: {counts:?}");

        // Verify all supported definition types are present
        assert!(
            counts.get(&RubyDefinitionType::Module).unwrap_or(&0) >= &2,
            "Should find at least 2 modules"
        );
        assert!(
            counts.get(&RubyDefinitionType::Class).unwrap_or(&0) >= &3,
            "Should find at least 3 classes"
        );
        assert!(
            counts.get(&RubyDefinitionType::Method).unwrap_or(&0) >= &8,
            "Should find at least 8 methods"
        );
        assert!(
            counts
                .get(&RubyDefinitionType::SingletonMethod)
                .unwrap_or(&0)
                >= &4,
            "Should find at least 4 singleton methods"
        );
        assert!(
            counts.get(&RubyDefinitionType::Lambda).unwrap_or(&0) >= &4,
            "Should find at least 4 lambdas"
        );
        assert!(
            counts.get(&RubyDefinitionType::Proc).unwrap_or(&0) >= &3,
            "Should find at least 3 procs"
        );

        // Test specific definitions we expect - updated for callable-only design
        let names = result.definition_names();
        let expected_definitions = [
            "DataProcessing",
            "Processor",
            "ConfigurationManager",
            "Utilities",
            "Cache",
            "VALIDATOR",
            "TRANSFORMER",
            "CONFIG_VALIDATOR",
            "initialize",
            "process",
            "create_default",
        ];

        for expected_def in &expected_definitions {
            assert!(
                names.contains(expected_def),
                "Should find definition: {expected_def}"
            );
        }

        // Test FQN functionality
        let definitions_with_fqn = result.definitions_with_fqn();
        assert!(
            !definitions_with_fqn.is_empty(),
            "Should have definitions with FQNs"
        );

        let fqn_strings = result.ruby_definition_fqn_strings();
        assert!(!fqn_strings.is_empty(), "Should have FQN strings");

        // Verify we have good representation of each definition type
        let lambda_defs = result.definitions_of_type(&RubyDefinitionType::Lambda);
        let proc_defs = result.definitions_of_type(&RubyDefinitionType::Proc);

        assert!(!lambda_defs.is_empty(), "Should find lambda definitions");
        assert!(!proc_defs.is_empty(), "Should find proc definitions");

        // Log some examples for verification
        println!("Found {} total definitions", result.definitions.len());
        println!("Lambda definitions found:");
        for def in lambda_defs {
            let fqn_str = def
                .fqn
                .as_ref()
                .map(ruby_fqn_to_string)
                .unwrap_or_else(|| "None".to_string());
            println!("  {} -> {}", def.name, fqn_str);
        }

        println!("Proc definitions found:");
        for def in proc_defs {
            let fqn_str = def
                .fqn
                .as_ref()
                .map(ruby_fqn_to_string)
                .unwrap_or_else(|| "None".to_string());
            println!("  {} -> {}", def.name, fqn_str);
        }

        Ok(())
    }
}

``````

------ python/imports.rs ------
``````
use crate::imports::ImportIdentifier;
use crate::python::fqn::find_python_fqn_for_node;
use crate::python::python_ast::PythonMatchKind;
use crate::python::types::{
    PythonFqn, PythonImportType, PythonImportedSymbolInfo, PythonNodeFqnMap,
};
use crate::rules::MatchWithNodes;
use crate::utils::{Position, Range};
use rustc_hash::FxHashMap;

/// Type-safe constants for capture variable names used in the rule engine
pub mod meta_vars {
    pub const IMPORT_STATEMENT: &str = "IMPORT_STATEMENT";
    pub const IMPORT_PATH: &str = "IMPORT_PATH";
    pub const ALIASED_IMPORT_PATH: &str = "ALIASED_IMPORT_PATH";
    pub const FROM_IMPORT_PATH: &str = "FROM_IMPORT_PATH";
    pub const ALIASED_FROM_IMPORT_PATH: &str = "ALIASED_FROM_IMPORT_PATH";
    pub const WILDCARD_IMPORT_PATH: &str = "WILDCARD_IMPORT_PATH";
    pub const RELATIVE_IMPORT_PATH: &str = "RELATIVE_IMPORT_PATH";
    pub const ALIASED_RELATIVE_IMPORT_PATH: &str = "ALIASED_RELATIVE_IMPORT_PATH";
    pub const RELATIVE_WILDCARD_IMPORT_PATH: &str = "RELATIVE_WILDCARD_IMPORT_PATH";
    pub const FUTURE_IMPORT_PATH: &str = "FUTURE_IMPORT_PATH";
    pub const ALIASED_FUTURE_IMPORT_PATH: &str = "ALIASED_FUTURE_IMPORT_PATH";
    pub const FROM_IMPORT_SYMBOL: &str = "FROM_IMPORT_SYMBOL";
    pub const ALIASED_FROM_IMPORT_SYMBOL: &str = "ALIASED_FROM_IMPORT_SYMBOL";
    pub const RELATIVE_IMPORT_SYMBOL: &str = "RELATIVE_IMPORT_SYMBOL";
    pub const ALIASED_RELATIVE_IMPORT_SYMBOL: &str = "ALIASED_RELATIVE_IMPORT_SYMBOL";
    pub const FUTURE_IMPORT_SYMBOL: &str = "FUTURE_IMPORT_SYMBOL";
    pub const ALIASED_FUTURE_IMPORT_SYMBOL: &str = "ALIASED_FUTURE_IMPORT_SYMBOL";
    pub const ALIASED_IMPORT_ALIAS: &str = "ALIASED_IMPORT_ALIAS";
    pub const ALIASED_FROM_IMPORT_ALIAS: &str = "ALIASED_FROM_IMPORT_ALIAS";
    pub const ALIASED_RELATIVE_IMPORT_ALIAS: &str = "ALIASED_RELATIVE_IMPORT_ALIAS";
    pub const ALIASED_FUTURE_IMPORT_ALIAS: &str = "ALIASED_FUTURE_IMPORT_ALIAS";
}

/// Configuration for extracting different types of imports
#[derive(Debug)]
struct ImportedSymbolExtractor {
    import_type: PythonImportType,
    import_path: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<String>,
    identifier: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<ImportIdentifier>,
    node: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<&crate::rules::MetaVarNode>,
}

/// Unified entry point for finding imported symbols
pub fn find_imports(
    matches: &[MatchWithNodes],
    node_fqn_map: &PythonNodeFqnMap,
) -> Vec<PythonImportedSymbolInfo> {
    let mut imported_symbols = Vec::new();

    for match_item in matches {
        // Only process import matches
        if PythonMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != PythonMatchKind::ImportedSymbol
        {
            continue;
        }

        // Extract imported symbol based on the captured variables
        if let Some(imported_symbol_info) = extract_imported_symbol_info(match_item, node_fqn_map) {
            imported_symbols.push(imported_symbol_info);
        }
    }

    imported_symbols
}

/// Create the imported symbol extractors configuration with enhanced env_var tracking
fn create_imported_symbol_extractors() -> Vec<ImportedSymbolExtractor> {
    use meta_vars::*;

    vec![
        ImportedSymbolExtractor {
            import_type: PythonImportType::Import,
            import_path: |env| env.get(IMPORT_PATH).map(|node| node.text.clone()),
            identifier: |env| {
                env.get(IMPORT_PATH)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            node: |env| env.get(IMPORT_PATH),
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::AliasedImport,
            import_path: |env| env.get(ALIASED_IMPORT_PATH).map(|node| node.text.clone()),
            identifier: |env| {
                env.get(ALIASED_IMPORT_PATH)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier {
                        name,
                        alias: env.get(ALIASED_IMPORT_ALIAS).map(|node| node.text.clone()),
                    })
            },
            node: |env| env.get(ALIASED_IMPORT_PATH),
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::FromImport,
            import_path: |env| env.get(FROM_IMPORT_PATH).map(|node| node.text.clone()),
            identifier: |env| {
                env.get(FROM_IMPORT_SYMBOL)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            node: |env| env.get(FROM_IMPORT_SYMBOL),
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::AliasedFromImport,
            import_path: |env| {
                env.get(ALIASED_FROM_IMPORT_PATH)
                    .map(|node| node.text.clone())
            },
            identifier: |env| {
                env.get(ALIASED_FROM_IMPORT_SYMBOL)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier {
                        name,
                        alias: env
                            .get(ALIASED_FROM_IMPORT_ALIAS)
                            .map(|node| node.text.clone()),
                    })
            },
            node: |env| env.get(ALIASED_FROM_IMPORT_SYMBOL),
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::WildcardImport,
            import_path: |env| env.get(WILDCARD_IMPORT_PATH).map(|node| node.text.clone()),
            identifier: |env| {
                env.get(WILDCARD_IMPORT_PATH)
                    .map(|node| node.text.clone())
                    .map(|_import_path| ImportIdentifier {
                        name: "*".to_string(),
                        alias: None,
                    })
            },
            node: |env| env.get(WILDCARD_IMPORT_PATH),
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::RelativeWildcardImport,
            import_path: |env| {
                env.get(RELATIVE_WILDCARD_IMPORT_PATH)
                    .map(|node| node.text.clone())
            },
            identifier: |env| {
                env.get(RELATIVE_WILDCARD_IMPORT_PATH)
                    .map(|node| node.text.clone())
                    .map(|_import_path| ImportIdentifier {
                        name: "*".to_string(),
                        alias: None,
                    })
            },
            node: |env| env.get(RELATIVE_WILDCARD_IMPORT_PATH),
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::RelativeImport,
            import_path: |env| env.get(RELATIVE_IMPORT_PATH).map(|node| node.text.clone()),
            identifier: |env| {
                env.get(RELATIVE_IMPORT_SYMBOL)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            node: |env| env.get(RELATIVE_IMPORT_SYMBOL),
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::AliasedRelativeImport,
            import_path: |env| {
                env.get(ALIASED_RELATIVE_IMPORT_PATH)
                    .map(|node| node.text.clone())
            },
            identifier: |env| {
                env.get(ALIASED_RELATIVE_IMPORT_SYMBOL)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier {
                        name,
                        alias: env
                            .get(ALIASED_RELATIVE_IMPORT_ALIAS)
                            .map(|node| node.text.clone()),
                    })
            },
            node: |env| env.get(ALIASED_RELATIVE_IMPORT_SYMBOL),
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::FutureImport,
            import_path: |env| {
                if env.get(FUTURE_IMPORT_SYMBOL).is_some() {
                    Some("__future__".to_string())
                } else {
                    None
                }
            },
            identifier: |env| {
                env.get(FUTURE_IMPORT_SYMBOL)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            node: |env| env.get(FUTURE_IMPORT_SYMBOL),
        },
        ImportedSymbolExtractor {
            import_type: PythonImportType::AliasedFutureImport,
            import_path: |env| {
                if env.get(ALIASED_FUTURE_IMPORT_SYMBOL).is_some() {
                    Some("__future__".to_string())
                } else {
                    None
                }
            },
            identifier: |env| {
                env.get(ALIASED_FUTURE_IMPORT_SYMBOL)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier {
                        name,
                        alias: env
                            .get(ALIASED_FUTURE_IMPORT_ALIAS)
                            .map(|node| node.text.clone()),
                    })
            },
            node: |env| env.get(ALIASED_FUTURE_IMPORT_SYMBOL),
        },
    ]
}

fn extract_imported_symbol_info(
    match_item: &MatchWithNodes,
    node_fqn_map: &PythonNodeFqnMap,
) -> Option<PythonImportedSymbolInfo> {
    let env = &match_item.match_info.meta_var_map;

    // Try each extractor until we find one that matches
    for extractor in create_imported_symbol_extractors() {
        if let Some(import_path) = (extractor.import_path)(env) {
            if let Some(env_node) = (extractor.node)(env) {
                let range = Range::new(
                    Position::new(env_node.range.0, env_node.range.1),
                    Position::new(env_node.range.2, env_node.range.3),
                    env_node.byte_offset,
                );
                let scope = get_import_scope(env, node_fqn_map);

                return Some(PythonImportedSymbolInfo {
                    import_type: extractor.import_type,
                    import_path,
                    identifier: (extractor.identifier)(env),
                    range,
                    scope,
                });
            }
        }
    }

    None
}

fn get_import_scope(
    env: &FxHashMap<String, crate::rules::MetaVarNode>,
    node_fqn_map: &PythonNodeFqnMap,
) -> Option<PythonFqn> {
    if let Some(env_node) = env.get(meta_vars::IMPORT_STATEMENT) {
        let range = Range::new(
            Position::new(env_node.range.0, env_node.range.1),
            Position::new(env_node.range.2, env_node.range.3),
            env_node.byte_offset,
        );
        return find_python_fqn_for_node(range, node_fqn_map);
    }

    None
}

#[cfg(test)]
mod import_tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::python::fqn::build_fqn_index;
    use crate::rules::{RuleManager, run_rules};

    fn test_import_extraction(
        code: &str,
        expected_imported_symbols: Vec<(PythonImportType, &str, ImportIdentifier)>, // (import_type, import_path, identifier)
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::Python);
        let parse_result = parser.parse(code, Some("test.py")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Python);
        let matches = run_rules(&parse_result.ast, Some("test.py"), &rule_manager);

        let node_fqn_map = build_fqn_index(&parse_result.ast);
        let imported_symbols = find_imports(&matches, &node_fqn_map);

        assert_eq!(
            imported_symbols.len(),
            expected_imported_symbols.len(),
            "Expected {} imported symbols, found {}",
            expected_imported_symbols.len(),
            imported_symbols.len()
        );

        println!("Found {} imported symbols:", imported_symbols.len());
        for (expected_type, expected_path, expected_identifier) in expected_imported_symbols {
            let _matching_symbol = imported_symbols
                .iter()
                .find(|i| {
                    i.import_type == expected_type
                        && i.import_path == expected_path
                        && i.identifier == Some(expected_identifier.clone())
                })
                .unwrap_or_else(|| {
                    panic!(
                        "Could not find: type={:?}, path={}, name={:?}, alias={:?}",
                        expected_type,
                        expected_path,
                        expected_identifier.name,
                        expected_identifier.alias
                    )
                });

            println!(
                "Found: type={:?}, path={}, name={:?}, alias={:?}",
                expected_type, expected_path, expected_identifier.name, expected_identifier.alias
            );
        }
        println!("✅ All assertions passed for: {description}\n");
    }

    #[test]
    fn test_regular_imports() {
        let code = r#"
import this.is.deeply.nested
import numpy, torch.nn
`       "#;
        let expected_imported_symbols = vec![
            (
                PythonImportType::Import,
                "this.is.deeply.nested",
                ImportIdentifier {
                    name: "this.is.deeply.nested".to_string(),
                    alias: None,
                },
            ),
            (
                PythonImportType::Import,
                "numpy",
                ImportIdentifier {
                    name: "numpy".to_string(),
                    alias: None,
                },
            ),
            (
                PythonImportType::Import,
                "torch.nn",
                ImportIdentifier {
                    name: "torch.nn".to_string(),
                    alias: None,
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Regular imports");
    }

    #[test]
    fn test_aliased_regular_imports() {
        let code = r#"
import xml.etree.ElementTree as ET
import numpy as np, torch as pytorch
`       "#;
        let expected_imported_symbols = vec![
            (
                PythonImportType::AliasedImport,
                "xml.etree.ElementTree",
                ImportIdentifier {
                    name: "xml.etree.ElementTree".to_string(),
                    alias: Some("ET".to_string()),
                },
            ),
            (
                PythonImportType::AliasedImport,
                "numpy",
                ImportIdentifier {
                    name: "numpy".to_string(),
                    alias: Some("np".to_string()),
                },
            ),
            (
                PythonImportType::AliasedImport,
                "torch",
                ImportIdentifier {
                    name: "torch".to_string(),
                    alias: Some("pytorch".to_string()),
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Aliased imports");
    }

    #[test]
    fn test_from_imports() {
        let code = r#"
from os.path import join
from numpy import array, matrix
`       "#;
        let expected_imported_symbols = vec![
            (
                PythonImportType::FromImport,
                "os.path",
                ImportIdentifier {
                    name: "join".to_string(),
                    alias: None,
                },
            ),
            (
                PythonImportType::FromImport,
                "numpy",
                ImportIdentifier {
                    name: "array".to_string(),
                    alias: None,
                },
            ),
            (
                PythonImportType::FromImport,
                "numpy",
                ImportIdentifier {
                    name: "matrix".to_string(),
                    alias: None,
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "From imports");
    }

    #[test]
    fn test_aliased_from_imports() {
        let code = r#"
from urllib.parse import quote as url_quote
from typing import List as ListType, Dict as DictType
`       "#;
        let expected_imported_symbols = vec![
            (
                PythonImportType::AliasedFromImport,
                "urllib.parse",
                ImportIdentifier {
                    name: "quote".to_string(),
                    alias: Some("url_quote".to_string()),
                },
            ),
            (
                PythonImportType::AliasedFromImport,
                "typing",
                ImportIdentifier {
                    name: "List".to_string(),
                    alias: Some("ListType".to_string()),
                },
            ),
            (
                PythonImportType::AliasedFromImport,
                "typing",
                ImportIdentifier {
                    name: "Dict".to_string(),
                    alias: Some("DictType".to_string()),
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Aliased from imports");
    }

    #[test]
    fn test_mixed_from_imports() {
        let code = r#"
from collections import namedtuple, defaultdict as dd, other_stuff
`       "#;
        let expected_imported_symbols = vec![
            (
                PythonImportType::FromImport,
                "collections",
                ImportIdentifier {
                    name: "namedtuple".to_string(),
                    alias: None,
                },
            ),
            (
                PythonImportType::AliasedFromImport,
                "collections",
                ImportIdentifier {
                    name: "defaultdict".to_string(),
                    alias: Some("dd".to_string()),
                },
            ),
            (
                PythonImportType::FromImport,
                "collections",
                ImportIdentifier {
                    name: "other_stuff".to_string(),
                    alias: None,
                },
            ),
        ];
        test_import_extraction(
            code,
            expected_imported_symbols,
            "Mixed from imports (aliased and non-aliased)",
        );
    }

    #[test]
    fn test_wildcard_imports() {
        let code = r#"
from tkinter import *
from this.is.nested import *
        "#;
        let expected_imported_symbols = vec![
            (
                PythonImportType::WildcardImport,
                "tkinter",
                ImportIdentifier {
                    name: "*".to_string(),
                    alias: None,
                },
            ),
            (
                PythonImportType::WildcardImport,
                "this.is.nested",
                ImportIdentifier {
                    name: "*".to_string(),
                    alias: None,
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Wildcard imports");
    }

    #[test]
    fn test_relative_imports() {
        let code = r#"
from .. import rel_symbol
from .. import rel_symbol1, rel_symbol2
`       "#;
        let expected_imported_symbols = vec![
            (
                PythonImportType::RelativeImport,
                "..",
                ImportIdentifier {
                    name: "rel_symbol".to_string(),
                    alias: None,
                },
            ),
            (
                PythonImportType::RelativeImport,
                "..",
                ImportIdentifier {
                    name: "rel_symbol1".to_string(),
                    alias: None,
                },
            ),
            (
                PythonImportType::RelativeImport,
                "..",
                ImportIdentifier {
                    name: "rel_symbol2".to_string(),
                    alias: None,
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Relative imports");
    }

    #[test]
    fn test_aliased_relative_imports() {
        let code = r#"
from .subpackage import something as sth
from .subpackage import one_thing as oth, another_thing as ath
`       "#;
        let expected_imported_symbols = vec![
            (
                PythonImportType::AliasedRelativeImport,
                ".subpackage",
                ImportIdentifier {
                    name: "something".to_string(),
                    alias: Some("sth".to_string()),
                },
            ),
            (
                PythonImportType::AliasedRelativeImport,
                ".subpackage",
                ImportIdentifier {
                    name: "one_thing".to_string(),
                    alias: Some("oth".to_string()),
                },
            ),
            (
                PythonImportType::AliasedRelativeImport,
                ".subpackage",
                ImportIdentifier {
                    name: "another_thing".to_string(),
                    alias: Some("ath".to_string()),
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Aliased relative imports");
    }

    #[test]
    fn test_relative_wildcard_imports() {
        let code = r#"
from ..parent_module import *
`       "#;
        let expected_imported_symbols = vec![(
            PythonImportType::RelativeWildcardImport,
            "..parent_module",
            ImportIdentifier {
                name: "*".to_string(),
                alias: None,
            },
        )];
        test_import_extraction(code, expected_imported_symbols, "Relative wildcard imports");
    }

    #[test]
    fn test_future_imports() {
        let code = r#"
from __future__ import annotations
from __future__ import print_function, division
`       "#;
        let expected_imported_symbols = vec![
            (
                PythonImportType::FutureImport,
                "__future__",
                ImportIdentifier {
                    name: "annotations".to_string(),
                    alias: None,
                },
            ),
            (
                PythonImportType::FutureImport,
                "__future__",
                ImportIdentifier {
                    name: "print_function".to_string(),
                    alias: None,
                },
            ),
            (
                PythonImportType::FutureImport,
                "__future__",
                ImportIdentifier {
                    name: "division".to_string(),
                    alias: None,
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Future imports");
    }

    #[test]
    fn test_aliased_future_imports() {
        let code = r#"
from __future__ import annotations as annot
from __future__ import print_function as pf, division as div
`       "#;
        let expected_imported_symbols = vec![
            (
                PythonImportType::AliasedFutureImport,
                "__future__",
                ImportIdentifier {
                    name: "annotations".to_string(),
                    alias: Some("annot".to_string()),
                },
            ),
            (
                PythonImportType::AliasedFutureImport,
                "__future__",
                ImportIdentifier {
                    name: "print_function".to_string(),
                    alias: Some("pf".to_string()),
                },
            ),
            (
                PythonImportType::AliasedFutureImport,
                "__future__",
                ImportIdentifier {
                    name: "division".to_string(),
                    alias: Some("div".to_string()),
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Aliased future imports");
    }
}

``````

------ typescript/mod.rs ------
``````
pub mod analyzer;
pub mod definitions;
pub mod fqn;
pub mod imports;
pub mod types;
pub mod typescript_ast;

``````

------ typescript/fqn.rs ------
``````
use crate::fqn::{FQNPart, Fqn};
use crate::typescript::types::TypeScriptDefinitionType;
use crate::typescript::types::TypeScriptNodeFqnMap;
use crate::utils::{Range, node_to_range};

use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use std::collections::HashMap;
use std::sync::Arc;

type ScopeStack = Vec<FQNPart>;

/// FQN indexing and computation functionality for JS/TS
/// This handles the core logic for building FQN maps from AST traversal
/// Returns a tuple of (js_node_fqn_map) where:
/// - js_node_fqn_map: Maps byte ranges to (Node, FQN parts with metadata)
pub fn build_fqn_and_node_indices<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> TypeScriptNodeFqnMap<'a> {
    let mut node_fqn_map = HashMap::new();
    let mut current_scope: ScopeStack = Vec::new(); // Start with empty scope

    // Stack of nodes to process
    let mut stack: Vec<Option<Node<StrDoc<SupportLang>>>> = vec![];
    stack.push(Some(ast.root()));

    while let Some(node_option) = stack.pop() {
        if let Some(node) = node_option {
            let children: Vec<_> = node.children().collect();
            stack.reserve(children.len());

            if let Some(new_scope) = process_node(node, &mut current_scope, &mut node_fqn_map) {
                current_scope.push(new_scope);
                stack.push(None); // Sentinel indicating end of scope
            }

            // Push children in reverse order to maintain left-to-right traversal
            for child in children.into_iter().rev() {
                stack.push(Some(child));
            }
        } else {
            // Sentinel found - pop from scope stack
            current_scope.pop();
        }
    }

    node_fqn_map
}

/// Process a node and returns the FQN part if the node creates a scope
fn process_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    node_fqn_map: &mut TypeScriptNodeFqnMap<'a>,
) -> Option<FQNPart> {
    let node_kind = node.kind();

    match node_kind.as_ref() {
        // Handle anonymous classes with a name assignment E.g with `const foo = class {}`
        "class" => {
            if let Some(parent) = node.parent() {
                let parent_kind = parent.kind();
                let name_node = if parent_kind == "variable_declarator"
                    || parent_kind == "public_field_definition"
                {
                    parent.field("name")
                } else {
                    None
                };

                if let Some(name_node) = name_node {
                    let def_type =
                        TypeScriptDefinitionType::from_node_kind(node_kind.as_ref()).unwrap();
                    return handle_named_declaration(
                        &name_node,
                        &node,
                        def_type,
                        current_scope,
                        node_fqn_map,
                    );
                }
            }
        }

        // Handle named declarations E.g with `* {}`
        "class_declaration"
        | "method_definition"
        | "function_declaration"
        | "generator_function_declaration"
        | "enum_declaration" => {
            if let Some(name_node) = node.field("name") {
                let def_type =
                    TypeScriptDefinitionType::from_node_kind(node_kind.as_ref()).unwrap();
                return handle_named_declaration(
                    &name_node,
                    &node,
                    def_type,
                    current_scope,
                    node_fqn_map,
                );
            }
        }

        // Handle anonymous declarations with a name assignment E.g with `() => {}`
        "arrow_function" | "function_expression" | "generator_function" => {
            if let Some(parent) = node.parent() {
                let parent_kind = parent.kind();
                let name_node = if parent_kind == "variable_declarator"
                    || parent_kind == "public_field_definition"
                {
                    parent.field("name")
                } else {
                    None
                };
                if let Some(name_node) = name_node {
                    let def_type =
                        TypeScriptDefinitionType::from_node_kind(node_kind.as_ref()).unwrap();
                    return handle_named_declaration(
                        &name_node,
                        &node,
                        def_type,
                        current_scope,
                        node_fqn_map,
                    );
                }
            }
        }

        // Capture type declarations
        "type_alias_declaration" | "interface_declaration" | "internal_module" => {
            if let Some(name_node) = node.field("name") {
                let def_type =
                    TypeScriptDefinitionType::from_node_kind(node_kind.as_ref()).unwrap();
                return handle_named_declaration(
                    &name_node,
                    &node,
                    def_type,
                    current_scope,
                    node_fqn_map,
                );
            }
        }

        // Handle variable declarator for named call expressions
        "variable_declarator" => {
            // Check if the value is a call_expression
            if let Some(value_node) = node.field("value") {
                if value_node.kind().as_ref() == "call_expression" {
                    // Get the variable name
                    if let Some(name_node) = node.field("name") {
                        let var_name = name_node.text();
                        let mut fqn_parts = current_scope.to_owned();
                        let new_part = FQNPart::new(
                            TypeScriptDefinitionType::NamedCallExpression
                                .as_str()
                                .to_string(),
                            var_name.to_string(),
                            node_to_range(&name_node),
                        );
                        fqn_parts.push(new_part.clone());
                        let name_range = node_to_range(&name_node);
                        node_fqn_map.insert(name_range, (name_node.clone(), Arc::new(fqn_parts)));
                    }
                }
            }
        }

        // FIXME: capture scope for imports properly
        "import_statement"
        | "shorthand_property_identifier_pattern"
        | "pair_pattern"
        | "await_expression" => {
            let fqn_parts = current_scope.clone();
            node_fqn_map.insert(node_to_range(&node), (node.clone(), Arc::new(fqn_parts)));
        }

        _ => {}
    }

    None
}

fn compute_metadata<'a>(
    name_node: &Node<'a, StrDoc<SupportLang>>,
    definition_type: TypeScriptDefinitionType,
) -> Option<&'a str> {
    if definition_type == TypeScriptDefinitionType::Method {
        let parent = name_node.parent().unwrap();
        if parent.text().starts_with("get ") {
            // println!("Parent text: {:?}", parent.text());
            return Some("METHOD_GETTER");
        }
        if parent.text().starts_with("set ") {
            // println!("Parent text: {:?}", parent.text());
            return Some("METHOD_SETTER");
        }
    }
    None
}

/// Helper function to create and insert FQN parts for a named node
fn handle_named_declaration<'a>(
    name_node: &Node<'a, StrDoc<SupportLang>>,
    definition_node: &Node<'a, StrDoc<SupportLang>>,
    definition_type: TypeScriptDefinitionType,
    current_scope: &mut [FQNPart],
    node_fqn_map: &mut TypeScriptNodeFqnMap<'a>,
) -> Option<FQNPart> {
    let name = name_node.text();
    let mut fqn_parts = current_scope.to_owned();

    // TODO: Add metadata to FQNPart
    let _metadata = compute_metadata(name_node, definition_type);
    let definition_range = node_to_range(definition_node);

    let new_part = FQNPart::new(
        definition_type.as_str().to_string(),
        name.to_string(),
        definition_range,
    );

    fqn_parts.push(new_part.clone());

    let name_range = node_to_range(name_node);
    node_fqn_map.insert(name_range, (name_node.clone(), Arc::new(fqn_parts)));

    Some(new_part)
}

/// Converts a TypeScript FQN to a string by joining node names with '::'
pub fn typescript_fqn_to_string(fqn: &Fqn<FQNPart>) -> String {
    if fqn.parts.is_empty() {
        return String::new();
    }
    fqn.parts
        .iter()
        .map(|part| part.node_name.as_str())
        .collect::<Vec<_>>()
        .join("::")
}

/// Find TypeScript FQN with metadata
pub fn find_typescript_fqn_for_node<'a>(
    range: &Range,
    node_fqn_map: &TypeScriptNodeFqnMap<'a>,
) -> Option<Fqn<FQNPart>> {
    node_fqn_map.get(range).map(|(_, fqn_parts)| Fqn {
        parts: fqn_parts.clone(),
    })
}

``````

------ kotlin/imports.rs ------
``````
use crate::{
    Position, Range,
    imports::{ImportIdentifier, ImportTypeInfo, ImportedSymbolInfo},
    kotlin::{kotlin_ast::KotlinMatchKind, types::KotlinFqn},
    rules::MatchWithNodes,
};
use rustc_hash::FxHashMap;

pub mod meta_vars {
    pub const IMPORT: &str = "IMPORT";
    pub const IMPORT_PATH: &str = "IMPORT_PATH";
    pub const WILDCARD_IMPORT: &str = "WILDCARD_IMPORT";
    pub const ALIASED_IMPORT: &str = "ALIASED_IMPORT";
    pub const IMPORT_ALIAS: &str = "IMPORT_ALIAS";
}

#[derive(Debug)]
struct ImportedSymbolExtractor {
    import_type: KotlinImportType,
    import_path: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> String,
    import_identifier:
        fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<ImportIdentifier>,
    env_node:
        fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<&crate::rules::MetaVarNode>,
}

pub type KotlinImportedSymbolInfo = ImportedSymbolInfo<KotlinImportType, KotlinFqn>;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum KotlinImportType {
    Import,
    WildcardImport,
    AliasedImport,
}

impl ImportTypeInfo for KotlinImportType {
    fn as_str(&self) -> &str {
        match self {
            KotlinImportType::Import => "Import",
            KotlinImportType::WildcardImport => "WildcardImport",
            KotlinImportType::AliasedImport => "AliasedImport",
        }
    }
}

fn create_imported_symbol_extractors() -> Vec<ImportedSymbolExtractor> {
    vec![
        ImportedSymbolExtractor {
            import_type: KotlinImportType::Import,
            import_path: |meta_vars| {
                meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| node.text.clone())
                    .unwrap_or_default()
            },
            import_identifier: |meta_vars| {
                meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::IMPORT),
        },
        ImportedSymbolExtractor {
            import_type: KotlinImportType::WildcardImport,
            import_path: |meta_vars| {
                meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| node.text.clone())
                    .unwrap_or_default()
            },
            import_identifier: |_| {
                Some(ImportIdentifier {
                    name: "*".to_string(),
                    alias: None,
                })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::WILDCARD_IMPORT),
        },
        ImportedSymbolExtractor {
            import_type: KotlinImportType::AliasedImport,
            import_path: |meta_vars| {
                meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| node.text.clone())
                    .unwrap_or_default()
            },
            import_identifier: |meta_vars| {
                let alias = meta_vars
                    .get(meta_vars::IMPORT_ALIAS)
                    .map(|node| node.text.clone());
                let name = meta_vars
                    .get(meta_vars::IMPORT_PATH)
                    .map(|node| node.text.clone());

                name.map(|name| ImportIdentifier { name, alias })
            },
            env_node: |meta_vars| meta_vars.get(meta_vars::ALIASED_IMPORT),
        },
    ]
}

pub fn find_imports(matches: &[MatchWithNodes]) -> Vec<KotlinImportedSymbolInfo> {
    let mut imported_symbols = Vec::with_capacity(32); // We expect most of the files to have less than 32 imports.

    for match_item in matches {
        if KotlinMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != KotlinMatchKind::ImportedSymbol
        {
            continue;
        }

        if let Some(imported_symbol_info) = extract_imported_symbol_info(match_item) {
            imported_symbols.push(imported_symbol_info);
        }
    }

    imported_symbols
}

fn extract_imported_symbol_info(match_item: &MatchWithNodes) -> Option<KotlinImportedSymbolInfo> {
    let env = &match_item.match_info.meta_var_map;

    for extractor in create_imported_symbol_extractors() {
        if let Some(env_node) = (extractor.env_node)(env) {
            let range = Range::new(
                Position::new(env_node.range.0, env_node.range.1),
                Position::new(env_node.range.2, env_node.range.3),
                env_node.byte_offset,
            );

            return Some(KotlinImportedSymbolInfo {
                import_type: extractor.import_type,
                import_path: (extractor.import_path)(env),
                identifier: (extractor.import_identifier)(env),
                range,
                scope: None,
            });
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LanguageParser;
    use crate::parser::{GenericParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};

    /// Helper function to test import extraction with a code snippet
    fn test_import_extraction(
        code: &str,
        expected_imports: Vec<(KotlinImportType, &str, ImportIdentifier)>, // (import_type, import_path, identifier)
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(code, Some("test.kt")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Kotlin);
        let matches = run_rules(&parse_result.ast, Some("test.kt"), &rule_manager);

        let imported_symbols = find_imports(&matches);

        println!("Found {} imported symbols:", imported_symbols.len());
        for import in &imported_symbols {
            println!(
                "  {:?}: {} -> {}",
                import.import_type,
                import.import_path,
                import
                    .identifier
                    .as_ref()
                    .map(|id| format!("{id:?}"))
                    .unwrap_or_else(|| "None".to_string()),
            );
        }

        assert_eq!(
            imported_symbols.len(),
            expected_imports.len(),
            "Expected {} imported symbols, found {}",
            expected_imports.len(),
            imported_symbols.len()
        );

        for (expected_type, expected_path, expected_identifier) in expected_imports {
            let matching_imports: Vec<_> = imported_symbols
                .iter()
                .filter(|i| {
                    i.import_type == expected_type
                        && i.import_path == expected_path
                        && i.identifier == Some(expected_identifier.clone())
                })
                .collect();

            assert!(
                !matching_imports.is_empty(),
                "Could not find import: type={expected_type:?}, path={expected_path}, identifier={expected_identifier:?}"
            );

            println!(
                "Found: type={expected_type:?}, path={expected_path}, identifier={expected_identifier:?}"
            );
        }
        println!("✅ All assertions passed for: {description}\n");
    }

    #[test]
    fn test_regular_imports() {
        let code = r#"
        import java.util.List
        import java.io
        import code;
        "#;
        let expected_imports = vec![
            (
                KotlinImportType::Import,
                "java.util.List",
                ImportIdentifier {
                    name: "java.util.List".to_string(),
                    alias: None,
                },
            ),
            (
                KotlinImportType::Import,
                "java.io",
                ImportIdentifier {
                    name: "java.io".to_string(),
                    alias: None,
                },
            ),
            (
                KotlinImportType::Import,
                "code",
                ImportIdentifier {
                    name: "code".to_string(),
                    alias: None,
                },
            ),
        ];

        test_import_extraction(code, expected_imports, "Regular imports");
    }

    #[test]
    fn test_wildcard_imports() {
        let code = r#"
        import java.io.*
        import code.*;
        "#;
        let expected_imports = vec![
            (
                KotlinImportType::WildcardImport,
                "java.io",
                ImportIdentifier {
                    name: "*".to_string(),
                    alias: None,
                },
            ),
            (
                KotlinImportType::WildcardImport,
                "code",
                ImportIdentifier {
                    name: "*".to_string(),
                    alias: None,
                },
            ),
        ];

        test_import_extraction(code, expected_imports, "Wildcard imports");
    }

    #[test]
    fn test_aliased_imports() {
        let code = r#"
        import java.util.HashMap as Map
        import com.example.LongClassName as Short;
        "#;
        let expected_imports = vec![
            (
                KotlinImportType::AliasedImport,
                "java.util.HashMap",
                ImportIdentifier {
                    name: "java.util.HashMap".to_string(),
                    alias: Some("Map".to_string()),
                },
            ),
            (
                KotlinImportType::AliasedImport,
                "com.example.LongClassName",
                ImportIdentifier {
                    name: "com.example.LongClassName".to_string(),
                    alias: Some("Short".to_string()),
                },
            ),
        ];

        test_import_extraction(code, expected_imports, "Aliased imports");
    }
}

``````

------ python/analyzer.rs ------
``````
use crate::ParseResult;
use crate::analyzer::{AnalysisResult, Analyzer};
use crate::python::definitions::find_definitions;
use crate::python::fqn::{build_fqn_index, python_fqn_to_string};
use crate::python::imports::find_imports;
use crate::python::types::{PythonDefinitionType, PythonFqn, PythonImportType};
use crate::rules::MatchWithNodes;

/// Type aliases for Python-specific analyzer and analysis result
pub type PythonAnalyzer = Analyzer<PythonFqn, PythonDefinitionType, PythonImportType>;
pub type PythonAnalysisResult = AnalysisResult<PythonFqn, PythonDefinitionType, PythonImportType>;

impl PythonAnalyzer {
    pub fn analyze(
        &self,
        matches: &[MatchWithNodes],
        parser_result: &ParseResult,
    ) -> crate::Result<PythonAnalysisResult> {
        let node_fqn_map = build_fqn_index(&parser_result.ast);
        let definitions = find_definitions(matches, &node_fqn_map);
        let imports = find_imports(matches, &node_fqn_map);

        Ok(PythonAnalysisResult::new(definitions, imports))
    }
}

impl PythonAnalysisResult {
    /// Get FQN strings for all definitions that have them
    pub fn python_definition_fqn_strings(&self) -> Vec<String> {
        self.definition_fqn_strings(python_fqn_to_string)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::DefinitionLookup;
    use crate::imports::ImportLookup;
    use crate::parser::SupportedLanguage;
    use crate::rules::{RuleManager, run_rules};
    use crate::{LanguageParser, parser::GenericParser};

    #[test]
    fn test_analyzer_with_comprehensive_definitions_fixture() -> crate::Result<()> {
        let analyzer = PythonAnalyzer::new();
        let fixture_path = "src/python/fixtures/definitions.py";
        let python_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read definitions.py fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Python);
        let parse_result = parser.parse(&python_code, Some(fixture_path))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Python);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Verify we found definitions
        assert!(
            !result.definitions.is_empty(),
            "Should find definitions in definitions.py"
        );

        // Count by type
        let counts = result.count_definitions_by_type();
        println!("definitions.py analyzer counts: {counts:?}");

        // Verify all supported definition types are present
        assert!(
            counts.get(&PythonDefinitionType::Class).unwrap_or(&0) >= &4,
            "Should find at least 4 classes"
        );
        assert!(
            counts
                .get(&PythonDefinitionType::DecoratedClass)
                .unwrap_or(&0)
                >= &1,
            "Should find at least 1 decorated class"
        );
        assert!(
            counts.get(&PythonDefinitionType::Function).unwrap_or(&0) >= &5,
            "Should find at least 5 functions"
        );
        assert!(
            counts
                .get(&PythonDefinitionType::DecoratedFunction)
                .unwrap_or(&0)
                >= &1,
            "Should find at least 1 decorated function"
        );
        assert!(
            counts
                .get(&PythonDefinitionType::AsyncFunction)
                .unwrap_or(&0)
                >= &2,
            "Should find at least 2 async functions"
        );
        assert!(
            counts
                .get(&PythonDefinitionType::DecoratedAsyncFunction)
                .unwrap_or(&0)
                >= &1,
            "Should find at least 1 decorated async function"
        );
        assert!(
            counts.get(&PythonDefinitionType::Method).unwrap_or(&0) >= &2,
            "Should find at least 2 methods"
        );
        assert!(
            counts.get(&PythonDefinitionType::AsyncMethod).unwrap_or(&0) >= &1,
            "Should find at least 1 async method"
        );
        assert!(
            counts
                .get(&PythonDefinitionType::DecoratedMethod)
                .unwrap_or(&0)
                >= &1,
            "Should find at least 1 decorated method"
        );
        assert!(
            counts
                .get(&PythonDefinitionType::DecoratedAsyncMethod)
                .unwrap_or(&0)
                >= &1,
            "Should find at least 1 decorated async method"
        );
        assert!(
            counts.get(&PythonDefinitionType::Lambda).unwrap_or(&0) >= &4,
            "Should find at least 4 lambdas"
        );

        // Test specific definitions we expect
        let names = result.definition_names();
        let expected_definitions = [
            "simple_function",
            "generator_function",
            "decorated_function",
            "async_function",
            "async_generator_function",
            "decorated_async_function",
            "module_lambda",
            "outer_function",
            "inner_function",
            "inner_lambda",
            "SimpleClass",
            "DecoratedClass",
            "ClassWithMethods",
            "method",
            "self.attr_lambda",
            "async_method",
            "nested_method",
            "inner_method",
            "class_method",
            "async_class_method",
            "lambda_method",
            "OuterClass",
            "InnerClass",
        ];

        for expected_def in &expected_definitions {
            assert!(
                names.contains(expected_def),
                "Should find definition: {expected_def}"
            );
        }

        // Test FQN functionality
        let definitions_with_fqn = result.definitions_with_fqn();
        assert!(
            !definitions_with_fqn.is_empty(),
            "Should have definitions with FQNs"
        );

        let fqn_strings = result.python_definition_fqn_strings();
        assert!(!fqn_strings.is_empty(), "Should have FQN strings");

        // Verify we have good representation of each definition type
        let class_defs = result.definitions_of_type(&PythonDefinitionType::Class);
        let decorated_class_defs =
            result.definitions_of_type(&PythonDefinitionType::DecoratedClass);
        let function_defs = result.definitions_of_type(&PythonDefinitionType::Function);
        let decorated_function_defs =
            result.definitions_of_type(&PythonDefinitionType::DecoratedFunction);
        let async_function_defs = result.definitions_of_type(&PythonDefinitionType::AsyncFunction);
        let decorated_async_function_defs =
            result.definitions_of_type(&PythonDefinitionType::DecoratedAsyncFunction);
        let method_defs = result.definitions_of_type(&PythonDefinitionType::Method);
        let async_method_defs = result.definitions_of_type(&PythonDefinitionType::AsyncMethod);
        let decorated_method_defs =
            result.definitions_of_type(&PythonDefinitionType::DecoratedMethod);
        let decorated_async_method_defs =
            result.definitions_of_type(&PythonDefinitionType::DecoratedAsyncMethod);
        let lambda_defs = result.definitions_of_type(&PythonDefinitionType::Lambda);

        assert!(!class_defs.is_empty(), "Should find class definitions");
        assert!(
            !decorated_class_defs.is_empty(),
            "Should find decorated class definitions"
        );
        assert!(
            !function_defs.is_empty(),
            "Should find function definitions"
        );
        assert!(
            !decorated_function_defs.is_empty(),
            "Should find decorated function definitions"
        );
        assert!(
            !async_function_defs.is_empty(),
            "Should find async function definitions"
        );
        assert!(
            !decorated_async_function_defs.is_empty(),
            "Should find decorated async function definitions"
        );
        assert!(!method_defs.is_empty(), "Should find method definitions");
        assert!(
            !async_method_defs.is_empty(),
            "Should find async method definitions"
        );
        assert!(
            !decorated_method_defs.is_empty(),
            "Should find decorated method definitions"
        );
        assert!(
            !decorated_async_method_defs.is_empty(),
            "Should find decorated async method definitions"
        );
        assert!(!lambda_defs.is_empty(), "Should find lambda definitions");

        Ok(())
    }

    #[test]
    fn test_analyzer_with_comprehensive_imports_fixture() -> crate::Result<()> {
        let analyzer = PythonAnalyzer::new();
        let fixture_path = "src/python/fixtures/imports.py";
        let python_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read imports.py fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Python);
        let parse_result = parser.parse(&python_code, Some(fixture_path))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Python);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Verify we found imports
        assert!(
            !result.imports.is_empty(),
            "Should find imports in imports.py"
        );

        // Count by type
        let counts = result.count_imports_by_type();
        println!("imports.py analyzer counts: {counts:?}");

        // Verify all supported definition types are present
        assert!(
            counts.get(&PythonImportType::Import).unwrap_or(&0) >= &3,
            "Should find at least 3 regular imports"
        );
        assert!(
            counts.get(&PythonImportType::AliasedImport).unwrap_or(&0) >= &3,
            "Should find at least 3 aliased imports"
        );
        assert!(
            counts.get(&PythonImportType::FromImport).unwrap_or(&0) >= &4,
            "Should find at least 4 from imports"
        );
        assert!(
            counts
                .get(&PythonImportType::AliasedFromImport)
                .unwrap_or(&0)
                >= &4,
            "Should find at least 4 aliased from imports"
        );
        assert!(
            counts.get(&PythonImportType::WildcardImport).unwrap_or(&0) >= &1,
            "Should find at least 1 wildcard import"
        );
        assert!(
            counts.get(&PythonImportType::RelativeImport).unwrap_or(&0) >= &3,
            "Should find at least 3 relative imports"
        );
        assert!(
            counts
                .get(&PythonImportType::AliasedRelativeImport)
                .unwrap_or(&0)
                >= &3,
            "Should find at least 3 aliased relative imports"
        );
        assert!(
            counts
                .get(&PythonImportType::RelativeWildcardImport)
                .unwrap_or(&0)
                >= &1,
            "Should find at least 1 relative wildcard import"
        );
        assert!(
            counts.get(&PythonImportType::FutureImport).unwrap_or(&0) >= &3,
            "Should find at least 3 future imports"
        );
        assert!(
            counts
                .get(&PythonImportType::AliasedFutureImport)
                .unwrap_or(&0)
                >= &3,
            "Should find at least 3 aliased future imports"
        );

        Ok(())
    }
}

``````

------ kotlin/analyzer.rs ------
``````
use crate::{
    AnalysisResult, Analyzer, ParseResult, Result,
    kotlin::{
        definitions::find_definitions,
        fqn::{build_fqn_and_node_indices, kotlin_fqn_to_string},
        imports::{KotlinImportType, find_imports},
        types::{KotlinDefinitionType, KotlinFqn},
    },
    rules::MatchWithNodes,
};

pub type KotlinAnalyzer = Analyzer<KotlinFqn, KotlinDefinitionType, KotlinImportType>;
pub type KotlinAnalyzerResult = AnalysisResult<KotlinFqn, KotlinDefinitionType, KotlinImportType>;

impl KotlinAnalyzer {
    pub fn analyze(
        &self,
        matches: &[MatchWithNodes],
        parser_result: &ParseResult,
    ) -> Result<KotlinAnalyzerResult> {
        let node_fqn_map = build_fqn_and_node_indices(&parser_result.ast);
        let definitions = find_definitions(matches, &node_fqn_map);
        let imports = find_imports(matches);

        Ok(KotlinAnalyzerResult::new(definitions, imports))
    }
}

impl KotlinAnalyzerResult {
    pub fn kotlin_definition_fqn_strings(&self) -> Vec<String> {
        self.definition_fqn_strings(kotlin_fqn_to_string)
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        DefinitionLookup, LanguageParser, RuleManager, SupportedLanguage, imports::ImportLookup,
        parser::GenericParser, rules::run_rules,
    };

    use super::*;

    #[test]
    fn test_definition_grouping_and_filtering() {
        let analyzer = KotlinAnalyzer::new();
        let fixture_path = "src/kotlin/fixtures/ComprehensiveKotlinDefinitions.kt";
        let kotlin_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read ComprehensiveKotlinDefinitions.kt fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(&kotlin_code, Some(fixture_path)).unwrap();

        let rule_manager = RuleManager::new(SupportedLanguage::Kotlin);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        let result = analyzer.analyze(&matches, &parse_result).unwrap();

        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::Class)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::DataClass)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::ValueClass)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::Function)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::Property)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::Constructor)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::CompanionObject)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::Object)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::EnumEntry)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::CompanionObject)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::Object)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::EnumEntry)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::Interface)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::Enum)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::AnnotationClass)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&KotlinDefinitionType::Lambda)
                .is_empty()
        );

        assert!(!result.imports_of_type(&KotlinImportType::Import).is_empty());
        assert!(
            !result
                .imports_of_type(&KotlinImportType::WildcardImport)
                .is_empty()
        );

        assert!(
            !result
                .imports_of_type(&KotlinImportType::AliasedImport)
                .is_empty()
        );
    }

    #[test]
    fn test_comprehensive_definitions_fixture() {
        let analyzer = KotlinAnalyzer::new();
        let fixture_path = "src/kotlin/fixtures/ComprehensiveKotlinDefinitions.kt";
        let kotlin_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read ComprehensiveKotlinDefinitions.kt fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(&kotlin_code, Some(fixture_path)).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Kotlin);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        let result = analyzer.analyze(&matches, &parse_result).unwrap();

        println!(
            "ComprehensiveKotlinDefinitions.kt analyzer definition counts: {:?}",
            result.count_definitions_by_type()
        );

        println!(
            "ComprehensiveKotlinDefinitions.kt analyzer import counts: {:?}",
            result.count_imports_by_type()
        );

        validate_import_exists(
            &result,
            "java.annotation.AnnotationTarget",
            KotlinImportType::Import,
        );
        validate_import_exists(&result, "java.time", KotlinImportType::WildcardImport);
        validate_import_exists(&result, "java.log", KotlinImportType::AliasedImport);

        validate_definition_exists(&result, "Disposable", KotlinDefinitionType::AnnotationClass);

        validate_definition_exists(&result, "Time", KotlinDefinitionType::Object);
        validate_definition_exists(&result, "utcClock", KotlinDefinitionType::Property);

        validate_definition_exists(&result, "ProjectId", KotlinDefinitionType::ValueClass);
        validate_definition_exists(&result, "id", KotlinDefinitionType::Property);

        validate_definition_exists(&result, "Project", KotlinDefinitionType::DataClass);
        validate_definition_exists(&result, "absolutePath", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "name", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "default", KotlinDefinitionType::Function);
        validate_definition_exists(&result, "display", KotlinDefinitionType::Function);

        validate_definition_exists(&result, "BASE_URL", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "urlAndPort", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "httpClient", KotlinDefinitionType::Property);

        validate_definition_exists(&result, "AccessResult", KotlinDefinitionType::Enum);
        validate_definition_exists(&result, "message", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "UNKNOWN_PROJECT", KotlinDefinitionType::EnumEntry);
        validate_definition_exists(&result, "ACCESS_EXPIRED", KotlinDefinitionType::EnumEntry);
        validate_definition_exists(&result, "ACCESS_OK", KotlinDefinitionType::EnumEntry);

        validate_definition_exists(
            &result,
            "IProjectAccessService",
            KotlinDefinitionType::Interface,
        );
        validate_definition_exists(&result, "ProjectAccessService", KotlinDefinitionType::Class);
        validate_definition_exists(&result, "logger", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "clock", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "validateAccess", KotlinDefinitionType::Function);
        validate_definition_exists(&result, "body", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "revokeAccess", KotlinDefinitionType::Function);

        validate_definition_exists_with_count(
            &result,
            "project",
            KotlinDefinitionType::Property,
            2,
        );

        validate_definition_exists_with_count(
            &result,
            "requestUrl",
            KotlinDefinitionType::Property,
            2,
        );

        validate_definition_exists_with_count(
            &result,
            "<init>",
            KotlinDefinitionType::Constructor,
            5,
        );
        validate_definition_exists_with_count(
            &result,
            "Companion",
            KotlinDefinitionType::CompanionObject,
            2,
        );

        validate_definition_exists(&result, "printUrlAndPort", KotlinDefinitionType::Lambda);
        validate_definition_exists(&result, "main", KotlinDefinitionType::Function);
        validate_definition_exists(&result, "url", KotlinDefinitionType::Property);
        validate_definition_exists(&result, "port", KotlinDefinitionType::Property);
    }

    fn validate_import_exists(
        result: &KotlinAnalyzerResult,
        name: &str,
        expected_type: KotlinImportType,
    ) {
        let imports = result.imports_of_type(&expected_type);

        assert!(!imports.is_empty(), "Should find {name} import");
        let matching_imports: Vec<_> = imports
            .iter()
            .filter(|import| import.import_type == expected_type)
            .collect();

        assert!(
            !matching_imports.is_empty(),
            "Import type mismatch for {}, expected {:?}, but found types: {:?}",
            name,
            expected_type,
            imports
                .iter()
                .map(|import| import.import_type)
                .collect::<Vec<_>>()
        );
    }

    fn validate_definition_exists(
        result: &KotlinAnalyzerResult,
        name: &str,
        expected_type: KotlinDefinitionType,
    ) {
        let defs = result.definitions_by_name(name);

        assert!(!defs.is_empty(), "Should find {name} definition");
        assert!(
            defs[0].definition_type == expected_type,
            "Definition type mismatch for {}, expected {:?}, got {:?}",
            name,
            expected_type,
            defs[0].definition_type
        );
        assert_eq!(defs.len(), 1, "Should find exactly 1 {name} definition");
    }

    fn validate_definition_exists_with_count(
        result: &KotlinAnalyzerResult,
        name: &str,
        expected_type: KotlinDefinitionType,
        expected_count: usize,
    ) {
        let defs = result.definitions_by_name(name);

        assert!(!defs.is_empty(), "Should find {name} definition");
        assert!(
            defs[0].definition_type == expected_type,
            "Definition type mismatch for {}, expected {:?}, got {:?}",
            name,
            expected_type,
            defs[0].definition_type
        );
        assert_eq!(
            defs.len(),
            expected_count,
            "Should find exactly {expected_count} {name} definitions"
        );
    }
}

``````

------ csharp/analyzer.rs ------
``````
use crate::ParseResult;
use crate::analyzer::{AnalysisResult, Analyzer};
use crate::csharp::definitions::{CSharpDefinitionType, find_definitions};
use crate::csharp::fqn::{CSharpFqn, build_fqn_index};
use crate::rules::MatchWithNodes;

/// Type alias for CSharp-specific analyzer
pub type CSharpAnalyzer = Analyzer<CSharpFqn, CSharpDefinitionType>;

/// Type alias for CSharp-specific analysis result
pub type CSharpAnalysisResult = AnalysisResult<CSharpFqn, CSharpDefinitionType>;

impl CSharpAnalyzer {
    /// Analyze CSharp code and extract definitions with FQN computation
    pub fn analyze(
        &self,
        matches: &[MatchWithNodes],
        parser_result: &ParseResult,
    ) -> crate::Result<CSharpAnalysisResult> {
        let fqn_index = build_fqn_index(&parser_result.ast);
        let definitions = find_definitions(matches, &fqn_index);
        let imports = Vec::new();

        Ok(CSharpAnalysisResult::new(definitions, imports))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        DefinitionLookup, LanguageParser, RuleManager, SupportedLanguage,
        csharp::analyzer::CSharpAnalyzer, parser::GenericParser, rules::run_rules,
    };

    use super::*;

    #[test]
    fn test_comprehensive_definitions_fixture() {
        let analyzer = CSharpAnalyzer::new();
        let fixture_path = "src/csharp/fixtures/ComprehensiveCSharp.cs";
        let csharp_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read ComprehensiveCSharp.cs fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::CSharp);
        let parse_result = parser.parse(&csharp_code, Some(fixture_path)).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::CSharp);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        let result = analyzer.analyze(&matches, &parse_result).unwrap();

        // Ensure all definitions have an FQN.
        let definitions_without_fqn: Vec<_> = result
            .definitions
            .iter()
            .filter(|d| d.fqn.is_none())
            .collect();
        assert!(
            definitions_without_fqn.is_empty(),
            "Found definitions without FQN: {definitions_without_fqn:?}"
        );

        println!(
            "ComprehensiveCSharp.cs analyzer counts: {:?}",
            result.count_definitions_by_type()
        );

        // Test that all major definition types are found
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::Class)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::Interface)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::Struct)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::Enum)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::Record)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::Property)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::InstanceMethod)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::Constructor)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::Operator)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::Indexer)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::Event)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::Field)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::AnonymousType)
                .is_empty()
        );
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::ExtensionMethod)
                .is_empty()
        );

        // Validate interfaces with different features
        validate_definition_exists(&result, "IBasicInterface", CSharpDefinitionType::Interface);
        validate_definition_exists(
            &result,
            "IGenericInterface",
            CSharpDefinitionType::Interface,
        );
        validate_definition_exists(&result, "IModernInterface", CSharpDefinitionType::Interface);
        validate_definition_exists(&result, "INestedInterface", CSharpDefinitionType::Interface);

        // Validate enums (simple, flags, and nested)
        validate_definition_exists(&result, "SimpleEnum", CSharpDefinitionType::Enum);
        validate_definition_exists(&result, "FlagsEnum", CSharpDefinitionType::Enum);
        validate_definition_exists(&result, "NestedEnum", CSharpDefinitionType::Enum);

        // Validate structs (simple, record, readonly, ref, and nested)
        validate_definition_exists(&result, "SimpleStruct", CSharpDefinitionType::Struct);
        validate_definition_exists(&result, "ImmutablePoint", CSharpDefinitionType::Struct);
        validate_definition_exists(&result, "SpanWrapper", CSharpDefinitionType::Struct);
        validate_definition_exists(&result, "NestedStruct", CSharpDefinitionType::Struct);

        // Validate records (basic, positional, with inheritance, and custom equality)
        validate_definition_exists(&result, "Person", CSharpDefinitionType::Record);
        validate_definition_exists(&result, "Employee", CSharpDefinitionType::Record);
        validate_definition_exists(&result, "Point", CSharpDefinitionType::Record);
        validate_definition_exists(&result, "CustomRecord", CSharpDefinitionType::Record);

        // Validate classes (attribute, abstract, sealed, generic, partial, static, nested, and specialized)
        validate_definition_exists(&result, "CustomAttribute", CSharpDefinitionType::Class);
        validate_definition_exists(&result, "AbstractBase", CSharpDefinitionType::Class);
        validate_definition_exists(&result, "SealedClass", CSharpDefinitionType::Class);
        validate_definition_exists(&result, "GenericClass", CSharpDefinitionType::Class);
        validate_definition_exists(&result, "PartialClass", CSharpDefinitionType::Class);
        validate_definition_exists(&result, "FeatureDemonstration", CSharpDefinitionType::Class);
        validate_definition_exists(&result, "NestedClass", CSharpDefinitionType::Class);
        validate_definition_exists(&result, "LambdaExamples", CSharpDefinitionType::Class);
        validate_definition_exists(&result, "ExceptionExamples", CSharpDefinitionType::Class);
        validate_definition_exists(&result, "CustomException", CSharpDefinitionType::Class);
        validate_definition_exists(&result, "LinqExamples", CSharpDefinitionType::Class);
        validate_definition_exists(&result, "UnsafeExamples", CSharpDefinitionType::Class);
        validate_definition_exists(&result, "PreprocessorExamples", CSharpDefinitionType::Class);
        validate_definition_exists(&result, "Program", CSharpDefinitionType::Class);
        validate_definition_exists(&result, "FileLocalClass", CSharpDefinitionType::Class);

        // Validate properties (auto, init-only, required, computed, mixed access, static, abstract)
        validate_definition_exists(&result, "AutoProperty", CSharpDefinitionType::Property);
        validate_definition_exists(&result, "InitOnlyProperty", CSharpDefinitionType::Property);
        validate_definition_exists(&result, "RequiredProperty", CSharpDefinitionType::Property);
        validate_definition_exists(
            &result,
            "PropertyWithBackingField",
            CSharpDefinitionType::Property,
        );
        validate_definition_exists(&result, "ComputedProperty", CSharpDefinitionType::Property);
        validate_definition_exists(
            &result,
            "MixedAccessProperty",
            CSharpDefinitionType::Property,
        );
        validate_definition_exists(&result, "StaticProperty", CSharpDefinitionType::Property);
        validate_definition_exists(&result, "AbstractProperty", CSharpDefinitionType::Property);

        // Validate instance methods (interface implementations, overrides, async, generic, expression-bodied)
        validate_definition_exists(
            &result,
            "AbstractMethod",
            CSharpDefinitionType::InstanceMethod,
        );
        validate_definition_exists(&result, "Method", CSharpDefinitionType::InstanceMethod);
        validate_definition_exists(&result, "GetValue", CSharpDefinitionType::InstanceMethod);
        validate_definition_exists(&result, "SetValue", CSharpDefinitionType::InstanceMethod);
        validate_definition_exists(&result, "AsyncMethod", CSharpDefinitionType::InstanceMethod);
        validate_definition_exists(
            &result,
            "ExpressionBodiedMethod",
            CSharpDefinitionType::InstanceMethod,
        );
        validate_definition_exists(
            &result,
            "ParameterModifiers",
            CSharpDefinitionType::InstanceMethod,
        );
        validate_definition_exists(
            &result,
            "PatternMatchingExamples",
            CSharpDefinitionType::InstanceMethod,
        );

        // Validate operator and indexer definitions
        validate_definition_exists(&result, "operator+", CSharpDefinitionType::Operator);
        validate_definition_exists(&result, "indexer", CSharpDefinitionType::Indexer);

        // Validate event and field definitions
        validate_definition_exists(&result, "Event", CSharpDefinitionType::Event);
        validate_definition_exists(&result, "_backingField", CSharpDefinitionType::Field);

        // Validate anonymous type definitions
        validate_definition_exists(&result, "anonymous", CSharpDefinitionType::AnonymousType);

        // Validate static methods (entry points and utility methods)
        validate_definition_exists(&result, "Main", CSharpDefinitionType::StaticMethod);
        validate_definition_exists(&result, "MainAsync", CSharpDefinitionType::StaticMethod);
        validate_definition_exists(
            &result,
            "ExtensionMethod",
            CSharpDefinitionType::ExtensionMethod,
        );
        validate_definition_exists(
            &result,
            "StaticAbstractMethod",
            CSharpDefinitionType::StaticMethod,
        );

        // Validate constructors are found across different classes
        let constructors = result.definitions_of_type(&CSharpDefinitionType::Constructor);
        assert!(
            constructors.len() > 3,
            "Should find multiple constructors, found {}",
            constructors.len()
        );

        // Validate nested and file-local definitions
        validate_definition_exists(
            &result,
            "NestedMethod",
            CSharpDefinitionType::InstanceMethod,
        );
        validate_definition_exists(
            &result,
            "NestedInterfaceMethod",
            CSharpDefinitionType::InstanceMethod,
        );
        validate_definition_exists(
            &result,
            "FileLocalMethod",
            CSharpDefinitionType::InstanceMethod,
        );

        // Validate lambda definitions
        validate_definition_exists(&result, "square", CSharpDefinitionType::Lambda);
        validate_definition_exists(&result, "print", CSharpDefinitionType::Lambda);
        validate_definition_exists(&result, "add", CSharpDefinitionType::Lambda);

        // Validate that we found the finalizer/destructor
        assert!(
            !result
                .definitions_of_type(&CSharpDefinitionType::Finalizer)
                .is_empty()
        );
    }

    #[test]
    fn test_definition_grouping_and_filtering() {
        let analyzer = CSharpAnalyzer::new();
        let fixture_path = "src/csharp/fixtures/ComprehensiveCSharp.cs";
        let csharp_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read ComprehensiveCSharp.cs fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::CSharp);
        let parse_result = parser.parse(&csharp_code, Some(fixture_path)).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::CSharp);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        let result = analyzer.analyze(&matches, &parse_result).unwrap();

        // Test that all definitions have an FQN, which is critical for references.
        let definitions_without_fqn: Vec<_> = result
            .definitions
            .iter()
            .filter(|d| d.fqn.is_none())
            .collect();
        assert!(
            definitions_without_fqn.is_empty(),
            "Found definitions without FQN: {definitions_without_fqn:?}"
        );

        // Test that we can filter definitions by type and they're not empty
        for definition_type in [
            CSharpDefinitionType::Class,
            CSharpDefinitionType::Interface,
            CSharpDefinitionType::Struct,
            CSharpDefinitionType::Enum,
            CSharpDefinitionType::Record,
            CSharpDefinitionType::Property,
            CSharpDefinitionType::InstanceMethod,
            CSharpDefinitionType::Constructor,
            CSharpDefinitionType::Operator,
            CSharpDefinitionType::Indexer,
            CSharpDefinitionType::Event,
            CSharpDefinitionType::Field,
            CSharpDefinitionType::AnonymousType,
            CSharpDefinitionType::ExtensionMethod,
        ] {
            let defs = result.definitions_of_type(&definition_type);
            assert!(
                !defs.is_empty(),
                "Should find {definition_type:?} definitions"
            );
        }

        // Test count_definitions_by_type returns reasonable counts
        let counts = result.count_definitions_by_type();
        assert!(
            counts.get(&CSharpDefinitionType::Class).unwrap_or(&0) > &10,
            "Should find multiple classes"
        );
        assert!(
            counts
                .get(&CSharpDefinitionType::InstanceMethod)
                .unwrap_or(&0)
                > &20,
            "Should find multiple instance methods"
        );
        assert!(
            counts.get(&CSharpDefinitionType::Property).unwrap_or(&0) > &10,
            "Should find multiple properties"
        );
    }

    fn validate_definition_exists(
        result: &CSharpAnalysisResult,
        name: &str,
        expected_type: CSharpDefinitionType,
    ) {
        let defs = result.definitions_by_name(name);

        assert!(
            !defs.is_empty(),
            "Should find definition with name '{name}'"
        );

        let matching_defs: Vec<_> = defs
            .iter()
            .filter(|d| d.definition_type == expected_type)
            .collect();

        assert!(
            !matching_defs.is_empty(),
            "Should find '{}' with type {:?}, found types for this name: {:?}",
            name,
            expected_type,
            defs.iter().map(|d| d.definition_type).collect::<Vec<_>>()
        );

        for def in matching_defs {
            assert!(
                def.fqn.is_some(),
                "Definition '{name}' ({expected_type:?}) should have an FQN but doesn't: {def:?}"
            );
        }
    }
}

``````

------ typescript/types.rs ------
``````
use std::collections::HashMap;
use std::sync::Arc;

use ast_grep_core::Node;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_language::SupportLang;

use crate::definitions::DefinitionInfo;
use crate::fqn::{FQNPart, Fqn};
use crate::imports::ImportTypeInfo;
use crate::imports::ImportedSymbolInfo;
use crate::utils::Range;

// typescript/fqn.rs

pub type TypeScriptNodeFqnMap<'a> =
    HashMap<Range, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<FQNPart>>)>;

// typescript/definitions.rs
pub type TypeScriptDefinitionInfo = DefinitionInfo<TypeScriptDefinitionType, Fqn<FQNPart>>;

/// Type-safe constants for capture variable names used in JS rule definitions
pub mod ts_definition_meta_vars {
    pub const CLASS_DEF_NAME: &str = "CLASS_DEF_NAME";
    pub const CLASS_EXPR_NAME: &str = "CLASS_EXPR_NAME";
    pub const CLASS_EXPR_BODY: &str = "CLASS_EXPR_BODY";
    pub const METHOD_DEF_NAME: &str = "METHOD_DEF_NAME";
    pub const FUNCTION_DEF_NAME: &str = "FUNCTION_DEF_NAME";
    pub const NAMED_ARROW_FUNC_DEF_NAME: &str = "NAMED_ARROW_FUNC_DEF_NAME";
    pub const NAMED_ARROW_FUNC_BODY: &str = "NAMED_ARROW_FUNC_BODY";
    pub const NAMED_FUNC_EXP_NAME: &str = "NAMED_FUNC_EXP_NAME";
    pub const NAMED_FUNC_EXP_BODY: &str = "NAMED_FUNC_EXP_BODY";
    pub const NAMED_GENERATOR_FUNC_DEF_NAME: &str = "NAMED_GENERATOR_FUNC_DEF_NAME";
    pub const NAMED_GENERATOR_FUNC_BODY: &str = "NAMED_GENERATOR_FUNC_BODY";
    pub const NAMED_CALL_EXP_NAME: &str = "NAMED_CALL_EXP_NAME";
    pub const NAMED_CALL_EXP_BODY: &str = "NAMED_CALL_EXP_BODY";
    pub const INTERFACE_DEF_NAME: &str = "INTERFACE_DEF_NAME";
    pub const NAMESPACE_DEF_NAME: &str = "NAMESPACE_DEF_NAME";
    pub const TYPE_DEF_NAME: &str = "TYPE_DEF_NAME";
    pub const ENUM_DEF_NAME: &str = "ENUM_DEF_NAME";
}

/// Types of definitions that can be found in TS/JS code
#[derive(Debug, Clone, PartialEq, Eq, Hash, Copy)]
pub enum TypeScriptDefinitionType {
    Class,
    NamedClassExpression,
    Method,
    Function,
    NamedFunctionExpression,
    NamedArrowFunction,
    NamedGeneratorFunctionExpression,
    NamedCallExpression,
    Interface,
    Namespace,
    Type,
    Enum,
}

impl TypeScriptDefinitionType {
    pub fn as_str(&self) -> &'static str {
        match self {
            TypeScriptDefinitionType::Class => "Class",
            TypeScriptDefinitionType::NamedClassExpression => "NamedClassExpression",
            TypeScriptDefinitionType::Method => "Method",
            TypeScriptDefinitionType::Function => "Function",
            TypeScriptDefinitionType::NamedArrowFunction => "NamedArrowFunction",
            TypeScriptDefinitionType::NamedFunctionExpression => "NamedFunctionExpression",
            TypeScriptDefinitionType::NamedGeneratorFunctionExpression => {
                "NamedGeneratorFunctionExpression"
            }
            TypeScriptDefinitionType::NamedCallExpression => "NamedCallExpression",
            TypeScriptDefinitionType::Interface => "Interface",
            TypeScriptDefinitionType::Namespace => "Namespace",
            TypeScriptDefinitionType::Type => "Type",
            TypeScriptDefinitionType::Enum => "Enum",
        }
    }

    pub fn as_env_var(&self) -> &'static str {
        match &self {
            TypeScriptDefinitionType::Class => ts_definition_meta_vars::CLASS_DEF_NAME,
            TypeScriptDefinitionType::NamedClassExpression => {
                ts_definition_meta_vars::CLASS_EXPR_NAME
            }
            TypeScriptDefinitionType::Method => ts_definition_meta_vars::METHOD_DEF_NAME,
            TypeScriptDefinitionType::Function => ts_definition_meta_vars::FUNCTION_DEF_NAME,
            TypeScriptDefinitionType::NamedArrowFunction => {
                ts_definition_meta_vars::NAMED_ARROW_FUNC_DEF_NAME
            }
            TypeScriptDefinitionType::NamedFunctionExpression => {
                ts_definition_meta_vars::NAMED_FUNC_EXP_NAME
            }
            TypeScriptDefinitionType::NamedGeneratorFunctionExpression => {
                ts_definition_meta_vars::NAMED_GENERATOR_FUNC_DEF_NAME
            }
            TypeScriptDefinitionType::NamedCallExpression => {
                ts_definition_meta_vars::NAMED_CALL_EXP_NAME
            }
            TypeScriptDefinitionType::Interface => ts_definition_meta_vars::INTERFACE_DEF_NAME,
            TypeScriptDefinitionType::Namespace => ts_definition_meta_vars::NAMESPACE_DEF_NAME,
            TypeScriptDefinitionType::Type => ts_definition_meta_vars::TYPE_DEF_NAME,
            TypeScriptDefinitionType::Enum => ts_definition_meta_vars::ENUM_DEF_NAME,
        }
    }

    pub fn from_node_kind(node_kind: &str) -> Option<TypeScriptDefinitionType> {
        match node_kind {
            "class" => Some(TypeScriptDefinitionType::NamedClassExpression),
            "class_declaration" => Some(TypeScriptDefinitionType::Class),
            "method_definition" => Some(TypeScriptDefinitionType::Method),
            "function_declaration" => Some(TypeScriptDefinitionType::Function),
            "generator_function_declaration" => Some(TypeScriptDefinitionType::Function),
            "arrow_function" => Some(TypeScriptDefinitionType::NamedArrowFunction),
            "function_expression" => Some(TypeScriptDefinitionType::NamedFunctionExpression),
            "generator_function" => {
                Some(TypeScriptDefinitionType::NamedGeneratorFunctionExpression)
            }
            "call_expression" => Some(TypeScriptDefinitionType::NamedCallExpression),
            "interface_declaration" => Some(TypeScriptDefinitionType::Interface),
            "type_alias_declaration" => Some(TypeScriptDefinitionType::Type),
            "internal_module" => Some(TypeScriptDefinitionType::Namespace),
            "enum_declaration" => Some(TypeScriptDefinitionType::Enum),
            _ => None,
        }
    }
}

// Import types

/// Represents a TypeScript/JS import found in the code
pub type TypeScriptImportedSymbolInfo = ImportedSymbolInfo<TypeScriptImportType, Fqn<FQNPart>>;

/// Types of imported symbols that can be found in TypeScript/JavaScript code
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum TypeScriptImportType {
    DefaultImport,               // import React from 'react'
    NamedImport,                 // import { useState } from 'react'
    AliasedImport,               // import { Component as ReactComponent } from 'react'
    SvaRequireOrImport, // const VAR_NAME = opt<await> either(require('SOURCE'), import('SOURCE'))
    DestructuredImportOrRequire, // const { readFile } = opt<await> either(require('fs'), import('fs'))
    AliasedImportOrRequire, // const { readFile: fsRead } = opt<await> either(require('fs'), import('fs'))
    SideEffectImport,       // import 'reflect-metadata'
    SideEffectImportOrRequire, // import('reflect-metadata') or require('reflect-metadata')
    ImportAndRequire,       // import express = require('express')
    NamespaceImport,        // import * as React from 'react'
    // TODO: Capture type-information too
    TypeOnlyImport, // import type { FC } from 'react'
                    // ReExport,            // export { Component } from 'react'
}

impl ImportTypeInfo for TypeScriptImportType {
    fn as_str(&self) -> &str {
        match self {
            TypeScriptImportType::DefaultImport => "DefaultImport",
            TypeScriptImportType::NamedImport => "NamedImport",
            TypeScriptImportType::AliasedImport => "AliasedImport",
            TypeScriptImportType::ImportAndRequire => "ImportAndRequire",
            TypeScriptImportType::NamespaceImport => "NamespaceImport",
            TypeScriptImportType::SideEffectImport => "SideEffectImport",
            TypeScriptImportType::TypeOnlyImport => "TypeOnlyImport",
            TypeScriptImportType::SvaRequireOrImport => "SvaRequireOrImport",
            TypeScriptImportType::SideEffectImportOrRequire => "SideEffectImportOrRequire",
            TypeScriptImportType::DestructuredImportOrRequire => "DestructuredImportOrRequire",
            TypeScriptImportType::AliasedImportOrRequire => "AliasedImportOrRequire",
            // TypeScriptImportType::ReExport => "ReExport",
        }
    }
}

/// Type-safe constants for capture variable names used in the TypeScript import rules
pub mod ts_import_meta_vars {
    // Default imports: import React from 'react'
    pub const DEFAULT_IMPORT_NAME: &str = "DEFAULT_IMPORT_NAME";
    pub const DEFAULT_IMPORT_SOURCE: &str = "DEFAULT_IMPORT_SOURCE";

    // Named imports: import { useState } from 'react'
    pub const NAMED_IMPORT_NAME: &str = "NAMED_IMPORT_NAME";
    pub const NAMED_IMPORT_SOURCE: &str = "NAMED_IMPORT_SOURCE";

    // Aliased imports: import { Component as ReactComponent } from 'react'
    pub const ALIASED_IMPORT_ORIGINAL: &str = "ALIASED_IMPORT_ORIGINAL";
    pub const ALIASED_IMPORT_ALIAS: &str = "ALIASED_IMPORT_ALIAS";
    pub const ALIASED_IMPORT_SOURCE: &str = "ALIASED_IMPORT_SOURCE";

    // Require Or Import imports: const VAR_NAME = opt<await> either(require('SOURCE'), import('SOURCE'))
    pub const SVA_REQUIRE_OR_IMPORT_NAME: &str = "SVA_REQUIRE_OR_IMPORT_NAME";
    pub const SVA_REQUIRE_OR_IMPORT_SOURCE: &str = "SVA_REQUIRE_OR_IMPORT_SOURCE";

    // Destructured require: const { readFile } = opt<await> either(require('fs'), import('fs'))
    pub const DESTRUCTURED_REQUIRE_OR_IMPORT_NAME: &str = "DESTRUCTURED_REQUIRE_OR_IMPORT_NAME";
    pub const DESTRUCTURED_REQUIRE_OR_IMPORT_SOURCE: &str = "DESTRUCTURED_REQUIRE_OR_IMPORT_SOURCE";

    // Aliased require: const { readFile: fsRead } = opt<await> either(require('fs'), import('fs'))
    pub const ALIASED_REQUIRE_OR_IMPORT_NAME: &str = "ALIASED_REQUIRE_OR_IMPORT_NAME";
    pub const ALIASED_REQUIRE_OR_IMPORT_ALIAS: &str = "ALIASED_REQUIRE_OR_IMPORT_ALIAS";
    pub const ALIASED_REQUIRE_OR_IMPORT_SOURCE: &str = "ALIASED_REQUIRE_OR_IMPORT_SOURCE";

    // Namespace imports: import * as React from 'react'
    pub const NAMESPACE_IMPORT_NAME: &str = "NAMESPACE_IMPORT_NAME";
    pub const NAMESPACE_IMPORT_SOURCE: &str = "NAMESPACE_IMPORT_SOURCE";

    // Import-require: import express = require('express')
    pub const IMPORT_AND_REQUIRE_NAME: &str = "IMPORT_AND_REQUIRE_NAME";
    pub const IMPORT_AND_REQUIRE_SOURCE: &str = "IMPORT_AND_REQUIRE_SOURCE";

    // Side effect imports: import 'reflect-metadata'
    pub const SIDE_EFFECT_IMPORT_SOURCE: &str = "SIDE_EFFECT_IMPORT_SOURCE";

    // Side effect requires: opt<await> either(require('SOURCE'), import('SOURCE'))
    pub const SIDE_EFFECT_IMPORT_OR_REQUIRE_SOURCE: &str = "SIDE_EFFECT_IMPORT_OR_REQUIRE_SOURCE";

    // Type-only imports: import type { FC } from 'react'
    pub const TYPE_ONLY_IMPORT_NAME: &str = "TYPE_ONLY_IMPORT_NAME";
    pub const TYPE_ONLY_IMPORT_SOURCE: &str = "TYPE_ONLY_IMPORT_SOURCE";
}

``````

------ rust/definitions.rs ------
``````
use crate::rust::fqn::find_rust_fqn_for_node;
use crate::rust::rust_ast::RustMatchKind;
use crate::rust::types::{
    RustDefinitionInfo, RustDefinitionType, RustNodeFqnMap,
};
use crate::rules::MatchWithNodes;
use rustc_hash::FxHashMap;

/// Type-safe constants for capture variable names used in the rule definitions
mod meta_vars {
    pub const STRUCT_DEF_NAME: &str = "STRUCT_DEF_NAME";
    pub const ENUM_DEF_NAME: &str = "ENUM_DEF_NAME";
    pub const UNION_DEF_NAME: &str = "UNION_DEF_NAME";
    pub const TRAIT_DEF_NAME: &str = "TRAIT_DEF_NAME";
    pub const FUNCTION_DEF_NAME: &str = "FUNCTION_DEF_NAME";
    pub const CONST_FUNCTION_DEF_NAME: &str = "CONST_FUNCTION_DEF_NAME";
    pub const ASYNC_FUNCTION_DEF_NAME: &str = "ASYNC_FUNCTION_DEF_NAME";
    pub const METHOD_DEF_NAME: &str = "METHOD_DEF_NAME";
    pub const ASYNC_METHOD_DEF_NAME: &str = "ASYNC_METHOD_DEF_NAME";
    pub const CONSTANT_DEF_NAME: &str = "CONSTANT_DEF_NAME";
    pub const STATIC_DEF_NAME: &str = "STATIC_DEF_NAME";
    pub const TYPE_ALIAS_DEF_NAME: &str = "TYPE_ALIAS_DEF_NAME";
    pub const MODULE_DEF_NAME: &str = "MODULE_DEF_NAME";
    pub const MACRO_DEF_NAME: &str = "MACRO_DEF_NAME";
}

/// Configuration for extracting different types of definitions
#[derive(Debug)]
struct DefinitionExtractor {
    definition_type: RustDefinitionType,
    extractor: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<String>,
}

/// Unified entry point for finding definitions with FQN computation
/// This function combines DefinitionExtractor functionality with FQN computation
pub fn find_definitions(
    matches: &[MatchWithNodes],
    node_fqn_map: &RustNodeFqnMap,
) -> Vec<RustDefinitionInfo> {
    let mut definitions = Vec::new();

    for match_item in matches {
        // Only process definition matches
        if RustMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != RustMatchKind::Definition
        {
            continue;
        }

        // Extract definition based on the captured variables
        if let Some(def_info) = extract_definition_info(match_item, node_fqn_map) {
            definitions.push(def_info);
        }
    }

    definitions
}

/// Create the definition extractors configuration
fn create_definition_extractors() -> Vec<DefinitionExtractor> {
    use meta_vars::*;

    vec![
        DefinitionExtractor {
            definition_type: RustDefinitionType::Struct,
            extractor: |env| env.get(STRUCT_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Enum,
            extractor: |env| env.get(ENUM_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Union,
            extractor: |env| env.get(UNION_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Trait,
            extractor: |env| env.get(TRAIT_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Function,
            extractor: |env| env.get(FUNCTION_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::ConstFunction,
            extractor: |env| env.get(CONST_FUNCTION_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::AsyncFunction,
            extractor: |env| env.get(ASYNC_FUNCTION_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Method,
            extractor: |env| env.get(METHOD_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::AsyncMethod,
            extractor: |env| env.get(ASYNC_METHOD_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Constant,
            extractor: |env| env.get(CONSTANT_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Static,
            extractor: |env| env.get(STATIC_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::TypeAlias,
            extractor: |env| env.get(TYPE_ALIAS_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Module,
            extractor: |env| env.get(MODULE_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Macro,
            extractor: |env| env.get(MACRO_DEF_NAME).map(|node| node.text.clone()),
        },
    ]
}

/// Extract definition information from a match
fn extract_definition_info(
    match_item: &MatchWithNodes,
    node_fqn_map: &RustNodeFqnMap,
) -> Option<RustDefinitionInfo> {
    let extractors = create_definition_extractors();
    
    for extractor in extractors {
        if let Some(name) = (extractor.extractor)(&match_item.match_info.meta_var_map) {
            // Get the FQN for this node's range
            let fqn = find_rust_fqn_for_node(&match_item.match_info.range, node_fqn_map)?;

            return Some(RustDefinitionInfo {
                name,
                definition_type: extractor.definition_type,
                fqn: Some(fqn),
                match_info: match_item.match_info.clone(),
            });
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};
    use crate::rust::fqn::build_rust_node_fqn_map;

    #[test]
    fn test_rust_struct_definitions() {
        let rust_code = r#"
pub struct Point {
    x: f64,
    y: f64,
}

struct Rectangle {
    width: f64,
    height: f64,
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parse_result.ast, Some("test.rs"), &rule_manager);
        
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);
        let definitions = find_definitions(&matches, &node_fqn_map);

        assert_eq!(definitions.len(), 2);
        assert_eq!(definitions[0].name, "Point");
        assert_eq!(definitions[0].definition_type, RustDefinitionType::Struct);
        assert_eq!(definitions[1].name, "Rectangle");
        assert_eq!(definitions[1].definition_type, RustDefinitionType::Struct);
    }

    #[test]
    fn test_rust_enum_definitions() {
        let rust_code = r#"
pub enum Color {
    Red,
    Green,
    Blue,
}

enum Status {
    Active,
    Inactive,
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parse_result.ast, Some("test.rs"), &rule_manager);
        
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);
        let definitions = find_definitions(&matches, &node_fqn_map);

        assert_eq!(definitions.len(), 2);
        assert_eq!(definitions[0].name, "Color");
        assert_eq!(definitions[0].definition_type, RustDefinitionType::Enum);
        assert_eq!(definitions[1].name, "Status");
        assert_eq!(definitions[1].definition_type, RustDefinitionType::Enum);
    }

    #[test]
    fn test_rust_function_definitions() {
        let rust_code = r#"
pub fn add(a: i32, b: i32) -> i32 {
    a + b
}

async fn fetch_data() -> Result<String, Error> {
    Ok("data".to_string())
}

const fn square(x: i32) -> i32 {
    x * x
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parse_result.ast, Some("test.rs"), &rule_manager);
        
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);
        let definitions = find_definitions(&matches, &node_fqn_map);

        assert_eq!(definitions.len(), 3);
        assert_eq!(definitions[0].name, "add");
        assert_eq!(definitions[0].definition_type, RustDefinitionType::Function);
        assert_eq!(definitions[1].name, "fetch_data");
        assert_eq!(definitions[1].definition_type, RustDefinitionType::AsyncFunction);
        assert_eq!(definitions[2].name, "square");
        assert_eq!(definitions[2].definition_type, RustDefinitionType::ConstFunction);
    }

    #[test]
    fn test_rust_trait_and_impl_definitions() {
        let rust_code = r#"
pub trait Display {
    fn fmt(&self) -> String;
}

impl Display for Point {
    fn fmt(&self) -> String {
        format!("({}, {})", self.x, self.y)
    }
}

impl Point {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    
    pub async fn distance(&self, other: &Point) -> f64 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parse_result.ast, Some("test.rs"), &rule_manager);
        
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);
        let definitions = find_definitions(&matches, &node_fqn_map);

        // Should find: trait Display, method fmt (in trait), method fmt (in impl), method new, async method distance

        // Should find: trait Display and the functions (method detection needs refinement)
        assert!(definitions.iter().any(|d| d.name == "Display" && d.definition_type == RustDefinitionType::Trait));
        assert!(definitions.iter().any(|d| d.name == "fmt"));
        assert!(definitions.iter().any(|d| d.name == "new"));
        assert!(definitions.iter().any(|d| d.name == "distance"));
    }

    #[test]
    fn test_rust_const_static_type_alias() {
        let rust_code = r#"
pub const PI: f64 = 3.14159;
static mut COUNTER: i32 = 0;
type NodeId = u64;
pub type Result<T> = std::result::Result<T, Error>;
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parse_result.ast, Some("test.rs"), &rule_manager);
        
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);
        let definitions = find_definitions(&matches, &node_fqn_map);

        // Basic detection - type classification needs refinement
        assert!(definitions.iter().any(|d| d.name == "PI"));
        assert!(definitions.iter().any(|d| d.name == "COUNTER"));
        assert!(definitions.iter().any(|d| d.name == "NodeId"));
        assert!(definitions.iter().any(|d| d.name == "Result"));
    }

    #[test]
    fn test_rust_module_and_macro_definitions() {
        let rust_code = r#"
mod utils {
    pub fn helper() {}
}

pub mod config {
    pub struct Config {}
}

macro_rules! vec_of_strings {
    ($($x:expr),*) => {
        vec![$($x.to_string()),*]
    };
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parse_result.ast, Some("test.rs"), &rule_manager);
        
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);
        let definitions = find_definitions(&matches, &node_fqn_map);

        assert!(definitions.iter().any(|d| d.name == "utils" && d.definition_type == RustDefinitionType::Module));
        assert!(definitions.iter().any(|d| d.name == "config" && d.definition_type == RustDefinitionType::Module));
        assert!(definitions.iter().any(|d| d.name == "vec_of_strings" && d.definition_type == RustDefinitionType::Macro));
    }
}

``````

------ java/definitions.rs ------
``````
use crate::java::java_ast::JavaMatchKind;
use crate::java::types::{JavaDefinitionInfo, JavaDefinitionType, JavaFqn, JavaNodeFqnMap};
use crate::rules::{MatchWithNodes, MetaVarNode};
use once_cell::sync::Lazy;
use rustc_hash::FxHashMap;

/// Type-safe constants for capture variable names used in Java rule definitions
pub mod meta_vars {
    pub const CLASS_DEF_NAME: &str = "CLASS_DEF_NAME";
    pub const INTERFACE_DEF_NAME: &str = "INTERFACE_DEF_NAME";
    pub const ENUM_DEF_NAME: &str = "ENUM_DEF_NAME";
    pub const ENUM_CONSTANT_DEF_NAME: &str = "ENUM_CONSTANT_DEF_NAME";
    pub const RECORD_DEF_NAME: &str = "RECORD_DEF_NAME";
    pub const ANNOTATION_DEF_NAME: &str = "ANNOTATION_DEF_NAME";
    pub const ANNOTATION_DECLARATION_DEF_NAME: &str = "ANNOTATION_DECLARATION_DEF_NAME";
    pub const METHOD_DEF_NAME: &str = "METHOD_DEF_NAME";
    pub const CONSTRUCTOR_DEF_NAME: &str = "CONSTRUCTOR_DEF_NAME";
    pub const LAMBDA_DEF_NAME: &str = "LAMBDA_DEF_NAME";
}

/// Configuration for extracting different types of definitions
/// Each extractor is configured with a specific definition type and extraction function
#[derive(Debug)]
struct DefinitionExtractor {
    /// The type of definition this extractor handles
    definition_type: JavaDefinitionType,
    /// Function that extracts the definition name from captured meta variables
    extractor: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<&MetaVarNode>,
}

/// Unified entry point for finding definitions with FQN computation
/// This function combines DefinitionExtractor functionality with FQN computation
/// and ensures all meta_vars are captured for each definition
pub fn find_definitions(
    matches: &[MatchWithNodes],
    java_node_fqn_map: &JavaNodeFqnMap,
) -> Vec<JavaDefinitionInfo> {
    let mut definitions = Vec::new();

    for match_item in matches {
        // Only process definition matches
        if JavaMatchKind::from_rule_id(&match_item.match_info.rule_id) != JavaMatchKind::Definition
        {
            continue;
        }

        // Extract definition based on the captured variables
        if let Some(def_info) = extract_definition_info(match_item, java_node_fqn_map) {
            definitions.push(def_info);
        }
    }

    definitions
}

static DEFINITIONS_EXTRACTORS: Lazy<Vec<DefinitionExtractor>> = Lazy::new(|| {
    use meta_vars::*;

    vec![
        DefinitionExtractor {
            definition_type: JavaDefinitionType::Class,
            extractor: |env| env.get(CLASS_DEF_NAME),
        },
        DefinitionExtractor {
            definition_type: JavaDefinitionType::Interface,
            extractor: |env| env.get(INTERFACE_DEF_NAME),
        },
        DefinitionExtractor {
            definition_type: JavaDefinitionType::Enum,
            extractor: |env| env.get(ENUM_DEF_NAME),
        },
        DefinitionExtractor {
            definition_type: JavaDefinitionType::EnumConstant,
            extractor: |env| env.get(ENUM_CONSTANT_DEF_NAME),
        },
        DefinitionExtractor {
            definition_type: JavaDefinitionType::Record,
            extractor: |env| env.get(RECORD_DEF_NAME),
        },
        DefinitionExtractor {
            definition_type: JavaDefinitionType::Annotation,
            extractor: |env| env.get(ANNOTATION_DEF_NAME),
        },
        DefinitionExtractor {
            definition_type: JavaDefinitionType::AnnotationDeclaration,
            extractor: |env| env.get(ANNOTATION_DECLARATION_DEF_NAME),
        },
        DefinitionExtractor {
            definition_type: JavaDefinitionType::Method,
            extractor: |env| env.get(METHOD_DEF_NAME),
        },
        DefinitionExtractor {
            definition_type: JavaDefinitionType::Constructor,
            extractor: |env| env.get(CONSTRUCTOR_DEF_NAME),
        },
        DefinitionExtractor {
            definition_type: JavaDefinitionType::Lambda,
            extractor: |env| env.get(LAMBDA_DEF_NAME),
        },
    ]
});

/// Extract definition information that combines DefinitionExtractor with FQN computation
/// and captures all variables. This function handles the core logic of extracting
/// definition information from AST matches.
fn extract_definition_info(
    match_item: &MatchWithNodes,
    java_node_fqn_map: &JavaNodeFqnMap,
) -> Option<JavaDefinitionInfo> {
    let env = &match_item.match_info.meta_var_map;

    // Try each extractor until we find one that matches
    for extractor in &*DEFINITIONS_EXTRACTORS {
        if let Some(meta_var_node) = (extractor.extractor)(env) {
            // Try to find FQN for this definition
            let fqn = find_fqn_for_definition(match_item, java_node_fqn_map);

            return Some(JavaDefinitionInfo::new(
                extractor.definition_type,
                meta_var_node.text.clone(),
                fqn.cloned(),
                match_item.match_info.clone(),
            ));
        }
    }

    None
}

/// Find FQN for a definition by looking up its name node in the Java FQN map
/// Returns the Java FQN with metadata directly
fn find_fqn_for_definition<'a>(
    match_item: &MatchWithNodes,
    node_fqn_map: &'a JavaNodeFqnMap,
) -> Option<&'a JavaFqn> {
    let range = match_item.match_info.range;

    node_fqn_map.get(&range).map(|(_, fqn)| fqn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::java::fqn::build_fqn_index;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};

    /// Helper function to test a definition type with a code snippet
    fn test_definition_extraction(
        code: &str,
        expected_definitions: Vec<(&str, JavaDefinitionType, &str)>, // (name, type, expected_fqn)
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(code, Some("test.java")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Java);
        let matches = run_rules(&parse_result.ast, Some("test.java"), &rule_manager);

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);
        let definitions = find_definitions(&matches, &java_node_fqn_map);

        println!("Found {} definitions:", definitions.len());
        for def in &definitions {
            let fqn_str = def
                .fqn
                .as_ref()
                .map(|fqn| {
                    fqn.iter()
                        .map(|part| part.node_name.clone())
                        .collect::<Vec<_>>()
                        .join(".")
                })
                .unwrap_or_else(|| "None".to_string());
            println!("  {:?}: {} -> {}", def.definition_type, def.name, fqn_str);
        }

        assert_eq!(
            definitions.len(),
            expected_definitions.len(),
            "Expected {} definitions, found {}",
            expected_definitions.len(),
            definitions.len()
        );

        for (expected_name, expected_type, expected_fqn) in expected_definitions {
            let matching_defs: Vec<_> = definitions
                .iter()
                .filter(|d| d.name == expected_name && d.definition_type == expected_type)
                .collect();

            assert!(
                !matching_defs.is_empty(),
                "Could not find definition: {expected_name} of type {expected_type:?}"
            );

            matching_defs
                .iter()
                .find(|d| {
                    let actual_fqn = d.fqn.as_ref().unwrap_or_else(|| {
                        panic!("Expected FQN for {expected_name}, but found None")
                    });
                    let actual_fqn_str = actual_fqn
                        .iter()
                        .map(|part| part.node_name.clone())
                        .collect::<Vec<_>>()
                        .join(".");
                    actual_fqn_str == expected_fqn
                })
                .unwrap_or_else(|| {
                    panic!(
                        "Found definition {expected_name} of type {expected_type:?} but with different FQN than expected '{expected_fqn}'"
                    )
                });
        }
    }

    #[test]
    fn test_java_code_with_package_definitions() {
        test_definition_extraction(
            r#"
            package com.example.test;

            public class MyClass {
                private int myField = 1;

                public void myMethod() {
                    System.out.println("Hello, World!");
                }
            }
            "#,
            vec![
                (
                    "MyClass",
                    JavaDefinitionType::Class,
                    "com.example.test.MyClass",
                ),
                (
                    "myMethod",
                    JavaDefinitionType::Method,
                    "com.example.test.MyClass.myMethod",
                ),
            ],
            "Package with class and method",
        );
    }

    #[test]
    fn test_java_code_with_class_definitions() {
        test_definition_extraction(
            r#"
            public class MyClass {
                private int myField = 1;

                public MyClass() {
                    // constructor
                }

                public void myMethod() {
                    System.out.println("Hello, World!");
                }
            }
            "#,
            vec![
                ("MyClass", JavaDefinitionType::Class, "MyClass"),
                (
                    "MyClass",
                    JavaDefinitionType::Constructor,
                    "MyClass.MyClass",
                ),
                ("myMethod", JavaDefinitionType::Method, "MyClass.myMethod"),
            ],
            "Basic class with constructor and method",
        );
    }

    #[test]
    fn test_java_code_with_interface_definitions() {
        test_definition_extraction(
            r#"
            public interface Repository<T> {
                T findById(String id);
                T save(T entity);
            }

            public class UserRepository implements Repository<User> {
                @Override
                public User findById(String id) {
                    return new User(id);
                }

                @Override
                public User save(User entity) {
                    return entity;
                }
            }
            "#,
            vec![
                ("Repository", JavaDefinitionType::Interface, "Repository"),
                (
                    "findById",
                    JavaDefinitionType::Method,
                    "Repository.findById",
                ),
                ("save", JavaDefinitionType::Method, "Repository.save"),
                (
                    "UserRepository",
                    JavaDefinitionType::Class,
                    "UserRepository",
                ),
                (
                    "findById",
                    JavaDefinitionType::Method,
                    "UserRepository.findById",
                ),
                ("save", JavaDefinitionType::Method, "UserRepository.save"),
            ],
            "Interface with implementation",
        );
    }

    #[test]
    fn test_java_code_with_enum_definitions() {
        test_definition_extraction(
            r#"
            public enum Status {
                ACTIVE("active"),
                INACTIVE("inactive");

                private final String value;

                Status(String value) {
                    this.value = value;
                }

                public String getValue() {
                    return value;
                }
            }
            "#,
            vec![
                ("Status", JavaDefinitionType::Enum, "Status"),
                ("ACTIVE", JavaDefinitionType::EnumConstant, "Status.ACTIVE"),
                (
                    "INACTIVE",
                    JavaDefinitionType::EnumConstant,
                    "Status.INACTIVE",
                ),
                ("Status", JavaDefinitionType::Constructor, "Status.Status"),
                ("getValue", JavaDefinitionType::Method, "Status.getValue"),
            ],
            "Enum class with entries",
        );
    }

    #[test]
    fn test_java_code_with_record_definitions() {
        test_definition_extraction(
            r#"
            public record Person(String name, int age) {
                public Person {
                    if (age < 0) {
                        throw new IllegalArgumentException("Age cannot be negative");
                    }
                }

                public String getDisplayName() {
                    return name + " (" + age + ")";
                }
            }
            "#,
            vec![
                ("Person", JavaDefinitionType::Record, "Person"),
                ("Person", JavaDefinitionType::Constructor, "Person.Person"),
                (
                    "getDisplayName",
                    JavaDefinitionType::Method,
                    "Person.getDisplayName",
                ),
            ],
            "Record class with compact constructor",
        );
    }

    #[test]
    fn test_java_code_with_annotation_definitions() {
        test_definition_extraction(
            r#"
            @Target(ElementType.TYPE)
            @Retention(RetentionPolicy.RUNTIME)
            public @interface MyAnnotation {
                String value() default "";
                int count() default 0;
            }

            @MyAnnotation(value = "test", count = 5)
            public class AnnotatedClass {
                public void myMethod() {
                    System.out.println("Hello, World!");
                }
            }
            "#,
            vec![
                (
                    "MyAnnotation",
                    JavaDefinitionType::Annotation,
                    "MyAnnotation",
                ),
                (
                    "value",
                    JavaDefinitionType::AnnotationDeclaration,
                    "MyAnnotation.value",
                ),
                (
                    "count",
                    JavaDefinitionType::AnnotationDeclaration,
                    "MyAnnotation.count",
                ),
                (
                    "AnnotatedClass",
                    JavaDefinitionType::Class,
                    "AnnotatedClass",
                ),
                (
                    "myMethod",
                    JavaDefinitionType::Method,
                    "AnnotatedClass.myMethod",
                ),
            ],
            "Annotation class",
        );
    }

    #[test]
    fn test_java_code_with_nested_classes() {
        test_definition_extraction(
            r#"
            public class OuterClass {
                public class InnerClass {
                    public void innerMethod() {
                        System.out.println("Hello from inner class!");
                    }
                }
            }
            "#,
            vec![
                ("OuterClass", JavaDefinitionType::Class, "OuterClass"),
                (
                    "InnerClass",
                    JavaDefinitionType::Class,
                    "OuterClass.InnerClass",
                ),
                (
                    "innerMethod",
                    JavaDefinitionType::Method,
                    "OuterClass.InnerClass.innerMethod",
                ),
            ],
            "Nested classes",
        );
    }

    #[test]
    fn test_java_code_with_lambda_definitions() {
        test_definition_extraction(
            r#"
             public class Main {
                static Function<Void> STATIC_CALLABLE = () -> {};
                Runnable fieldCallable = () -> {};
            
                public void main() {
                    BiFunction<Integer, String, Void> mainCallable = (i, s) -> {};
                }
            }
            "#,
            vec![
                ("Main", JavaDefinitionType::Class, "Main"),
                (
                    "STATIC_CALLABLE",
                    JavaDefinitionType::Lambda,
                    "Main.STATIC_CALLABLE",
                ),
                (
                    "fieldCallable",
                    JavaDefinitionType::Lambda,
                    "Main.fieldCallable",
                ),
                ("main", JavaDefinitionType::Method, "Main.main"),
                (
                    "mainCallable",
                    JavaDefinitionType::Lambda,
                    "Main.main.mainCallable",
                ),
            ],
            "Lambda definitions",
        );
    }
}

``````

------ ruby/definitions.rs ------
``````
use crate::definitions::DefinitionInfo;
use crate::ruby::fqn::{RubyFqn, RubyNodeFqnMap, find_ruby_fqn_for_node};
use crate::ruby::ruby_ast::RubyMatchKind;
use crate::ruby::types::{RubyDefinitionType, definition_meta_vars};
use crate::rules::MatchWithNodes;
use once_cell::sync::Lazy;
use rustc_hash::FxHashMap;
use std::collections::HashMap;

/// Configuration for extracting different types of definitions
#[derive(Debug)]
struct DefinitionExtractor {
    definition_type: RubyDefinitionType,
    extractor: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<String>,
    /// List of meta_vars this extractor captures
    meta_vars: Vec<&'static str>,
}

/// Represents a Ruby definition found in the code
/// This is now a type alias using the generic DefinitionInfo with Ruby-specific types
pub type RubyDefinitionInfo = DefinitionInfo<RubyDefinitionType, RubyFqn>;

/// Unified entry point for finding definitions with FQN computation
/// This function combines DefinitionExtractor functionality with FQN computation
/// and ensures all meta_vars are captured for each definition
pub fn find_definitions(
    matches: &[MatchWithNodes],
    ruby_node_fqn_map: &RubyNodeFqnMap,
) -> Vec<RubyDefinitionInfo> {
    let mut definitions = Vec::new();

    for match_item in matches {
        if RubyMatchKind::from_rule_id(&match_item.match_info.rule_id) != RubyMatchKind::Definition
        {
            continue;
        }

        if let Some(def_info) = extract_definition_info(match_item, ruby_node_fqn_map) {
            definitions.push(def_info);
        }
    }

    definitions
}

static DEFINITION_EXTRACTORS: Lazy<Vec<DefinitionExtractor>> = Lazy::new(|| {
    vec![
        DefinitionExtractor {
            definition_type: RubyDefinitionType::Class,
            extractor: |env| {
                env.get(definition_meta_vars::CLASS_DEF_NAME)
                    .map(|node| node.text.clone())
            },
            meta_vars: vec![definition_meta_vars::CLASS_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: RubyDefinitionType::Module,
            extractor: |env| {
                env.get(definition_meta_vars::MODULE_DEF_NAME)
                    .map(|node| node.text.clone())
            },
            meta_vars: vec![definition_meta_vars::MODULE_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: RubyDefinitionType::Method,
            extractor: |env| {
                env.get(definition_meta_vars::METHOD_DEF_NAME)
                    .map(|node| node.text.clone())
            },
            meta_vars: vec![definition_meta_vars::METHOD_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: RubyDefinitionType::SingletonMethod,
            extractor: |meta_vars| {
                meta_vars
                    .get(definition_meta_vars::SINGLETON_METHOD_DEF_NAME)
                    .map(|node| node.text.clone())
            },
            meta_vars: vec![definition_meta_vars::SINGLETON_METHOD_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: RubyDefinitionType::Lambda,
            extractor: |meta_vars| {
                if meta_vars.get(definition_meta_vars::LAMBDA_DEF).is_some() {
                    // For lambda assignments, extract the variable/constant name
                    if let Some(constant_node) =
                        meta_vars.get(definition_meta_vars::LAMBDA_CONSTANT_NAME)
                    {
                        Some(constant_node.text.clone())
                    } else if let Some(var_node) =
                        meta_vars.get(definition_meta_vars::LAMBDA_VARIABLE_NAME)
                    {
                        Some(var_node.text.clone())
                    } else if let Some(ivar_node) =
                        meta_vars.get(definition_meta_vars::LAMBDA_INSTANCE_VAR)
                    {
                        Some(ivar_node.text.clone())
                    } else {
                        meta_vars
                            .get(definition_meta_vars::LAMBDA_CLASS_VAR)
                            .map(|cvar_node| cvar_node.text.clone())
                    }
                } else {
                    None
                }
            },
            meta_vars: vec![
                definition_meta_vars::LAMBDA_DEF,
                definition_meta_vars::LAMBDA_CONSTANT_NAME,
                definition_meta_vars::LAMBDA_VARIABLE_NAME,
                definition_meta_vars::LAMBDA_INSTANCE_VAR,
                definition_meta_vars::LAMBDA_CLASS_VAR,
            ],
        },
        DefinitionExtractor {
            definition_type: RubyDefinitionType::Proc,
            extractor: |meta_vars| {
                if meta_vars.get(definition_meta_vars::PROC_DEF).is_some() {
                    Some("Proc.new".to_string())
                } else if meta_vars
                    .get(definition_meta_vars::PROC_ASSIGNMENT)
                    .is_some()
                {
                    // For proc assignments, extract the variable/constant name
                    if let Some(constant_node) =
                        meta_vars.get(definition_meta_vars::PROC_CONSTANT_NAME)
                    {
                        Some(constant_node.text.clone())
                    } else if let Some(var_node) =
                        meta_vars.get(definition_meta_vars::PROC_VARIABLE_NAME)
                    {
                        Some(var_node.text.clone())
                    } else if let Some(ivar_node) =
                        meta_vars.get(definition_meta_vars::PROC_INSTANCE_VAR)
                    {
                        Some(ivar_node.text.clone())
                    } else if let Some(cvar_node) =
                        meta_vars.get(definition_meta_vars::PROC_CLASS_VAR)
                    {
                        Some(cvar_node.text.clone())
                    } else {
                        Some("Proc.new".to_string())
                    }
                } else {
                    None
                }
            },
            meta_vars: vec![
                definition_meta_vars::PROC_DEF,
                definition_meta_vars::PROC_ASSIGNMENT,
                definition_meta_vars::PROC_CONSTANT_NAME,
                definition_meta_vars::PROC_VARIABLE_NAME,
                definition_meta_vars::PROC_INSTANCE_VAR,
                definition_meta_vars::PROC_CLASS_VAR,
            ],
        },
    ]
});

/// Extract definition information that combines DefinitionExtractor with FQN computation
/// and captures all variables
fn extract_definition_info(
    match_item: &MatchWithNodes,
    ruby_node_fqn_map: &RubyNodeFqnMap,
) -> Option<RubyDefinitionInfo> {
    let meta_var_map = &match_item.match_info.meta_var_map;

    // Try each extractor until we find one that matches
    for extractor in &*DEFINITION_EXTRACTORS {
        if let Some(name) = (extractor.extractor)(meta_var_map) {
            // Capture all variables for this definition type
            let mut captured_meta_var = HashMap::new();

            // Capture the primary meta_vars for this extractor
            for meta_var in &extractor.meta_vars {
                if let Some(meta_var_node) = meta_var_map.get(*meta_var) {
                    captured_meta_var.insert(meta_var.to_string(), meta_var_node.text.clone());
                }
            }

            // Capture any additional meta_vars that might be present
            for (key, meta_var_node) in meta_var_map {
                if !captured_meta_var.contains_key(key) {
                    captured_meta_var.insert(key.clone(), meta_var_node.text.clone());
                }
            }

            // Try to find FQN for this definition
            let fqn = find_fqn_for_definition(
                &extractor.definition_type,
                meta_var_map,
                ruby_node_fqn_map,
            );

            return Some(RubyDefinitionInfo::new(
                extractor.definition_type,
                name,
                fqn,
                match_item.match_info.clone(),
            ));
        }
    }

    None
}

/// Find FQN for a definition by looking up its name node in the Ruby FQN map
/// Returns the Ruby FQN with metadata directly
fn find_fqn_for_definition(
    def_type: &RubyDefinitionType,
    meta_var_map: &FxHashMap<String, crate::rules::MetaVarNode>,
    ruby_node_fqn_map: &RubyNodeFqnMap,
) -> Option<RubyFqn> {
    // Try to find the capture variable for this definition type
    let meta_var_name = if let Some(var) = def_type.as_meta_var() {
        var
    } else {
        match def_type {
            RubyDefinitionType::Lambda => {
                // For lambdas, find the assignment target
                find_lambda_meta_var(meta_var_map)
            }
            RubyDefinitionType::Proc => {
                // For procs, find the assignment target
                find_proc_meta_var(meta_var_map)
            }
            _ => return None, // Should not happen due to as_meta_var check
        }
    };

    if let Some(meta_var_node) = meta_var_map.get(meta_var_name) {
        use crate::utils::{Position, Range};
        let range = Range::new(
            Position::new(meta_var_node.range.0, meta_var_node.range.1),
            Position::new(meta_var_node.range.2, meta_var_node.range.3),
            meta_var_node.byte_offset,
        );

        return find_ruby_fqn_for_node(range, ruby_node_fqn_map);
    }

    None
}

fn find_lambda_meta_var(
    meta_var_map: &FxHashMap<String, crate::rules::MetaVarNode>,
) -> &'static str {
    if meta_var_map.contains_key(definition_meta_vars::LAMBDA_CONSTANT_NAME) {
        definition_meta_vars::LAMBDA_CONSTANT_NAME
    } else if meta_var_map.contains_key(definition_meta_vars::LAMBDA_VARIABLE_NAME) {
        definition_meta_vars::LAMBDA_VARIABLE_NAME
    } else if meta_var_map.contains_key(definition_meta_vars::LAMBDA_INSTANCE_VAR) {
        definition_meta_vars::LAMBDA_INSTANCE_VAR
    } else if meta_var_map.contains_key(definition_meta_vars::LAMBDA_CLASS_VAR) {
        definition_meta_vars::LAMBDA_CLASS_VAR
    } else {
        definition_meta_vars::LAMBDA_DEF
    }
}

fn find_proc_meta_var(meta_var_map: &FxHashMap<String, crate::rules::MetaVarNode>) -> &'static str {
    if meta_var_map.contains_key(definition_meta_vars::PROC_CONSTANT_NAME) {
        definition_meta_vars::PROC_CONSTANT_NAME
    } else if meta_var_map.contains_key(definition_meta_vars::PROC_VARIABLE_NAME) {
        definition_meta_vars::PROC_VARIABLE_NAME
    } else if meta_var_map.contains_key(definition_meta_vars::PROC_INSTANCE_VAR) {
        definition_meta_vars::PROC_INSTANCE_VAR
    } else if meta_var_map.contains_key(definition_meta_vars::PROC_CLASS_VAR) {
        definition_meta_vars::PROC_CLASS_VAR
    } else {
        definition_meta_vars::PROC_DEF
    }
}

#[cfg(test)]
mod definition_tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::ruby::fqn::{build_fqn_and_node_indices, ruby_fqn_to_string};
    use crate::rules::{RuleManager, run_rules};

    /// Helper function to test a definition type with a code snippet
    fn test_definition_extraction(
        code: &str,
        expected_definitions: Vec<(&str, RubyDefinitionType, &str)>, // (name, type, expected_fqn)
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(code, Some("test.rb")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let (ruby_node_fqn_map, _) = build_fqn_and_node_indices(&parse_result.ast);
        let definitions = find_definitions(&matches, &ruby_node_fqn_map);

        println!("Found {} definitions:", definitions.len());
        for def in &definitions {
            let fqn_str = def
                .fqn
                .as_ref()
                .map(ruby_fqn_to_string)
                .unwrap_or_else(|| "None".to_string());
            println!("  {:?}: {} -> {}", def.definition_type, def.name, fqn_str);
        }

        assert_eq!(
            definitions.len(),
            expected_definitions.len(),
            "Expected {} definitions, found {}",
            expected_definitions.len(),
            definitions.len()
        );

        for (expected_name, expected_type, expected_fqn) in expected_definitions {
            let matching_def = definitions
                .iter()
                .find(|d| d.name == expected_name && d.definition_type == expected_type)
                .unwrap_or_else(|| {
                    panic!("Could not find definition: {expected_name} of type {expected_type:?}")
                });

            let actual_fqn = matching_def
                .fqn
                .as_ref()
                .unwrap_or_else(|| panic!("Expected FQN for {expected_name}, but found None"));
            let actual_fqn_str = ruby_fqn_to_string(actual_fqn);
            assert_eq!(
                actual_fqn_str, expected_fqn,
                "FQN mismatch for {expected_name}: expected '{expected_fqn}', got '{actual_fqn_str}'"
            );
        }
        println!("✅ All assertions passed for: {description}\n");
    }

    #[test]
    fn test_class_definitions_comprehensive() {
        // Basic class
        test_definition_extraction(
            r#"
class User
end
"#,
            vec![("User", RubyDefinitionType::Class, "User")],
            "Basic class definition",
        );

        // Class with inheritance
        test_definition_extraction(
            r#"
class AdminUser < User
end
"#,
            vec![("AdminUser", RubyDefinitionType::Class, "AdminUser")],
            "Class with inheritance",
        );

        // Nested classes
        test_definition_extraction(
            r#"
module Authentication
  class User
    class Profile
    end
  end
end
"#,
            vec![
                (
                    "Authentication",
                    RubyDefinitionType::Module,
                    "Authentication",
                ),
                ("User", RubyDefinitionType::Class, "Authentication::User"),
                (
                    "Profile",
                    RubyDefinitionType::Class,
                    "Authentication::User::Profile",
                ),
            ],
            "Nested classes with modules",
        );

        // Class with complex inheritance and mixins
        test_definition_extraction(
            r#"
module Trackable
end

class ApplicationRecord
end

class User < ApplicationRecord
  include Trackable
end
"#,
            vec![
                ("Trackable", RubyDefinitionType::Module, "Trackable"),
                (
                    "ApplicationRecord",
                    RubyDefinitionType::Class,
                    "ApplicationRecord",
                ),
                ("User", RubyDefinitionType::Class, "User"),
            ],
            "Class with inheritance and module inclusion",
        );
    }

    #[test]
    fn test_module_definitions_comprehensive() {
        // Basic module
        test_definition_extraction(
            r#"
module Utilities
end
"#,
            vec![("Utilities", RubyDefinitionType::Module, "Utilities")],
            "Basic module definition",
        );

        // Nested modules
        test_definition_extraction(
            r#"
module Authentication
  module Providers
    module OAuth
    end
  end
end
"#,
            vec![
                (
                    "Authentication",
                    RubyDefinitionType::Module,
                    "Authentication",
                ),
                (
                    "Providers",
                    RubyDefinitionType::Module,
                    "Authentication::Providers",
                ),
                (
                    "OAuth",
                    RubyDefinitionType::Module,
                    "Authentication::Providers::OAuth",
                ),
            ],
            "Deeply nested modules",
        );

        // Module with classes and methods
        test_definition_extraction(
            r#"
module ServiceLayer
  class BaseService
    def call
    end
  end
  
  def self.configure
  end
end
"#,
            vec![
                ("ServiceLayer", RubyDefinitionType::Module, "ServiceLayer"),
                (
                    "BaseService",
                    RubyDefinitionType::Class,
                    "ServiceLayer::BaseService",
                ),
                (
                    "call",
                    RubyDefinitionType::Method,
                    "ServiceLayer::BaseService::call",
                ),
                (
                    "configure",
                    RubyDefinitionType::SingletonMethod,
                    "ServiceLayer::.configure",
                ),
            ],
            "Module with mixed definitions",
        );
    }

    #[test]
    fn test_method_definitions_comprehensive() {
        // Basic instance methods
        test_definition_extraction(
            r#"
class Calculator
  def add(a, b)
    a + b
  end
  
  def subtract(a, b)
    a - b
  end
end
"#,
            vec![
                ("Calculator", RubyDefinitionType::Class, "Calculator"),
                ("add", RubyDefinitionType::Method, "Calculator::add"),
                (
                    "subtract",
                    RubyDefinitionType::Method,
                    "Calculator::subtract",
                ),
            ],
            "Basic instance methods",
        );

        // Methods with complex parameters
        test_definition_extraction(
            r#"
class User
  def initialize(name, email, age: 18, **options)
    @name = name
  end
  
  def update_profile(name: nil, email: nil, &block)
    # Update logic
  end
end
"#,
            vec![
                ("User", RubyDefinitionType::Class, "User"),
                ("initialize", RubyDefinitionType::Method, "User::initialize"),
                (
                    "update_profile",
                    RubyDefinitionType::Method,
                    "User::update_profile",
                ),
            ],
            "Methods with complex parameter signatures",
        );

        // Private and protected methods
        test_definition_extraction(
            r#"
class SecureService
  def public_method
  end
  
  private
  
  def private_method
  end
  
  protected
  
  def protected_method
  end
end
"#,
            vec![
                ("SecureService", RubyDefinitionType::Class, "SecureService"),
                (
                    "public_method",
                    RubyDefinitionType::Method,
                    "SecureService::public_method",
                ),
                (
                    "private_method",
                    RubyDefinitionType::Method,
                    "SecureService::private_method",
                ),
                (
                    "protected_method",
                    RubyDefinitionType::Method,
                    "SecureService::protected_method",
                ),
            ],
            "Methods with visibility modifiers",
        );
    }

    #[test]
    fn test_singleton_method_definitions_comprehensive() {
        // Class methods with self
        test_definition_extraction(
            r#"
class User
  def self.find_by_email(email)
    # Implementation
  end
  
  def self.create_with_defaults(name)
    # Implementation
  end
end
"#,
            vec![
                ("User", RubyDefinitionType::Class, "User"),
                (
                    "find_by_email",
                    RubyDefinitionType::SingletonMethod,
                    "User::.find_by_email",
                ),
                (
                    "create_with_defaults",
                    RubyDefinitionType::SingletonMethod,
                    "User::.create_with_defaults",
                ),
            ],
            "Class methods with self keyword",
        );

        // Singleton methods on objects
        test_definition_extraction(
            r#"
user = User.new

def user.special_method
  # Implementation
end

module Service
  def self.call
    # Implementation
  end
end
"#,
            vec![
                (
                    "special_method",
                    RubyDefinitionType::SingletonMethod,
                    "user::.special_method",
                ),
                ("Service", RubyDefinitionType::Module, "Service"),
                (
                    "call",
                    RubyDefinitionType::SingletonMethod,
                    "Service::.call",
                ),
            ],
            "Singleton methods on objects and modules",
        );

        // Class << self syntax
        test_definition_extraction(
            r#"
class DatabaseConnection
  class << self
    def establish_connection
      # Implementation
    end
    
    def close_connection
      # Implementation
    end
  end
end
"#,
            vec![
                (
                    "DatabaseConnection",
                    RubyDefinitionType::Class,
                    "DatabaseConnection",
                ),
                (
                    "establish_connection",
                    RubyDefinitionType::Method,
                    "DatabaseConnection::establish_connection",
                ),
                (
                    "close_connection",
                    RubyDefinitionType::Method,
                    "DatabaseConnection::close_connection",
                ),
            ],
            "Class methods using class << self syntax",
        );
    }

    #[test]
    fn test_lambda_definitions_comprehensive() {
        // Lambda assigned to constant - this creates a named, reusable entity
        test_definition_extraction(
            r#"
class MathOperations
  VALIDATOR = lambda do |input|
    input.is_a?(Numeric) && input > 0
  end
  
  TRANSFORMER = lambda { |x| x * 2 }
end
"#,
            vec![
                (
                    "MathOperations",
                    RubyDefinitionType::Class,
                    "MathOperations",
                ),
                (
                    "VALIDATOR",
                    RubyDefinitionType::Lambda,
                    "MathOperations::VALIDATOR",
                ),
                (
                    "TRANSFORMER",
                    RubyDefinitionType::Lambda,
                    "MathOperations::TRANSFORMER",
                ),
            ],
            "Lambda assigned to constants",
        );

        // Lambda assigned to variables
        test_definition_extraction(
            r#"
module Processors
  processor = lambda { |data| data.process }
  @instance_processor = lambda { |item| item.transform }
  @@class_processor = lambda { |batch| batch.validate }
end
"#,
            vec![
                ("Processors", RubyDefinitionType::Module, "Processors"),
                (
                    "processor",
                    RubyDefinitionType::Lambda,
                    "Processors::processor",
                ),
                (
                    "@instance_processor",
                    RubyDefinitionType::Lambda,
                    "Processors::@instance_processor",
                ),
                (
                    "@@class_processor",
                    RubyDefinitionType::Lambda,
                    "Processors::@@class_processor",
                ),
            ],
            "Lambda assigned to different variable types",
        );
    }

    #[test]
    fn test_proc_definitions_comprehensive() {
        // Basic Proc.new assigned to variable
        test_definition_extraction(
            r#"
increment = Proc.new { |x| x + 1 }
"#,
            vec![("increment", RubyDefinitionType::Proc, "increment")],
            "Basic Proc.new assignment to variable",
        );

        test_definition_extraction(
            r#"
class Calculator
  OPERATIONS = {
    add: Proc.new { |a, b| a + b },
    multiply: Proc.new { |a, b| a * b }
  }
end
"#,
            vec![("Calculator", RubyDefinitionType::Class, "Calculator")],
            "Proc expressions in hash definitions - non-callable constant not captured",
        );

        // Multiple Proc assignments - only capture callable assignments, not constants assigned to Proc.new
        test_definition_extraction(
            r#"
module EventHandlers
  ON_SUCCESS = Proc.new do |result|
    puts "Success: #{result}"
  end
  
  ON_ERROR = Proc.new do |error|
    puts "Error: #{error.message}"
  end
end
"#,
            vec![
                ("EventHandlers", RubyDefinitionType::Module, "EventHandlers"),
                (
                    "ON_SUCCESS",
                    RubyDefinitionType::Proc,
                    "EventHandlers::ON_SUCCESS",
                ),
                (
                    "ON_ERROR",
                    RubyDefinitionType::Proc,
                    "EventHandlers::ON_ERROR",
                ),
            ],
            "Multiple Proc assignments - callable definitions captured",
        );
    }

    #[test]
    fn test_complex_mixed_definitions() {
        test_definition_extraction(
            r#"
module Api
  module V1
    class UsersController < ApplicationController
      attr_reader :current_user
      
      CACHE_DURATION = 1.hour
      
      def index
        users = User.all
        render json: users
      end
      
      def show
        user = find_user
        render json: user
      end
      
      def self.authenticate
        # Authentication logic
      end
      
      private
      
      def find_user
        User.find(params[:id])
      end
      
      SERIALIZER = lambda do |user|
        { id: user.id, name: user.name }
      end
      
      FORMATTER = Proc.new do |data|
        data.to_json
      end
    end
  end
end
"#,
            vec![
                ("Api", RubyDefinitionType::Module, "Api"),
                ("V1", RubyDefinitionType::Module, "Api::V1"),
                (
                    "UsersController",
                    RubyDefinitionType::Class,
                    "Api::V1::UsersController",
                ),
                (
                    "index",
                    RubyDefinitionType::Method,
                    "Api::V1::UsersController::index",
                ),
                (
                    "show",
                    RubyDefinitionType::Method,
                    "Api::V1::UsersController::show",
                ),
                (
                    "authenticate",
                    RubyDefinitionType::SingletonMethod,
                    "Api::V1::UsersController::.authenticate",
                ),
                (
                    "find_user",
                    RubyDefinitionType::Method,
                    "Api::V1::UsersController::find_user",
                ),
                (
                    "SERIALIZER",
                    RubyDefinitionType::Lambda,
                    "Api::V1::UsersController::SERIALIZER",
                ),
                (
                    "FORMATTER",
                    RubyDefinitionType::Proc,
                    "Api::V1::UsersController::FORMATTER",
                ),
                // Anonymous blocks are no longer captured
            ],
            "Complex Rails controller with only callable definitions captured",
        );
    }

    #[test]
    fn test_edge_cases_and_error_conditions() {
        // Empty definitions
        test_definition_extraction(
            r#"
class EmptyClass
end

module EmptyModule
end
"#,
            vec![
                ("EmptyClass", RubyDefinitionType::Class, "EmptyClass"),
                ("EmptyModule", RubyDefinitionType::Module, "EmptyModule"),
            ],
            "Empty class and module definitions",
        );

        // Single-line definitions
        test_definition_extraction(
            r#"
class User; end
module Auth; end
def quick_method; end
"#,
            vec![
                ("User", RubyDefinitionType::Class, "User"),
                ("Auth", RubyDefinitionType::Module, "Auth"),
                ("quick_method", RubyDefinitionType::Method, "quick_method"),
            ],
            "Single-line definitions",
        );

        // Complex nesting levels
        test_definition_extraction(
            r#"
module A
  module B
    module C
      class D
        class E
          def f
            puts "method body"
          end
        end
      end
    end
  end
end
"#,
            vec![
                ("A", RubyDefinitionType::Module, "A"),
                ("B", RubyDefinitionType::Module, "A::B"),
                ("C", RubyDefinitionType::Module, "A::B::C"),
                ("D", RubyDefinitionType::Class, "A::B::C::D"),
                ("E", RubyDefinitionType::Class, "A::B::C::D::E"),
                ("f", RubyDefinitionType::Method, "A::B::C::D::E::f"),
            ],
            "Deep nesting of definitions",
        );
    }

    #[test]
    fn ensure_callable_only() {
        let code = r#"
# Issue 1: Non-callable constants that should NOT be captured as definitions
MY_CONSTANT = "some_value"
SERVICE = SomeClass.new
CONFIG = { key: "value" }
NUMBERS = [1, 2, 3]

# Issue 2: Callable constants that SHOULD be captured as definitions
MY_LAMBDA = -> { puts "hello" }
PROC_CONSTANT = Proc.new { puts "world" }

# Issue 3: Anonymous blocks that should NOT be captured (no stable FQN possible)
[1, 2, 3].each do |item|
  puts item
end

# Issue 4: Blocks assigned to variables (should be captured as lambda/proc definitions)
my_block = proc { |x| x * 2 }

# Issue 5: Complex cases
module TestModule
  # Non-callable constant (should NOT be captured)
  API_URL = "https://example.com"
  
  # Callable constant (should be captured)
  VALIDATOR = lambda { |x| x.valid? }
  
  def test_method
    # Anonymous block (should NOT be captured)
    items.each do |item|
      process(item)
    end
    
    # Block assigned to variable (should be captured)
    processor = proc { |data| data.transform }
  end
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(code, Some("test.rb")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let (ruby_node_fqn_map, _) = build_fqn_and_node_indices(&parse_result.ast);
        let definitions = find_definitions(&matches, &ruby_node_fqn_map);

        let problematic_constants = definitions
            .iter()
            .filter(|d| {
                matches!(
                    d.name.as_str(),
                    "MY_CONSTANT" | "SERVICE" | "CONFIG" | "NUMBERS" | "API_URL"
                )
            })
            .collect::<Vec<_>>();

        let anonymous_blocks = definitions
            .iter()
            .filter(|d| d.name == "block")
            .collect::<Vec<_>>();

        assert_eq!(
            problematic_constants.len(),
            0,
            "Non-callable constants should not be captured"
        );
        assert_eq!(
            anonymous_blocks.len(),
            0,
            "Anonymous blocks should not be captured"
        );
    }

    #[test]
    fn test_definition_ranges_capture_entire_definitions() {
        let code = r#"
class User
  def initialize(name)
    @name = name
  end

  def self.find_by_email(email)
    # Implementation
  end
end

module Authentication
  TIMEOUT = 30.minutes
  
  def self.authenticate(credentials)
    # Authentication logic
  end
end

LAMBDA_CONSTANT = lambda { |x| x * 2 }
proc_variable = Proc.new { |data| data.process }
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(code, Some("test.rb")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let (ruby_node_fqn_map, _) = build_fqn_and_node_indices(&parse_result.ast);
        let definitions = find_definitions(&matches, &ruby_node_fqn_map);

        for def in &definitions {
            let start_byte = def.match_info.range.byte_offset.0;
            let end_byte = def.match_info.range.byte_offset.1;
            let definition_text = &code[start_byte..end_byte];

            match def.definition_type {
                RubyDefinitionType::Class => {
                    assert!(
                        definition_text.trim_start().starts_with("class"),
                        "Class definition should start with 'class', but got: '{definition_text}'"
                    );
                    assert!(
                        definition_text.trim_end().ends_with("end"),
                        "Class definition should end with 'end', but got: '{definition_text}'"
                    );
                }
                RubyDefinitionType::Module => {
                    assert!(
                        definition_text.trim_start().starts_with("module"),
                        "Module definition should start with 'module', but got: '{definition_text}'"
                    );
                    assert!(
                        definition_text.trim_end().ends_with("end"),
                        "Module definition should end with 'end', but got: '{definition_text}'"
                    );
                }
                RubyDefinitionType::Method => {
                    assert!(
                        definition_text.trim_start().starts_with("def"),
                        "Method definition should start with 'def', but got: '{definition_text}'"
                    );
                    assert!(
                        definition_text.trim_end().ends_with("end"),
                        "Method definition should end with 'end', but got: '{definition_text}'"
                    );
                }
                RubyDefinitionType::SingletonMethod => {
                    assert!(
                        definition_text.trim_start().starts_with("def"),
                        "Singleton method definition should start with 'def', but got: '{definition_text}'"
                    );
                    assert!(
                        definition_text.trim_end().ends_with("end"),
                        "Singleton method definition should end with 'end', but got: '{definition_text}'"
                    );
                }
                RubyDefinitionType::Lambda => {
                    assert!(
                        definition_text.starts_with("LAMBDA_CONSTANT"),
                        "Lambda definition should start with 'LAMBDA_CONSTANT', but got: '{definition_text}'"
                    );
                    assert!(
                        definition_text.ends_with("}"),
                        "Lambda definition should end with '}}', but got: '{definition_text}'"
                    );
                }
                RubyDefinitionType::Proc => {
                    assert!(
                        definition_text.starts_with("proc_variable"),
                        "Proc definition should start with 'proc_variable', but got: '{definition_text}'"
                    );
                    assert!(
                        definition_text.ends_with("}"),
                        "Proc definition should end with '}}', but got: '{definition_text}'"
                    );
                }
            }
        }

        let user_class = definitions
            .iter()
            .find(|d| d.name == "User" && d.definition_type == RubyDefinitionType::Class);
        assert!(user_class.is_some(), "Should find User class");

        let auth_module = definitions.iter().find(|d| {
            d.name == "Authentication" && d.definition_type == RubyDefinitionType::Module
        });
        assert!(auth_module.is_some(), "Should find Authentication module");
    }

    #[test]
    fn test_nested_definition_ranges() {
        let code = r#"
module Outer
  class Inner
    def method_one
      puts "hello"
    end

    def self.class_method
      puts "class method"
    end

    CONSTANT = lambda do |x|
      x.process
    end
  end
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(code, Some("test.rb")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let (ruby_node_fqn_map, _) = build_fqn_and_node_indices(&parse_result.ast);
        let definitions = find_definitions(&matches, &ruby_node_fqn_map);

        // Verify that nested definitions don't overlap incorrectly
        for (i, def1) in definitions.iter().enumerate() {
            for (j, def2) in definitions.iter().enumerate() {
                if i == j {
                    continue;
                }

                let range1 = &def1.match_info.range.byte_offset;
                let range2 = &def2.match_info.range.byte_offset;

                // Check if ranges overlap incorrectly
                let overlaps = !(range1.1 <= range2.0 || range2.1 <= range1.0);

                if overlaps {
                    // If they overlap, one should be completely contained within the other
                    let def1_contains_def2 = range1.0 <= range2.0 && range2.1 <= range1.1;
                    let def2_contains_def1 = range2.0 <= range1.0 && range1.1 <= range2.1;

                    assert!(
                        def1_contains_def2 || def2_contains_def1,
                        "Definitions {} ({:?}) and {} ({:?}) have invalid overlapping ranges: {}-{} vs {}-{}",
                        def1.name,
                        def1.definition_type,
                        def2.name,
                        def2.definition_type,
                        range1.0,
                        range1.1,
                        range2.0,
                        range2.1
                    );
                }
            }
        }
    }

    #[test]
    fn test_single_line_definition_ranges() {
        let code = r#"
class SingleLine; end
module SingleMod; end
def single_method; end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(code, Some("test.rb")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let (ruby_node_fqn_map, _) = build_fqn_and_node_indices(&parse_result.ast);
        let definitions = find_definitions(&matches, &ruby_node_fqn_map);

        for def in &definitions {
            let start_byte = def.match_info.range.byte_offset.0;
            let end_byte = def.match_info.range.byte_offset.1;
            let definition_text = &code[start_byte..end_byte];

            println!("Single-line definition {}: '{}'", def.name, definition_text);

            match def.definition_type {
                RubyDefinitionType::Class => {
                    assert!(
                        definition_text.contains("class") && definition_text.contains("end"),
                        "Single-line class should contain both 'class' and 'end': '{definition_text}'"
                    );
                }
                RubyDefinitionType::Module => {
                    assert!(
                        definition_text.contains("module") && definition_text.contains("end"),
                        "Single-line module should contain both 'module' and 'end': '{definition_text}'"
                    );
                }
                RubyDefinitionType::Method => {
                    assert!(
                        definition_text.contains("def") && definition_text.contains("end"),
                        "Single-line method should contain both 'def' and 'end': '{definition_text}'"
                    );
                }
                _ => {}
            }
        }
    }
}

``````

------ python/python_ast.rs ------
``````
use crate::parser::{SupportedLanguage, load_rules_from_yaml};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use once_cell::sync::Lazy;
use rustc_hash::FxHashMap;

pub const DEFINITIONS_YAML: &str = include_str!("./rules/definitions.yaml");
pub const IMPORTS_YAML: &str = include_str!("./rules/imports.yaml");

pub static PYTHON_RULES: Lazy<String> =
    Lazy::new(|| format!("{DEFINITIONS_YAML}\n---\n{IMPORTS_YAML}"));

pub static RULES_CONFIG: Lazy<Vec<RuleConfig<SupportLang>>> =
    Lazy::new(|| load_rules_from_yaml(&PYTHON_RULES, SupportedLanguage::Python));

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum PythonMatchKind {
    Definition,
    ImportedSymbol,
    Other(String),
}

pub static RULE_ID_KIND_MAP: Lazy<FxHashMap<&'static str, PythonMatchKind>> = Lazy::new(|| {
    let mut m = FxHashMap::default();
    m.insert("python-definitions", PythonMatchKind::Definition);
    m.insert("python-imports", PythonMatchKind::ImportedSymbol);
    m
});

impl PythonMatchKind {
    pub fn from_rule_id(rule_id: &str) -> Self {
        RULE_ID_KIND_MAP
            .get(rule_id)
            .cloned()
            .unwrap_or_else(|| PythonMatchKind::Other(rule_id.to_string()))
    }
}

``````

------ kotlin/kotlin_ast.rs ------
``````
use crate::parser::{SupportedLanguage, load_rules_from_yaml};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;
use std::sync::LazyLock;

pub const DEFINITIONS_YAML: &str = include_str!("./rules/definitions.yaml");
pub const IMPORTS_YAML: &str = include_str!("./rules/imports.yaml");

pub static KOTLIN_RULES: LazyLock<String> =
    LazyLock::new(|| format!("{DEFINITIONS_YAML}\n---\n{IMPORTS_YAML}"));

pub static RULES_CONFIG: LazyLock<Vec<RuleConfig<SupportLang>>> =
    LazyLock::new(|| load_rules_from_yaml(&KOTLIN_RULES, SupportedLanguage::Kotlin));

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum KotlinMatchKind {
    Definition,
    ImportedSymbol,
    Other(String),
}

pub static RULE_ID_KIND_MAP: LazyLock<FxHashMap<&'static str, KotlinMatchKind>> =
    LazyLock::new(|| {
        let mut m = FxHashMap::default();
        m.insert("kotlin-definitions", KotlinMatchKind::Definition);
        m.insert("kotlin-imports", KotlinMatchKind::ImportedSymbol);
        m
    });

impl KotlinMatchKind {
    pub fn from_rule_id(rule_id: &str) -> Self {
        RULE_ID_KIND_MAP
            .get(rule_id)
            .cloned()
            .unwrap_or_else(|| KotlinMatchKind::Other(rule_id.to_string()))
    }
}

``````

------ csharp/csharp_ast.rs ------
``````
use crate::parser::{SupportedLanguage, load_rules_from_yaml};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use once_cell::sync::Lazy;
use rustc_hash::FxHashMap;

pub const DEFINITIONS_YAML: &str = include_str!("./rules/definitions.yaml");

pub static CSHARP_RULES: Lazy<String> = Lazy::new(|| DEFINITIONS_YAML.to_string());

pub static RULES_CONFIG: Lazy<Vec<RuleConfig<SupportLang>>> =
    Lazy::new(|| load_rules_from_yaml(&CSHARP_RULES, SupportedLanguage::CSharp));

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum CSharpMatchKind {
    Definition,
    Other(String),
}

pub static RULE_ID_KIND_MAP: Lazy<FxHashMap<&'static str, CSharpMatchKind>> = Lazy::new(|| {
    let mut m = FxHashMap::default();
    m.insert("csharp-definitions", CSharpMatchKind::Definition);
    m
});

impl CSharpMatchKind {
    pub fn from_rule_id(rule_id: &str) -> Self {
        RULE_ID_KIND_MAP
            .get(rule_id)
            .cloned()
            .unwrap_or_else(|| CSharpMatchKind::Other(rule_id.to_string()))
    }
}

``````

------ python/definitions.rs ------
``````
use crate::python::fqn::find_python_fqn_for_node;
use crate::python::python_ast::PythonMatchKind;
use crate::python::types::{
    PythonDefinitionInfo, PythonDefinitionType, PythonFqn, PythonNodeFqnMap,
};
use crate::rules::MatchWithNodes;
use crate::utils::{Position, Range};
use rustc_hash::FxHashMap;

/// Type-safe constants for capture variable names used in the rule definitions
mod meta_vars {
    pub const CLASS_DEF_NAME: &str = "CLASS_DEF_NAME";
    pub const DECORATED_CLASS_DEF_NAME: &str = "DECORATED_CLASS_DEF_NAME";
    pub const METHOD_DEF_NAME: &str = "METHOD_DEF_NAME";
    pub const DECORATED_METHOD_DEF_NAME: &str = "DECORATED_METHOD_DEF_NAME";
    pub const ASYNC_METHOD_DEF_NAME: &str = "ASYNC_METHOD_DEF_NAME";
    pub const DECORATED_ASYNC_METHOD_DEF_NAME: &str = "DECORATED_ASYNC_METHOD_DEF_NAME";
    pub const FUNCTION_DEF_NAME: &str = "FUNCTION_DEF_NAME";
    pub const DECORATED_FUNCTION_DEF_NAME: &str = "DECORATED_FUNCTION_DEF_NAME";
    pub const ASYNC_FUNCTION_DEF_NAME: &str = "ASYNC_FUNCTION_DEF_NAME";
    pub const DECORATED_ASYNC_FUNCTION_DEF_NAME: &str = "DECORATED_ASYNC_FUNCTION_DEF_NAME";
    pub const LAMBDA_DEF: &str = "LAMBDA_DEF";
    pub const LAMBDA_VARIABLE_NAME: &str = "LAMBDA_VARIABLE_NAME";
    pub const LAMBDA_ATTRIBUTE_NAME: &str = "LAMBDA_ATTRIBUTE_NAME";
}

/// Configuration for extracting different types of definitions
#[derive(Debug)]
struct DefinitionExtractor {
    definition_type: PythonDefinitionType,
    extractor: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<String>,
}

/// Unified entry point for finding definitions with FQN computation
/// This function combines DefinitionExtractor functionality with FQN computation
pub fn find_definitions(
    matches: &[MatchWithNodes],
    node_fqn_map: &PythonNodeFqnMap,
) -> Vec<PythonDefinitionInfo> {
    let mut definitions = Vec::new();

    for match_item in matches {
        // Only process definition matches
        if PythonMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != PythonMatchKind::Definition
        {
            continue;
        }

        // Extract definition based on the captured variables
        if let Some(def_info) = extract_definition_info(match_item, node_fqn_map) {
            definitions.push(def_info);
        }
    }

    definitions
}

/// Create the definition extractors configuration with enhanced env_var tracking
fn create_definition_extractors() -> Vec<DefinitionExtractor> {
    use meta_vars::*;

    vec![
        DefinitionExtractor {
            definition_type: PythonDefinitionType::Class,
            extractor: |env| env.get(CLASS_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: PythonDefinitionType::DecoratedClass,
            extractor: |env| {
                env.get(DECORATED_CLASS_DEF_NAME)
                    .map(|node| node.text.clone())
            },
        },
        DefinitionExtractor {
            definition_type: PythonDefinitionType::Method,
            extractor: |env| env.get(METHOD_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: PythonDefinitionType::DecoratedMethod,
            extractor: |env| {
                env.get(DECORATED_METHOD_DEF_NAME)
                    .map(|node| node.text.clone())
            },
        },
        DefinitionExtractor {
            definition_type: PythonDefinitionType::AsyncMethod,
            extractor: |env| env.get(ASYNC_METHOD_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: PythonDefinitionType::DecoratedAsyncMethod,
            extractor: |env| {
                env.get(DECORATED_ASYNC_METHOD_DEF_NAME)
                    .map(|node| node.text.clone())
            },
        },
        DefinitionExtractor {
            definition_type: PythonDefinitionType::AsyncFunction,
            extractor: |env| {
                env.get(ASYNC_FUNCTION_DEF_NAME)
                    .map(|node| node.text.clone())
            },
        },
        DefinitionExtractor {
            definition_type: PythonDefinitionType::DecoratedAsyncFunction,
            extractor: |env| {
                env.get(DECORATED_ASYNC_FUNCTION_DEF_NAME)
                    .map(|node| node.text.clone())
            },
        },
        DefinitionExtractor {
            definition_type: PythonDefinitionType::Function,
            extractor: |env| env.get(FUNCTION_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: PythonDefinitionType::DecoratedFunction,
            extractor: |env| {
                env.get(DECORATED_FUNCTION_DEF_NAME)
                    .map(|node| node.text.clone())
            },
        },
        DefinitionExtractor {
            definition_type: PythonDefinitionType::Lambda,
            extractor: |env| {
                if env.get(LAMBDA_DEF).is_some() {
                    // For lambda assignments, extract the variable/attribute name
                    if let Some(var_node) = env.get(LAMBDA_VARIABLE_NAME) {
                        Some(var_node.text.clone())
                    } else {
                        env.get(LAMBDA_ATTRIBUTE_NAME)
                            .map(|attr_node| attr_node.text.clone())
                    }
                } else {
                    None
                }
            },
        },
    ]
}

/// Extract definition information that combines DefinitionExtractor with FQN computation
/// and captures all variables
fn extract_definition_info(
    match_item: &MatchWithNodes,
    node_fqn_map: &PythonNodeFqnMap,
) -> Option<PythonDefinitionInfo> {
    let env = &match_item.match_info.meta_var_map;

    // Try each extractor until we find one that matches
    for extractor in create_definition_extractors() {
        if let Some(name) = (extractor.extractor)(env) {
            let fqn = find_fqn_for_definition(&extractor.definition_type, env, node_fqn_map);
            return Some(PythonDefinitionInfo {
                definition_type: extractor.definition_type,
                name,
                fqn,
                match_info: match_item.match_info.clone(),
            });
        }
    }

    None
}

/// Find FQN for a definition by looking up its name node in the FQN map
fn find_fqn_for_definition(
    def_type: &PythonDefinitionType,
    env: &FxHashMap<String, crate::rules::MetaVarNode>,
    node_fqn_map: &PythonNodeFqnMap,
) -> Option<PythonFqn> {
    // Try to find the capture variable for this definition type
    let meta_var_name = match def_type {
        PythonDefinitionType::Class => meta_vars::CLASS_DEF_NAME,
        PythonDefinitionType::DecoratedClass => meta_vars::DECORATED_CLASS_DEF_NAME,
        PythonDefinitionType::Function => meta_vars::FUNCTION_DEF_NAME,
        PythonDefinitionType::DecoratedFunction => meta_vars::DECORATED_FUNCTION_DEF_NAME,
        PythonDefinitionType::AsyncFunction => meta_vars::ASYNC_FUNCTION_DEF_NAME,
        PythonDefinitionType::DecoratedAsyncFunction => {
            meta_vars::DECORATED_ASYNC_FUNCTION_DEF_NAME
        }
        PythonDefinitionType::Method => meta_vars::METHOD_DEF_NAME,
        PythonDefinitionType::AsyncMethod => meta_vars::ASYNC_METHOD_DEF_NAME,
        PythonDefinitionType::DecoratedMethod => meta_vars::DECORATED_METHOD_DEF_NAME,
        PythonDefinitionType::DecoratedAsyncMethod => meta_vars::DECORATED_ASYNC_METHOD_DEF_NAME,
        PythonDefinitionType::Lambda => {
            // For lambdas, find the assignment target
            find_lambda_meta_var(env)
        }
    };

    // Get the environment node for this definition
    if let Some(env_node) = env.get(meta_var_name) {
        let range = Range::new(
            Position::new(env_node.range.0, env_node.range.1),
            Position::new(env_node.range.2, env_node.range.3),
            env_node.byte_offset,
        );

        return find_python_fqn_for_node(range, node_fqn_map);
    }

    None
}

/// Find the appropriate capture variable for lambda definitions
fn find_lambda_meta_var(env: &FxHashMap<String, crate::rules::MetaVarNode>) -> &'static str {
    if env.contains_key(meta_vars::LAMBDA_VARIABLE_NAME) {
        meta_vars::LAMBDA_VARIABLE_NAME
    } else if env.contains_key(meta_vars::LAMBDA_ATTRIBUTE_NAME) {
        meta_vars::LAMBDA_ATTRIBUTE_NAME
    } else {
        meta_vars::LAMBDA_DEF
    }
}

#[cfg(test)]
mod definition_tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::python::fqn::{build_fqn_index, python_fqn_to_string};
    use crate::rules::{RuleManager, run_rules};

    fn test_definition_extraction(
        code: &str,
        expected_definitions: Vec<(&str, PythonDefinitionType, &str)>, // (name, type, expected_fqn)
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::Python);
        let parse_result = parser.parse(code, Some("test.py")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Python);
        let matches = run_rules(&parse_result.ast, Some("test.py"), &rule_manager);

        let node_fqn_map = build_fqn_index(&parse_result.ast);
        let definitions = find_definitions(&matches, &node_fqn_map);

        println!("Found {} definitions:", definitions.len());
        for def in &definitions {
            let fqn_str = def
                .fqn
                .as_ref()
                .map(python_fqn_to_string)
                .unwrap_or_else(|| "None".to_string());
            println!("  {:?}: {} -> {}", def.definition_type, def.name, fqn_str);
        }

        assert_eq!(
            definitions.len(),
            expected_definitions.len(),
            "Expected {} definitions, found {}",
            expected_definitions.len(),
            definitions.len()
        );

        for (expected_name, expected_type, expected_fqn) in expected_definitions {
            let matching_def = definitions
                .iter()
                .find(|d| d.name == expected_name && d.definition_type == expected_type)
                .unwrap_or_else(|| {
                    panic!("Could not find definition: {expected_name} of type {expected_type:?}")
                });

            let actual_fqn = matching_def
                .fqn
                .as_ref()
                .unwrap_or_else(|| panic!("Expected FQN for {expected_name}, but found None"));
            let actual_fqn_str = python_fqn_to_string(actual_fqn);
            assert_eq!(
                actual_fqn_str, expected_fqn,
                "FQN mismatch for {expected_name}: expected '{expected_fqn}', got '{actual_fqn_str}'"
            );
        }
        println!("✅ All assertions passed for: {description}\n");
    }

    #[test]
    fn test_simple_function_definition() {
        let code = r#"
def simple_function(x: int, y: str = "default") -> bool:
    return len(y) > x
        "#;
        let expected_definitions = vec![(
            "simple_function",
            PythonDefinitionType::Function,
            "simple_function",
        )];
        test_definition_extraction(code, expected_definitions, "Simple function definition");
    }

    #[test]
    fn test_generator_function_definition() {
        let code = r#"
def generator_function():
    yield 1
    yield 2
        "#;
        let expected_definitions = vec![(
            "generator_function",
            PythonDefinitionType::Function,
            "generator_function",
        )];
        test_definition_extraction(code, expected_definitions, "Generator definition");
    }

    #[test]
    fn test_decorated_function_definition() {
        let code = r#"
@staticmethod
@property
def decorated_function():
    pass
        "#;
        let expected_definitions = vec![(
            "decorated_function",
            PythonDefinitionType::DecoratedFunction,
            "decorated_function",
        )];
        test_definition_extraction(code, expected_definitions, "Decorated function definition");
    }

    #[test]
    fn test_async_function_definition() {
        let code = r#"
async def async_function():
    pass
        "#;
        let expected_definitions = vec![(
            "async_function",
            PythonDefinitionType::AsyncFunction,
            "async_function",
        )];
        test_definition_extraction(
            code,
            expected_definitions,
            "Asynchronous function definition",
        );
    }

    #[test]
    fn test_decorated_async_function_definition() {
        let code = r#"
@decorator
async def decorated_async_function():
    pass
        "#;
        let expected_definitions = vec![(
            "decorated_async_function",
            PythonDefinitionType::DecoratedAsyncFunction,
            "decorated_async_function",
        )];
        test_definition_extraction(
            code,
            expected_definitions,
            "Decorated asynchronous function definition",
        );
    }

    #[test]
    fn test_lambda_function_definition() {
        let code = r#"
module_lambda = lambda x: x * 2
        "#;
        let expected_definitions = vec![(
            "module_lambda",
            PythonDefinitionType::Lambda,
            "module_lambda",
        )];
        test_definition_extraction(code, expected_definitions, "Module-level lambda definition");
    }

    #[test]
    fn test_nested_function_definitions() {
        let code = r#"
def outer_function():
    def inner_function():
        pass
    
    inner_lambda = lambda x: x
    return inner_function
        "#;
        let expected_definitions = vec![
            (
                "outer_function",
                PythonDefinitionType::Function,
                "outer_function",
            ),
            (
                "inner_function",
                PythonDefinitionType::Function,
                "outer_function.inner_function",
            ),
            (
                "inner_lambda",
                PythonDefinitionType::Lambda,
                "outer_function.inner_lambda",
            ),
        ];
        test_definition_extraction(code, expected_definitions, "Nested function definitions");
    }

    #[test]
    fn test_simple_class_definition() {
        let code = r#"
class SimpleClass:
    class_var = 42
        "#;
        let expected_definitions =
            vec![("SimpleClass", PythonDefinitionType::Class, "SimpleClass")];
        test_definition_extraction(code, expected_definitions, "Simple class definition");
    }

    #[test]
    fn test_decorated_class_definition() {
        let code = r#"
from dataclasses import dataclass
@dataclass
class DecoratedClass:
    field: int
        "#;
        let expected_definitions = vec![(
            "DecoratedClass",
            PythonDefinitionType::DecoratedClass,
            "DecoratedClass",
        )];
        test_definition_extraction(code, expected_definitions, "Decorated class definition");
    }

    #[test]
    fn test_method_definitions() {
        let code = r#"
class MyClass:
    def method(self):
        self.attr_lambda = lambda x: x * 2
    
    async def async_method(self):
        pass
    
    def nested_method(self):
        def inner_function():
            pass
    
    @classmethod
    def decorated_method(cls):
        pass
    
    @classmethod
    async def decorated_async_method(cls):
        pass
    
    lambda_method = lambda self: self.class_var * 2
        "#;
        let expected_definitions = vec![
            ("MyClass", PythonDefinitionType::Class, "MyClass"),
            ("method", PythonDefinitionType::Method, "MyClass.method"),
            (
                "self.attr_lambda",
                PythonDefinitionType::Lambda,
                "MyClass.method.self#attr_lambda",
            ),
            (
                "async_method",
                PythonDefinitionType::AsyncMethod,
                "MyClass.async_method",
            ),
            (
                "nested_method",
                PythonDefinitionType::Method,
                "MyClass.nested_method",
            ),
            (
                "inner_function",
                PythonDefinitionType::Function,
                "MyClass.nested_method.inner_function",
            ),
            (
                "decorated_method",
                PythonDefinitionType::DecoratedMethod,
                "MyClass.decorated_method",
            ),
            (
                "decorated_async_method",
                PythonDefinitionType::DecoratedAsyncMethod,
                "MyClass.decorated_async_method",
            ),
            (
                "lambda_method",
                PythonDefinitionType::Lambda,
                "MyClass.lambda_method",
            ),
        ];
        test_definition_extraction(code, expected_definitions, "Class method definitions");
    }

    #[test]
    fn test_nested_class_definitions() {
        let code = r#"
class NestedClass:
    class InnerClass:
        class_var = 42
        "#;
        let expected_definitions = vec![
            ("NestedClass", PythonDefinitionType::Class, "NestedClass"),
            (
                "InnerClass",
                PythonDefinitionType::Class,
                "NestedClass.InnerClass",
            ),
        ];
        test_definition_extraction(code, expected_definitions, "Class method definitions");
    }
}

``````

------ typescript/imports.rs ------
``````
use crate::imports::ImportIdentifier;
use crate::rules::MatchWithNodes;
use crate::typescript::fqn::find_typescript_fqn_for_node;
use crate::typescript::types::{
    TypeScriptImportType, TypeScriptImportedSymbolInfo, TypeScriptNodeFqnMap,
};
use crate::typescript::typescript_ast::TypeScriptMatchKind;
use crate::utils::{Position, Range};
use rustc_hash::FxHashMap;

/// Configuration for extracting different types of imports
#[derive(Debug)]
struct ImportedSymbolExtractor {
    import_type: TypeScriptImportType,
    import_path: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<String>,
    identifier: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<ImportIdentifier>,
    env_node:
        fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<&crate::rules::MetaVarNode>,
}

/// Unified entry point for finding imported symbols
pub fn find_imports(
    matches: &[MatchWithNodes],
    node_fqn_map: &TypeScriptNodeFqnMap,
) -> Vec<TypeScriptImportedSymbolInfo> {
    let mut imported_symbols = Vec::new();

    for match_item in matches {
        // Only process import matches
        if TypeScriptMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != TypeScriptMatchKind::Import
        {
            continue;
        }

        // Extract imported symbol based on the captured variables
        if let Some(imported_symbol_info) = extract_imported_symbol_info(match_item, node_fqn_map) {
            imported_symbols.push(imported_symbol_info);
        }
    }

    imported_symbols
}

/// Create the imported symbol extractors configuration
fn create_imported_symbol_extractors() -> Vec<ImportedSymbolExtractor> {
    use crate::typescript::types::ts_import_meta_vars::*;
    vec![
        // Default imports: import React from 'react'
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::DefaultImport,
            import_path: |env| {
                env.get(DEFAULT_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(DEFAULT_IMPORT_NAME)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            env_node: |env| env.get(DEFAULT_IMPORT_NAME),
        },
        // Named imports: import { useState } from 'react'
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::NamedImport,
            import_path: |env| {
                env.get(NAMED_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(NAMED_IMPORT_NAME)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            env_node: |env| env.get(NAMED_IMPORT_NAME),
        },
        // Aliased imports: import { Component as ReactComponent } from 'react'
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::AliasedImport,
            import_path: |env| {
                env.get(ALIASED_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(ALIASED_IMPORT_ORIGINAL)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier {
                        name,
                        alias: env.get(ALIASED_IMPORT_ALIAS).map(|node| node.text.clone()),
                    })
            },
            env_node: |env| env.get(ALIASED_IMPORT_ALIAS),
        },
        // Require imports: const fs = require('fs')
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::SvaRequireOrImport,
            import_path: |env| {
                env.get(SVA_REQUIRE_OR_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(SVA_REQUIRE_OR_IMPORT_NAME)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            env_node: |env| env.get(SVA_REQUIRE_OR_IMPORT_NAME),
        },
        // Destructured require: const { readFile } = require('fs')
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::DestructuredImportOrRequire,
            import_path: |env| {
                env.get(DESTRUCTURED_REQUIRE_OR_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(DESTRUCTURED_REQUIRE_OR_IMPORT_NAME)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            env_node: |env| env.get(DESTRUCTURED_REQUIRE_OR_IMPORT_NAME),
        },
        // Aliased require: const { readFile: fsRead } = require('fs')
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::AliasedImportOrRequire,
            import_path: |env| {
                env.get(ALIASED_REQUIRE_OR_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(ALIASED_REQUIRE_OR_IMPORT_NAME)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier {
                        name,
                        alias: env
                            .get(ALIASED_REQUIRE_OR_IMPORT_ALIAS)
                            .map(|node| node.text.clone()),
                    })
            },
            env_node: |env| env.get(ALIASED_REQUIRE_OR_IMPORT_ALIAS),
        },
        // Import-require: import express = require('express')
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::ImportAndRequire,
            import_path: |env| {
                env.get(IMPORT_AND_REQUIRE_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(IMPORT_AND_REQUIRE_NAME)
                    .map(|node| node.text.clone())
                    .map(|name| ImportIdentifier { name, alias: None })
            },
            env_node: |env| env.get(IMPORT_AND_REQUIRE_NAME),
        },
        // Namespace imports: import * as React from 'react'
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::NamespaceImport,
            import_path: |env| {
                env.get(NAMESPACE_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |env| {
                env.get(NAMESPACE_IMPORT_NAME)
                    .map(|node| node.text.clone())
                    .map(|alias| ImportIdentifier {
                        name: "*".to_string(),
                        alias: Some(alias),
                    })
            },
            env_node: |env| env.get(NAMESPACE_IMPORT_NAME),
        },
        // Side effect imports: import 'reflect-metadata'
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::SideEffectImport,
            import_path: |env| {
                env.get(SIDE_EFFECT_IMPORT_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |_env| None, // Side effect imports don't have identifiers
            env_node: |env| env.get(SIDE_EFFECT_IMPORT_SOURCE),
        },
        // Require side effect: either(require('reflect-metadata'), import('reflect-metadata'))
        ImportedSymbolExtractor {
            import_type: TypeScriptImportType::SideEffectImportOrRequire,
            import_path: |env| {
                env.get(SIDE_EFFECT_IMPORT_OR_REQUIRE_SOURCE)
                    .map(|node| clean_source_string(&node.text))
            },
            identifier: |_env| None, // Side effect requires don't have identifiers
            env_node: |env| env.get(SIDE_EFFECT_IMPORT_OR_REQUIRE_SOURCE),
        },
    ]
}

/// Helper function to clean source strings by removing quotes
fn clean_source_string(source: &str) -> String {
    source
        .trim_start_matches(['\'', '"'])
        .trim_end_matches(['\'', '"'])
        .to_string()
}

fn extract_imported_symbol_info(
    match_item: &MatchWithNodes,
    node_fqn_map: &TypeScriptNodeFqnMap,
) -> Option<TypeScriptImportedSymbolInfo> {
    let env = &match_item.match_info.meta_var_map;

    // Try each extractor until we find one that matches
    // Each extractor will only match if its specific meta variables are present
    for extractor in create_imported_symbol_extractors() {
        if let Some(import_path) = (extractor.import_path)(env) {
            if let Some(env_node) = (extractor.env_node)(env) {
                let range = Range::new(
                    Position::new(env_node.range.0, env_node.range.1),
                    Position::new(env_node.range.2, env_node.range.3),
                    env_node.byte_offset,
                );
                let scope = find_typescript_fqn_for_node(&range, node_fqn_map);
                return Some(TypeScriptImportedSymbolInfo {
                    import_type: extractor.import_type,
                    import_path,
                    identifier: (extractor.identifier)(env),
                    range,
                    scope,
                });
            }
        }
    }

    None
}

#[cfg(test)]
mod import_tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};
    use crate::typescript::fqn::build_fqn_and_node_indices;
    use rustc_hash::FxHashSet;

    fn test_import_extraction(
        code: &str,
        expected_imported_symbols: Vec<(TypeScriptImportType, &str, Option<ImportIdentifier>)>,
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some("test.ts"), &rule_manager);

        let node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let imported_symbols = find_imports(&matches, &node_fqn_map);

        for symbol in &imported_symbols {
            println!("symbol: {symbol:?}");
        }

        assert_eq!(
            imported_symbols.len(),
            expected_imported_symbols.len(),
            "Expected {} imported symbols, found {}",
            expected_imported_symbols.len(),
            imported_symbols.len()
        );

        let ranges = FxHashSet::from_iter(imported_symbols.iter().map(|i| i.range.byte_offset));
        assert_eq!(
            ranges.len(),
            imported_symbols.len(),
            "Imported symbols have duplicate ranges"
        );

        println!("Found {} imported symbols:", imported_symbols.len());
        for (expected_type, expected_path, expected_identifier) in expected_imported_symbols {
            let _matching_symbol = imported_symbols
                .iter()
                .find(|i| {
                    i.import_type == expected_type
                        && i.import_path == expected_path
                        && i.identifier == expected_identifier.clone()
                })
                .unwrap_or_else(|| {
                    panic!(
                        "Could not find: type={:?}, path={}, name={:?}, alias={:?}",
                        expected_type,
                        expected_path,
                        expected_identifier.as_ref().unwrap().name,
                        expected_identifier.as_ref().unwrap().alias
                    )
                });

            if expected_identifier.is_some() {
                println!(
                    "Found: type={:?}, path={}, name={:?}, alias={:?}",
                    expected_type,
                    expected_path,
                    expected_identifier.as_ref().unwrap().name,
                    expected_identifier.as_ref().unwrap().alias
                );
            } else {
                println!(
                    "Found: type={:?}, path={}, name={:?}, alias={:?}",
                    expected_type, expected_path, "None", "None"
                );
            }
        }
        println!("✅ All assertions passed for: {description}\n");
    }

    #[test]
    fn test_import_extraction_typescript_code() -> crate::Result<()> {
        let path = "src/typescript/fixtures/typescript/imports.ts";
        let code = std::fs::read_to_string(path)?;
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(&code, Some("test.ts")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some("test.ts"), &rule_manager);

        let node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        for symbol in &find_imports(&matches, &node_fqn_map) {
            println!(
                "Found: type={:?}, path={}, name={:?}, alias={:?}",
                symbol.import_type, symbol.import_path, "None", "None"
            );
            let range = symbol.range;
            println!("Imported symbol range: {range:?}");
        }

        Ok(())
    }

    #[test]
    fn test_mixed_imports() -> crate::Result<()> {
        let code = r#"
        import React, { useState, useEffect, banana as apple } from 'react';
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::DefaultImport,
                "react",
                Some(ImportIdentifier {
                    name: "React".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "useState".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "useEffect".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::AliasedImport,
                "react",
                Some(ImportIdentifier {
                    name: "banana".to_string(),
                    alias: Some("apple".to_string()),
                }),
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Mixed imports");
        Ok(())
    }

    #[test]
    fn test_sva_require_or_import() -> crate::Result<()> {
        let code = r#"
        const VAR_NAME_1 = await require("hello1");
        const VAR_NAME_2 = require("hello2");
        const VAR_NAME_3 = import("hello3");
        const VAR_NAME_4 = await import("hello4");
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::SvaRequireOrImport,
                "hello1",
                Some(ImportIdentifier {
                    name: "VAR_NAME_1".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::SvaRequireOrImport,
                "hello2",
                Some(ImportIdentifier {
                    name: "VAR_NAME_2".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::SvaRequireOrImport,
                "hello3",
                Some(ImportIdentifier {
                    name: "VAR_NAME_3".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::SvaRequireOrImport,
                "hello4",
                Some(ImportIdentifier {
                    name: "VAR_NAME_4".to_string(),
                    alias: None,
                }),
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "SvaRequireOrImport");
        Ok(())
    }

    #[test]
    fn test_import_with_assignment() -> crate::Result<()> {
        let code = r#"
        import express = require('express');
        "#;
        let expected_imported_symbols = vec![(
            TypeScriptImportType::ImportAndRequire,
            "express",
            Some(ImportIdentifier {
                name: "express".to_string(),
                alias: None,
            }),
        )];
        test_import_extraction(code, expected_imported_symbols, "Import with assignment");
        Ok(())
    }

    #[test]
    fn test_advanced_import_or_require() -> crate::Result<()> {
        // const { NAME: ALIAS } = opt<await> either(require('SOURCE'), import('SOURCE'))
        // const { NAME } = opt<await> either(require('SOURCE'), import('SOURCE'))
        let code = r#"
        const { VAR_NAME_1: ALIAS_1 } = await require("hello1");
        const { VAR_NAME_2: ALIAS_2 } = require("hello2");
        const { VAR_NAME_3: ALIAS_3 } = import("hello3");
        const { VAR_NAME_4: ALIAS_4 } = await import("hello4");
        const { VAR_NAME_5 } = await require("hello5");
        const { VAR_NAME_6 } = require("hello6");
        const { VAR_NAME_7 } = import("hello7");
        const { VAR_NAME_8 } = await import("hello8");
        const { VAR_NAME_9: ALIAS_9, VAR_NAME_10: ALIAS_10 } = await require("hello9");
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "hello1",
                Some(ImportIdentifier {
                    name: "VAR_NAME_1".to_string(),
                    alias: Some("ALIAS_1".to_string()),
                }),
            ),
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "hello2",
                Some(ImportIdentifier {
                    name: "VAR_NAME_2".to_string(),
                    alias: Some("ALIAS_2".to_string()),
                }),
            ),
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "hello3",
                Some(ImportIdentifier {
                    name: "VAR_NAME_3".to_string(),
                    alias: Some("ALIAS_3".to_string()),
                }),
            ),
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "hello4",
                Some(ImportIdentifier {
                    name: "VAR_NAME_4".to_string(),
                    alias: Some("ALIAS_4".to_string()),
                }),
            ),
            (
                TypeScriptImportType::DestructuredImportOrRequire,
                "hello5",
                Some(ImportIdentifier {
                    name: "VAR_NAME_5".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::DestructuredImportOrRequire,
                "hello6",
                Some(ImportIdentifier {
                    name: "VAR_NAME_6".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::DestructuredImportOrRequire,
                "hello7",
                Some(ImportIdentifier {
                    name: "VAR_NAME_7".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::DestructuredImportOrRequire,
                "hello8",
                Some(ImportIdentifier {
                    name: "VAR_NAME_8".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "hello9",
                Some(ImportIdentifier {
                    name: "VAR_NAME_9".to_string(),
                    alias: Some("ALIAS_9".to_string()),
                }),
            ),
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "hello9",
                Some(ImportIdentifier {
                    name: "VAR_NAME_10".to_string(),
                    alias: Some("ALIAS_10".to_string()),
                }),
            ),
        ];
        test_import_extraction(
            code,
            expected_imported_symbols,
            "Advanced import or require",
        );
        Ok(())
    }

    #[test]
    fn test_dynamic_imports() -> crate::Result<()> {
        let code = r#"
        await import('reflect-metadata-3');
        import('reflect-metadata-4');
        await require('reflect-metadata-5');
        require('reflect-metadata-6');
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::SideEffectImportOrRequire,
                "reflect-metadata-3",
                None,
            ),
            (
                TypeScriptImportType::SideEffectImportOrRequire,
                "reflect-metadata-4",
                None,
            ),
            (
                TypeScriptImportType::SideEffectImportOrRequire,
                "reflect-metadata-5",
                None,
            ),
            (
                TypeScriptImportType::SideEffectImportOrRequire,
                "reflect-metadata-6",
                None,
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Dynamic imports");
        Ok(())
    }

    #[test]
    fn test_require_imports_advanced() -> crate::Result<()> {
        let code = r#"
        const APP = require('SOURCE_1');
        const { BigApple } = require('SOURCE_2');
        const { MyApp : MyAppAlias } = require('SOURCE_3');
        const { MyApp : MyAppAlias, BigApple } = require('SOURCE_4');
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::SvaRequireOrImport,
                "SOURCE_1",
                Some(ImportIdentifier {
                    name: "APP".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::DestructuredImportOrRequire,
                "SOURCE_2",
                Some(ImportIdentifier {
                    name: "BigApple".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "SOURCE_3",
                Some(ImportIdentifier {
                    name: "MyApp".to_string(),
                    alias: Some("MyAppAlias".to_string()),
                }),
            ),
            (
                TypeScriptImportType::AliasedImportOrRequire,
                "SOURCE_4",
                Some(ImportIdentifier {
                    name: "MyApp".to_string(),
                    alias: Some("MyAppAlias".to_string()),
                }),
            ),
            (
                TypeScriptImportType::DestructuredImportOrRequire,
                "SOURCE_4",
                Some(ImportIdentifier {
                    name: "BigApple".to_string(),
                    alias: None,
                }),
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Require imports");
        Ok(())
    }

    #[test]
    fn test_side_effect_imports_all() -> crate::Result<()> {
        let code = r#"
        import 'reflect-metadata';
        require('reflect-metadata-2');
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::SideEffectImport,
                "reflect-metadata",
                None,
            ),
            (
                TypeScriptImportType::SideEffectImportOrRequire,
                "reflect-metadata-2",
                None,
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Side effect imports");
        Ok(())
    }

    #[test]
    fn test_namespace_imports() {
        let code = r#"
        import * as React from 'react';
        import * as fs from 'fs';
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::NamespaceImport,
                "react",
                Some(ImportIdentifier {
                    name: "*".to_string(),
                    alias: Some("React".to_string()),
                }),
            ),
            (
                TypeScriptImportType::NamespaceImport,
                "fs",
                Some(ImportIdentifier {
                    name: "*".to_string(),
                    alias: Some("fs".to_string()),
                }),
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Namespace imports");
    }

    #[test]
    fn test_type_only_imports() {
        let code = r#"
        import type { FC } from 'react';
        import type React from 'react';
        import { type FC2 } from 'react';
        import { type FC3, type FC4 } from 'react';
        import type { FC5, FC6 } from 'react';
        import type { FC7 as FC8 } from 'react';
        import { type FC9 as FC10 } from 'react';
        "#;
        let expected_imported_symbols = vec![
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::DefaultImport,
                "react",
                Some(ImportIdentifier {
                    name: "React".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC2".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC3".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC4".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC5".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::NamedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC6".to_string(),
                    alias: None,
                }),
            ),
            (
                TypeScriptImportType::AliasedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC7".to_string(),
                    alias: Some("FC8".to_string()),
                }),
            ),
            (
                TypeScriptImportType::AliasedImport,
                "react",
                Some(ImportIdentifier {
                    name: "FC9".to_string(),
                    alias: Some("FC10".to_string()),
                }),
            ),
        ];
        test_import_extraction(code, expected_imported_symbols, "Type only imports");
    }
}

``````

------ kotlin/definitions.rs ------
``````
use crate::kotlin::kotlin_ast::KotlinMatchKind;
use crate::kotlin::types::{
    KotlinDefinitionInfo, KotlinDefinitionType, KotlinFqn, KotlinNodeFqnMap,
};
use crate::rules::{MatchWithNodes, MetaVarNode};
use once_cell::sync::Lazy;
use rustc_hash::FxHashMap;

/// Type-safe constants for capture variable names used in Kotlin rule definitions
pub mod meta_vars {
    pub const CLASS_DEF_NAME: &str = "CLASS_DEF_NAME";
    pub const DATA_CLASS_DEF_NAME: &str = "DATA_CLASS_DEF_NAME";
    pub const VALUE_CLASS_DEF_NAME: &str = "VALUE_CLASS_DEF_NAME";
    pub const FUNCTION_DEF_NAME: &str = "FUNCTION_DEF_NAME";
    pub const PROPERTY_DEF_NAME: &str = "PROPERTY_DEF_NAME";
    pub const COMPANION_OBJECT_DEF: &str = "COMPANION_OBJECT_DEF";
    pub const CONSTRUCTOR_DEF: &str = "CONSTRUCTOR_DEF";
    pub const PACKAGE_NAME: &str = "PACKAGE_NAME";
    pub const OBJECT_DEF_NAME: &str = "OBJECT_DEF_NAME";
    pub const ENUM_ENTRY_DEF_NAME: &str = "ENUM_ENTRY_DEF_NAME";
    pub const INTERFACE_DEF_NAME: &str = "INTERFACE_DEF_NAME";
    pub const ENUM_DEF_NAME: &str = "ENUM_DEF_NAME";
    pub const ANNOTATION_CLASS_DEF_NAME: &str = "ANNOTATION_CLASS_DEF_NAME";
    pub const LAMBDA_DEF_NAME: &str = "LAMBDA_DEF_NAME";
}

/// Configuration for extracting different types of definitions
/// Each extractor is configured with a specific definition type and extraction function
#[derive(Debug)]
struct DefinitionExtractor {
    /// The type of definition this extractor handles
    definition_type: KotlinDefinitionType,
    /// Function that extracts the definition name from captured meta variables
    extractor: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<&MetaVarNode>,
    /// Function that extracts the definition name from captured meta variables
    extract_name: fn(&MetaVarNode) -> String,
}

/// Unified entry point for finding definitions with FQN computation
/// This function combines DefinitionExtractor functionality with FQN computation
/// and ensures all meta_vars are captured for each definition
pub fn find_definitions(
    matches: &[MatchWithNodes],
    kotlin_node_fqn_map: &KotlinNodeFqnMap,
) -> Vec<KotlinDefinitionInfo> {
    let mut definitions = Vec::new();

    for match_item in matches {
        // Only process definition matches
        if KotlinMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != KotlinMatchKind::Definition
        {
            continue;
        }

        // Extract definition based on the captured variables
        if let Some(def_info) = extract_definition_info(match_item, kotlin_node_fqn_map) {
            definitions.push(def_info);
        }
    }

    definitions
}

static DEFINITIONS_EXTRACTORS: Lazy<Vec<DefinitionExtractor>> = Lazy::new(|| {
    use meta_vars::*;

    vec![
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::Class,
            extractor: |env| env.get(CLASS_DEF_NAME),
            extract_name: |node| node.text.clone(),
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::DataClass,
            extractor: |env| env.get(DATA_CLASS_DEF_NAME),
            extract_name: |node| node.text.clone(),
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::ValueClass,
            extractor: |env| env.get(VALUE_CLASS_DEF_NAME),
            extract_name: |node| node.text.clone(),
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::Function,
            extractor: |env| env.get(FUNCTION_DEF_NAME),
            extract_name: |node| node.text.clone(),
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::Property,
            extractor: |env| env.get(PROPERTY_DEF_NAME),
            extract_name: |node| node.text.clone(),
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::CompanionObject,
            extractor: |env| env.get(COMPANION_OBJECT_DEF),
            extract_name: |_| "Companion".to_string(),
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::Constructor,
            extractor: |env| env.get(CONSTRUCTOR_DEF),
            extract_name: |_| "<init>".to_string(),
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::Object,
            extractor: |env| env.get(OBJECT_DEF_NAME),
            extract_name: |node| node.text.clone(),
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::EnumEntry,
            extractor: |env| env.get(ENUM_ENTRY_DEF_NAME),
            extract_name: |node| node.text.clone(),
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::Interface,
            extractor: |env| env.get(INTERFACE_DEF_NAME),
            extract_name: |node| node.text.clone(),
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::Enum,
            extractor: |env| env.get(ENUM_DEF_NAME),
            extract_name: |node| node.text.clone(),
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::AnnotationClass,
            extractor: |env| env.get(ANNOTATION_CLASS_DEF_NAME),
            extract_name: |node| node.text.clone(),
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::Lambda,
            extractor: |env| env.get(LAMBDA_DEF_NAME),
            extract_name: |node| node.text.clone(),
        },
    ]
});

/// Extract definition information that combines DefinitionExtractor with FQN computation
/// and captures all variables. This function handles the core logic of extracting
/// definition information from AST matches.
fn extract_definition_info(
    match_item: &MatchWithNodes,
    kotlin_node_fqn_map: &KotlinNodeFqnMap,
) -> Option<KotlinDefinitionInfo> {
    let env = &match_item.match_info.meta_var_map;

    // Try each extractor until we find one that matches
    for extractor in &*DEFINITIONS_EXTRACTORS {
        if let Some(node) = (extractor.extractor)(env) {
            // Try to find FQN for this definition
            let fqn = find_fqn_for_definition(match_item, kotlin_node_fqn_map);

            return Some(KotlinDefinitionInfo::new(
                extractor.definition_type,
                (extractor.extract_name)(node),
                fqn.cloned(),
                match_item.match_info.clone(),
            ));
        }
    }

    None
}

/// Find FQN for a definition by looking up its name node in the Java FQN map
/// Returns the Java FQN with metadata directly
fn find_fqn_for_definition<'a>(
    match_item: &MatchWithNodes,
    node_fqn_map: &'a KotlinNodeFqnMap,
) -> Option<&'a KotlinFqn> {
    let range = match_item.match_info.range;

    node_fqn_map.get(&range).map(|(_, fqn)| fqn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kotlin::fqn::{build_fqn_and_node_indices, kotlin_fqn_to_string};
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};

    /// Helper function to test a definition type with a code snippet
    fn test_definition_extraction(
        code: &str,
        expected_definitions: Vec<(&str, KotlinDefinitionType, &str)>, // (name, type, expected_fqn)
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(code, Some("test.kt")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Kotlin);
        let matches = run_rules(&parse_result.ast, Some("test.kt"), &rule_manager);

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        // print keys
        for key in kotlin_node_fqn_map.keys() {
            println!("Kotlin node FQN map key: {key:?}");
        }

        let definitions = find_definitions(&matches, &kotlin_node_fqn_map);

        // print definitions
        for def in &definitions {
            println!("Definition: {:?}", def.match_info.matched);
        }

        println!("Found {} definitions:", definitions.len());
        for def in &definitions {
            let fqn_str = def
                .fqn
                .as_ref()
                .map(kotlin_fqn_to_string)
                .unwrap_or_else(|| "None".to_string());
            println!("  {:?}: {} -> {}", def.definition_type, def.name, fqn_str);
        }

        assert_eq!(
            definitions.len(),
            expected_definitions.len(),
            "Expected {} definitions, found {}",
            expected_definitions.len(),
            definitions.len()
        );

        for (expected_name, expected_type, expected_fqn) in expected_definitions {
            let matching_defs: Vec<_> = definitions
                .iter()
                .filter(|d| d.name == expected_name && d.definition_type == expected_type)
                .collect();

            assert!(
                !matching_defs.is_empty(),
                "Could not find definition: {expected_name} of type {expected_type:?}"
            );

            matching_defs
                .iter()
                .find(|d| {
                    let actual_fqn = d.fqn.as_ref().unwrap_or_else(|| {
                        panic!("Expected FQN for {expected_name}, but found None")
                    });
                    let actual_fqn_str = kotlin_fqn_to_string(actual_fqn);
                    actual_fqn_str == expected_fqn
                })
                .unwrap_or_else(|| {
                    panic!(
                        "Found definition {expected_name} of type {expected_type:?} but with different FQN than expected '{expected_fqn}'"
                    )
                });
        }
    }

    #[test]
    fn test_kotlin_code_with_package_definitions() {
        test_definition_extraction(
            r#"
            package com.example.test

            const val MY_CONSTANT = 1

            class MyClass {
                val myProperty = 1
            }
            "#,
            vec![
                (
                    "MyClass",
                    KotlinDefinitionType::Class,
                    "com.example.test.MyClass",
                ),
                (
                    "MY_CONSTANT",
                    KotlinDefinitionType::Property,
                    "com.example.test.MY_CONSTANT",
                ),
                (
                    "myProperty",
                    KotlinDefinitionType::Property,
                    "com.example.test.MyClass.myProperty",
                ),
            ],
            "Package with class and property",
        );
    }

    #[test]
    fn test_kotlin_code_with_class_definitions() {
        test_definition_extraction(
            r#"
            class MyClass(
                val myConstructorParameter: Int
            ) {
                val myProperty = 1

                fun myMethod() {
                    println("Hello, World!")
                }
            }
            "#,
            vec![
                ("MyClass", KotlinDefinitionType::Class, "MyClass"),
                (
                    "<init>",
                    KotlinDefinitionType::Constructor,
                    "MyClass.<init>",
                ),
                (
                    "myConstructorParameter",
                    KotlinDefinitionType::Property,
                    "MyClass.myConstructorParameter",
                ),
                (
                    "myProperty",
                    KotlinDefinitionType::Property,
                    "MyClass.myProperty",
                ),
                (
                    "myMethod",
                    KotlinDefinitionType::Function,
                    "MyClass.myMethod",
                ),
            ],
            "Basic class with property and method",
        );
    }

    #[test]
    fn test_kotlin_code_with_companion_object() {
        test_definition_extraction(
            r#"
            class MyClass {
                companion object {
                    val myProperty = 1

                    fun myMethod() {
                        println("Hello, World!")
                    }
                }
            }
            "#,
            vec![
                ("MyClass", KotlinDefinitionType::Class, "MyClass"),
                (
                    "Companion",
                    KotlinDefinitionType::CompanionObject,
                    "MyClass.Companion",
                ),
                (
                    "myProperty",
                    KotlinDefinitionType::Property,
                    "MyClass.Companion.myProperty",
                ),
                (
                    "myMethod",
                    KotlinDefinitionType::Function,
                    "MyClass.Companion.myMethod",
                ),
            ],
            "Class with companion object",
        );
    }

    #[test]
    fn test_kotlin_code_with_constructor() {
        test_definition_extraction(
            r#"
            open class MyClass {
                constructor(a: Int) {
                    println("Constructor with Int")
                }

                constructor(a: String) {
                    println("Constructor with String")
                }
            }
            "#,
            vec![
                ("MyClass", KotlinDefinitionType::Class, "MyClass"),
                (
                    "<init>",
                    KotlinDefinitionType::Constructor,
                    "MyClass.<init>",
                ),
                (
                    "<init>",
                    KotlinDefinitionType::Constructor,
                    "MyClass.<init>",
                ),
            ],
            "Class with multiple constructors",
        );
    }

    #[test]
    fn test_kotlin_code_with_nested_classes() {
        test_definition_extraction(
            r#"
            class OuterClass {
                data class InnerClass {
                    val myProperty = 1

                    fun innerMethod() {
                        println("Inner method")
                    }
                }
            }
            "#,
            vec![
                ("OuterClass", KotlinDefinitionType::Class, "OuterClass"),
                (
                    "InnerClass",
                    KotlinDefinitionType::DataClass,
                    "OuterClass.InnerClass",
                ),
                (
                    "myProperty",
                    KotlinDefinitionType::Property,
                    "OuterClass.InnerClass.myProperty",
                ),
                (
                    "innerMethod",
                    KotlinDefinitionType::Function,
                    "OuterClass.InnerClass.innerMethod",
                ),
            ],
            "Nested classes",
        );
    }

    #[test]
    fn test_kotlin_code_with_extension_functions() {
        test_definition_extraction(
            r#"
            fun String.display(): String {
                return "[$this]"
            }
            "#,
            vec![("display", KotlinDefinitionType::Function, "display")],
            "Extension functions",
        );
    }

    #[test]
    fn test_kotlin_code_with_interface_definitions() {
        test_definition_extraction(
            r#"
            interface Repository<T> {
                fun findById(id: String): T
                fun save(entity: T): T
            }

            class UserRepository : Repository<User> {
                override fun findById(id: String): User {
                    return User(id)
                }

                override fun save(entity: User): User {
                    return entity
                }
            }
            "#,
            vec![
                ("Repository", KotlinDefinitionType::Interface, "Repository"),
                (
                    "findById",
                    KotlinDefinitionType::Function,
                    "Repository.findById",
                ),
                ("save", KotlinDefinitionType::Function, "Repository.save"),
                (
                    "UserRepository",
                    KotlinDefinitionType::Class,
                    "UserRepository",
                ),
                (
                    "findById",
                    KotlinDefinitionType::Function,
                    "UserRepository.findById",
                ),
                (
                    "save",
                    KotlinDefinitionType::Function,
                    "UserRepository.save",
                ),
            ],
            "Interface with implementation",
        );
    }

    #[test]
    fn test_kotlin_code_with_object_declarations() {
        test_definition_extraction(
            r#"
            object MyObject {
                fun myMethod() {
                    println("Hello, World!")
                }
            }
            "#,
            vec![
                ("MyObject", KotlinDefinitionType::Object, "MyObject"),
                (
                    "myMethod",
                    KotlinDefinitionType::Function,
                    "MyObject.myMethod",
                ),
            ],
            "Object declaration",
        );
    }

    #[test]
    fn test_kotlin_code_with_annotation_classes() {
        test_definition_extraction(
            r#"
            annotation class MyAnnotation(
                val myProperty: Int
            )

            @MyAnnotation(1)
            class MyClass {
                fun myMethod() {
                    println("Hello, World!")
                }
            }
            "#,
            vec![
                (
                    "MyAnnotation",
                    KotlinDefinitionType::AnnotationClass,
                    "MyAnnotation",
                ),
                (
                    "<init>",
                    KotlinDefinitionType::Constructor,
                    "MyAnnotation.<init>",
                ),
                (
                    "myProperty",
                    KotlinDefinitionType::Property,
                    "MyAnnotation.myProperty",
                ),
                ("MyClass", KotlinDefinitionType::Class, "MyClass"),
                (
                    "myMethod",
                    KotlinDefinitionType::Function,
                    "MyClass.myMethod",
                ),
            ],
            "Annotation class",
        );
    }

    #[test]
    fn test_kotlin_code_with_enum_entries() {
        test_definition_extraction(
            r#"
            enum class MyEnum(val myProperty: Int) {
                ENTRY1(1),
                ENTRY2(2)
            }
            "#,
            vec![
                ("MyEnum", KotlinDefinitionType::Enum, "MyEnum"),
                ("<init>", KotlinDefinitionType::Constructor, "MyEnum.<init>"),
                (
                    "myProperty",
                    KotlinDefinitionType::Property,
                    "MyEnum.myProperty",
                ),
                ("ENTRY1", KotlinDefinitionType::EnumEntry, "MyEnum.ENTRY1"),
                ("ENTRY2", KotlinDefinitionType::EnumEntry, "MyEnum.ENTRY2"),
            ],
            "Enum class with entries",
        );
    }

    #[test]
    fn test_kotlin_code_with_extension_property() {
        test_definition_extraction(
            r#"
            val String.count: Int
                get() = length
            "#,
            vec![("count", KotlinDefinitionType::Property, "count")],
            "Extension property extraction",
        );
    }

    #[test]
    fn test_kotlin_code_with_nested_functions() {
        test_definition_extraction(
            r#"
            fun main() {
                val myProperty = 1

                fun myMethod() {
                    val myMethodProperty = 1
                }

                class MyClass {
                    val myClassProperty = 1
                }

                println(myProperty)
            }
            "#,
            vec![
                ("main", KotlinDefinitionType::Function, "main"),
                (
                    "myProperty",
                    KotlinDefinitionType::Property,
                    "main.myProperty",
                ),
                ("myMethod", KotlinDefinitionType::Function, "main.myMethod"),
                (
                    "myMethodProperty",
                    KotlinDefinitionType::Property,
                    "main.myMethod.myMethodProperty",
                ),
                ("MyClass", KotlinDefinitionType::Class, "main.MyClass"),
                (
                    "myClassProperty",
                    KotlinDefinitionType::Property,
                    "main.MyClass.myClassProperty",
                ),
            ],
            "Nested functions",
        );
    }

    #[test]
    fn test_kotlin_code_with_destructuring_declarations() {
        test_definition_extraction(
            r#"
            class MyClass {
                val (a, b) = Pair(1, 2)
            }
            "#,
            vec![
                ("MyClass", KotlinDefinitionType::Class, "MyClass"),
                ("a", KotlinDefinitionType::Property, "MyClass.a"),
                ("b", KotlinDefinitionType::Property, "MyClass.b"),
            ],
            "Destructuring declarations",
        );
    }

    #[test]
    fn test_kotlin_code_with_lambda_declarations() {
        test_definition_extraction(
            r#"
             val declaredLambda = { a, b -> 
                val result = a + b
                println(result)
            }
            val referencedLambda = ::println
            val anonymousFunction = fun (a: Int) { println(a) }

            data class LambdaAsClassParameter(
                val anonymousClassFunction: Int = {}
            )
            "#,
            vec![
                (
                    "declaredLambda",
                    KotlinDefinitionType::Lambda,
                    "declaredLambda",
                ),
                (
                    "result",
                    KotlinDefinitionType::Property,
                    "declaredLambda.result",
                ),
                (
                    "referencedLambda",
                    KotlinDefinitionType::Lambda,
                    "referencedLambda",
                ),
                (
                    "anonymousFunction",
                    KotlinDefinitionType::Lambda,
                    "anonymousFunction",
                ),
                (
                    "LambdaAsClassParameter",
                    KotlinDefinitionType::DataClass,
                    "LambdaAsClassParameter",
                ),
                (
                    "<init>",
                    KotlinDefinitionType::Constructor,
                    "LambdaAsClassParameter.<init>",
                ),
                (
                    "anonymousClassFunction",
                    KotlinDefinitionType::Lambda,
                    "LambdaAsClassParameter.anonymousClassFunction",
                ),
            ],
            "Lambda declarations",
        );
    }

    #[test]
    fn test_kotlin_code_with_value_class() {
        test_definition_extraction(
            r#"
            @JvmInline
            value class UserId(val id: String)
            "#,
            vec![
                ("UserId", KotlinDefinitionType::ValueClass, "UserId"),
                ("id", KotlinDefinitionType::Property, "UserId.id"),
                ("<init>", KotlinDefinitionType::Constructor, "UserId.<init>"),
            ],
            "Value class with property",
        );
    }

    #[test]
    fn test_ignores_uncallable_lambdas() {
        test_definition_extraction(
            r#"
            class Runner(val run: () -> Unit)

            fun main() {
                Runner(fun() {
                    class C {}
                    interface I {}
                    fun f() {}
                    val v = 1
                })

                Runner({
                    class C {}
                    interface I {}
                    fun f() {}
                    val v = 1
                })
            }

            fun foo() {
                val x = listOf(1, 2, 3).map { it * 2 }
                val y = { z: Int -> z + 1 }
                val result = y(5)
            }
            "#,
            vec![
                ("Runner", KotlinDefinitionType::Class, "Runner"),
                ("<init>", KotlinDefinitionType::Constructor, "Runner.<init>"),
                ("run", KotlinDefinitionType::Property, "Runner.run"),
                ("main", KotlinDefinitionType::Function, "main"),
                ("foo", KotlinDefinitionType::Function, "foo"),
                ("x", KotlinDefinitionType::Property, "foo.x"),
                ("y", KotlinDefinitionType::Lambda, "foo.y"),
                ("result", KotlinDefinitionType::Property, "foo.result"),
            ],
            "Ignores lambdas that can't be referenced (e.g., map { ... })",
        );
    }
}

``````

------ csharp/definitions.rs ------
``````
use crate::{
    Position, Range,
    csharp::{
        csharp_ast::CSharpMatchKind,
        fqn::{CSharpFqn, CSharpNodeFqnMap},
    },
    definitions::DefinitionInfo,
    rules::{MatchWithNodes, MetaVarNode},
};
use once_cell::sync::Lazy;
use rustc_hash::FxHashMap;

/// Type-safe constants for capture variable names used in CSharp rule definitions
pub mod meta_vars {
    pub const NAMESPACE_IDENTIFIER: &str = "NAMESPACE_IDENTIFIER";
    pub const INTERFACE_IDENTIFIER: &str = "INTERFACE_IDENTIFIER";
    pub const CLASS_IDENTIFIER: &str = "CLASS_IDENTIFIER";
    pub const RECORD_IDENTIFIER: &str = "RECORD_IDENTIFIER";
    pub const STRUCT_IDENTIFIER: &str = "STRUCT_IDENTIFIER";
    pub const ENUM_IDENTIFIER: &str = "ENUM_IDENTIFIER";
    pub const DELEGATE_IDENTIFIER: &str = "DELEGATE_IDENTIFIER";
    pub const PROPERTY_IDENTIFIER: &str = "PROPERTY_IDENTIFIER";
    pub const INSTANCE_METHOD_IDENTIFIER: &str = "INSTANCE_METHOD_IDENTIFIER";
    pub const STATIC_METHOD_IDENTIFIER: &str = "STATIC_METHOD_IDENTIFIER";
    pub const EXTENSION_METHOD_IDENTIFIER: &str = "EXTENSION_METHOD_IDENTIFIER";
    pub const CONSTRUCTOR: &str = "CONSTRUCTOR";
    pub const FINALIZER: &str = "FINALIZER";
    pub const LAMBDA_LOCAL_NAME: &str = "LAMBDA_LOCAL_NAME";
    pub const EVENT_DECLARATION: &str = "EVENT_DECLARATION";
    pub const FIELD_DECLARATION: &str = "FIELD_DECLARATION";
    pub const ANONYMOUS_TYPE: &str = "ANONYMOUS_TYPE";
    pub const INDEXER_DECLARATION: &str = "INDEXER_DECLARATION";
    pub const OPERATOR_DECLARATION: &str = "OPERATOR_DECLARATION_BODY";
}

/// Configuration for extracting different types of definitions
#[derive(Debug)]
struct DefinitionExtractor {
    definition_type: CSharpDefinitionType,
    extractor: fn(&FxHashMap<String, MetaVarNode>) -> Option<&MetaVarNode>,
}

pub type CSharpDefinitionInfo = DefinitionInfo<CSharpDefinitionType, CSharpFqn>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CSharpDefinitionType {
    Class,
    InstanceMethod,
    StaticMethod,
    ExtensionMethod,
    Property,
    Constructor,
    Finalizer,
    Interface,
    Enum,
    Struct,
    Record,
    Delegate,
    Lambda,
    Operator,
    Field,
    AnonymousType,
    Indexer,
    Event,
}

pub fn find_definitions(
    matches: &[MatchWithNodes],
    fqn_map: &CSharpNodeFqnMap,
) -> Vec<CSharpDefinitionInfo> {
    let mut definitions = Vec::new();

    for match_item in matches {
        if CSharpMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != CSharpMatchKind::Definition
        {
            continue;
        }

        if let Some(def_info) = extract_definition_info(match_item, fqn_map) {
            definitions.push(def_info);
        }
    }

    definitions
}

fn find_fqn_for_definition<'a>(
    meta_var_node: &MetaVarNode,
    node_fqn_map: &'a CSharpNodeFqnMap,
) -> Option<&'a CSharpFqn> {
    let range = Range::new(
        Position::new(meta_var_node.range.0, meta_var_node.range.1),
        Position::new(meta_var_node.range.2, meta_var_node.range.3),
        meta_var_node.byte_offset,
    );

    node_fqn_map.get(&range).map(|(_, fqn)| fqn)
}

fn extract_definition_info(
    match_item: &MatchWithNodes,
    fqn_map: &CSharpNodeFqnMap,
) -> Option<CSharpDefinitionInfo> {
    let meta_var_map = &match_item.match_info.meta_var_map;

    // Try each extractor until we find one that matches
    for extractor in &*DEFINITION_EXTRACTORS {
        if let Some(meta_var_node) = (extractor.extractor)(meta_var_map) {
            // Try to find FQN for this definition
            let fqn = find_fqn_for_definition(meta_var_node, fqn_map);

            if extractor.definition_type == CSharpDefinitionType::Operator {
                return Some(CSharpDefinitionInfo::new(
                    CSharpDefinitionType::Operator,
                    fqn.and_then(|vec| vec.last())
                        .map(|part| part.node_name.clone())
                        .unwrap_or("operator".to_string()),
                    fqn.cloned(),
                    match_item.match_info.clone(),
                ));
            } else if extractor.definition_type == CSharpDefinitionType::Indexer {
                return Some(CSharpDefinitionInfo::new(
                    CSharpDefinitionType::Indexer,
                    "indexer".to_string(),
                    fqn.cloned(),
                    match_item.match_info.clone(),
                ));
            }

            return Some(CSharpDefinitionInfo::new(
                extractor.definition_type,
                meta_var_node.text.clone(),
                fqn.cloned(),
                match_item.match_info.clone(),
            ));
        }
    }

    None
}

static DEFINITION_EXTRACTORS: Lazy<Vec<DefinitionExtractor>> = Lazy::new(|| {
    vec![
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Class,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::CLASS_IDENTIFIER),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Interface,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::INTERFACE_IDENTIFIER),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Record,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::RECORD_IDENTIFIER),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Struct,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::STRUCT_IDENTIFIER),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Enum,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::ENUM_IDENTIFIER),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Property,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::PROPERTY_IDENTIFIER),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::InstanceMethod,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::INSTANCE_METHOD_IDENTIFIER),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::StaticMethod,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::STATIC_METHOD_IDENTIFIER),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::ExtensionMethod,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::EXTENSION_METHOD_IDENTIFIER),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Constructor,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::CONSTRUCTOR),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Finalizer,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::FINALIZER),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Lambda,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::LAMBDA_LOCAL_NAME),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Field,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::FIELD_DECLARATION),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::AnonymousType,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::ANONYMOUS_TYPE),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Indexer,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::INDEXER_DECLARATION),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Operator,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::OPERATOR_DECLARATION),
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Event,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::EVENT_DECLARATION),
        },
    ]
});

``````

------ typescript/analyzer.rs ------
``````
use crate::analyzer::{AnalysisResult, Analyzer};
use crate::fqn::{FQNPart, Fqn};
use crate::parser::ParseResult;
use crate::rules::MatchWithNodes;
use crate::typescript::definitions::find_definitions;
use crate::typescript::fqn::build_fqn_and_node_indices;
use crate::typescript::imports::find_imports;
use crate::typescript::types::{TypeScriptDefinitionType, TypeScriptImportType};

pub const TS_FQN_SEPARATOR: &str = "::";

/// Type aliases for Typescript-specific analyzer and analysis result
pub type TypeScriptAnalyzer =
    Analyzer<Fqn<FQNPart>, TypeScriptDefinitionType, TypeScriptImportType>;
pub type TypeScriptAnalysisResult =
    AnalysisResult<Fqn<FQNPart>, TypeScriptDefinitionType, TypeScriptImportType>;

impl TypeScriptAnalyzer {
    /// Analyze Typescript code and extract definitions with FQN computation
    pub fn analyze(
        &self,
        matches: &[MatchWithNodes],
        parser_result: &ParseResult,
    ) -> crate::Result<TypeScriptAnalysisResult> {
        let ts_node_fqn_map = build_fqn_and_node_indices(&parser_result.ast);
        let definitions = find_definitions(matches, &ts_node_fqn_map);
        let imports = find_imports(matches, &ts_node_fqn_map);

        Ok(TypeScriptAnalysisResult {
            definitions,
            imports,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::DefinitionLookup;
    use crate::parser::SupportedLanguage;
    use crate::parser::{GenericParser, LanguageParser};
    use crate::rules::{RuleManager, run_rules};
    use crate::typescript::types::{TypeScriptDefinitionInfo, TypeScriptDefinitionType};
    use crate::utils::{Position, Range};
    use std::fs;

    fn get_analysis_result(
        analyzer: &TypeScriptAnalyzer,
        test_path: &str,
    ) -> crate::Result<TypeScriptAnalysisResult> {
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let code = fs::read_to_string(test_path).expect("Error in reading JS file");
        let parse_result = parser.parse(&code, Some(test_path))?;
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some(test_path), &rule_manager);
        analyzer.analyze(&matches, &parse_result)
    }

    fn print_definitions(result: &Vec<&TypeScriptDefinitionInfo>) {
        let mut num_without_fqn = 0;
        let mut defns_without_fqn = Vec::new();
        for def in result {
            if let Some(fqn) = &def.fqn {
                println!("Definition FQN: {:?}", fqn.to_string(TS_FQN_SEPARATOR));
            } else {
                num_without_fqn += 1;
                defns_without_fqn.push(def);
            }
        }
        if num_without_fqn > 0 {
            for def in defns_without_fqn {
                println!("Definition without FQN: {}", def.name);
            }
            println!("Number of definitions without FQN: {num_without_fqn}");
            assert!(num_without_fqn == 0, "Should find FQNs for all definitions");
        }
        println!("--------------------------------");
    }

    #[test]
    fn test_analyze_simple_js_code() -> crate::Result<()> {
        let analyzer = TypeScriptAnalyzer::new();
        let fqn_separator = TS_FQN_SEPARATOR;
        let test_path = "src/typescript/fixtures/javascript/sample.js";
        let result = get_analysis_result(&analyzer, test_path)?;

        // Check that we found definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");
        println!("Total # of Definitions: {:?}", result.definitions.len());

        // Check specific constructs
        let classes = result.definitions_of_type(&TypeScriptDefinitionType::Class);
        println!("Classes: {:?}", classes.len());
        print_definitions(&classes);

        // Class FQN tests + class methods
        let class_defs = result.definitions_by_name("BaseAuthController");
        let class_def = class_defs.first().unwrap();
        let class_def_range = class_def.match_info.range;
        let class_def_fqn = class_def.fqn.as_ref().unwrap().to_string(fqn_separator);
        assert_eq!(
            class_def_fqn, "BaseAuthController",
            "Class definition FQN should be BaseAuthController"
        );
        assert_eq!(
            class_def.name, "BaseAuthController",
            "Class definition name should be BaseAuthController"
        );
        assert_eq!(
            class_def_range,
            Range::new(Position::new(11, 0), Position::new(40, 1), (236, 1183)),
            "Class definition range should be {class_def_range:?}"
        );
        assert_eq!(
            class_def.definition_type,
            TypeScriptDefinitionType::Class,
            "Class definition type should be Class"
        );

        let class_defs_2 = result.definitions_by_name("findForGitClient");
        let class_def_2 = class_defs_2.first().unwrap();
        let class_def_2_fqn = class_def_2.fqn.as_ref().unwrap().to_string(fqn_separator);
        let class_def_2_range = class_def_2.match_info.range;
        assert_eq!(
            class_def_2_fqn, "JwtController::findForGitClient",
            "Class definition FQN should be JwtController::findForGitClient"
        );
        assert_eq!(
            class_def_2.name, "findForGitClient",
            "Class definition name should be findForGitClient"
        );
        assert_eq!(
            class_def_2.definition_type,
            TypeScriptDefinitionType::Method,
            "Class definition type should be Method"
        );
        assert_eq!(
            class_def_2_range,
            Range::new(Position::new(146, 4), Position::new(174, 5), (4645, 5540)),
            "Class definition range should be {class_def_2_range:?}"
        );

        let methods = result.definitions_of_type(&TypeScriptDefinitionType::Method);
        println!("Methods: {:?}", methods.len());
        print_definitions(&methods);

        let functions = result.definitions_of_type(&TypeScriptDefinitionType::Function);
        println!("Functions: {:?}", functions.len());
        print_definitions(&functions);

        let arrow_functions =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedArrowFunction);
        println!("Arrow Functions: {:?}", arrow_functions.len());
        print_definitions(&arrow_functions);

        Ok(())
    }

    #[test]
    fn test_js_analyze_edge_cases_functions() -> crate::Result<()> {
        let analyzer = TypeScriptAnalyzer::new();
        let fqn_separator = TS_FQN_SEPARATOR;
        let test_path = "src/typescript/fixtures/javascript/functions.js";
        let result = get_analysis_result(&analyzer, test_path)?;

        // Check that we found definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");
        println!("Total # of Definitions: {:?}", result.definitions.len());

        // make sure we find all functions
        let functions = result.definitions_of_type(&TypeScriptDefinitionType::Function);
        println!("Functions: {:?}", functions.len());
        assert_eq!(functions.len(), 7, "Should find 7 functions");
        print_definitions(&functions);

        // make sure nested function has correct FQN
        let nested_defs = result.definitions_by_name("nested");
        let nested_def = nested_defs.first().unwrap();
        let nested_def_fqn = nested_def.fqn.as_ref().unwrap().to_string(fqn_separator);
        let nested_def_range = nested_def.match_info.range;
        assert_eq!(
            nested_def_fqn, "withNestedDeclaration::nested",
            "Nested definition FQN should be withNestedDeclaration::nested"
        );
        assert_eq!(
            nested_def.name, "nested",
            "Nested definition name should be nested"
        );
        assert_eq!(
            nested_def.definition_type,
            TypeScriptDefinitionType::Function,
            "Nested definition type should be Function"
        );
        // Nested definition range: Range { start: Position { line: 124, column: 4 }, end: Position { line: 126, column: 5 }, byte_offset: (3877, 3939) }
        assert_eq!(
            nested_def_range,
            Range::new(Position::new(124, 4), Position::new(126, 5), (3877, 3939)),
            "Nested definition range should be {nested_def_range:?}"
        );

        // mixed nesting FQN (making sure anonymous functions are not included)
        let mixed_nesting_defs = result.definitions_by_name("mixedNesting");
        let mixed_nesting_def = mixed_nesting_defs.first().unwrap();
        let mixed_nesting_def_fqn = mixed_nesting_def
            .fqn
            .as_ref()
            .unwrap()
            .to_string(fqn_separator);
        let mixed_nesting_def_range = mixed_nesting_def.match_info.range;
        assert_eq!(
            mixed_nesting_def_fqn, "mixedNesting",
            "Mixed nesting definition FQN should be mixedNesting"
        );
        assert_eq!(
            mixed_nesting_def.name, "mixedNesting",
            "Mixed nesting definition name should be mixedNesting"
        );
        assert_eq!(
            mixed_nesting_def.definition_type,
            TypeScriptDefinitionType::NamedFunctionExpression,
            "Mixed nesting definition type should be Function"
        );
        // Mixed nesting definition range: Range { start: Position { line: 114, column: 6 }, end: Position { line: 120, column: 1 }, byte_offset: (3665, 3789) }
        assert_eq!(
            mixed_nesting_def_range,
            Range::new(Position::new(114, 6), Position::new(120, 1), (3665, 3789)),
            "Mixed nesting definition range should be {mixed_nesting_def_range:?}"
        );

        // make sure we find all arrow functions
        let arrow_functions =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedArrowFunction);
        println!("Arrow Functions: {:?}", arrow_functions.len());
        assert_eq!(arrow_functions.len(), 21, "Should find 21 arrow functions");
        print_definitions(&arrow_functions);

        // make sure we find all named function expressions
        let named_functions_exprs =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedFunctionExpression);
        println!(
            "Named Functions Expressions: {:?}",
            named_functions_exprs.len()
        );
        assert_eq!(
            named_functions_exprs.len(),
            8,
            "Should find 8 named function expressions"
        );
        print_definitions(&named_functions_exprs);

        // make sure we find all named generator functions
        let named_generator_functions =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedGeneratorFunctionExpression);
        println!(
            "Named Generator Functions: {:?}",
            named_generator_functions.len()
        );
        assert_eq!(
            named_generator_functions.len(),
            1,
            "Should find 1 named generator function"
        );
        print_definitions(&named_generator_functions);

        // EXTRA: Test getters and setters
        let methods = result.definitions_of_type(&TypeScriptDefinitionType::Method);
        println!("Methods: {:?}", methods.len());
        assert_eq!(methods.len(), 5, "Should find 5 class methods");
        print_definitions(&methods);

        let unique_types = result
            .definitions
            .iter()
            .map(|def| def.definition_type)
            .collect::<std::collections::HashSet<_>>();
        println!("Unique Types: {:?}", unique_types.len());
        println!("Unique Types: {unique_types:?}");

        Ok(())
    }

    #[test]
    fn test_analyze_classes_js_code() -> crate::Result<()> {
        let analyzer = TypeScriptAnalyzer::new();
        let test_path = "src/typescript/fixtures/javascript/classes.js";
        let result = get_analysis_result(&analyzer, test_path)?;

        // Check that we found definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");
        println!("Total # of Definitions: {:?}", result.definitions.len());

        // Check specific constructs
        let classes = result.definitions_of_type(&TypeScriptDefinitionType::Class);
        println!("Classes: {:?}", classes.len());
        print_definitions(&classes);
        assert_eq!(classes.len(), 12, "Should find 12 classes");

        let class_exprs =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedClassExpression);
        println!("Class Expressions: {:?}", class_exprs.len());
        print_definitions(&class_exprs);
        assert_eq!(class_exprs.len(), 3, "Should find 3 class expressions");

        let methods = result.definitions_of_type(&TypeScriptDefinitionType::Method);
        println!("Methods: {:?}", methods.len());
        print_definitions(&methods);
        assert_eq!(methods.len(), 35, "Should find 35 class methods");

        // assigned class fields (arrow funcs, func exprs, generator funcs)
        let class_arrow_funcs =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedArrowFunction);
        println!("Class Arrow Functions: {:?}", class_arrow_funcs.len());
        print_definitions(&class_arrow_funcs);
        assert_eq!(
            class_arrow_funcs.len(),
            3,
            "Should find 3 class arrow functions"
        );

        let class_func_exprs =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedFunctionExpression);
        println!("Class Function Expressions: {:?}", class_func_exprs.len());
        print_definitions(&class_func_exprs);
        assert_eq!(
            class_func_exprs.len(),
            1,
            "Should find 1 class function expression"
        );

        let class_generator_funcs =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedGeneratorFunctionExpression);
        println!(
            "Class Generator Functions: {:?}",
            class_generator_funcs.len()
        );
        print_definitions(&class_generator_funcs);
        assert_eq!(
            class_generator_funcs.len(),
            1,
            "Should find 1 class generator function"
        );

        Ok(())
    }

    #[test]
    fn test_analyze_typescript_code() -> crate::Result<()> {
        let analyzer = TypeScriptAnalyzer::new();
        let test_path = "src/typescript/fixtures/typescript/sample.ts";
        let result = get_analysis_result(&analyzer, test_path)?;

        // Check that we found definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");
        println!("Total # of Definitions: {:?}", result.definitions.len());

        // Check specific constructs
        let types = result.definitions_of_type(&TypeScriptDefinitionType::Type);
        println!("Types: {:?}", types.len());
        print_definitions(&types);

        // Definition FQN: "MyNamespace::Nested::NestedType"
        let type_defs = result.definitions_by_name("NestedType");
        let type_def = type_defs.first().unwrap();
        let type_def_fqn = type_def.fqn.as_ref().unwrap().to_string(TS_FQN_SEPARATOR);
        let type_def_range = type_def.match_info.range;
        assert_eq!(
            type_def_fqn, "MyNamespace::Nested::NestedType",
            "Type definition FQN should be MyNamespace::Nested::NestedType"
        );
        assert_eq!(
            type_def.name, "NestedType",
            "Type definition name should be NestedType"
        );
        assert_eq!(
            type_def_range,
            Range::new(Position::new(388, 11), Position::new(388, 36), (9278, 9303)),
            "Type definition range should be {type_def_range:?}"
        );

        let interfaces = result.definitions_of_type(&TypeScriptDefinitionType::Interface);
        println!("Interfaces: {:?}", interfaces.len());
        print_definitions(&interfaces);

        // Config definition FQN: "MyNamespace::Config"
        let config_defs = result.definitions_by_name("Config");
        let config_def = config_defs.first().unwrap();
        let config_def_fqn = config_def.fqn.as_ref().unwrap().to_string(TS_FQN_SEPARATOR);
        let config_def_range = config_def.match_info.range;
        assert_eq!(
            config_def_fqn, "MyNamespace::Config",
            "Config definition FQN should be MyNamespace::Config"
        );
        assert_eq!(
            config_def.name, "Config",
            "Config definition name should be Config"
        );
        assert_eq!(
            config_def_range,
            Range::new(Position::new(379, 9), Position::new(381, 3), (9117, 9160)),
            "Config definition range should be {config_def_range:?}"
        );

        // FQN part range validation
        for part in config_def.fqn.as_ref().unwrap().parts.iter() {
            if part.node_type == "Namespace" {
                assert_eq!(
                    part.range,
                    Range::new(Position::new(378, 0), Position::new(390, 1), (9084, 9309)),
                    "Config definition range should be {:?}",
                    part.range
                );
            }
            if part.node_type == "Interface" {
                assert_eq!(
                    part.range,
                    Range::new(Position::new(379, 9), Position::new(381, 3), (9117, 9160)),
                    "Config definition range should be {:?}",
                    part.range
                );
            }
        }

        let namespaces = result.definitions_of_type(&TypeScriptDefinitionType::Namespace);
        print_definitions(&namespaces);
        // Namespace definition FQN: "MyNamespace"
        let namespace_defs = result.definitions_by_name("MyNamespace");
        let namespace_def = namespace_defs.first().unwrap();
        let namespace_def_fqn = namespace_def
            .fqn
            .as_ref()
            .unwrap()
            .to_string(TS_FQN_SEPARATOR);
        let namespace_def_range = namespace_def.match_info.range;
        assert_eq!(
            namespace_def_fqn, "MyNamespace",
            "Namespace definition FQN should be MyNamespace"
        );
        assert_eq!(
            namespace_def_range,
            Range::new(Position::new(378, 0), Position::new(390, 1), (9084, 9309)),
            "Namespace definition range should be {namespace_def_range:?}"
        );

        // Check if namespace contains Config
        assert!(
            namespace_def_range.contains(&config_def_range.start),
            "Namespace definition range should contain Config definition range"
        );

        Ok(())
    }

    #[test]
    fn test_analyze_enums_typescript_code() -> crate::Result<()> {
        let analyzer = TypeScriptAnalyzer::new();
        let test_path = "src/typescript/fixtures/typescript/enums.ts";
        let result = get_analysis_result(&analyzer, test_path)?;

        // Check that we found definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");
        println!("Total # of Definitions: {:?}", result.definitions.len());

        // Check specific constructs
        let enums = result.definitions_of_type(&TypeScriptDefinitionType::Enum);
        println!("Enums: {:?}", enums.len());
        print_definitions(&enums);
        assert_eq!(enums.len(), 16, "Should find 16 enums");

        // Computed
        let enum_defs = result.definitions_by_name("Computed");
        let enum_def = enum_defs.first().unwrap();
        let enum_def_fqn = enum_def.fqn.as_ref().unwrap().to_string(TS_FQN_SEPARATOR);
        let enum_def_range = enum_def.match_info.range;
        assert_eq!(
            enum_def_fqn, "Computed",
            "Enum definition FQN should be Computed"
        );
        assert_eq!(
            enum_def_range,
            Range::new(Position::new(14, 0), Position::new(14, 66), (387, 453)),
            "Enum definition range should be {enum_def_range:?}"
        );

        Ok(())
    }
}

``````

------ typescript/definitions.rs ------
``````
use crate::rules::MatchWithNodes;
use crate::typescript::fqn::find_typescript_fqn_for_node;
use crate::typescript::types::TypeScriptNodeFqnMap;
use crate::typescript::types::{TypeScriptDefinitionInfo, TypeScriptDefinitionType};
use crate::typescript::typescript_ast::TypeScriptMatchKind;
use crate::utils::{Position, Range};

use rustc_hash::FxHashMap;
use std::sync::LazyLock;

/// Configuration for extracting different types of definitions
#[derive(Debug)]
struct DefinitionExtractor {
    definition_type: TypeScriptDefinitionType,
    extractor: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<String>,
}

static DEFINITION_EXTRACTORS: LazyLock<Vec<DefinitionExtractor>> = LazyLock::new(|| {
    use crate::typescript::types::ts_definition_meta_vars::*;
    vec![
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::Function,
            extractor: |env| env.get(FUNCTION_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::Class,
            extractor: |env| env.get(CLASS_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::NamedClassExpression,
            extractor: |env| env.get(CLASS_EXPR_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::Method,
            extractor: |env| env.get(METHOD_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::NamedArrowFunction,
            extractor: |env| {
                env.get(NAMED_ARROW_FUNC_DEF_NAME)
                    .map(|node| node.text.clone())
            },
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::NamedFunctionExpression,
            extractor: |env| env.get(NAMED_FUNC_EXP_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::NamedGeneratorFunctionExpression,
            extractor: |env| {
                env.get(NAMED_GENERATOR_FUNC_DEF_NAME)
                    .map(|node| node.text.clone())
            },
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::NamedCallExpression,
            extractor: |env| env.get(NAMED_CALL_EXP_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::Interface,
            extractor: |env| env.get(INTERFACE_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::Namespace,
            extractor: |env| env.get(NAMESPACE_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::Type,
            extractor: |env| env.get(TYPE_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::Enum,
            extractor: |env| env.get(ENUM_DEF_NAME).map(|node| node.text.clone()),
        },
    ]
});

/// Unified entry point for finding definitions with FQN computation
/// This function combines DefinitionExtractor functionality with FQN computation
/// and ensures all meta_vars are captured for each definition
pub fn find_definitions(
    matches: &[MatchWithNodes],
    js_node_fqn_map: &TypeScriptNodeFqnMap,
) -> Vec<TypeScriptDefinitionInfo> {
    let mut definitions = Vec::new();
    for match_item in matches {
        // Only process definition matches
        let match_kind = TypeScriptMatchKind::from_rule_id(&match_item.match_info.rule_id);
        if match_kind == TypeScriptMatchKind::Definition {
            // Extract definition based on the captured variables
            if let Some(def_info) = extract_definition_info(match_item, js_node_fqn_map) {
                definitions.push(def_info);
            }
        }
    }

    definitions
}

/// Extract definition information that combines DefinitionExtractor with FQN computation
/// and captures all variables
fn extract_definition_info(
    match_item: &MatchWithNodes,
    js_node_fqn_map: &TypeScriptNodeFqnMap,
) -> Option<TypeScriptDefinitionInfo> {
    let env = &match_item.match_info.meta_var_map;

    // Try each extractor until we find one that matches
    for extractor in DEFINITION_EXTRACTORS.iter() {
        if let Some(name) = (extractor.extractor)(env) {
            // Try to find FQN for this definition
            let env_var_name = extractor.definition_type.as_env_var();
            let fqn = if let Some(env_node) = env.get(env_var_name) {
                let range = Range::new(
                    Position::new(env_node.range.0, env_node.range.1),
                    Position::new(env_node.range.2, env_node.range.3),
                    env_node.byte_offset,
                );
                find_typescript_fqn_for_node(&range, js_node_fqn_map)
            } else {
                None
            };

            return Some(TypeScriptDefinitionInfo {
                definition_type: extractor.definition_type,
                name,
                fqn,
                match_info: match_item.match_info.clone(),
            });
        }
    }

    None
}

#[cfg(test)]
mod definition_tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};
    use crate::typescript::fqn::{build_fqn_and_node_indices, typescript_fqn_to_string};

    /// Helper function to test a definition type with a code snippet
    fn test_definition_extraction(
        code: &str,
        expected_definitions: Vec<(&str, TypeScriptDefinitionType, &str)>, // (name, type, expected_fqn)
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some("test.ts"), &rule_manager);

        let typescript_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let definitions = find_definitions(&matches, &typescript_node_fqn_map);

        println!("Found {} definitions:", definitions.len());
        for def in &definitions {
            let fqn_str = def
                .fqn
                .as_ref()
                .map(typescript_fqn_to_string)
                .unwrap_or_else(|| "None".to_string());
            println!("  {:?}: {} -> {}", def.definition_type, def.name, fqn_str);
        }

        assert_eq!(
            definitions.len(),
            expected_definitions.len(),
            "Expected {} definitions, found {}",
            expected_definitions.len(),
            definitions.len()
        );

        for (expected_name, expected_type, expected_fqn) in expected_definitions {
            let matching_def = definitions
                .iter()
                .find(|d| d.name == expected_name && d.definition_type == expected_type)
                .unwrap_or_else(|| {
                    panic!("Could not find definition: {expected_name} of type {expected_type:?}")
                });

            let actual_fqn = matching_def
                .fqn
                .as_ref()
                .unwrap_or_else(|| panic!("Expected FQN for {expected_name}, but found None"));
            let actual_fqn_str = typescript_fqn_to_string(actual_fqn);
            assert_eq!(
                actual_fqn_str, expected_fqn,
                "FQN mismatch for {expected_name}: expected '{expected_fqn}', got '{actual_fqn_str}'"
            );
        }
        println!("✅ All assertions passed for: {description}\n");
    }

    #[test]
    fn test_named_call_expression_extraction() {
        test_definition_extraction(
            "
              export const POST = withSession(async ({ session }) => {
                const [user, _] = await Promise.all([
                  prisma.user.update({
                    where: {
                      id: session.user.id,
                    },
                    data: {
                      subscribed: true,
                    },
                    select: {
                      id: true,
                      name: true,
                      email: true,
                      subscribed: true,
                    },
                  }),
                  subscribe({ email: session.user.email, name: session.user.name }),
                ]);

                return NextResponse.json(user);
              });",
            vec![(
                "POST",
                TypeScriptDefinitionType::NamedCallExpression,
                "POST",
            )],
            "Named call expression extraction",
        );
    }
}

``````

------ typescript/typescript_ast.rs ------
``````
use crate::parser::{SupportedLanguage, load_rules_from_yaml};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use std::{collections::HashMap, sync::LazyLock};

const RULES_SEPARATOR: &str = "\n---\n";
pub const DEFINITIONS_YAML: &str = include_str!("./rules/definitions.yaml");
pub const IMPORTS_YAML: &str = include_str!("./rules/imports.yaml");

pub static TYPESCRIPT_RULES: LazyLock<String> =
    LazyLock::new(|| [DEFINITIONS_YAML, IMPORTS_YAML].join(RULES_SEPARATOR));

pub static RULES_CONFIG: LazyLock<Vec<RuleConfig<SupportLang>>> =
    LazyLock::new(|| load_rules_from_yaml(&TYPESCRIPT_RULES, SupportedLanguage::TypeScript));

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum TypeScriptMatchKind {
    Assignment,
    Definition,
    Reference,
    Import,
    Other(String),
}

pub static RULE_ID_KIND_MAP: LazyLock<HashMap<&'static str, TypeScriptMatchKind>> =
    LazyLock::new(|| {
        let mut m = HashMap::new();
        m.insert("typescript-definitions", TypeScriptMatchKind::Definition);
        m.insert("typescript-imports", TypeScriptMatchKind::Import);
        m
    });

impl TypeScriptMatchKind {
    pub fn from_rule_id(rule_id: &str) -> Self {
        RULE_ID_KIND_MAP
            .get(rule_id)
            .cloned()
            .unwrap_or_else(|| TypeScriptMatchKind::Other(rule_id.to_string()))
    }
}

``````

------ rust/fixtures/comprehensive_rust_definitions.rs ------
``````
// Comprehensive Rust definitions test fixture
// This file contains various Rust constructs for testing the parser

// Module definitions
mod utils {
    pub fn helper() -> i32 {
        42
    }
}

pub mod config {
    pub struct Config {
        pub debug: bool,
        pub timeout: u64,
    }
}

// Struct definitions
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone)]
struct Rectangle {
    width: f64,
    height: f64,
}

// Tuple struct
struct Color(u8, u8, u8);

// Unit struct
struct Marker;

// Enum definitions
pub enum Status {
    Active,
    Inactive,
    Pending { since: u64 },
}

#[derive(Debug)]
enum Result<T, E> {
    Ok(T),
    Err(E),
}

// Union definition
union FloatOrInt {
    f: f32,
    i: i32,
}

// Trait definitions
pub trait Display {
    fn fmt(&self) -> String;
}

trait Iterator {
    type Item;
    
    fn next(&mut self) -> Option<Self::Item>;
    
    fn collect<B>(self) -> B
    where
        Self: Sized,
        B: FromIterator<Self::Item>;
}

// Function definitions
pub fn add(a: i32, b: i32) -> i32 {
    a + b
}

async fn fetch_data(url: &str) -> Result<String, Error> {
    // Async function body
    Ok("data".to_string())
}

const fn square(x: i32) -> i32 {
    x * x
}

#[inline]
fn optimized_function() {
    // Function with attribute
}

// Generic function
fn generic_function<T, U>(x: T, y: U) -> (T, U)
where
    T: Clone,
    U: Default,
{
    (x, y)
}

// Implementation blocks
impl Point {
    // Associated function (constructor)
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    
    // Method
    pub fn distance(&self, other: &Point) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        (dx * dx + dy * dy).sqrt()
    }
    
    // Async method
    pub async fn async_operation(&self) -> Result<(), Error> {
        Ok(())
    }
    
    // Mutable method
    pub fn translate(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
    }
}

// Trait implementation
impl Display for Point {
    fn fmt(&self) -> String {
        format!("Point({}, {})", self.x, self.y)
    }
}

// Generic impl
impl<T> From<T> for Box<T> {
    fn from(value: T) -> Self {
        Box::new(value)
    }
}

// Constants and statics
pub const PI: f64 = 3.14159265359;
const MAX_SIZE: usize = 1024;

pub static VERSION: &str = "1.0.0";
static mut COUNTER: AtomicUsize = AtomicUsize::new(0);

// Type aliases
type NodeId = u64;
pub type Result<T> = std::result::Result<T, Error>;
type HashMap<K, V> = std::collections::HashMap<K, V>;

// Macro definitions
macro_rules! vec_of_strings {
    () => {
        Vec::<String>::new()
    };
    ($($x:expr),+ $(,)?) => {
        vec![$($x.to_string()),+]
    };
}

#[macro_export]
macro_rules! assert_approx_eq {
    ($left:expr, $right:expr, $tolerance:expr) => {
        let diff = ($left - $right).abs();
        assert!(
            diff < $tolerance,
            "assertion failed: `(left ≈ right)`\n  left: `{:?}`,\n right: `{:?}`,\n  diff: `{:?}`,\n tolerance: `{:?}`",
            $left, $right, diff, $tolerance
        );
    };
}

// Nested modules with complex hierarchy
pub mod app {
    pub mod models {
        pub struct User {
            pub id: u64,
            pub username: String,
        }
        
        impl User {
            pub fn new(id: u64, username: String) -> Self {
                Self { id, username }
            }
        }
    }
    
    pub mod controllers {
        use super::models::User;
        
        pub struct UserController {
            users: Vec<User>,
        }
        
        impl UserController {
            pub async fn create_user(&mut self, username: String) -> u64 {
                let id = self.users.len() as u64 + 1;
                self.users.push(User::new(id, username));
                id
            }
        }
    }
}

// Associated types and constants
struct Container<T> {
    items: Vec<T>,
}

impl<T> Container<T> {
    const MAX_CAPACITY: usize = 100;
    
    type Item = T;
    
    fn new() -> Self {
        Self { items: Vec::new() }
    }
}

// Lifetime parameters
struct Reference<'a, T> {
    data: &'a T,
}

impl<'a, T> Reference<'a, T> {
    fn new(data: &'a T) -> Self {
        Self { data }
    }
}

// Closure types
fn takes_closure<F>(f: F)
where
    F: Fn(i32) -> i32,
{
    let result = f(42);
    println!("Result: {}", result);
}

// Foreign function interface
extern "C" {
    fn external_function(x: i32) -> i32;
}

// Unsafe functions
unsafe fn unsafe_operation(ptr: *mut i32) {
    *ptr = 42;
}

// Private module with re-exports
mod private {
    pub(super) fn internal_helper() -> &'static str {
        "internal"
    }
}

// Use declarations (not definitions, but included for completeness)
use std::collections::{HashMap as Map, HashSet};
use std::io::{self, Read, Write};

``````
