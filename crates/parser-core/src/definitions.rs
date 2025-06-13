//! Generic definition structures for representing code definitions across languages
//!
//! This module provides generic data structures for representing definitions found in source code.
//! It is designed to be language-agnostic while allowing for language-specific extensions through
//! generics and trait implementations.

use crate::fqn::Fqn;
use crate::rules::MatchInfo;
use std::collections::HashMap;

/// Generic Definition Information structure
///
/// This represents a definition found in source code with its metadata.
/// It is generic over both the definition type (`T`) and the FQN type (`F`)
/// to allow language-specific implementations while maintaining a common structure.
///
/// # Type Parameters
/// - `T`: The definition type enum (language-specific)
/// - `F`: The FQN type (defaults to `Fqn<String>` but can be language-specific)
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
pub struct DefinitionInfo<T, F = Fqn<String>> {
    /// The type of definition (class, method, etc.) - language-specific
    pub definition_type: T,
    /// The name of the definition
    pub name: String,
    /// The fully qualified name of the definition (language-specific)
    pub fqn: Option<F>,
    /// The match information from the rule engine
    pub match_info: MatchInfo,
    /// All captured variables for this definition
    pub captured_meta_vars: HashMap<String, String>,
}

impl<T, F> DefinitionInfo<T, F> {
    /// Create a new definition info with the specified parameters
    pub fn new(
        definition_type: T,
        name: String,
        fqn: Option<F>,
        match_info: MatchInfo,
        captured_meta_vars: HashMap<String, String>,
    ) -> Self {
        Self {
            definition_type,
            name,
            fqn,
            match_info,
            captured_meta_vars,
        }
    }

    /// Create a new definition info without FQN
    pub fn without_fqn(
        definition_type: T,
        name: String,
        match_info: MatchInfo,
        captured_meta_vars: HashMap<String, String>,
    ) -> Self {
        Self {
            definition_type,
            name,
            fqn: None,
            match_info,
            captured_meta_vars,
        }
    }

    /// Get the definition name
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Get the definition type
    pub fn definition_type(&self) -> &T {
        &self.definition_type
    }

    /// Check if this definition has an FQN
    pub fn has_fqn(&self) -> bool {
        self.fqn.is_some()
    }

    /// Get a reference to the FQN if it exists
    pub fn fqn(&self) -> Option<&F> {
        self.fqn.as_ref()
    }

    /// Get the match information
    pub fn match_info(&self) -> &MatchInfo {
        &self.match_info
    }

    /// Get the captured environment variables
    pub fn captured_meta_vars(&self) -> &HashMap<String, String> {
        &self.captured_meta_vars
    }

    /// Check if a specific environment variable was captured
    pub fn has_meta_var(&self, name: &str) -> bool {
        self.captured_meta_vars.contains_key(name)
    }

    /// Get the value of a specific environment variable
    pub fn get_meta_var(&self, name: &str) -> Option<&String> {
        self.captured_meta_vars.get(name)
    }

    /// Transform this definition info to use a different definition type
    /// This is useful for converting between different representation layers
    pub fn map_definition_type<U>(self, f: impl FnOnce(T) -> U) -> DefinitionInfo<U, F> {
        DefinitionInfo {
            definition_type: f(self.definition_type),
            name: self.name,
            fqn: self.fqn,
            match_info: self.match_info,
            captured_meta_vars: self.captured_meta_vars,
        }
    }

    /// Transform this definition info to use a different FQN type
    /// This is useful for converting between different FQN representations
    pub fn map_fqn<G>(self, f: impl FnOnce(Option<F>) -> Option<G>) -> DefinitionInfo<T, G> {
        DefinitionInfo {
            definition_type: self.definition_type,
            name: self.name,
            fqn: f(self.fqn),
            match_info: self.match_info,
            captured_meta_vars: self.captured_meta_vars,
        }
    }
}

/// Trait for definition types that can be converted to string representations
/// This enables generic processing of definitions across different languages
pub trait DefinitionTypeInfo {
    /// Get the string representation of this definition type
    fn as_str(&self) -> &str;

    /// Check if this definition type represents a container (like class, module, namespace)
    /// that can contain other definitions
    fn is_container(&self) -> bool {
        false
    }

