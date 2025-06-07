//! GitLab Code Parser Core
//!
//! A foundational library for parsing and analyzing code across multiple programming languages
//! using `ast-grep` for pattern matching and AST analysis.

pub mod parser;
pub mod ruby;
pub mod rules;
pub mod utils;

// Re-export commonly used types
pub use ast_grep_language::{LanguageExt, SupportLang};
pub use parser::{LanguageParser, ParseResult, SupportedLanguage};
pub use rules::{MatchInfo, RuleEngine, RuleLoader};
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
    fn test_rule_loading_and_execution() -> Result<()> {
        // 1. Create rule manager
        let mut rule_manager = RuleManager::new();

        // 2. Test language detection
        let language = detect_language_from_path("test.rb")?;
        assert_eq!(language, SupportedLanguage::Ruby);

        // 3. Load embedded rules
        rule_manager.load_language_rules(language)?;
        println!("Successfully loaded embedded rules for {}", language);

        if let Some(lang_rules) = rule_manager.get_language_rules(language) {
            println!("  Total rule sets: {}", lang_rules.rule_sets.len());
            println!("  Total rules: {}", lang_rules.rule_count());

            // Test rule execution with embedded rules
            if lang_rules.has_rules() {
                let ruby_code = "class Test\n  def hello\n    puts 'world'\n  end\nend";
                let ast = language.to_support_lang().ast_grep(ruby_code);
                let all_rules = lang_rules.all_rules();
                let engine = RuleEngine::new(&all_rules);
                let matches = run_rules(&ast, Some("test.rb"), &engine);

                println!("  Found {} matches", matches.len());
                for (i, m) in matches.iter().take(5).enumerate() {
                    println!(
                        "    Match {}: {} (rule: {})",
                        i + 1,
                        m.matched.trim(),
                        m.rule_id
                    );
                }
            }
        }

        Ok(())
    }

    #[test]
    fn test_cross_language_support() -> Result<()> {
        let languages = [
            ("test.rb", SupportedLanguage::Ruby),
            ("test.py", SupportedLanguage::Python),
            ("test.js", SupportedLanguage::JavaScript),
            ("test.ts", SupportedLanguage::TypeScript),
            ("test.go", SupportedLanguage::Go),
            ("test.rs", SupportedLanguage::Rust),
        ];

        for (file_path, expected_lang) in languages {
            let detected = detect_language_from_path(file_path)?;
            assert_eq!(detected, expected_lang);

            // Test parser creation for each language
            let parser = GenericParser::default_for_language(expected_lang);
            assert_eq!(parser.language(), expected_lang);
            assert!(parser.can_parse_file(file_path));
        }

        Ok(())
    }

    #[test]
    fn test_error_handling() {
        // Test unsupported language
        assert!(detect_language_from_path("unknown.xyz").is_err());
        assert!(SupportedLanguage::from_str("unknown").is_err());
    }

    #[test]
    fn test_utility_functions() {
        use crate::rules::engine::filter_matches_by_rule_id;

        // Create some sample matches
        let matches = vec![
            MatchInfo {
                rule_id: "test-rule-1".to_string(),
                range: Range::new(Position::new(1, 0), Position::new(1, 5), (0, 5)),
                matched: "test1".to_string(),
                file: Some("test.rb".to_string()),
                language: Some("Ruby".to_string()),
                env: std::collections::HashMap::new(),
            },
            MatchInfo {
                rule_id: "test-rule-2".to_string(),
                range: Range::new(Position::new(2, 0), Position::new(2, 5), (6, 11)),
                matched: "test2".to_string(),
                file: Some("test.rb".to_string()),
                language: Some("Ruby".to_string()),
                env: std::collections::HashMap::new(),
            },
        ];

        // Test filtering
        let filtered = filter_matches_by_rule_id(&matches, "test-rule-1");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].rule_id, "test-rule-1");
    }
}
