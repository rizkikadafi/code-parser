use crate::javascript::definitions::{find_definitions, DefinitionInfo};
use crate::javascript::fqn::{build_fqn_and_node_indices};
use crate::rules::MatchWithNodes;
use crate::ParseResult;

const JS_FQN_SEPARATOR: &str = "::";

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
        let js_node_fqn_map = build_fqn_and_node_indices(&parser_result.ast);
        // Extract definitions using the unified function with FQN computation
        let definitions = find_definitions(matches, &js_node_fqn_map);

        Ok(JavascriptAnalysisResult { definitions })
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
            .filter_map(|def| def.fqn.as_ref().map(|fqn| fqn.to_string(JS_FQN_SEPARATOR)))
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

    fn print_definitions(result: &Vec<&DefinitionInfo>) {
        let mut num_without_fqn = 0;
        for def in result {
            if let Some(fqn) = &def.fqn {
                println!("Definition FQN: {:?}", fqn.to_string("::"));
            } else {
                // println!("Definition without FQN: {}", def.name);
                num_without_fqn += 1;
            }
        }
        if num_without_fqn > 0 {
            println!("Number of definitions without FQN: {}", num_without_fqn);
        }
        println!("--------------------------------");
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
        assert!(!result.definitions.is_empty(), "Should find definitions");
        println!("Total # of Definitions: {:?}", result.definitions.len());

        // Check specific constructs
        let classes: Vec<&DefinitionInfo> = result.definitions_of_type(&DefinitionType::Class);
        println!("Classes: {:?}", classes.len());
        print_definitions(&classes);

        let methods = result.definitions_of_type(&DefinitionType::Method);
        println!("Methods: {:?}", methods.len());
        print_definitions(&methods);

        let functions: Vec<&DefinitionInfo> = result.definitions_of_type(&DefinitionType::Function);
        println!("Functions: {:?}", functions.len());
        print_definitions(&functions);

        let arrow_functions = result.definitions_of_type(&DefinitionType::NamedArrowFunction);
        println!("Arrow Functions: {:?}", arrow_functions.len());
        print_definitions(&arrow_functions);

        Ok(())
    }
}