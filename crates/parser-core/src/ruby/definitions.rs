use crate::ruby::fqn::{build_fqn_and_node_indices, find_ruby_fqn_for_node, ruby_fqn_to_string, RubyNodeFqnMap, RubyFqn};
use crate::ruby::ruby_ast::RubyMatchKind;
use crate::rules::{MatchInfo, MatchWithNodes};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::AstGrep;
use ast_grep_language::SupportLang;
use std::collections::HashMap;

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
/// ## Adding New Definition Types
/// 
/// To add a new definition type:
/// 1. Add the environment variable constant to `env_vars`
/// 2. Add the new `DefinitionType` variant
/// 3. Add a new `DefinitionExtractor` to this function with its env_vars list
/// 4. Update the YAML rules to include the new pattern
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
                    Some("lambda".to_string())
                } else {
                    None
                }
            },
            env_vars: vec![LAMBDA_DEF],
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
        DefinitionType::Lambda => env_vars::LAMBDA_DEF,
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
