//! Rule loading and management system for ast-grep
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

/// Type of metavariable capture
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureType {
    /// Single capture like $A
    Single,
    /// Multi capture like $$$A (captures sequences)
    Multi,
    /// Transformed variable (result of transformations)
    Transformed,
}

/// Information about a single AST node captured in a rule match
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvNode {
    /// The text content of the node
    pub text: String,

    /// Position range (line, column) of the node
    pub range: (usize, usize, usize, usize),

    /// Byte offset range of the node
    pub byte_offset: (usize, usize),

    /// Type of capture (single, multi, transformed)
    pub capture_type: CaptureType,
}

/// Information about a match found by a rule
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchInfo {
    /// ID of the rule that matched
    pub rule_id: String,

    /// Position and range of the match
    pub range: Range,

    /// The matched text content
    pub matched: String,

    /// File path (if available)
    pub file: Option<String>,

    /// Language that was parsed
    pub language: Option<String>,

    /// Variables captured by the rule
    pub env: HashMap<String, EnvNode>,
}

/// Raw node information that can be returned alongside MatchInfo
pub struct MatchWithNodes<'t> {
    /// The match information (serializable)
    pub match_info: MatchInfo,
    
    /// The raw AST node for the main match
    pub raw_node: Node<'t, StrDoc<SupportLang>>,
    
    /// Raw AST nodes for captured variables (single captures)
    pub env_nodes: HashMap<String, Node<'t, StrDoc<SupportLang>>>,
    
    /// Raw AST nodes for multi-captured variables (sequences)
    pub multi_env_nodes: HashMap<String, Vec<Node<'t, StrDoc<SupportLang>>>>,
}

impl MatchInfo {
    /// Get a specific variable
    pub fn get_env(&self, name: &str) -> Option<&EnvNode> {
        self.env.get(name)
    }

    /// Check if the match has a specific variable
    pub fn has_env(&self, name: &str) -> bool {
        self.env.contains_key(name)
    }

    /// Get all variable names
    pub fn env_names(&self) -> Vec<&str> {
        self.env.keys().map(|s| s.as_str()).collect()
    }

    /// Get the line span of this match
    pub fn line_span(&self) -> usize {
        self.range.line_span()
    }

    /// Get the byte length of this match
    pub fn byte_length(&self) -> usize {
        self.range.byte_length()
    }
}

/// Combined rule manager that loads rules and executes them for a specific language
pub struct RuleManager {
    /// The target language
    pub language: SupportedLanguage,

    /// Pre-compiled rule scanner so that we can execute rules efficiently
    /// We save this to avoid re-compiling the rules for each execution
    combined_scan: CombinedScan<'static, SupportLang>,

    /// The loaded rules (for reference/debugging)
    rules: Vec<&'static RuleConfig<SupportLang>>,
}

impl RuleManager {
    /// Create a new rule manager for a specific language
    /// Panics if no rules are available for the language
    pub fn new(language: SupportedLanguage) -> Self {
        let rules = Self::load_rules_for_language(language);
        if rules.is_empty() {
            panic!("No rules available for language: {:?}", language);
        }

        let combined_scan = CombinedScan::new(rules.clone());

        Self {
            language,
            combined_scan,
            rules,
        }
    }

