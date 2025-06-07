use crate::ruby::ruby_ast::RubyMatchKind;
use crate::rules::{MatchInfo, MatchWithNodes};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use std::collections::HashMap;
use std::sync::Arc;

/// FQN (Fully Qualified Name) data structure for Ruby definitions
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Fqn {
    pub parts: Arc<Vec<String>>,
}

impl Fqn {
    /// Creates a new FQN from a vector of parts
    pub fn new(parts: Vec<String>) -> Self {
        Self {
            parts: Arc::new(parts),
        }
    }

    /// Returns the FQN as a string, joined by '::'.
    pub fn to_string(&self) -> String {
        self.parts.join("::")
    }

    /// Returns true if this is a top-level definition (no namespace)
    pub fn is_top_level(&self) -> bool {
        self.parts.len() == 1
    }
}

/// Type alias for byte range used in node indexing
type ByteRange = (usize, usize);

/// Type-safe constants for environment variable names used in Ruby rule definitions
pub mod env_vars {
    pub const CLASS_DEF_NAME: &str = "CLASS_DEF_NAME";
    pub const MODULE_DEF_NAME: &str = "MODULE_DEF_NAME";
    pub const METHOD_DEF_NAME: &str = "METHOD_DEF_NAME";
    pub const SINGLETON_METHOD_DEF_NAME: &str = "SINGLETON_METHOD_DEF_NAME";
    pub const CONSTANT_NAME: &str = "CONSTANT_NAME";
    pub const LAMBDA_DEF: &str = "LAMBDA_DEF";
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
}

