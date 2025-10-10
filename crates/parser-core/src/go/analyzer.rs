use std::collections::HashMap;

use crate::go::{
    ast::{go_fqn_to_string, parse_ast},
    types::{
        GoDefinitionInfo, GoDefinitionType, GoFqn, GoImportType, GoImportedSymbolInfo,
        GoReferenceInfo,
    },
};
use crate::{Analyzer, ParseResult, Result};

/// Type alias for Go analyzer
pub type GoAnalyzer = Analyzer<GoFqn, GoDefinitionInfo, GoImportType>;

/// Result of analyzing Go source code
pub struct GoAnalyzerResult {
    /// All definitions found in the code
    pub definitions: Vec<GoDefinitionInfo>,
    /// All imported symbols found in the code
    pub imports: Vec<GoImportedSymbolInfo>,
    /// All references found in the code (currently not implemented)
    pub references: Vec<GoReferenceInfo>,
}

impl GoAnalyzer {
    /// Analyze a Go source file and extract definitions, imports, and references
    ///
    /// # Arguments
    /// * `parser_result` - The parsed AST from the parser
    ///
    /// # Returns
    /// * `Result<GoAnalyzerResult>` containing all extracted information
    ///
    /// # Example
    /// ```no_run
    /// use parser_core::{LanguageParser, SupportedLanguage, parser::GenericParser};
    /// use parser_core::go::GoAnalyzer;
    ///
    /// let analyzer = GoAnalyzer::new();
    /// let parser = GenericParser::default_for_language(SupportedLanguage::Go);
    /// let go_code = "package main\n\nfunc Hello() string {\n    return \"hello\"\n}";
    /// let parse_result = parser.parse(go_code, Some("test.go")).unwrap();
    /// let result = analyzer.analyze(&parse_result).unwrap();
    /// ```
    pub fn analyze(&self, parser_result: &ParseResult) -> Result<GoAnalyzerResult> {
        Ok(parse_ast(&parser_result.ast))
    }
}

impl GoAnalyzerResult {
    /// Get FQN strings for all definitions
    ///
    /// # Returns
    /// * `Vec<String>` containing all fully qualified names
    pub fn go_definition_fqn_strings(&self) -> Vec<String> {
        self.definitions
            .iter()
            .map(|def| go_fqn_to_string(&def.fqn))
            .collect()
    }

    /// Filter definitions by type
    ///
    /// # Arguments
    /// * `def_type` - The definition type to filter by
    ///
    /// # Returns
    /// * `Vec<&GoDefinitionInfo>` containing all definitions of the specified type
    pub fn definitions_of_type(&self, def_type: &GoDefinitionType) -> Vec<&GoDefinitionInfo> {
        self.definitions
            .iter()
            .filter(|def| def.definition_type == *def_type)
            .collect()
    }

    /// Filter definitions by name
    ///
    /// # Arguments
    /// * `name` - The name to search for
    ///
    /// # Returns
    /// * `Vec<&GoDefinitionInfo>` containing all definitions with the specified name
    pub fn definitions_by_name(&self, name: &str) -> Vec<&GoDefinitionInfo> {
        self.definitions
            .iter()
            .filter(|def| def.name == name)
            .collect()
    }

    /// Filter imports by type
    ///
    /// # Arguments
    /// * `import_type` - The import type to filter by
    ///
    /// # Returns
    /// * `Vec<&GoImportedSymbolInfo>` containing all imports of the specified type
    pub fn imports_of_type(&self, import_type: &GoImportType) -> Vec<&GoImportedSymbolInfo> {
        self.imports
            .iter()
            .filter(|import| import.import_type == *import_type)
            .collect()
    }

    /// Count definitions by type
    ///
    /// # Returns
    /// * `HashMap<GoDefinitionType, usize>` containing counts for each definition type
    pub fn count_definitions_by_type(&self) -> HashMap<GoDefinitionType, usize> {
        let mut counts = HashMap::new();
        for def in &self.definitions {
            *counts.entry(def.definition_type).or_insert(0) += 1;
        }
        counts
    }

    /// Count imports by type
    ///
    /// # Returns
    /// * `HashMap<GoImportType, usize>` containing counts for each import type
    pub fn count_imports_by_type(&self) -> HashMap<GoImportType, usize> {
        let mut counts = HashMap::new();
        for import in &self.imports {
            *counts.entry(import.import_type).or_insert(0) += 1;
        }
        counts
    }

    /// Get total number of definitions
    pub fn total_definitions(&self) -> usize {
        self.definitions.len()
    }

    /// Get total number of imports
    pub fn total_imports(&self) -> usize {
        self.imports.len()
    }