    /// Load rules from RULES_CONFIG for the specified language
    fn load_rules_for_language(
        language: SupportedLanguage,
    ) -> Vec<&'static RuleConfig<SupportLang>> {
        match language {
            SupportedLanguage::Ruby => {
                let ruby_rules = &*crate::ruby::ruby_ast::RULES_CONFIG;
                ruby_rules.iter().collect()
            }
            _ => {
                panic!("Language {:?} is not supported yet", language);
            }
        }
    }

    /// Get all rules as a reference
    pub fn rules(&self) -> &[&'static RuleConfig<SupportLang>] {
        &self.rules
    }

    /// Execute rules against an AST and return matches
    pub fn execute_rules(
        &self,
        ast: &AstGrep<StrDoc<SupportLang>>,
        file_path: Option<&str>,
    ) -> Result<Vec<MatchInfo>> {
        let matches_with_nodes = self.execute_rules_with_nodes(ast, file_path)?;
        Ok(matches_with_nodes.into_iter().map(|m| m.match_info).collect())
    }

    /// Execute rules against an AST and return matches with raw nodes
    pub fn execute_rules_with_nodes<'t>(
        &self,
        ast: &'t AstGrep<StrDoc<SupportLang>>,
        file_path: Option<&str>,
    ) -> Result<Vec<MatchWithNodes<'t>>> {
        // Execute the scan
        let scan_result = self.combined_scan.scan(ast, false);
        let mut results = Vec::new();

        for (rule, matches) in scan_result.matches {
            for m in matches {
                let range = m.range();
                let start_pos = m.start_pos();
                let end_pos = m.end_pos();
                let node = m.get_node();
                let (env, env_nodes, multi_env_nodes) = env_to_map_with_nodes(m.get_env());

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

/// Execute rules against an AST (convenience function)
pub fn run_rules(
    ast: &AstGrep<StrDoc<SupportLang>>,
    file_path: Option<&str>,
    manager: &RuleManager,
) -> Vec<MatchInfo> {
    manager.execute_rules(ast, file_path).unwrap_or_else(|e| {
        tracing::error!("Failed to execute rules: {}", e);
        Vec::new()
    })
}

/// Convert ast-grep's MetaVarEnv to our HashMap format, also returning raw nodes
fn env_to_map_with_nodes<'t>(env: &MetaVarEnv<'t, StrDoc<SupportLang>>) -> (HashMap<String, EnvNode>, HashMap<String, Node<'t, StrDoc<SupportLang>>>, HashMap<String, Vec<Node<'t, StrDoc<SupportLang>>>>) {
    let mut map = HashMap::new();
    let mut node_map = HashMap::new();
    let mut multi_node_map = HashMap::new();

    for id in env.get_matched_variables() {
        match id {
            MetaVariable::Capture(name, _) => {
                if let Some(node) = env.get_match(&name) {
                    let node_range = node.range();
                    let range = (
                        node.start_pos().line(),
                        node.start_pos().column(node),
                        node.end_pos().line(),
                        node.end_pos().column(node),
                    );
                    map.insert(
                        name.clone(),
                        EnvNode {
                            text: node.text().to_string(),
                            range,
                            byte_offset: (node_range.start, node_range.end),
                            capture_type: CaptureType::Single,
                        },
                    );
                    node_map.insert(name.clone(), node.clone());
                } else if let Some(bytes) = env.get_transformed(&name) {
                    map.insert(
                        name.clone(),
                        EnvNode {
                            text: bytes.iter().map(|b| *b as char).collect(),
                            range: (0, 0, 0, 0),
                            byte_offset: (0, 0),
                            capture_type: CaptureType::Transformed,
                        },
                    );
                    // No raw node for transformed variables
                }
            }
            MetaVariable::MultiCapture(name) => {
                let nodes = env.get_multiple_matches(&name);
                let (Some(first), Some(last)) = (nodes.first(), nodes.last()) else {
                    continue;
                };
                let start = first.start_pos();
                let end = last.end_pos();
                let start_byte = first.range().start;
                let end_byte = last.range().end;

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
                // For MultiCapture, store all nodes in the sequence
                multi_node_map.insert(name.clone(), nodes);
            }
            // Ignore anonymous variables
            _ => continue,
        }
    }

    (map, node_map, multi_node_map)
}

/// Filter matches by rule ID
pub fn filter_matches_by_rule_id<'a>(
    matches: &'a [MatchInfo],
    rule_id: &str,
) -> Vec<&'a MatchInfo> {
    matches.iter().filter(|m| m.rule_id == rule_id).collect()
}

/// Group matches by rule ID
pub fn group_matches_by_rule_id(matches: &[MatchInfo]) -> HashMap<String, Vec<&MatchInfo>> {
    let mut grouped = HashMap::new();
    for m in matches {
        grouped
            .entry(m.rule_id.clone())
            .or_insert_with(Vec::new)
            .push(m);
    }
    grouped
}

/// Extract all variables from matches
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
        let matches = vec![
            MatchInfo {
                rule_id: "rule1".to_string(),
                range: Range::new(Position::new(1, 0), Position::new(1, 4), (0, 4)),
                matched: "test1".to_string(),
                file: None,
                language: None,
                env: HashMap::new(),
            },
            MatchInfo {
                rule_id: "rule2".to_string(),
                range: Range::new(Position::new(2, 0), Position::new(2, 4), (5, 9)),
                matched: "test2".to_string(),
                file: None,
                language: None,
                env: HashMap::new(),
            },
        ];

        let filtered = filter_matches_by_rule_id(&matches, "rule1");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].rule_id, "rule1");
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
            println!("  Rule: {}, Match: {}", m.rule_id, m.matched.trim());
        }

        // Test rule execution with raw nodes
        let matches_with_nodes = manager.execute_rules_with_nodes(&ast, Some("test.rb")).unwrap();
        assert!(!matches_with_nodes.is_empty());
        
        for match_with_nodes in &matches_with_nodes {
            let raw_node = &match_with_nodes.raw_node;
            println!("Raw node kind: {}", raw_node.kind());
            println!("Raw node text: {}", raw_node.text());
            
            // Test access to environment variables' raw nodes (single captures)
            for (var_name, env_node) in &match_with_nodes.env_nodes {
                println!("Single capture '{}' raw node kind: {}", var_name, env_node.kind());
            }
            
            // Test access to multi-captured variables' raw nodes (sequences)
            for (var_name, env_nodes) in &match_with_nodes.multi_env_nodes {
                println!("Multi capture '{}' has {} nodes:", var_name, env_nodes.len());
                for (i, node) in env_nodes.iter().enumerate() {
                    println!("  [{}] kind: {}, text: {}", i, node.kind(), node.text().trim());
                }
            }
            
            // Test access to capture type information from match_info
            for (var_name, env_node) in &match_with_nodes.match_info.env {
                println!("Variable '{}' capture type: {:?}", var_name, env_node.capture_type);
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
        let ast = SupportedLanguage::Ruby.to_support_lang().ast_grep(ruby_code);
        
        let matches_with_nodes = manager.execute_rules_with_nodes(&ast, Some("test.rb")).unwrap();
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