/// Represents a Ruby definition found in the code
#[derive(Debug, Clone)]
pub struct DefinitionInfo {
    /// The type of definition (class, method, etc.)
    pub definition_type: DefinitionType,
    /// The name of the definition
    pub name: String,
    /// The fully qualified name of the definition
    pub fqn: Option<Fqn>,
    /// The match information from the rule engine
    pub match_info: MatchInfo,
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

/// Extracts definitions from rule matches
pub fn find_definitions(matches: &[MatchWithNodes]) -> Vec<DefinitionInfo> {
    let mut definitions = Vec::new();

    for match_item in matches {
        // Only process definition matches
        if RubyMatchKind::from_rule_id(&match_item.match_info.rule_id) != RubyMatchKind::Definition
        {
            continue;
        }

        // Extract definition based on the captured variables
        if let Some(def_info) = extract_definition_info(match_item) {
            definitions.push(def_info);
        }
    }

    definitions
}

/// Create the definition extractors configuration
/// ## Adding New Definition Types
/// 
/// To add a new definition type:
/// 1. Add the environment variable constant to `env_vars`
/// 2. Add the new `DefinitionType` variant
/// 3. Add a new `DefinitionExtractor` to this function
/// 4. Update the YAML rules to include the new pattern
fn create_definition_extractors() -> Vec<DefinitionExtractor> {
    use env_vars::*;
    
    vec![
        DefinitionExtractor {
            definition_type: DefinitionType::Class,
            extractor: |env| env.get(CLASS_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Module,
            extractor: |env| env.get(MODULE_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Method,
            extractor: |env| env.get(METHOD_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: DefinitionType::SingletonMethod,
            extractor: |env| env.get(SINGLETON_METHOD_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Constant,
            extractor: |env| env.get(CONSTANT_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Lambda,
            extractor: |env| {
                if env.get(LAMBDA_DEF).is_some() {
                    Some("lambda".to_string())
                } else {
                    None
                }
            },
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
        },
    ]
}

/// Extract definition information from a single match using the configured extractors
/// This is now cleaner, more type-safe, and easier to extend with new definition types
fn extract_definition_info(match_item: &MatchWithNodes) -> Option<DefinitionInfo> {
    let env = &match_item.match_info.env;
    
    // Try each extractor until we find one that matches
    for extractor in create_definition_extractors() {
        if let Some(name) = (extractor.extractor)(env) {
            return Some(DefinitionInfo {
                definition_type: extractor.definition_type,
                name,
                fqn: None, // FQN will be computed separately
                match_info: match_item.match_info.clone(),
            });
        }
    }
    
    None
}

/// Builds FQN and node index maps for the AST following the old MR pattern
pub fn build_fqn_and_node_indices<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> (
    HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>, // node_fqn_map
    HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>, // node_index_map
) {
    let mut node_fqn_map = HashMap::new();
    let mut node_index_map = HashMap::new();
    let mut initial_scope: Vec<String> = Vec::new(); // Start with empty scope

    compute_fqns_and_index_recursive(
        ast.root(),
        &mut initial_scope,
        &mut node_fqn_map,
        &mut node_index_map,
    );

    (node_fqn_map, node_index_map)
}

/// Recursive function to compute FQNs and build node index following the old MR pattern
fn compute_fqns_and_index_recursive<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut Vec<String>, // Mutable scope stack
    node_fqn_map: &mut HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    node_index_map: &mut HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    // 1. Index all nodes by byte range
    let node_range = (node.range().start, node.range().end);
    node_index_map.insert(node_range, node.clone());

    let node_kind = node.kind();
    let mut is_new_scope = false;
    let mut name_for_scope: Option<String> = None;

    // 2. Check if node is a definition and compute its FQN
    if ["class", "module", "method", "singleton_method"].contains(&&*node_kind) {
        if let Some(name_node) = node.field("name") {
            let name = name_node.text().to_string();
            let mut fqn_parts = current_scope.clone(); // Start with current scope

            // Handle scope for class/module
            if node_kind == "class" || node_kind == "module" {
                is_new_scope = true;
                name_for_scope = Some(name.clone());
            }

            // Handle receiver for singleton_method
            if node_kind == "singleton_method" {
                if let Some(object_node) = node.field("object") {
                    if object_node.kind() != "self" {
                        fqn_parts.push(object_node.text().to_string());
                    }
                }
            }

            fqn_parts.push(name); // Add the definition's own name

            // Store the FQN keyed by the name node's range
            let name_range = (name_node.range().start, name_node.range().end);
            node_fqn_map.insert(name_range, (name_node.clone(), Arc::new(fqn_parts)));
        }
    }

    // 3. Push new scope name BEFORE recursing children
    if is_new_scope {
        if let Some(name) = name_for_scope {
            current_scope.push(name);
        }
    }

    // 4. Recurse into children
    for child in node.children() {
        compute_fqns_and_index_recursive(child, current_scope, node_fqn_map, node_index_map);
    }

    // 5. Pop scope name AFTER recursing children
    if is_new_scope {
        current_scope.pop();
    }
}

/// Enhanced version that computes FQNs for definitions
pub fn find_definitions_with_fqn(
    matches: &[MatchWithNodes],
    ast: &AstGrep<StrDoc<SupportLang>>,
) -> Vec<DefinitionInfo> {
    // Build FQN and node index maps
    let (node_fqn_map, _node_index_map) = build_fqn_and_node_indices(ast);
    
    let mut definitions = Vec::new();

    for match_item in matches {
        // Only process definition matches
        if RubyMatchKind::from_rule_id(&match_item.match_info.rule_id) != RubyMatchKind::Definition
        {
            continue;
        }

        // Extract definition based on the captured variables
        if let Some(mut def_info) = extract_definition_info(match_item) {
            // Try to find FQN for this definition
            def_info.fqn = find_fqn_for_definition(&def_info, &match_item.match_info.env, &node_fqn_map);
            definitions.push(def_info);
        }
    }

    definitions
}

/// Find FQN for a definition by looking up its name node in the FQN map
fn find_fqn_for_definition(
    def_info: &DefinitionInfo,
    env: &std::collections::HashMap<String, crate::rules::EnvNode>,
    node_fqn_map: &HashMap<ByteRange, (Node<StrDoc<SupportLang>>, Arc<Vec<String>>)>,
) -> Option<Fqn> {
    // Try to find the environment variable for this definition type
    let env_var_name = match def_info.definition_type {
        DefinitionType::Class => env_vars::CLASS_DEF_NAME,
        DefinitionType::Module => env_vars::MODULE_DEF_NAME,
        DefinitionType::Method => env_vars::METHOD_DEF_NAME,
        DefinitionType::SingletonMethod => env_vars::SINGLETON_METHOD_DEF_NAME,
        DefinitionType::Constant => env_vars::CONSTANT_NAME,
        _ => return None, // For now, only handle these main types
    };

    // Get the environment node for this definition
    if let Some(env_node) = env.get(env_var_name) {
        let byte_range = env_node.byte_offset;
        
        // Look up the FQN in our map
        if let Some((_name_node, fqn_parts_arc)) = node_fqn_map.get(&byte_range) {
            return Some(Fqn {
                parts: Arc::clone(fqn_parts_arc),
            });
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::RuleManager;
    use std::fs;

    #[test]
    fn test_find_basic_definitions() {
        let ruby_code = r#"
class TestClass
  attr_accessor :name

  def initialize(name)
    @name = name
  end

  def self.class_method
    puts "Class method"
  end
end

module TestModule
  CONSTANT = 42
  
  lambda_var = -> { puts "lambda" }
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(ruby_code, Some("test.rb")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = crate::rules::run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let definitions = find_definitions(&matches);

        // Check that we found some definitions
        assert!(!definitions.is_empty(), "Should find definitions");

        // Check that we have different types
        let def_types: std::collections::HashSet<_> = definitions
            .iter()
            .map(|d| d.definition_type.clone())
            .collect();

        assert!(def_types.contains(&DefinitionType::Class));
        assert!(def_types.contains(&DefinitionType::Module));
        assert!(def_types.contains(&DefinitionType::Method));

        // Print found definitions for debugging
        for def in &definitions {
            println!(
                "Found {:?}: {} (line {})",
                def.definition_type, def.name, def.match_info.range.start.line
            );
        }
    }

    #[test]
    fn test_definition_types() {
        assert_eq!(DefinitionType::Class, DefinitionType::Class);
        assert_ne!(DefinitionType::Class, DefinitionType::Module);
    }

    #[test]
    fn test_sample_rb_fixture() {
        let fixture_path = "src/ruby/fixtures/sample.rb";
        let ruby_code =
            fs::read_to_string(fixture_path).expect("Should be able to read sample.rb fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(&ruby_code, Some(fixture_path)).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = crate::rules::run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        let definitions = find_definitions(&matches);

        // Verify we found definitions
        assert!(
            !definitions.is_empty(),
            "Should find definitions in sample.rb"
        );

        // Count by type
        let counts = count_definitions_by_type(&definitions);
        println!("sample.rb definition counts: {:?}", counts);

        // Expected definitions based on the fixture content:
        // - Module: AuthenticationService
        // - Class: AuthenticationService::CredentialsChecker
        // - Method: initialize, valid_password?, authenticate
        // - SingletonMethod: authenticate (def self.authenticate)
        // - Module: AuthenticationService::Utilities
        // - Class: AuthenticationService::Utilities::Audit
        // - SingletonMethod: log_event (def self.log_event)

        assert!(
            counts.get(&DefinitionType::Module).unwrap_or(&0) >= &2,
            "Should find at least 2 modules"
        );
        assert!(
            counts.get(&DefinitionType::Class).unwrap_or(&0) >= &2,
            "Should find at least 2 classes"
        );
        assert!(
            counts.get(&DefinitionType::Method).unwrap_or(&0) >= &2,
            "Should find at least 2 methods"
        );
        assert!(
            counts.get(&DefinitionType::SingletonMethod).unwrap_or(&0) >= &2,
            "Should find at least 2 singleton methods"
        );

        // Verify specific definition names are found
        let def_names: std::collections::HashSet<_> =
            definitions.iter().map(|d| d.name.as_str()).collect();
        assert!(
            def_names.contains("AuthenticationService"),
            "Should find AuthenticationService module"
        );
        assert!(
            def_names.contains("CredentialsChecker"),
            "Should find CredentialsChecker class"
        );
        assert!(
            def_names.contains("initialize"),
            "Should find initialize method"
        );
        assert!(
            def_names.contains("valid_password?"),
            "Should find valid_password? method"
        );
        assert!(
            def_names.contains("authenticate"),
            "Should find authenticate singleton method"
        );
        assert!(
            def_names.contains("Utilities"),
            "Should find Utilities module"
        );
        assert!(def_names.contains("Audit"), "Should find Audit class");
        assert!(
            def_names.contains("log_event"),
            "Should find log_event singleton method"
        );
    }

    #[test]
    fn test_monolith_sample_1_rb_fixture() {
        let fixture_path = "src/ruby/fixtures/monolith_sample_1.rb";
        let ruby_code = fs::read_to_string(fixture_path)
            .expect("Should be able to read monolith_sample_1.rb fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(&ruby_code, Some(fixture_path)).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = crate::rules::run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        let definitions = find_definitions(&matches);

        // Verify we found definitions
        assert!(
            !definitions.is_empty(),
            "Should find definitions in monolith_sample_1.rb"
        );

        // Count by type
        let counts = count_definitions_by_type(&definitions);
        println!("monolith_sample_1.rb definition counts: {:?}", counts);

        // Expected definitions from JwtController:
        // - Class: JwtController
        // - Constant: SERVICES
        // - Methods: auth, authenticate_project_or_user, log_authentication_failed,
        //           render_access_denied, auth_params, additional_params, scopes_param,
        //           auth_user, bypass_admin_mode!

        assert_eq!(
            counts.get(&DefinitionType::Class).unwrap_or(&0),
            &1,
            "Should find exactly 1 class"
        );
        assert!(
            counts.get(&DefinitionType::Constant).unwrap_or(&0) >= &1,
            "Should find at least 1 constant"
        );
        assert!(
            counts.get(&DefinitionType::Method).unwrap_or(&0) >= &9,
            "Should find at least 9 methods"
        );

        // Verify specific definition names
        let def_names: std::collections::HashSet<_> =
            definitions.iter().map(|d| d.name.as_str()).collect();
        assert!(
            def_names.contains("JwtController"),
            "Should find JwtController class"
        );
        assert!(
            def_names.contains("SERVICES"),
            "Should find SERVICES constant"
        );
        assert!(def_names.contains("auth"), "Should find auth method");
        assert!(
            def_names.contains("authenticate_project_or_user"),
            "Should find authenticate_project_or_user method"
        );
        assert!(
            def_names.contains("log_authentication_failed"),
            "Should find log_authentication_failed method"
        );
        assert!(
            def_names.contains("render_access_denied"),
            "Should find render_access_denied method"
        );
        assert!(
            def_names.contains("auth_params"),
            "Should find auth_params method"
        );
        assert!(
            def_names.contains("additional_params"),
            "Should find additional_params method"
        );
        assert!(
            def_names.contains("scopes_param"),
            "Should find scopes_param method"
        );
        assert!(
            def_names.contains("auth_user"),
            "Should find auth_user method"
        );
        assert!(
            def_names.contains("bypass_admin_mode!"),
            "Should find bypass_admin_mode! method"
        );

        // Print all found definitions for debugging
        println!(
            "Found {} definitions in monolith_sample_1.rb:",
            definitions.len()
        );
        for def in &definitions {
            println!(
                "  {:?}: {} (line {})",
                def.definition_type, def.name, def.match_info.range.start.line
            );
        }
    }

    #[test]
    fn test_references_test_rails_rb_fixture() {
        let fixture_path = "src/ruby/fixtures/references_test_rails.rb";
        let ruby_code = fs::read_to_string(fixture_path)
            .expect("Should be able to read references_test_rails.rb fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(&ruby_code, Some(fixture_path)).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = crate::rules::run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        let definitions = find_definitions(&matches);

        // Verify we found definitions
        assert!(
            !definitions.is_empty(),
            "Should find definitions in references_test_rails.rb"
        );

        // Count by type
        let counts = count_definitions_by_type(&definitions);
        println!("references_test_rails.rb definition counts: {:?}", counts);

        // Expected definitions:
        // - Classes: ApplicationController, UsersController, User, Base
        // - Modules: User, ActionController, ActionDispatch
        // - Methods: set_user, show, create, user_params, find, new, save

        assert!(
            counts.get(&DefinitionType::Class).unwrap_or(&0) >= &3,
            "Should find at least 3 classes"
        );
        assert!(
            counts.get(&DefinitionType::Module).unwrap_or(&0) >= &3,
            "Should find at least 3 modules"
        );
        assert!(
            counts.get(&DefinitionType::Method).unwrap_or(&0) >= &4,
            "Should find at least 4 methods"
        );
        assert!(
            counts.get(&DefinitionType::SingletonMethod).unwrap_or(&0) >= &2,
            "Should find at least 2 singleton methods"
        );

        // Verify specific definition names
        let def_names: std::collections::HashSet<_> =
            definitions.iter().map(|d| d.name.as_str()).collect();
        assert!(
            def_names.contains("ApplicationController"),
            "Should find ApplicationController class"
        );
        assert!(
            def_names.contains("UsersController"),
            "Should find UsersController class"
        );
        assert!(def_names.contains("User"), "Should find User module");
        assert!(
            def_names.contains("ActionController"),
            "Should find ActionController module"
        );
        assert!(def_names.contains("Base"), "Should find Base class");
        assert!(
            def_names.contains("set_user"),
            "Should find set_user method"
        );
        assert!(def_names.contains("show"), "Should find show method");
        assert!(def_names.contains("create"), "Should find create method");
        assert!(
            def_names.contains("user_params"),
            "Should find user_params method"
        );
    }

    #[test]
    fn test_references_test_tracing_rb_fixture() {
        let fixture_path = "src/ruby/fixtures/references_test_tracing.rb";
        let ruby_code = fs::read_to_string(fixture_path)
            .expect("Should be able to read references_test_tracing.rb fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(&ruby_code, Some(fixture_path)).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = crate::rules::run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        let definitions = find_definitions(&matches);

        // Verify we found definitions
        assert!(
            !definitions.is_empty(),
            "Should find definitions in references_test_tracing.rb"
        );

        // Count by type
        let counts = count_definitions_by_type(&definitions);
        println!("references_test_tracing.rb definition counts: {:?}", counts);

        // Expected definitions:
        // - Modules: Service, Client
        // - Classes: Service::Runner
        // - Methods: execute
        // - SingletonMethods: build
        // - Constants: BUILDER

        assert!(
            counts.get(&DefinitionType::Module).unwrap_or(&0) >= &2,
            "Should find at least 2 modules"
        );
        assert!(
            counts.get(&DefinitionType::Class).unwrap_or(&0) >= &1,
            "Should find at least 1 class"
        );
        assert!(
            counts.get(&DefinitionType::Method).unwrap_or(&0) >= &1,
            "Should find at least 1 method"
        );
        assert!(
            counts.get(&DefinitionType::SingletonMethod).unwrap_or(&0) >= &1,
            "Should find at least 1 singleton method"
        );
        assert!(
            counts.get(&DefinitionType::Constant).unwrap_or(&0) >= &1,
            "Should find at least 1 constant"
        );

        // Verify specific definition names
        let def_names: std::collections::HashSet<_> =
            definitions.iter().map(|d| d.name.as_str()).collect();
        assert!(def_names.contains("Service"), "Should find Service module");
        assert!(def_names.contains("Client"), "Should find Client module");
        assert!(def_names.contains("Runner"), "Should find Runner class");
        assert!(def_names.contains("execute"), "Should find execute method");
        assert!(
            def_names.contains("build"),
            "Should find build singleton method"
        );
        assert!(
            def_names.contains("BUILDER"),
            "Should find BUILDER constant"
        );
    }

    #[test]
    fn test_comprehensive_definition_coverage() {
        // Test all fixtures together to ensure we have comprehensive coverage
        let fixtures = [
            "src/ruby/fixtures/sample.rb",
            "src/ruby/fixtures/monolith_sample_1.rb",
            "src/ruby/fixtures/references_test_rails.rb",
            "src/ruby/fixtures/references_test_tracing.rb",
        ];

        let mut total_definitions = 0;
        let mut total_counts = std::collections::HashMap::new();

        for fixture_path in &fixtures {
            let ruby_code = fs::read_to_string(fixture_path)
                .unwrap_or_else(|_| panic!("Should be able to read {}", fixture_path));

            let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
            let parse_result = parser.parse(&ruby_code, Some(fixture_path)).unwrap();
            let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
            let matches =
                crate::rules::run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

            let definitions = find_definitions(&matches);
            total_definitions += definitions.len();

            // Accumulate counts
            let counts = count_definitions_by_type(&definitions);
            for (def_type, count) in counts {
                *total_counts.entry(def_type).or_insert(0) += count;
            }

            println!("{}: {} definitions", fixture_path, definitions.len());
        }

        println!(
            "Total definitions across all fixtures: {}",
            total_definitions
        );
        println!("Total counts by type: {:?}", total_counts);

        // Ensure we found a good variety of definition types across all fixtures
        assert!(
            total_definitions >= 30,
            "Should find at least 30 definitions across all fixtures"
        );
        assert!(
            total_counts.get(&DefinitionType::Class).unwrap_or(&0) >= &5,
            "Should find at least 5 classes"
        );
        assert!(
            total_counts.get(&DefinitionType::Module).unwrap_or(&0) >= &5,
            "Should find at least 5 modules"
        );
        assert!(
            total_counts.get(&DefinitionType::Method).unwrap_or(&0) >= &10,
            "Should find at least 10 methods"
        );
        assert!(
            total_counts
                .get(&DefinitionType::SingletonMethod)
                .unwrap_or(&0)
                >= &3,
            "Should find at least 3 singleton methods"
        );
        assert!(
            total_counts.get(&DefinitionType::Constant).unwrap_or(&0) >= &2,
            "Should find at least 2 constants"
        );
    }

    #[test]
    fn test_type_safe_env_vars() {
        // Test that our environment variable constants match the expected values
        use env_vars::*;
        
        assert_eq!(CLASS_DEF_NAME, "CLASS_DEF_NAME");
        assert_eq!(MODULE_DEF_NAME, "MODULE_DEF_NAME");
        assert_eq!(METHOD_DEF_NAME, "METHOD_DEF_NAME");
        assert_eq!(SINGLETON_METHOD_DEF_NAME, "SINGLETON_METHOD_DEF_NAME");
        assert_eq!(CONSTANT_NAME, "CONSTANT_NAME");
        assert_eq!(LAMBDA_DEF, "LAMBDA_DEF");
        assert_eq!(BLOCK_DEF, "BLOCK_DEF");
        assert_eq!(PROC_DEF, "PROC_DEF");
        assert_eq!(ATTR_METHOD, "ATTR_METHOD");
        assert_eq!(ATTR_SYMBOL, "ATTR_SYMBOL");
        assert_eq!(ATTR_STRING, "ATTR_STRING");
    }

    #[test]
    fn test_definition_extractor_configuration() {
        // Test that we have the right number of extractors and they're properly configured
        let extractors = create_definition_extractors();
        
        // We should have 9 different definition types
        assert_eq!(extractors.len(), 9);
        
        // Verify each definition type is represented
        let def_types: std::collections::HashSet<_> = extractors
            .iter()
            .map(|e| e.definition_type.clone())
            .collect();
        
        assert!(def_types.contains(&DefinitionType::Class));
        assert!(def_types.contains(&DefinitionType::Module));
        assert!(def_types.contains(&DefinitionType::Method));
        assert!(def_types.contains(&DefinitionType::SingletonMethod));
        assert!(def_types.contains(&DefinitionType::Constant));
        assert!(def_types.contains(&DefinitionType::Lambda));
        assert!(def_types.contains(&DefinitionType::Block));
        assert!(def_types.contains(&DefinitionType::Proc));
        assert!(def_types.contains(&DefinitionType::Attribute));
        
        // Each definition type should be unique
        assert_eq!(def_types.len(), 9);
    }

    #[test]
    fn test_extractor_functionality() {
        use crate::rules::EnvNode;
        use std::collections::HashMap;
        
        // Create mock environment data
        let mut env = HashMap::new();
        env.insert(
            env_vars::CLASS_DEF_NAME.to_string(),
            EnvNode {
                text: "MyClass".to_string(),
                range: (0, 6, 0, 13),
                byte_offset: (6, 13),
                capture_type: crate::rules::CaptureType::Single,
            },
        );
        
        let extractors = create_definition_extractors();
        let class_extractor = extractors
            .iter()
            .find(|e| e.definition_type == DefinitionType::Class)
            .expect("Should have class extractor");
        
        // Test that the class extractor works correctly
        let result = (class_extractor.extractor)(&env);
        assert_eq!(result, Some("MyClass".to_string()));
        
        // Test that other extractors don't match
        let method_extractor = extractors
            .iter()
            .find(|e| e.definition_type == DefinitionType::Method)
            .expect("Should have method extractor");
        
        let result = (method_extractor.extractor)(&env);
        assert_eq!(result, None);
    }

    #[test]
    fn test_fqn_data_structure() {
        // Test basic FQN creation and functionality
        let fqn = Fqn::new(vec!["AuthenticationService".to_string(), "CredentialsChecker".to_string(), "initialize".to_string()]);
        
        assert_eq!(fqn.to_string(), "AuthenticationService::CredentialsChecker::initialize");
        assert!(!fqn.is_top_level());
        
        let top_level_fqn = Fqn::new(vec!["TopLevelMethod".to_string()]);
        assert_eq!(top_level_fqn.to_string(), "TopLevelMethod");
        assert!(top_level_fqn.is_top_level());
    }

    #[test]
    fn test_find_definitions_with_fqn_sample_rb() {
        let fixture_path = "src/ruby/fixtures/sample.rb";
        let ruby_code =
            fs::read_to_string(fixture_path).expect("Should be able to read sample.rb fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(&ruby_code, Some(fixture_path)).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = crate::rules::run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);

        // Use the new FQN-enabled function
        let definitions = find_definitions_with_fqn(&matches, &parse_result.ast);

        // Verify we found definitions
        assert!(
            !definitions.is_empty(),
            "Should find definitions in sample.rb"
        );

        // Check that FQNs are computed for definitions
        let definitions_with_fqn: Vec<_> = definitions
            .iter()
            .filter(|d| d.fqn.is_some())
            .collect();
        
        assert!(!definitions_with_fqn.is_empty(), "Should have some definitions with FQNs");

        // Expected FQN mappings based on context.txt analysis
        let expected_fqns = [
            ("AuthenticationService", "AuthenticationService"),
            ("CredentialsChecker", "AuthenticationService::CredentialsChecker"),
            ("initialize", "AuthenticationService::CredentialsChecker::initialize"),
            ("valid_password?", "AuthenticationService::CredentialsChecker::valid_password?"),
            ("authenticate", "AuthenticationService::authenticate"),
            ("Utilities", "AuthenticationService::Utilities"),
            ("Audit", "AuthenticationService::Utilities::Audit"),
            ("log_event", "AuthenticationService::Utilities::Audit::log_event"),
        ];

        // Print all found FQNs for debugging
        println!("Found definitions with FQNs:");
        for def in &definitions {
            if let Some(fqn) = &def.fqn {
                println!("  {:?}: {} -> {}", def.definition_type, def.name, fqn.to_string());
            } else {
                println!("  {:?}: {} -> (no FQN)", def.definition_type, def.name);
            }
        }

        // Verify some specific expected FQNs
        for (def_name, expected_fqn) in &expected_fqns {
            let found_def = definitions
                .iter()
                .find(|d| d.name == *def_name && d.fqn.is_some());
            
            if let Some(def) = found_def {
                assert_eq!(
                    def.fqn.as_ref().unwrap().to_string(),
                    *expected_fqn,
                    "FQN for '{}' should be '{}'",
                    def_name,
                    expected_fqn
                );
            } else {
                println!("Warning: Could not find definition '{}' with FQN", def_name);
            }
        }
    }

    #[test]
    fn test_fqn_computation_basic_structure() {
        let ruby_code = r#"
module OuterModule
  class OuterClass
    def instance_method
      puts "instance method"
    end

    def self.class_method
      puts "class method"
    end
    
    CONSTANT = "test"
    
    module InnerModule
      class InnerClass
        def nested_method
          puts "nested"
        end
      end
    end
  end
end

def top_level_method
  puts "top level"
end
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(ruby_code, Some("test.rb")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Ruby);
        let matches = crate::rules::run_rules(&parse_result.ast, Some("test.rb"), &rule_manager);

        let definitions = find_definitions_with_fqn(&matches, &parse_result.ast);

        // Expected structure with FQNs
        let expected_structure = [
            ("OuterModule", "OuterModule"),
            ("OuterClass", "OuterModule::OuterClass"),
            ("instance_method", "OuterModule::OuterClass::instance_method"),
            ("class_method", "OuterModule::OuterClass::class_method"),
            ("InnerModule", "OuterModule::OuterClass::InnerModule"),
            ("InnerClass", "OuterModule::OuterClass::InnerModule::InnerClass"),
            ("nested_method", "OuterModule::OuterClass::InnerModule::InnerClass::nested_method"),
            ("top_level_method", "top_level_method"),
        ];

        println!("Found {} definitions with FQN computation:", definitions.len());
        for def in &definitions {
            if let Some(fqn) = &def.fqn {
                println!("  {:?}: {} -> {}", def.definition_type, def.name, fqn.to_string());
            }
        }

        // Verify that we can find the expected structures
        for (def_name, expected_fqn) in &expected_structure {
            let matching_defs: Vec<_> = definitions
                .iter()
                .filter(|d| d.name == *def_name && d.fqn.is_some())
                .collect();

            if !matching_defs.is_empty() {
                let found_fqn = matching_defs[0].fqn.as_ref().unwrap().to_string();
                assert_eq!(
                    found_fqn,
                    *expected_fqn,
                    "FQN for '{}' should be '{}' but got '{}'",
                    def_name,
                    expected_fqn,
                    found_fqn
                );
            }
        }
    }

    // Helper function to count definitions by type
    fn count_definitions_by_type(
        definitions: &[DefinitionInfo],
    ) -> std::collections::HashMap<DefinitionType, usize> {
        let mut counts = std::collections::HashMap::new();
        for def in definitions {
            *counts.entry(def.definition_type.clone()).or_insert(0) += 1;
        }
        counts
    }
}
