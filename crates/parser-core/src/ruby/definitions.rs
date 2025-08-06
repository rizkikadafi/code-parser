use crate::references::ReferenceTarget;
use crate::ruby::types::{RubyDefinitionType, RubyFqn, RubyFqnPartType};
use crate::utils::Range;
use rustc_hash::FxHashMap;

/// Represents a Ruby definition found in the code with inheritance information
#[derive(Debug, Clone)]
pub struct RubyDefinitionInfo {
    /// The type of definition (class, method, etc.) - language-specific
    pub definition_type: RubyDefinitionType,
    /// The name of the definition
    pub name: String,
    /// The fully qualified name of the definition (language-specific)
    pub fqn: RubyFqn,
    /// The match information from the rule engine
    pub range: Range,
    /// References to parent classes/modules (empty if no inheritance)
    pub parents: Vec<ReferenceTarget<String>>,
}

impl RubyDefinitionInfo {
    /// Create a new Ruby definition info
    pub fn new(
        definition_type: RubyDefinitionType,
        name: String,
        fqn: RubyFqn,
        range: Range,
    ) -> Self {
        Self {
            definition_type,
            name,
            fqn,
            range,
            parents: Vec::new(),
        }
    }

    /// Create a new Ruby definition info with parent relationships
    pub fn new_with_parents(
        definition_type: RubyDefinitionType,
        name: String,
        fqn: RubyFqn,
        range: Range,
        parents: Vec<ReferenceTarget<String>>,
    ) -> Self {
        Self {
            definition_type,
            name,
            fqn,
            range,
            parents,
        }
    }
}

/// Map that stores definitions by their node ranges
/// This is populated during FQN traversal and used by the analyzer
pub type RubyDefinitionsMap = FxHashMap<Range, RubyDefinitionInfo>;

/// Create definition info from FQN data
/// This is called during FQN traversal when we encounter nodes that represent definitions
pub fn create_definition_from_fqn(
    fqn_part_type: RubyFqnPartType,
    name: String,
    fqn: RubyFqn,
    range: Range,
) -> Option<RubyDefinitionInfo> {
    if let Ok(definition_type) = RubyDefinitionType::try_from(fqn_part_type) {
        Some(RubyDefinitionInfo::new(definition_type, name, fqn, range))
    } else {
        None
    }
}

/// Create definition info from FQN data with parent information
/// This is called during FQN traversal when we encounter nodes that represent definitions with inheritance
pub fn create_definition_from_fqn_with_parents(
    fqn_part_type: RubyFqnPartType,
    name: String,
    fqn: RubyFqn,
    range: Range,
    parents: Vec<ReferenceTarget<String>>,
) -> Option<RubyDefinitionInfo> {
    if let Ok(definition_type) = RubyDefinitionType::try_from(fqn_part_type) {
        Some(RubyDefinitionInfo::new_with_parents(
            definition_type,
            name,
            fqn,
            range,
            parents,
        ))
    } else {
        None
    }
}

