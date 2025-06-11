use crate::javascript::definitions::{find_definitions, DefinitionInfo};
use crate::javascript::fqn::{build_fqn_and_node_indices, js_fqn_to_string};
use crate::rules::MatchWithNodes;
use crate::ParseResult;

/// Main analyzer for Javascript code that extracts AST data
pub struct JavascriptAnalyzer {}

/// Result of analyzing Javascript code
pub struct JavascriptAnalysisResult {
    /// All definitions found in the code
    pub definitions: Vec<DefinitionInfo>,
}

impl JavascriptAnalyzer {
    /// Create a new Javascript analyzer
    pub fn new() -> Self {
        Self {}
    }

    /// Analyze Javascript code and extract definitions with FQN computation
    pub fn analyze(
        &self,
        matches: &[MatchWithNodes],
        parser_result: &ParseResult,
    ) -> crate::Result<JavascriptAnalysisResult> {
        let (js_node_fqn_map, _node_index_map) = build_fqn_and_node_indices(&parser_result.ast);
        // Extract definitions using the unified function with FQN computation
        let definitions = find_definitions(matches, &js_node_fqn_map);

        Ok(JavascriptAnalysisResult { definitions })
    }
}

impl Default for JavascriptAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl JavascriptAnalysisResult {
    /// Get definitions of a specific type
    pub fn definitions_of_type(
        &self,
        def_type: &crate::javascript::definitions::DefinitionType,
    ) -> Vec<&DefinitionInfo> {
        self.definitions
            .iter()
            .filter(|def| &def.definition_type == def_type)
            .collect()
    }

    /// Get definitions by name (case-sensitive)
    pub fn definitions_by_name(&self, name: &str) -> Vec<&DefinitionInfo> {
        self.definitions
            .iter()
            .filter(|def| def.name == name)
            .collect()
    }

    /// Count definitions by type
    pub fn count_by_type(
        &self,
    ) -> std::collections::HashMap<crate::javascript::definitions::DefinitionType, usize> {
        let mut counts = std::collections::HashMap::new();
        for def in &self.definitions {
            *counts.entry(def.definition_type.clone()).or_insert(0) += 1;
        }
        counts
    }

    /// Get all definition names
    pub fn definition_names(&self) -> Vec<&str> {
        self.definitions
            .iter()
            .map(|def| def.name.as_str())
            .collect()
    }

    /// Get all definitions with FQNs
    pub fn definitions_with_fqn(&self) -> Vec<&DefinitionInfo> {
        self.definitions
            .iter()
            .filter(|def| def.fqn.is_some())
            .collect()
    }

    /// Get FQN strings for all definitions that have them
    pub fn fqn_strings(&self) -> Vec<String> {
        self.definitions
            .iter()
            .filter_map(|def| def.fqn.as_ref().map(js_fqn_to_string))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::SupportedLanguage;
    use crate::rules::{run_rules, RuleManager};
    use crate::{parser::GenericParser, javascript::definitions::DefinitionType, LanguageParser};
    use std::fs;

    #[test]
    fn test_analyzer_creation() {
        let _analyzer: JavascriptAnalyzer = JavascriptAnalyzer::new();
    }

    #[test]
    fn test_analyze_simple_js_code() -> crate::Result<()> {
        let analyzer = JavascriptAnalyzer::new();
        let js_code = fs::read_to_string("src/javascript/fixtures/sample.js").expect("Error in reading JS file");
        let parser = GenericParser::default_for_language(SupportedLanguage::JavaScript);
        let parse_result = parser.parse(&js_code, Some("sample.js"))?;
        let rule_manager = RuleManager::new(SupportedLanguage::JavaScript);
        let matches = run_rules(&parse_result.ast, Some("sample.js"), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Check that we found definitions
        println!("Num Definitions: {:?}", result.definitions.len());
        assert!(!result.definitions.is_empty(), "Should find definitions");

        for def in &result.definitions {
            println!("Definition: {:?}", def);
        }

        // Check specific types
        let classes = result.definitions_of_type(&DefinitionType::Class);
        let methods = result.definitions_of_type(&DefinitionType::Method);
        let functions = result.definitions_of_type(&DefinitionType::Function);
        let arrow_functions = result.definitions_of_type(&DefinitionType::ArrowFunction);

        // assert!(!classes.is_empty(), "Should find classes");
        // assert!(!modules.is_empty(), "Should find modules");
        // assert!(!methods.is_empty(), "Should find methods");
        // assert!(
        //     !singleton_methods.is_empty(),
        //     "Should find singleton methods"
        // );
        // assert!(!constants.is_empty(), "Should find constants");

        // // Check specific names
        // let calculator_class = result.definitions_by_name("Calculator");
        // assert!(!calculator_class.is_empty(), "Should find Calculator class");

        // let math_utils_module = result.definitions_by_name("MathUtils");
        // assert!(
        //     !math_utils_module.is_empty(),
        //     "Should find MathUtils module"
        // );

        // // Check FQN functionality
        // let fqn_strings = result.fqn_strings();
        // assert!(!fqn_strings.is_empty(), "Should have FQN strings");

        // println!("Found FQN strings: {:?}", fqn_strings);

        // // Print results for debugging
        // println!("Found {} definitions:", result.definitions.len());
        // for def in &result.definitions {
        //     if let Some(fqn) = &def.fqn {
        //         println!(
        //             "  {:?}: {} -> {} (line {})",
        //             def.definition_type,
        //             def.name,
        //             ruby_fqn_to_string(fqn),
        //             def.match_info.range.start.line
        //         );
        //     } else {
        //         println!(
        //             "  {:?}: {} (line {})",
        //             def.definition_type, def.name, def.match_info.range.start.line
        //         );
        //     }
        // }

        // let counts = result.count_by_type();
        // println!("Counts by type: {:?}", counts);

        Ok(())
    }
}