    /// Check if this definition type represents a callable entity (like function, method)
    fn is_callable(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fqn::Fqn;
    use crate::rules::MatchInfo;
    use crate::utils::{Position, Range};
    use rustc_hash::FxHashMap;

    // Test definition type for testing
    #[derive(Debug, Clone, PartialEq, Eq)]
    enum TestDefinitionType {
        Class,
        Method,
        Variable,
    }

    impl DefinitionTypeInfo for TestDefinitionType {
        fn as_str(&self) -> &str {
            match self {
                TestDefinitionType::Class => "Class",
                TestDefinitionType::Method => "Method",
                TestDefinitionType::Variable => "Variable",
            }
        }

        fn is_container(&self) -> bool {
            matches!(self, TestDefinitionType::Class)
        }

        fn is_callable(&self) -> bool {
            matches!(self, TestDefinitionType::Method)
        }
    }

    fn create_test_match_info() -> MatchInfo {
        MatchInfo {
            rule_id: "test-rule".to_string().into_boxed_str(),
            range: Range::new(Position::new(1, 0), Position::new(1, 10), (0, 10)),
            matched: "test code".to_string(),
            file: Some("test.rb".to_string().into_boxed_str()),
            language: Some("Test".to_string().into_boxed_str()),
            meta_var_map: FxHashMap::default(),
        }
    }

    #[test]
    fn test_definition_info_creation() {
        let mut meta_vars = HashMap::new();
        meta_vars.insert("CLASS_NAME".to_string(), "TestClass".to_string());

        let def_info = DefinitionInfo::new(
            TestDefinitionType::Class,
            "TestClass".to_string(),
            Some(Fqn::new(vec!["TestClass".to_string()])),
            create_test_match_info(),
            meta_vars,
        );

        assert_eq!(def_info.name(), "TestClass");
        assert_eq!(*def_info.definition_type(), TestDefinitionType::Class);
        assert!(def_info.has_fqn());
        assert!(def_info.has_meta_var("CLASS_NAME"));
        assert_eq!(
            def_info.get_meta_var("CLASS_NAME"),
            Some(&"TestClass".to_string())
        );
    }

    #[test]
    fn test_definition_info_without_fqn() {
        let def_info = DefinitionInfo::<TestDefinitionType, String>::without_fqn(
            TestDefinitionType::Variable,
            "local_var".to_string(),
            create_test_match_info(),
            HashMap::new(),
        );

        assert_eq!(def_info.name(), "local_var");
        assert!(!def_info.has_fqn());
        assert_eq!(def_info.fqn(), None);
    }

    #[test]
    fn test_definition_type_info_trait() {
        let class_def = TestDefinitionType::Class;
        let method_def = TestDefinitionType::Method;
        let var_def = TestDefinitionType::Variable;

        assert_eq!(class_def.as_str(), "Class");
        assert_eq!(method_def.as_str(), "Method");
        assert_eq!(var_def.as_str(), "Variable");

        assert!(class_def.is_container());
        assert!(!method_def.is_container());
        assert!(!var_def.is_container());

        assert!(!class_def.is_callable());
        assert!(method_def.is_callable());
        assert!(!var_def.is_callable());
    }

    #[test]
    fn test_map_definition_type() {
        let def_info = DefinitionInfo::new(
            TestDefinitionType::Class,
            "TestClass".to_string(),
            Some(Fqn::new(vec!["TestClass".to_string()])),
            create_test_match_info(),
            HashMap::new(),
        );

        // Transform to a string representation
        let string_def_info = def_info.map_definition_type(|dt| dt.as_str().to_string());
        assert_eq!(*string_def_info.definition_type(), "Class".to_string());
        assert_eq!(string_def_info.name(), "TestClass");
    }

    #[test]
    fn test_map_fqn() {
        let original_fqn = Some(Fqn::new(vec!["Module".to_string(), "Class".to_string()]));
        let def_info = DefinitionInfo::new(
            TestDefinitionType::Class,
            "TestClass".to_string(),
            original_fqn,
            create_test_match_info(),
            HashMap::new(),
        );

        // Transform FQN to string representation
        let string_fqn_def_info =
            def_info.map_fqn(|fqn_opt| fqn_opt.map(|fqn| fqn.parts.join("::")));

        assert_eq!(
            string_fqn_def_info.fqn(),
            Some(&"Module::Class".to_string())
        );
        assert_eq!(string_fqn_def_info.name(), "TestClass");
    }

    #[test]
    fn test_meta_var_operations() {
        let mut meta_vars = HashMap::new();
        meta_vars.insert("NAME".to_string(), "test_name".to_string());
        meta_vars.insert("TYPE".to_string(), "class".to_string());

        let def_info = DefinitionInfo::<TestDefinitionType, String>::without_fqn(
            TestDefinitionType::Class,
            "TestClass".to_string(),
            create_test_match_info(),
            meta_vars,
        );

        assert!(def_info.has_meta_var("NAME"));
        assert!(def_info.has_meta_var("TYPE"));
        assert!(!def_info.has_meta_var("NONEXISTENT"));

        assert_eq!(
            def_info.get_meta_var("NAME"),
            Some(&"test_name".to_string())
        );
        assert_eq!(def_info.get_meta_var("TYPE"), Some(&"class".to_string()));
        assert_eq!(def_info.get_meta_var("NONEXISTENT"), None);

        assert_eq!(def_info.captured_meta_vars().len(), 2);
    }

    #[test]
    fn test_definition_info_accessors() {
        let match_info = create_test_match_info();
        let def_info: DefinitionInfo<TestDefinitionType, String> = DefinitionInfo::without_fqn(
            TestDefinitionType::Method,
            "test_method".to_string(),
            match_info.clone(),
            HashMap::new(),
        );

        assert_eq!(def_info.name(), "test_method");
        assert_eq!(*def_info.definition_type(), TestDefinitionType::Method);
        assert_eq!(def_info.match_info().rule_id.as_ref(), "test-rule");
        assert!(!def_info.has_fqn());
        assert!(def_info.captured_meta_vars().is_empty());
    }

    #[test]
    fn test_generic_definition_info_with_different_fqn_types() {
        // Test with string FQN
        let string_fqn_def: DefinitionInfo<TestDefinitionType, String> = DefinitionInfo::new(
            TestDefinitionType::Class,
            "TestClass".to_string(),
            Some("Module::TestClass".to_string()),
            create_test_match_info(),
            HashMap::new(),
        );

        assert_eq!(string_fqn_def.fqn(), Some(&"Module::TestClass".to_string()));

        // Test with Vec<String> FQN
        let vec_fqn_def: DefinitionInfo<TestDefinitionType, Vec<String>> = DefinitionInfo::new(
            TestDefinitionType::Method,
            "test_method".to_string(),
            Some(vec![
                "Module".to_string(),
                "Class".to_string(),
                "test_method".to_string(),
            ]),
            create_test_match_info(),
            HashMap::new(),
        );

        assert_eq!(vec_fqn_def.fqn().as_ref().unwrap().len(), 3);
        assert_eq!(vec_fqn_def.fqn().as_ref().unwrap()[2], "test_method");
    }
}