/// Extract definitions from the definitions map
/// This is called by the analyzer to get all definitions found during FQN traversal
pub fn extract_definitions_from_map(
    definitions_map: &RubyDefinitionsMap,
) -> Vec<RubyDefinitionInfo> {
    definitions_map.values().cloned().collect()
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
        let _matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let (_ruby_node_fqn_map, _, definitions_map, _) =
            build_fqn_and_node_indices(&parse_result.ast);
        let definitions = extract_definitions_from_map(&definitions_map);

        println!("Found {} definitions:", definitions.len());
        for def in &definitions {
            let fqn_str = ruby_fqn_to_string(&def.fqn);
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

            let actual_fqn = &matching_def.fqn;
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
        let _matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let (_ruby_node_fqn_map, _, definitions_map, _) =
            build_fqn_and_node_indices(&parse_result.ast);
        let definitions = extract_definitions_from_map(&definitions_map);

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
        let _matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let (_ruby_node_fqn_map, _, definitions_map, _) =
            build_fqn_and_node_indices(&parse_result.ast);
        let definitions = extract_definitions_from_map(&definitions_map);

        for def in &definitions {
            let start_byte = def.range.byte_offset.0;
            let end_byte = def.range.byte_offset.1;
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
        let _matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let (_ruby_node_fqn_map, _, definitions_map, _) =
            build_fqn_and_node_indices(&parse_result.ast);
        let definitions = extract_definitions_from_map(&definitions_map);

        // Verify that nested definitions don't overlap incorrectly
        for (i, def1) in definitions.iter().enumerate() {
            for (j, def2) in definitions.iter().enumerate() {
                if i == j {
                    continue;
                }

                let range1 = &def1.range.byte_offset;
                let range2 = &def2.range.byte_offset;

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
        let _matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let (_ruby_node_fqn_map, _, definitions_map, _) =
            build_fqn_and_node_indices(&parse_result.ast);
        let definitions = extract_definitions_from_map(&definitions_map);

        for def in &definitions {
            let start_byte = def.range.byte_offset.0;
            let end_byte = def.range.byte_offset.1;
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

    #[test]
    fn test_ruby_class_inheritance_parsing() {
        let code = r#"
class User
  def initialize(name)
    @name = name
  end
end

class AdminUser < User
  def initialize(name, role)
    super(name)
    @role = role
  end
end

module Authentication
end

class SuperAdminUser < AdminUser
  include Authentication
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(code, Some("test.rb")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let _matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let (_ruby_node_fqn_map, _, definitions_map, _) =
            build_fqn_and_node_indices(&parse_result.ast);
        let definitions = extract_definitions_from_map(&definitions_map);

        println!("Found {} definitions:", definitions.len());
        for def in &definitions {
            let fqn_str = ruby_fqn_to_string(&def.fqn);
            println!(
                "  {:?}: {} -> {} (parents: {})",
                def.definition_type,
                def.name,
                fqn_str,
                def.parents.len()
            );
        }

        // Find the AdminUser class
        let admin_user = definitions
            .iter()
            .find(|d| {
                d.name == "AdminUser" && matches!(d.definition_type, RubyDefinitionType::Class)
            })
            .expect("Should find AdminUser class");

        assert!(
            !admin_user.parents.is_empty(),
            "AdminUser should have parent classes"
        );
        assert_eq!(
            admin_user.parents.len(),
            1,
            "AdminUser should have exactly one parent"
        );

        // Find the SuperAdminUser class
        let super_admin_user = definitions
            .iter()
            .find(|d| {
                d.name == "SuperAdminUser" && matches!(d.definition_type, RubyDefinitionType::Class)
            })
            .expect("Should find SuperAdminUser class");

        assert!(
            !super_admin_user.parents.is_empty(),
            "SuperAdminUser should have parent classes"
        );
        assert_eq!(
            super_admin_user.parents.len(),
            1,
            "SuperAdminUser should have exactly one parent"
        );

        // Find the User class (should have no parents)
        let user = definitions
            .iter()
            .find(|d| d.name == "User" && matches!(d.definition_type, RubyDefinitionType::Class))
            .expect("Should find User class");

        assert!(
            user.parents.is_empty(),
            "User should have no parent classes"
        );

        println!("All inheritance assertions passed");
    }

    #[test]
    fn test_ruby_class_inheritance_edge_cases() {
        let code = r#"
# Class with constant parent
class Config < Hash
end

# Class with namespaced parent
class MyApp::User < ActiveRecord::Base
end

# Class with complex nested inheritance
module Services
  class BaseService
  end

  class UserService < BaseService
  end

  class AdminService < UserService
  end
end

# Multiple classes with same base
class Customer < User
end

class Employee < User
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(code, Some("test.rb")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let _matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let (_ruby_node_fqn_map, _, definitions_map, _) =
            build_fqn_and_node_indices(&parse_result.ast);
        let definitions = extract_definitions_from_map(&definitions_map);

        println!("Found {} definitions:", definitions.len());
        for def in &definitions {
            let fqn_str = ruby_fqn_to_string(&def.fqn);
            println!(
                "  {:?}: {} -> {} (parents: {})",
                def.definition_type,
                def.name,
                fqn_str,
                def.parents.len()
            );
        }

        // Test Config class inherits from Hash
        let config = definitions
            .iter()
            .find(|d| d.name == "Config" && matches!(d.definition_type, RubyDefinitionType::Class))
            .expect("Should find Config class");
        assert_eq!(config.parents.len(), 1, "Config should inherit from Hash");

        // Test MyApp::User class inherits from ActiveRecord::Base
        // Note: Looking for any User class since we need to check how the parser handles MyApp::User
        let myapp_user = definitions
            .iter()
            .find(|d| {
                (d.name == "User" || d.name.contains("User"))
                    && matches!(d.definition_type, RubyDefinitionType::Class)
                    && !d.parents.is_empty() // Look for a User class that has inheritance
            })
            .expect("Should find MyApp::User class with inheritance");
        assert_eq!(
            myapp_user.parents.len(),
            1,
            "MyApp::User should inherit from ActiveRecord::Base"
        );

        // Test nested service classes
        let user_service = definitions
            .iter()
            .find(|d| {
                d.name == "UserService" && matches!(d.definition_type, RubyDefinitionType::Class)
            })
            .expect("Should find UserService class");
        assert_eq!(
            user_service.parents.len(),
            1,
            "UserService should inherit from BaseService"
        );

        let admin_service = definitions
            .iter()
            .find(|d| {
                d.name == "AdminService" && matches!(d.definition_type, RubyDefinitionType::Class)
            })
            .expect("Should find AdminService class");
        assert_eq!(
            admin_service.parents.len(),
            1,
            "AdminService should inherit from UserService"
        );

        // Test multiple classes inheriting from same base
        let customer = definitions
            .iter()
            .find(|d| {
                d.name == "Customer" && matches!(d.definition_type, RubyDefinitionType::Class)
            })
            .expect("Should find Customer class");
        assert_eq!(
            customer.parents.len(),
            1,
            "Customer should inherit from User"
        );

        let employee = definitions
            .iter()
            .find(|d| {
                d.name == "Employee" && matches!(d.definition_type, RubyDefinitionType::Class)
            })
            .expect("Should find Employee class");
        assert_eq!(
            employee.parents.len(),
            1,
            "Employee should inherit from User"
        );

        println!("All edge case inheritance assertions passed");
    }

    #[test]
    fn test_ruby_class_no_inheritance_scenarios() {
        let code = r#"
# Regular class without inheritance
class PlainClass
  def method_one
  end
end

# Module (modules don't inherit)
module PlainModule
  def self.module_method
  end
end

# Class with includes/extends but no inheritance
class ClassWithMixins
  include Enumerable
  extend ClassMethods

  def instance_method
  end
end

# Nested classes without inheritance
module Namespace
  class InnerClass
    def inner_method
    end
  end
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(code, Some("test.rb")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let _matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let (_ruby_node_fqn_map, _, definitions_map, _) =
            build_fqn_and_node_indices(&parse_result.ast);
        let definitions = extract_definitions_from_map(&definitions_map);

        // Find all class definitions and verify they have no parents
        let classes: Vec<_> = definitions
            .iter()
            .filter(|d| matches!(d.definition_type, RubyDefinitionType::Class))
            .collect();

        println!("Found {} classes without inheritance:", classes.len());
        for class in &classes {
            let fqn_str = ruby_fqn_to_string(&class.fqn);
            println!(
                "  {}: {} (parents: {})",
                class.name,
                fqn_str,
                class.parents.len()
            );
            assert!(
                class.parents.is_empty(),
                "Class {} should have no parent classes but has {}",
                class.name,
                class.parents.len()
            );
        }

        // Find all modules and verify they have no parents
        let modules: Vec<_> = definitions
            .iter()
            .filter(|d| matches!(d.definition_type, RubyDefinitionType::Module))
            .collect();

        println!("Found {} modules:", modules.len());
        for module in &modules {
            assert!(
                module.parents.is_empty(),
                "Module {} should have no parent classes",
                module.name
            );
        }

        // Find all methods and verify they have no parents
        let methods: Vec<_> = definitions
            .iter()
            .filter(|d| {
                matches!(
                    d.definition_type,
                    RubyDefinitionType::Method | RubyDefinitionType::SingletonMethod
                )
            })
            .collect();

        println!("Found {} methods:", methods.len());
        for method in &methods {
            assert!(
                method.parents.is_empty(),
                "Method {} should have no parent classes",
                method.name
            );
        }

        println!("All non-inheritance scenarios passed");
    }

    #[test]
    fn test_ruby_class_inheritance_syntax_variations() {
        let code = r#"
# Standard inheritance
class StandardChild < Parent
end

# Inheritance with spaces
class SpacedChild  <  SpacedParent
end

# Single-line inheritance
class SingleLineChild < SingleLineParent; end

# Inheritance from constant
PARENT_CLASS = Object
class ConstantChild < PARENT_CLASS
end

# Inheritance from namespaced constant
class NamespacedChild < Some::Deeply::Nested::Parent
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(code, Some("test.rb")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let _matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let (_ruby_node_fqn_map, _, definitions_map, _) =
            build_fqn_and_node_indices(&parse_result.ast);
        let definitions = extract_definitions_from_map(&definitions_map);

        // Find all classes and verify they all have exactly one parent
        let inherited_classes: Vec<_> = definitions
            .iter()
            .filter(|d| matches!(d.definition_type, RubyDefinitionType::Class))
            .filter(|d| d.name.ends_with("Child")) // Only check child classes, not PARENT_CLASS constant
            .collect();

        println!("Found {} inherited classes:", inherited_classes.len());
        for class in &inherited_classes {
            let fqn_str = ruby_fqn_to_string(&class.fqn);
            println!(
                "  {}: {} (parents: {})",
                class.name,
                fqn_str,
                class.parents.len()
            );
            assert_eq!(
                class.parents.len(),
                1,
                "Class {} should have exactly one parent",
                class.name
            );
        }

        assert!(
            inherited_classes.len() >= 5,
            "Should find at least 5 inherited classes, found {}",
            inherited_classes.len()
        );

        println!("All syntax variation tests passed");
    }

    #[test]
    fn test_fqn_map_uses_definition_node_ranges_not_name_ranges() {
        let ruby_code = r#"module TestModule
  class Calculator
    def initialize(value)
      @value = value
    end
    
    def self.create(value)
      new(value)
    end
    
    LAMBDA_PROC = lambda do |x|
      x * 2
    end
  end
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(ruby_code, Some("test.rb")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let _matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);
        let (_ruby_node_fqn_map, _, definitions_map, _) =
            build_fqn_and_node_indices(&parse_result.ast);

        let definitions = extract_definitions_from_map(&definitions_map);

        assert!(!definitions.is_empty(), "Should find definitions");

        let module_def = definitions
            .iter()
            .find(|def| {
                def.name == "TestModule"
                    && matches!(def.definition_type, RubyDefinitionType::Module)
            })
            .expect("Should find TestModule");
        assert_eq!(
            module_def.range.start.line, 0,
            "Module should start at line 0"
        );
        assert_eq!(
            module_def.range.end.line, 14,
            "Module should end at line 14 (entire definition)"
        );

        let class_def = definitions
            .iter()
            .find(|def| {
                def.name == "Calculator" && matches!(def.definition_type, RubyDefinitionType::Class)
            })
            .expect("Should find Calculator");
        assert_eq!(
            class_def.range.start.line, 1,
            "Class should start at line 1"
        );
        assert_eq!(
            class_def.range.end.line, 13,
            "Class should end at line 13 (entire definition)"
        );

        let method_def = definitions
            .iter()
            .find(|def| {
                def.name == "initialize"
                    && matches!(def.definition_type, RubyDefinitionType::Method)
            })
            .expect("Should find initialize");
        assert_eq!(
            method_def.range.start.line, 2,
            "Method should start at line 2"
        );
        assert_eq!(
            method_def.range.end.line, 4,
            "Method should end at line 4 (entire definition)"
        );

        let singleton_def = definitions
            .iter()
            .find(|def| {
                def.name == "create"
                    && matches!(def.definition_type, RubyDefinitionType::SingletonMethod)
            })
            .expect("Should find create singleton method");
        assert_eq!(
            singleton_def.range.start.line, 6,
            "Singleton method should start at line 6"
        );
        assert_eq!(
            singleton_def.range.end.line, 8,
            "Singleton method should end at line 8 (entire definition)"
        );

        let lambda_def = definitions
            .iter()
            .find(|def| {
                def.name == "LAMBDA_PROC"
                    && matches!(def.definition_type, RubyDefinitionType::Lambda)
            })
            .expect("Should find LAMBDA_PROC");
        assert_eq!(
            lambda_def.range.start.line, 10,
            "Lambda should start at line 10"
        );
        assert_eq!(
            lambda_def.range.end.line, 12,
            "Lambda should end at line 12 (entire definition)"
        );
    }
}
