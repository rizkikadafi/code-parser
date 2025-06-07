use crate::ruby::fqn::{find_ruby_fqn_for_node, RubyNodeFqnMap, RubyFqn};
use crate::ruby::ruby_ast::RubyMatchKind;
use crate::rules::{MatchInfo, MatchWithNodes};
use std::collections::HashMap;

/// Type-safe constants for environment variable names used in Ruby rule definitions
pub mod env_vars {
    pub const CLASS_DEF_NAME: &str = "CLASS_DEF_NAME";
    pub const MODULE_DEF_NAME: &str = "MODULE_DEF_NAME";
    pub const METHOD_DEF_NAME: &str = "METHOD_DEF_NAME";
    pub const SINGLETON_METHOD_DEF_NAME: &str = "SINGLETON_METHOD_DEF_NAME";
    pub const CONSTANT_NAME: &str = "CONSTANT_NAME";
    pub const LAMBDA_DEF: &str = "LAMBDA_DEF";
    pub const LAMBDA_CONSTANT_NAME: &str = "LAMBDA_CONSTANT_NAME";
    pub const LAMBDA_VARIABLE_NAME: &str = "LAMBDA_VARIABLE_NAME";
    pub const LAMBDA_INSTANCE_VAR: &str = "LAMBDA_INSTANCE_VAR";
    pub const LAMBDA_CLASS_VAR: &str = "LAMBDA_CLASS_VAR";
    pub const BLOCK_DEF: &str = "BLOCK_DEF";
    pub const PROC_DEF: &str = "PROC_DEF";
    pub const ATTR_METHOD: &str = "ATTR_METHOD";
    pub const ATTR_SYMBOL: &str = "ATTR_SYMBOL";
    pub const ATTR_STRING: &str = "ATTR_STRING";
}

/// Configuration for extracting different types of definitions
#[derive(Debug)]
struct DefinitionExtractor {
    definition_type: DefinitionType,
    extractor: fn(&std::collections::HashMap<String, crate::rules::EnvNode>) -> Option<String>,
    /// List of env_vars this extractor captures
    env_vars: Vec<&'static str>,
}

/// Represents a Ruby definition found in the code
#[derive(Debug, Clone)]
pub struct DefinitionInfo {
    /// The type of definition (class, method, etc.)
    pub definition_type: DefinitionType,
    /// The name of the definition
    pub name: String,
    /// The fully qualified name of the definition with metadata
    pub fqn: Option<RubyFqn>,
    /// The match information from the rule engine
    pub match_info: MatchInfo,
    /// All captured environment variables for this definition
    pub captured_env_vars: HashMap<String, String>,
}

/// Types of definitions that can be found in Ruby code
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DefinitionType {
    Class,
    Module,
    Method,
    SingletonMethod,
    Constant,
    Lambda,
    Block,
    Proc,
    Attribute,
}

/// Unified entry point for finding definitions with FQN computation
/// This function combines DefinitionExtractor functionality with FQN computation
/// and ensures all env_vars are captured for each definition
pub fn find_definitions(
    matches: &[MatchWithNodes], 
    ruby_node_fqn_map: &RubyNodeFqnMap
) -> Vec<DefinitionInfo> {
    let mut definitions = Vec::new();

    for match_item in matches {
        // Only process definition matches
        if RubyMatchKind::from_rule_id(&match_item.match_info.rule_id) != RubyMatchKind::Definition
        {
            continue;
        }

        // Extract definition based on the captured variables
        if let Some(def_info) = extract_definition_info(match_item, ruby_node_fqn_map) {
            definitions.push(def_info);
        }
    }

    definitions
}

