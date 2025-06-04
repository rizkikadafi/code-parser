//! GitLab Code Parser Core
//!
//! A foundational library for parsing and analyzing code across multiple programming languages
//! using `ast-grep` and `tree-sitter` for pattern matching and AST analysis.

pub mod fqn;
pub mod parser;
pub mod ruby;
pub mod javascript;
pub mod rules;
pub mod utils;

// Re-export commonly used types
pub use ast_grep_language::{LanguageExt, SupportLang};
pub use fqn::{ByteRange, FQNPart, Fqn};
pub use parser::{LanguageParser, ParseResult, SupportedLanguage};
pub use rules::{MatchInfo, RuleManager};
pub use utils::{Position, Range};

// Re-export Ruby-specific functionality
pub use ruby::{
    analyzer::{RubyAnalysisResult, RubyAnalyzer},
    definitions::{DefinitionInfo, DefinitionType},
};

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

// #[cfg(test)]
// mod tests {
//     use std::fs;

//     use crate::{
//         parser::SupportedLang,
//         ruby::{analyzer::RubyAnalyzer, ruby_ast::RULES_CONFIG},
//     };

//     use super::*;

//     #[test]
//     fn it_works() {
//         let ruby_code = fs::read_to_string("src/fixtures/ruby/sample.rb").unwrap();
//         let parsed_code = parser::parse_code(&ruby_code, SupportedLang::Ruby);
//         let rules = &RULES_CONFIG;
//         let analyzer = RubyAnalyzer::new(&ruby_code, "sample.rb".to_string(), parsed_code, &rules);
//         let matches = analyzer.matches();
//         let analysis = analyzer.analyze(&matches);

//         let definitions = analysis.definitions;
//         let references = analysis.references;

//         assert!(!definitions.is_empty(), "Should find definitions");
//         assert!(!references.is_empty(), "Should find references");

//         println!("Found {} definitions", definitions.len());
//         println!("Found {} references", references.len());

//         let auth_def = definitions
//             .iter()
//             .find(|d| d.fqn.clone() == "AuthenticationService");
//         assert!(
//             auth_def.is_some(),
//             "Should find AuthenticationService definition"
//         );

//         let checker_ref = references
//             .iter()
//             .find(|r| r.match_info.matched.contains("checker.valid_password?"));
//         assert!(
//             checker_ref.is_some(),
//             "Should find checker.valid_password? reference"
//         );
//         assert_eq!(
//             checker_ref
//                 .unwrap()
//                 .origin_fqn
//                 .as_ref()
//                 .unwrap()
//                 .to_string(),
//             "CredentialsChecker::new::valid_password?"
//         );

//         let all_matches = analyzer.matches();
//         let assignment_matches = filter_matches_by_kind(&all_matches, RubyMatchKind::Assignment);
//         println!("Assignment matches: {}", assignment_matches.len());
//         let variables = extract_all_variable_matches(&all_matches);
//         println!("Variables extracted: {}", variables.len());
//     }
// }

#[cfg(test)]
mod tests {
    use std::fs;

    use ast_grep_config::RuleConfig;
    use ast_grep_language::SupportLang;

    use crate::{
        parser::SupportedLang,
        javascript::{analyzer::JavaScriptAnalyzer, javascript_ast::RULES_CONFIG},
    };

    use super::*;
    use crate::{
        parser::{detect_language_from_path, GenericParser},
        rules::{run_rules, RuleManager},
    };

    #[test]
    fn test_library_exports() {
        // Test that main exports are available
        let _: SupportedLanguage = SupportedLanguage::Ruby;
        let _: Result<()> = Ok(());
    }

    #[test]
    fn test_ruby_analyzer_export() {
        // Test that Ruby analyzer is properly exported
        let _analyzer = RubyAnalyzer::new();
        let _def_type = DefinitionType::Class;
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
        assert_eq!(parse_result.file_path, Some("calculator.rb".to_string()));
        assert!(!parse_result.ast.root().text().is_empty());

        println!("Parse result:");
        println!("  Language: {}", parse_result.language);
        println!("  File: {:?}", parse_result.file_path);
        println!("  AST root node: {}", parse_result.ast.root().kind());

        Ok(())
    }

    #[test]
    fn test_ruby_analyzer_workflow() -> Result<()> {
        // Test the new Ruby analyzer functionality
        let analyzer = RubyAnalyzer::new();
        let ruby_code = r#"
class TestClass
  attr_reader :value
  
  def initialize
    @value = 42
  end
  
  def self.create
    new
  end
end

module TestModule
  CONSTANT = "test"
  
  def self.helper
    puts "helper"
  end
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(ruby_code, Some("test.rb"))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Verify we found definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");

        // Check that we found the expected types
        let classes = result.definitions_of_type(&DefinitionType::Class);
        let modules = result.definitions_of_type(&DefinitionType::Module);
        let methods = result.definitions_of_type(&DefinitionType::Method);
        let singleton_methods = result.definitions_of_type(&DefinitionType::SingletonMethod);
        let constants = result.definitions_of_type(&DefinitionType::Constant);

        assert!(!classes.is_empty(), "Should find classes");
        assert!(!modules.is_empty(), "Should find modules");
        assert!(!methods.is_empty(), "Should find methods");
        assert!(
            !singleton_methods.is_empty(),
            "Should find singleton methods"
        );
        assert!(!constants.is_empty(), "Should find constants");

        println!(
            "Ruby analyzer found {} definitions",
            result.definitions.len()
        );
        for def in &result.definitions {
            println!("  {:?}: {}", def.definition_type, def.name);
        }

        Ok(())
    }

    #[test]
    fn test_rule_loading_and_execution() -> Result<()> {
        // 1. Test language detection
        let language = detect_language_from_path("test.rb")?;
        assert_eq!(language, SupportedLanguage::Ruby);

        // 2. Create rule manager (automatically loads rules)
        let rule_manager = RuleManager::new(language);
        println!("Successfully loaded embedded rules for {}", language);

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
        use crate::rules::{filter_matches_by_rule_id, MatchWithNodes};
        use std::collections::HashMap;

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
                    rule_id: "test-rule-1".to_string(),
                    range: Range::new(Position::new(1, 0), Position::new(1, 5), (0, 5)),
                    matched: "test1".to_string(),
                    file: Some("test.rb".to_string()),
                    language: Some("Ruby".to_string()),
                    env: HashMap::new(),
                },
                raw_node: test_node1,
                env_nodes: HashMap::new(),
                multi_env_nodes: HashMap::new(),
            },
            MatchWithNodes {
                match_info: MatchInfo {
                    rule_id: "test-rule-2".to_string(),
                    range: Range::new(Position::new(2, 0), Position::new(2, 5), (6, 11)),
                    matched: "test2".to_string(),
                    file: Some("test.rb".to_string()),
                    language: Some("Ruby".to_string()),
                    env: HashMap::new(),
                },
                raw_node: test_node2,
                env_nodes: HashMap::new(),
                multi_env_nodes: HashMap::new(),
            },
        ];

        // Test filtering
        let filtered = filter_matches_by_rule_id(&matches, "test-rule-1");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].match_info.rule_id, "test-rule-1");
    }
}