    /// Get total number of references
    pub fn total_references(&self) -> usize {
        self.references.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LanguageParser, SupportedLanguage, parser::GenericParser};

    #[test]
    fn test_go_analyzer_basic() {
        let analyzer = GoAnalyzer::new();
        let go_code = r#"
package main

import "fmt"

func Hello() string {
    return "hello"
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Go);
        let parse_result = parser.parse(go_code, Some("test.go")).unwrap();
        let result = analyzer.analyze(&parse_result).unwrap();

        // Should have at least one function
        assert!(
            !result
                .definitions_of_type(&GoDefinitionType::Function)
                .is_empty()
        );
        // Should have at least one import
        assert!(!result.imports.is_empty());
    }

    #[test]
    fn test_go_analyzer_struct() {
        let analyzer = GoAnalyzer::new();
        let go_code = r#"
package models

type Person struct {
    Name string
    Age  int
}

func (p *Person) GetName() string {
    return p.Name
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Go);
        let parse_result = parser.parse(go_code, Some("person.go")).unwrap();
        let result = analyzer.analyze(&parse_result).unwrap();

        // Should have a struct
        let structs = result.definitions_of_type(&GoDefinitionType::Struct);
        assert!(!structs.is_empty());
        assert_eq!(structs[0].name, "Person");

        // Should have a method
        let methods = result.definitions_of_type(&GoDefinitionType::Method);
        assert!(!methods.is_empty());
        assert_eq!(methods[0].name, "GetName");
    }

    #[test]
    fn test_go_analyzer_interface() {
        let analyzer = GoAnalyzer::new();
        let go_code = r#"
package services

type UserService interface {
    GetUser(id int) (*User, error)
    CreateUser(user *User) error
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Go);
        let parse_result = parser.parse(go_code, Some("service.go")).unwrap();
        let result = analyzer.analyze(&parse_result).unwrap();

        // Should have an interface
        let interfaces = result.definitions_of_type(&GoDefinitionType::Interface);
        assert!(!interfaces.is_empty());
        assert_eq!(interfaces[0].name, "UserService");
    }

    #[test]
    fn test_count_definitions_by_type() {
        let analyzer = GoAnalyzer::new();
        let go_code = r#"
package main

type User struct {
    ID int
}

type Role struct {
    Name string
}

func NewUser() *User {
    return &User{}
}

func (u *User) Save() error {
    return nil
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Go);
        let parse_result = parser.parse(go_code, Some("test.go")).unwrap();
        let result = analyzer.analyze(&parse_result).unwrap();

        let counts = result.count_definitions_by_type();
        assert_eq!(counts.get(&GoDefinitionType::Struct), Some(&2));
        assert_eq!(counts.get(&GoDefinitionType::Function), Some(&1));
        assert_eq!(counts.get(&GoDefinitionType::Method), Some(&1));
    }

    #[test]
    fn test_definitions_by_name() {
        let analyzer = GoAnalyzer::new();
        let go_code = r#"
package main

func Hello() string {
    return "hello"
}

func Hello(name string) string {
    return "hello " + name
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Go);
        let parse_result = parser.parse(go_code, Some("test.go")).unwrap();
        let result = analyzer.analyze(&parse_result).unwrap();

        let hello_funcs = result.definitions_by_name("Hello");
        // Note: Go doesn't support function overloading, so this test
        // demonstrates the filtering capability even though the code is invalid
        assert!(!hello_funcs.is_empty());
    }

    #[test]
    fn test_go_fqn_strings() {
        let analyzer = GoAnalyzer::new();
        let go_code = r#"
package services

type UserService struct {}

func (s *UserService) GetUser() string {
    return "user"
}

func NewUserService() *UserService {
    return &UserService{}
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Go);
        let parse_result = parser.parse(go_code, Some("service.go")).unwrap();
        let result = analyzer.analyze(&parse_result).unwrap();

        let fqns = result.go_definition_fqn_strings();
        assert!(fqns.contains(&"services.UserService".to_string()));
        assert!(fqns.contains(&"services.UserService.GetUser".to_string()));
        assert!(fqns.contains(&"services.NewUserService".to_string()));
    }

    #[test]
    fn test_imports_by_type() {
        let analyzer = GoAnalyzer::new();
        let go_code = r#"
package main

import (
    "fmt"
    "net/http"
    "github.com/user/repo"
)

func main() {
    fmt.Println("Hello")
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Go);
        let parse_result = parser.parse(go_code, Some("main.go")).unwrap();
        let result = analyzer.analyze(&parse_result).unwrap();

        let std_imports = result.imports_of_type(&GoImportType::Standard);
        let ext_imports = result.imports_of_type(&GoImportType::External);

        assert!(!std_imports.is_empty());
        assert!(!ext_imports.is_empty());
    }
}