/// Create the definition extractors configuration with enhanced env_var tracking
fn create_definition_extractors() -> Vec<DefinitionExtractor> {
    use env_vars::*;
    
    vec![
        DefinitionExtractor {
            definition_type: DefinitionType::Class,
            extractor: |env| env.get(CLASS_DEF_NAME).map(|node| node.text.clone()),
            env_vars: vec![CLASS_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Module,
            extractor: |env| env.get(MODULE_DEF_NAME).map(|node| node.text.clone()),
            env_vars: vec![MODULE_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Method,
            extractor: |env| env.get(METHOD_DEF_NAME).map(|node| node.text.clone()),
            env_vars: vec![METHOD_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::SingletonMethod,
            extractor: |env| env.get(SINGLETON_METHOD_DEF_NAME).map(|node| node.text.clone()),
            env_vars: vec![SINGLETON_METHOD_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Constant,
            extractor: |env| env.get(CONSTANT_NAME).map(|node| node.text.clone()),
            env_vars: vec![CONSTANT_NAME, "CONSTANT_VALUE"],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Lambda,
            extractor: |env| {
                if env.get(LAMBDA_DEF).is_some() {
                    // For lambda assignments, extract the variable/constant name
                    if let Some(constant_node) = env.get(LAMBDA_CONSTANT_NAME) {
                        Some(constant_node.text.clone())
                    } else if let Some(var_node) = env.get(LAMBDA_VARIABLE_NAME) {
                        Some(var_node.text.clone())
                    } else if let Some(ivar_node) = env.get(LAMBDA_INSTANCE_VAR) {
                        Some(ivar_node.text.clone())
                    } else if let Some(cvar_node) = env.get(LAMBDA_CLASS_VAR) {
                        Some(cvar_node.text.clone())
                    } else {
                        Some("lambda".to_string())
                    }
                } else {
                    None
                }
            },
            env_vars: vec![LAMBDA_DEF, LAMBDA_CONSTANT_NAME, LAMBDA_VARIABLE_NAME, LAMBDA_INSTANCE_VAR, LAMBDA_CLASS_VAR],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Block,
            extractor: |env| {
                if env.get(BLOCK_DEF).is_some() {
                    Some("block".to_string())
                } else {
                    None
                }
            },
            env_vars: vec![BLOCK_DEF, "BLOCK_PARAMS"],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Proc,
            extractor: |env| {
                if env.get(PROC_DEF).is_some() {
                    Some("Proc.new".to_string())
                } else {
                    None
                }
            },
            env_vars: vec![PROC_DEF],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Attribute,
            extractor: |env| {
                env.get(ATTR_METHOD).map(|attr_method| {
                    let attr_name = env
                        .get(ATTR_SYMBOL)
                        .or_else(|| env.get(ATTR_STRING))
                        .map(|node| node.text.clone())
                        .unwrap_or_else(|| "unknown".to_string());
                    
                    format!("{}({})", attr_method.text, attr_name)
                })
            },
            env_vars: vec![ATTR_METHOD, ATTR_SYMBOL, ATTR_STRING],
        },
    ]
}

/// Extract definition information that combines DefinitionExtractor with FQN computation
/// and captures all environment variables
fn extract_definition_info(
    match_item: &MatchWithNodes, 
    ruby_node_fqn_map: &RubyNodeFqnMap
) -> Option<DefinitionInfo> {
    let env = &match_item.match_info.env;
    
    // Try each extractor until we find one that matches
    for extractor in create_definition_extractors() {
        if let Some(name) = (extractor.extractor)(env) {
            // Capture all environment variables for this definition type
            let mut captured_env_vars = HashMap::new();
            
            // Capture the primary env_vars for this extractor
            for env_var in &extractor.env_vars {
                if let Some(env_node) = env.get(*env_var) {
                    captured_env_vars.insert(env_var.to_string(), env_node.text.clone());
                }
            }
            
            // Capture any additional env_vars that might be present
            for (key, env_node) in env {
                if !captured_env_vars.contains_key(key) {
                    captured_env_vars.insert(key.clone(), env_node.text.clone());
                }
            }
            
            // Try to find FQN for this definition
            let fqn = find_fqn_for_definition(&extractor.definition_type, env, ruby_node_fqn_map);
            
            return Some(DefinitionInfo {
                definition_type: extractor.definition_type,
                name,
                fqn,
                match_info: match_item.match_info.clone(),
                captured_env_vars,
            });
        }
    }
    
    None
}

/// Find FQN for a definition by looking up its name node in the Ruby FQN map
/// Returns the Ruby FQN with metadata directly
fn find_fqn_for_definition(
    def_type: &DefinitionType,
    env: &std::collections::HashMap<String, crate::rules::EnvNode>,
    ruby_node_fqn_map: &RubyNodeFqnMap,
) -> Option<RubyFqn> {
    // Try to find the environment variable for this definition type
    let env_var_name = match def_type {
        DefinitionType::Class => env_vars::CLASS_DEF_NAME,
        DefinitionType::Module => env_vars::MODULE_DEF_NAME,
        DefinitionType::Method => env_vars::METHOD_DEF_NAME,
        DefinitionType::SingletonMethod => env_vars::SINGLETON_METHOD_DEF_NAME,
        DefinitionType::Constant => env_vars::CONSTANT_NAME,
        DefinitionType::Lambda => {
            // For lambdas, find the assignment target
            find_lambda_env_var(env)
        },
        DefinitionType::Block => env_vars::BLOCK_DEF,
        DefinitionType::Proc => env_vars::PROC_DEF,
        DefinitionType::Attribute => env_vars::ATTR_METHOD,
    };

    // Get the environment node for this definition
    if let Some(env_node) = env.get(env_var_name) {
        let byte_range = env_node.byte_offset;
        
        // Look up the Ruby FQN with metadata
        return find_ruby_fqn_for_node(byte_range, ruby_node_fqn_map);
    }

    None
}

/// Helper function to find the appropriate environment variable for lambda definitions
fn find_lambda_env_var(env: &std::collections::HashMap<String, crate::rules::EnvNode>) -> &'static str {
    if env.contains_key(env_vars::LAMBDA_CONSTANT_NAME) {
        env_vars::LAMBDA_CONSTANT_NAME
    } else if env.contains_key(env_vars::LAMBDA_VARIABLE_NAME) {
        env_vars::LAMBDA_VARIABLE_NAME
    } else if env.contains_key(env_vars::LAMBDA_INSTANCE_VAR) {
        env_vars::LAMBDA_INSTANCE_VAR
    } else if env.contains_key(env_vars::LAMBDA_CLASS_VAR) {
        env_vars::LAMBDA_CLASS_VAR
    } else {
        env_vars::LAMBDA_DEF
    }
}

#[cfg(test)]
mod definition_tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::{run_rules, RuleManager};
    use crate::ruby::fqn::{build_fqn_and_node_indices, ruby_fqn_to_string};

    /// Helper function to test a definition type with a code snippet
    fn test_definition_extraction(
        code: &str,
        expected_definitions: Vec<(&str, DefinitionType, Option<&str>)>, // (name, type, expected_fqn)
        description: &str,
    ) {
        println!("\n=== Testing: {} ===", description);
        println!("Code snippet:\n{}", code);
        
        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(code, Some("test.rb")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);
        
        let (ruby_node_fqn_map, _) = build_fqn_and_node_indices(&parse_result.ast);
        let definitions = find_definitions(&matches, &ruby_node_fqn_map);
        
        println!("Found {} definitions:", definitions.len());
        for def in &definitions {
            let fqn_str = def.fqn.as_ref().map(|fqn| ruby_fqn_to_string(fqn)).unwrap_or_else(|| "None".to_string());
            println!("  {:?}: {} -> {}", def.definition_type, def.name, fqn_str);
        }
        
        assert_eq!(definitions.len(), expected_definitions.len(), 
                   "Expected {} definitions, found {}", expected_definitions.len(), definitions.len());
        
        for (expected_name, expected_type, expected_fqn) in expected_definitions {
            let matching_def = definitions.iter().find(|d| d.name == expected_name && d.definition_type == expected_type)
                .unwrap_or_else(|| panic!("Could not find definition: {} of type {:?}", expected_name, expected_type));
            
            if let Some(expected_fqn_str) = expected_fqn {
                let actual_fqn = matching_def.fqn.as_ref()
                    .unwrap_or_else(|| panic!("Expected FQN for {}, but found None", expected_name));
                let actual_fqn_str = ruby_fqn_to_string(actual_fqn);
                assert_eq!(actual_fqn_str, expected_fqn_str, 
                          "FQN mismatch for {}: expected '{}', got '{}'", expected_name, expected_fqn_str, actual_fqn_str);
                
                // Verify FQN metadata
                for part in actual_fqn.parts.iter() {
                    assert!(part.metadata.is_some(), "FQN part '{}' should have metadata", part.node_name);
                    let metadata = part.metadata.as_ref().unwrap();
                    assert!(!metadata.ast_node_kind.is_empty(), "FQN part '{}' should have AST node kind", part.node_name);
                }
            }
        }
        println!("✅ All assertions passed for: {}\n", description);
    }

    #[test]
    fn test_class_definitions_comprehensive() {
        // Basic class
        test_definition_extraction(
            r#"
class User
end
"#,
            vec![("User", DefinitionType::Class, Some("User"))],
            "Basic class definition"
        );

        // Class with inheritance
        test_definition_extraction(
            r#"
class AdminUser < User
end
"#,
            vec![("AdminUser", DefinitionType::Class, Some("AdminUser"))],
            "Class with inheritance"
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
                ("Authentication", DefinitionType::Module, Some("Authentication")),
                ("User", DefinitionType::Class, Some("Authentication::User")),
                ("Profile", DefinitionType::Class, Some("Authentication::User::Profile")),
            ],
            "Nested classes with modules"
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
                ("Trackable", DefinitionType::Module, Some("Trackable")),
                ("ApplicationRecord", DefinitionType::Class, Some("ApplicationRecord")),
                ("User", DefinitionType::Class, Some("User")),
            ],
            "Class with inheritance and module inclusion"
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
            vec![("Utilities", DefinitionType::Module, Some("Utilities"))],
            "Basic module definition"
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
                ("Authentication", DefinitionType::Module, Some("Authentication")),
                ("Providers", DefinitionType::Module, Some("Authentication::Providers")),
                ("OAuth", DefinitionType::Module, Some("Authentication::Providers::OAuth")),
            ],
            "Deeply nested modules"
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
                ("ServiceLayer", DefinitionType::Module, Some("ServiceLayer")),
                ("BaseService", DefinitionType::Class, Some("ServiceLayer::BaseService")),
                ("call", DefinitionType::Method, Some("ServiceLayer::BaseService::call")),
                ("configure", DefinitionType::SingletonMethod, Some("ServiceLayer::configure")),
            ],
            "Module with mixed definitions"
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
                ("Calculator", DefinitionType::Class, Some("Calculator")),
                ("add", DefinitionType::Method, Some("Calculator::add")),
                ("subtract", DefinitionType::Method, Some("Calculator::subtract")),
            ],
            "Basic instance methods"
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
                ("User", DefinitionType::Class, Some("User")),
                ("initialize", DefinitionType::Method, Some("User::initialize")),
                ("update_profile", DefinitionType::Method, Some("User::update_profile")),
            ],
            "Methods with complex parameter signatures"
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
                ("SecureService", DefinitionType::Class, Some("SecureService")),
                ("public_method", DefinitionType::Method, Some("SecureService::public_method")),
                ("private_method", DefinitionType::Method, Some("SecureService::private_method")),
                ("protected_method", DefinitionType::Method, Some("SecureService::protected_method")),
            ],
            "Methods with visibility modifiers"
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
                ("User", DefinitionType::Class, Some("User")),
                ("find_by_email", DefinitionType::SingletonMethod, Some("User::find_by_email")),
                ("create_with_defaults", DefinitionType::SingletonMethod, Some("User::create_with_defaults")),
            ],
            "Class methods with self keyword"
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
                ("special_method", DefinitionType::SingletonMethod, Some("user::special_method")),
                ("Service", DefinitionType::Module, Some("Service")),
                ("call", DefinitionType::SingletonMethod, Some("Service::call")),
            ],
            "Singleton methods on objects and modules"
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
                ("DatabaseConnection", DefinitionType::Class, Some("DatabaseConnection")),
                ("establish_connection", DefinitionType::Method, Some("DatabaseConnection::establish_connection")),
                ("close_connection", DefinitionType::Method, Some("DatabaseConnection::close_connection")),
            ],
            "Class methods using class << self syntax"
        );
    }

    #[test]
    fn test_constant_definitions_comprehensive() {
        // Basic constants (top-level constants may not have FQNs)
        test_definition_extraction(
            r#"
API_VERSION = "v1"
MAX_RETRIES = 3
DEFAULT_CONFIG = { timeout: 30 }
"#,
            vec![
                ("API_VERSION", DefinitionType::Constant, None),
                ("MAX_RETRIES", DefinitionType::Constant, None),
                ("DEFAULT_CONFIG", DefinitionType::Constant, None),
            ],
            "Basic constant assignments"
        );

        // Nested constants
        test_definition_extraction(
            r#"
module Configuration
  API_URL = "https://api.example.com"
  
  class Settings
    DEFAULT_TIMEOUT = 30
    ENVIRONMENTS = %w[development test production]
  end
end
"#,
            vec![
                ("Configuration", DefinitionType::Module, Some("Configuration")),
                ("API_URL", DefinitionType::Constant, None),
                ("Settings", DefinitionType::Class, Some("Configuration::Settings")),
                ("DEFAULT_TIMEOUT", DefinitionType::Constant, None),
                ("ENVIRONMENTS", DefinitionType::Constant, None),
            ],
            "Nested constants in modules and classes"
        );

        // Constants with complex values
        test_definition_extraction(
            r#"
REGEX_PATTERNS = {
  email: /\A[\w+\-.]+@[a-z\d\-]+(\.[a-z\d\-]+)*\.[a-z]+\z/i,
  phone: /\A\+?[\d\s\-\(\)]+\z/
}.freeze

STATUS_CODES = [200, 201, 400, 401, 404, 500].freeze
"#,
            vec![
                ("REGEX_PATTERNS", DefinitionType::Constant, None),
                ("STATUS_CODES", DefinitionType::Constant, None),
            ],
            "Constants with complex hash and array values"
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
                ("MathOperations", DefinitionType::Class, Some("MathOperations")),
                ("VALIDATOR", DefinitionType::Lambda, None),
                ("TRANSFORMER", DefinitionType::Lambda, None),
            ],
            "Lambda assigned to constants"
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
                ("Processors", DefinitionType::Module, Some("Processors")),
                ("processor", DefinitionType::Lambda, None),
                ("@instance_processor", DefinitionType::Lambda, None),
                ("@@class_processor", DefinitionType::Lambda, None),
            ],
            "Lambda assigned to different variable types"
        );
    }

    #[test]
    fn test_block_definitions_comprehensive() {
        // Basic blocks with parameters
        test_definition_extraction(
            r#"
[1, 2, 3].each do |item|
  puts item
end
"#,
            vec![("block", DefinitionType::Block, None)],
            "Basic do block with parameters"
        );

        // Blocks with complex parameters
        test_definition_extraction(
            r#"
data.process do |item, index, *metadata, **options|
  # Processing logic
end
"#,
            vec![("block", DefinitionType::Block, None)],
            "Block with complex parameter signature"
        );

        // Nested blocks within methods
        test_definition_extraction(
            r#"
class DataProcessor
  def process_batch(items)
    items.each_with_index do |item, index|
      # Processing logic
    end
  end
end
"#,
            vec![
                ("DataProcessor", DefinitionType::Class, Some("DataProcessor")),
                ("process_batch", DefinitionType::Method, Some("DataProcessor::process_batch")),
                ("block", DefinitionType::Block, None),
            ],
            "Nested blocks within methods"
        );
    }

    #[test]
    fn test_proc_definitions_comprehensive() {
        // Basic Proc.new
        test_definition_extraction(
            r#"
increment = Proc.new { |x| x + 1 }
"#,
            vec![("Proc.new", DefinitionType::Proc, None)],
            "Basic Proc.new expression"
        );

        // Proc with complex logic
        test_definition_extraction(
            r#"
class Calculator
  OPERATIONS = {
    add: Proc.new { |a, b| a + b },
    multiply: Proc.new { |a, b| a * b }
  }
end
"#,
            vec![
                ("Calculator", DefinitionType::Class, Some("Calculator")),
                ("OPERATIONS", DefinitionType::Constant, None),
                ("Proc.new", DefinitionType::Proc, None),
                ("Proc.new", DefinitionType::Proc, None),
            ],
            "Proc expressions in hash definitions"
        );

        // Multiple Proc definitions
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
                ("EventHandlers", DefinitionType::Module, Some("EventHandlers")),
                ("ON_SUCCESS", DefinitionType::Constant, None),
                ("Proc.new", DefinitionType::Proc, None),
                ("block", DefinitionType::Block, None),
                ("ON_ERROR", DefinitionType::Constant, None),
                ("Proc.new", DefinitionType::Proc, None),
                ("block", DefinitionType::Block, None),
            ],
            "Multiple Proc definitions in module"
        );
    }

    #[test]
    fn test_attribute_definitions_comprehensive() {
        // Basic attribute readers (may only capture first symbol)
        test_definition_extraction(
            r#"
class User
  attr_reader :name, :email
end
"#,
            vec![
                ("User", DefinitionType::Class, Some("User")),
                ("attr_reader(:name)", DefinitionType::Attribute, None),
            ],
            "Basic attr_reader with multiple symbols"
        );

        // Mixed attribute types (may only capture first symbol of multi-symbol attrs)
        test_definition_extraction(
            r#"
class Profile
  attr_reader :id
  attr_writer :password
  attr_accessor :name, :email, :age
end
"#,
            vec![
                ("Profile", DefinitionType::Class, Some("Profile")),
                ("attr_reader(:id)", DefinitionType::Attribute, None),
                ("attr_writer(:password)", DefinitionType::Attribute, None),
                ("attr_accessor(:name)", DefinitionType::Attribute, None),
            ],
            "Mixed attribute types"
        );

        // Attributes with string arguments
        test_definition_extraction(
            r#"
class DynamicModel
  attr_reader "computed_field"
  attr_accessor "dynamic_attribute"
end
"#,
            vec![
                ("DynamicModel", DefinitionType::Class, Some("DynamicModel")),
                ("attr_reader(\"computed_field\")", DefinitionType::Attribute, None),
                ("attr_accessor(\"dynamic_attribute\")", DefinitionType::Attribute, None),
            ],
            "Attributes with string arguments"
        );

        // Nested class attributes
        test_definition_extraction(
            r#"
module Models
  class User
    attr_reader :id, :created_at
    
    class Profile
      attr_accessor :bio, :avatar_url
    end
  end
end
"#,
            vec![
                ("Models", DefinitionType::Module, Some("Models")),
                ("User", DefinitionType::Class, Some("Models::User")),
                ("attr_reader(:id)", DefinitionType::Attribute, None),
                ("Profile", DefinitionType::Class, Some("Models::User::Profile")),
                ("attr_accessor(:bio)", DefinitionType::Attribute, None),
            ],
            "Nested class attributes"
        );
    }

    #[test]
    fn test_complex_mixed_definitions() {
        // Real-world Rails controller example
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
                ("Api", DefinitionType::Module, Some("Api")),
                ("V1", DefinitionType::Module, Some("Api::V1")),
                ("UsersController", DefinitionType::Class, Some("Api::V1::UsersController")),
                ("attr_reader(:current_user)", DefinitionType::Attribute, None),
                ("CACHE_DURATION", DefinitionType::Constant, None),
                ("index", DefinitionType::Method, Some("Api::V1::UsersController::index")),
                ("show", DefinitionType::Method, Some("Api::V1::UsersController::show")),
                ("authenticate", DefinitionType::SingletonMethod, Some("Api::V1::UsersController::authenticate")),
                ("find_user", DefinitionType::Method, Some("Api::V1::UsersController::find_user")),
                ("SERIALIZER", DefinitionType::Lambda, None),
                ("FORMATTER", DefinitionType::Constant, None),
                ("Proc.new", DefinitionType::Proc, None),
                ("block", DefinitionType::Block, None),
            ],
            "Complex Rails controller with mixed definition types"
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
                ("EmptyClass", DefinitionType::Class, Some("EmptyClass")),
                ("EmptyModule", DefinitionType::Module, Some("EmptyModule")),
            ],
            "Empty class and module definitions"
        );

        // Single-line definitions
        test_definition_extraction(
            r#"
class User; end
module Auth; end
def quick_method; end
"#,
            vec![
                ("User", DefinitionType::Class, Some("User")),
                ("Auth", DefinitionType::Module, Some("Auth")),
                ("quick_method", DefinitionType::Method, Some("quick_method")),
            ],
            "Single-line definitions"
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
                ("A", DefinitionType::Module, Some("A")),
                ("B", DefinitionType::Module, Some("A::B")),
                ("C", DefinitionType::Module, Some("A::B::C")),
                ("D", DefinitionType::Class, Some("A::B::C::D")),
                ("E", DefinitionType::Class, Some("A::B::C::D::E")),
                ("f", DefinitionType::Method, Some("A::B::C::D::E::f")),
            ],
            "Deep nesting of definitions"
        );
    }

    #[test]
    fn test_environment_variable_capture() {
        // Test that environment variables are properly captured
        let code = r#"
module TestModule
  class TestClass
    attr_reader :test_attr
    
    TEST_CONSTANT = "value"
    
    def test_method(param)
      # method body
    end
    
    def self.test_singleton
      # singleton method body
    end
  end
end
"#;
        
        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(code, Some("test.rb")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);
        
        let (ruby_node_fqn_map, _) = build_fqn_and_node_indices(&parse_result.ast);
        let definitions = find_definitions(&matches, &ruby_node_fqn_map);
        
        // Verify environment variables are captured
        for def in &definitions {
            assert!(!def.captured_env_vars.is_empty(), 
                    "Definition '{}' should have captured environment variables", def.name);
            
            match def.definition_type {
                DefinitionType::Module => {
                    assert!(def.captured_env_vars.contains_key("MODULE_DEF_NAME"),
                            "Module should capture MODULE_DEF_NAME");
                }
                DefinitionType::Class => {
                    assert!(def.captured_env_vars.contains_key("CLASS_DEF_NAME"),
                            "Class should capture CLASS_DEF_NAME");
                }
                DefinitionType::Method => {
                    assert!(def.captured_env_vars.contains_key("METHOD_DEF_NAME"),
                            "Method should capture METHOD_DEF_NAME");
                }
                DefinitionType::SingletonMethod => {
                    assert!(def.captured_env_vars.contains_key("SINGLETON_METHOD_DEF_NAME"),
                            "Singleton method should capture SINGLETON_METHOD_DEF_NAME");
                }
                DefinitionType::Constant => {
                    assert!(def.captured_env_vars.contains_key("CONSTANT_NAME"),
                            "Constant should capture CONSTANT_NAME");
                }
                DefinitionType::Attribute => {
                    assert!(def.captured_env_vars.contains_key("ATTR_METHOD"),
                            "Attribute should capture ATTR_METHOD");
                }
                _ => {} // Other types have their own patterns
            }
        }
        
        println!("✅ Environment variable capture verification passed");
    }
}
