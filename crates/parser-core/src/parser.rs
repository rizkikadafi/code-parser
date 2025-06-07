//! Core parser traits and implementations

use crate::{Error, Result};
use ast_grep_config::{from_yaml_string, GlobalRules, RuleConfig};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::AstGrep;
use ast_grep_language::{LanguageExt, SupportLang};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Supported languages for parsing
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SupportedLanguage {
    Ruby,
    Python,
    JavaScript,
    TypeScript,
    Go,
    Rust,
}

impl SupportedLanguage {
    /// Convert to ast-grep's SupportLang
    pub fn to_support_lang(&self) -> SupportLang {
        match self {
            SupportedLanguage::Ruby => SupportLang::Ruby,
            SupportedLanguage::Python => SupportLang::Python,
            SupportedLanguage::JavaScript => SupportLang::JavaScript,
            SupportedLanguage::TypeScript => SupportLang::TypeScript,
            SupportedLanguage::Go => SupportLang::Go,
            SupportedLanguage::Rust => SupportLang::Rust,
        }
    }

    /// Get the language name as a string
    pub fn as_str(&self) -> &'static str {
        match self {
            SupportedLanguage::Ruby => "ruby",
            SupportedLanguage::Python => "python",
            SupportedLanguage::JavaScript => "javascript",
            SupportedLanguage::TypeScript => "typescript",
            SupportedLanguage::Go => "go",
            SupportedLanguage::Rust => "rust",
        }
    }

    /// Parse from string
    pub fn from_str(s: &str) -> Result<Self> {
        match s.to_lowercase().as_str() {
            "ruby" | "rb" => Ok(SupportedLanguage::Ruby),
            "python" | "py" => Ok(SupportedLanguage::Python),
            "javascript" | "js" => Ok(SupportedLanguage::JavaScript),
            "typescript" | "ts" => Ok(SupportedLanguage::TypeScript),
            "go" => Ok(SupportedLanguage::Go),
            "rust" | "rs" => Ok(SupportedLanguage::Rust),
            _ => Err(Error::UnsupportedLanguage(s.to_string())),
        }
    }

    /// Get file extensions for this language
    pub fn file_extensions(&self) -> &'static [&'static str] {
        match self {
            SupportedLanguage::Ruby => &["rb", "rbw", "rake", "gemspec"],
            SupportedLanguage::Python => &["py", "pyw", "pyi"],
            SupportedLanguage::JavaScript => &["js", "mjs", "cjs"],
            SupportedLanguage::TypeScript => &["ts", "tsx"],
            SupportedLanguage::Go => &["go"],
            SupportedLanguage::Rust => &["rs"],
        }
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
pub struct ParseResult {
    /// The language that was parsed
    pub language: SupportedLanguage,

    /// File path (if available)
    pub file_path: Option<String>,

    /// The AST grep instance for further rule matching
    pub ast: AstGrep<StrDoc<SupportLang>>,
}

/// Core trait for language parsers
pub trait LanguageParser {
    /// Parse source code and return matches
    fn parse(&self, code: &str, file_path: Option<&str>) -> Result<ParseResult>;

    /// Get the supported language
    fn language(&self) -> SupportedLanguage;

    /// Validate that the parser can handle the given file
    fn can_parse_file(&self, file_path: &str) -> bool {
        if let Some(ext) = std::path::Path::new(file_path).extension() {
            if let Some(ext_str) = ext.to_str() {
                return self.language().file_extensions().contains(&ext_str);
            }
        }
        false
    }

    /// Parse AST from source code
    fn parse_ast(&self, code: &str) -> Result<AstGrep<StrDoc<SupportLang>>> {
        let ast = self.language().to_support_lang().ast_grep(code);

        // Validate the AST was created successfully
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
    /// Create a new parser for the specified language
    pub fn new(language: SupportedLanguage) -> Self {
        Self { language }
    }

    /// Create a parser with default configuration
    pub fn default_for_language(language: SupportedLanguage) -> Self {
        Self::new(language)
    }

    /// Get the language
    pub fn language(&self) -> SupportedLanguage {
        self.language
    }
}

impl LanguageParser for GenericParser {
    fn parse(&self, code: &str, file_path: Option<&str>) -> Result<ParseResult> {
        // Parse the AST
        let ast = self.parse_ast(code)?;

        Ok(ParseResult {
            language: self.language,
            file_path: file_path.map(String::from),
            ast,
        })
    }

    fn language(&self) -> SupportedLanguage {
        self.language
    }
}

pub fn detect_language_from_path(file_path: &str) -> Result<SupportedLanguage> {
    let path = std::path::Path::new(file_path);
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .ok_or_else(|| Error::UnsupportedLanguage("No file extension".to_string()))?;

    match extension {
        "rb" | "rbw" | "rake" | "gemspec" => Ok(SupportedLanguage::Ruby),
        "py" | "pyw" | "pyi" => Ok(SupportedLanguage::Python),
        "js" | "mjs" | "cjs" => Ok(SupportedLanguage::JavaScript),
        "ts" | "tsx" => Ok(SupportedLanguage::TypeScript),
        "go" => Ok(SupportedLanguage::Go),
        "rs" => Ok(SupportedLanguage::Rust),
        // Unsupported extension
        _ => Err(Error::UnsupportedLanguage(format!(
            "Unsupported file extension: {}",
            extension
        ))),
    }
}

/// Parse source code using automatic language detection
pub fn parse_with_auto_detection(code: &str, file_path: &str) -> Result<ParseResult> {
    let language = detect_language_from_path(file_path)?;
    let parser = GenericParser::default_for_language(language);
    parser.parse(code, Some(file_path))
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
    fn test_language_from_str() {
        assert_eq!(
            SupportedLanguage::from_str("ruby").unwrap(),
            SupportedLanguage::Ruby
        );
        assert_eq!(
            SupportedLanguage::from_str("py").unwrap(),
            SupportedLanguage::Python
        );
        assert!(SupportedLanguage::from_str("unknown").is_err());
    }

    #[test]
    fn test_file_extensions() {
        assert!(SupportedLanguage::Ruby.file_extensions().contains(&"rb"));
        assert!(SupportedLanguage::Python.file_extensions().contains(&"py"));
    }

    #[test]
    fn test_language_detection() {
        assert_eq!(
            detect_language_from_path("test.rb").unwrap(),
            SupportedLanguage::Ruby
        );
        assert_eq!(
            detect_language_from_path("script.py").unwrap(),
            SupportedLanguage::Python
        );
        assert!(detect_language_from_path("unknown.xyz").is_err());
    }

    #[test]
    fn test_parser_creation() {
        let parser = GenericParser::new(SupportedLanguage::Ruby);
        assert_eq!(parser.language(), SupportedLanguage::Ruby);
    }

    #[test]
    fn test_can_parse_file() {
        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        assert!(parser.can_parse_file("test.rb"));
        assert!(!parser.can_parse_file("test.py"));
    }

    #[test]
    fn test_parse_simple_ruby() -> Result<()> {
        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let code = "class Test\n  def hello\n    puts 'world'\n  end\nend";
        let result = parser.parse(code, Some("test.rb"))?;

        assert_eq!(result.language, SupportedLanguage::Ruby);
        assert_eq!(result.file_path, Some("test.rb".to_string()));
        assert!(!result.ast.root().text().is_empty());

        Ok(())
    }

    #[test]
    fn test_auto_detection_parse() -> Result<()> {
        let code = "puts 'Hello, Ruby!'";
        let result = parse_with_auto_detection(code, "hello.rb")?;

        assert_eq!(result.language, SupportedLanguage::Ruby);
        assert_eq!(result.file_path, Some("hello.rb".to_string()));

        Ok(())
    }
}
