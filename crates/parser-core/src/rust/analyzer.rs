use crate::ParseResult;
use crate::analyzer::{AnalysisResult, Analyzer};
use crate::rules::MatchWithNodes;
use crate::rust::fqn::{build_fqn_and_node_indices, rust_fqn_to_string};
use crate::rust::types::{RustDefinitionType, RustFqn};

/// Type aliases for Rust-specific analyzer and analysis result
/// Note: Rust doesn't have imports in the same way as other languages, so we use () for import type
pub type RustAnalyzer = Analyzer<RustFqn, RustDefinitionType, ()>;
pub type RustAnalysisResult = AnalysisResult<RustFqn, RustDefinitionType, ()>;

impl RustAnalyzer {
    pub fn analyze(
        &self,
        _matches: &[MatchWithNodes], // Rust FQN computation doesn't use rule matches currently
        parser_result: &ParseResult,
    ) -> crate::Result<RustAnalysisResult> {
        // Build FQN index using our iterative approach
        let (_node_fqn_map, _node_index_map) = build_fqn_and_node_indices(&parser_result.ast);

        // TODO: Convert node FQN map to definitions - not implemented yet
        let definitions = Vec::new();

        let imports = Vec::new();

        Ok(RustAnalysisResult::new(definitions, imports))
    }
}

impl RustAnalysisResult {
    /// Get FQN strings for all definitions that have them
    pub fn rust_definition_fqn_strings(&self) -> Vec<String> {
        self.definition_fqn_strings(rust_fqn_to_string)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::SupportedLanguage;
    use crate::rules::{RuleManager, run_rules};
    use crate::{LanguageParser, parser::GenericParser};

    #[test]
    fn test_rust_analyzer_builds_fqn_map() -> crate::Result<()> {
        let analyzer = RustAnalyzer::new();
        let rust_code = r#"
mod network {
    pub struct Connection {
        url: String,
    }
    
    impl Connection {
        pub fn new(url: String) -> Self {
            Connection { url }
        }
        
        pub async fn connect(&self) -> Result<(), std::io::Error> {
            Ok(())
        }
    }
}

pub fn main() {
    let conn = network::Connection::new("localhost".to_string());
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs"))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parse_result.ast, Some("test.rs"), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Currently the analyzer only builds the FQN map but doesn't create definitions yet
        assert!(
            result.definitions.is_empty(),
            "No definitions should be created yet"
        );
        assert!(
            result.imports.is_empty(),
            "Rust doesn't have imports like other languages"
        );

        Ok(())
    }

    #[test]
    fn test_rust_analyzer_empty_result() -> crate::Result<()> {
        let analyzer = RustAnalyzer::new();
        let rust_code = r#"
fn simple_function() {
    println!("Hello, world!");
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("simple.rs"))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parse_result.ast, Some("simple.rs"), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Verify the result structure is correct even with no definitions
        assert_eq!(result.definitions.len(), 0);
        assert_eq!(result.imports.len(), 0);
        assert_eq!(result.rust_definition_fqn_strings().len(), 0);

        Ok(())
    }
}
