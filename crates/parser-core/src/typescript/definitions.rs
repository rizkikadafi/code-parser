use crate::fqn::{FQNPart, Fqn};
use crate::rules::{MatchInfo, MatchWithNodes};
use crate::typescript::types::TypeScriptNodeFqnMap;
use crate::utils::{Position, Range};
use crate::typescript::typescript_ast::TypeScriptMatchKind;
use rustc_hash::FxHashMap;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::LazyLock;

/// Type-safe constants for capture variable names used in JS rule definitions
pub mod meta_vars {
    pub const CLASS_DEF_NAME: &str = "CLASS_DEF_NAME";
    pub const CLASS_EXPR_NAME: &str = "CLASS_EXPR_NAME";
    pub const CLASS_EXPR_BODY: &str = "CLASS_EXPR_BODY";
    pub const METHOD_DEF_NAME: &str = "METHOD_DEF_NAME";
    pub const FUNCTION_DEF_NAME: &str = "FUNCTION_DEF_NAME";
    pub const NAMED_ARROW_FUNC_DEF_NAME: &str = "NAMED_ARROW_FUNC_DEF_NAME";
    pub const NAMED_ARROW_FUNC_BODY: &str = "NAMED_ARROW_FUNC_BODY";
    pub const NAMED_FUNC_EXP_NAME: &str = "NAMED_FUNC_EXP_NAME";
    pub const NAMED_FUNC_EXP_BODY: &str = "NAMED_FUNC_EXP_BODY";
    pub const NAMED_GENERATOR_FUNC_DEF_NAME: &str = "NAMED_GENERATOR_FUNC_DEF_NAME";
    pub const NAMED_GENERATOR_FUNC_BODY: &str = "NAMED_GENERATOR_FUNC_BODY";
    pub const INTERFACE_DEF_NAME: &str = "INTERFACE_DEF_NAME";
    pub const NAMESPACE_DEF_NAME: &str = "NAMESPACE_DEF_NAME";
    pub const TYPE_DEF_NAME: &str = "TYPE_DEF_NAME";
}

/// Configuration for extracting different types of definitions
#[derive(Debug)]
struct DefinitionExtractor {
    definition_type: DefinitionType,
    extractor: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<String>,
    /// List of meta_vars this extractor captures
    meta_vars: Vec<&'static str>,
}

static DEFINITION_EXTRACTORS: LazyLock<Vec<DefinitionExtractor>> = LazyLock::new(|| {
    use meta_vars::*;
    vec![
        DefinitionExtractor {
            definition_type: DefinitionType::Function,
            extractor: |env| env.get(FUNCTION_DEF_NAME).map(|node| node.text.clone()),
            meta_vars: vec![FUNCTION_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Class,
            extractor: |env| env.get(CLASS_DEF_NAME).map(|node| node.text.clone()),
            meta_vars: vec![CLASS_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::NamedClassExpression,
            extractor: |env| env.get(CLASS_EXPR_NAME).map(|node| node.text.clone()),
            meta_vars: vec![CLASS_EXPR_NAME, CLASS_EXPR_BODY],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Method,
            extractor: |env| env.get(METHOD_DEF_NAME).map(|node| node.text.clone()),
            meta_vars: vec![METHOD_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::NamedArrowFunction,
            extractor: |env| {
                env.get(NAMED_ARROW_FUNC_DEF_NAME)
                    .map(|node| node.text.clone())
            },
            meta_vars: vec![NAMED_ARROW_FUNC_DEF_NAME, NAMED_ARROW_FUNC_BODY],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::NamedFunctionExpression,
            extractor: |env| env.get(NAMED_FUNC_EXP_NAME).map(|node| node.text.clone()),
            meta_vars: vec![NAMED_FUNC_EXP_NAME, NAMED_FUNC_EXP_BODY],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::NamedGeneratorFunctionExpression,
            extractor: |env| {
                env.get(NAMED_GENERATOR_FUNC_DEF_NAME)
                    .map(|node| node.text.clone())
            },
            meta_vars: vec![NAMED_GENERATOR_FUNC_DEF_NAME, NAMED_GENERATOR_FUNC_BODY],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Interface,
            extractor: |env| env.get(INTERFACE_DEF_NAME).map(|node| node.text.clone()),
            meta_vars: vec![INTERFACE_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Namespace,
            extractor: |env| env.get(NAMESPACE_DEF_NAME).map(|node| node.text.clone()),
            meta_vars: vec![NAMESPACE_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: DefinitionType::Type,
            extractor: |env| env.get(TYPE_DEF_NAME).map(|node| node.text.clone()),
            meta_vars: vec![TYPE_DEF_NAME],
        },
    ]
});

/// Represents a TS/JS definition found in the code
#[derive(Debug, Clone)]
pub struct DefinitionInfo {
    /// The type of definition (class, method, etc.)
    pub definition_type: DefinitionType,
    /// The name of the definition
    pub name: String,
    /// The fully qualified name of the definition with metadata
    pub fqn: Option<Fqn<FQNPart>>,
    /// The match information from the rule engine
    pub match_info: MatchInfo,
    /// All captured variables for this definition
    pub captured_meta_vars: HashMap<String, String>,
}

/// Types of definitions that can be found in TS/JS code
#[derive(Debug, Clone, PartialEq, Eq, Hash, Copy)]
pub enum DefinitionType {
    Class,
    NamedClassExpression,
    Method,
    Function,
    NamedFunctionExpression,
    NamedArrowFunction,
    NamedGeneratorFunctionExpression,
    Interface,
    Namespace,
    Type,
}

impl DefinitionType {
    pub fn as_str(&self) -> &'static str {
        match self {
            DefinitionType::Class => "Class",
            DefinitionType::NamedClassExpression => "NamedClassExpression",
            DefinitionType::Method => "Method",
            DefinitionType::Function => "Function",
            DefinitionType::NamedArrowFunction => "NamedArrowFunction",
            DefinitionType::NamedFunctionExpression => "NamedFunctionExpression",
            DefinitionType::NamedGeneratorFunctionExpression => "NamedGeneratorFunctionExpression",
            DefinitionType::Interface => "Interface",
            DefinitionType::Namespace => "Namespace",
            DefinitionType::Type => "Type",
        }
    }

    pub fn as_env_var(&self) -> &'static str {
        match &self {
            DefinitionType::Class => meta_vars::CLASS_DEF_NAME,
            DefinitionType::NamedClassExpression => meta_vars::CLASS_EXPR_NAME,
            DefinitionType::Method => meta_vars::METHOD_DEF_NAME,
            DefinitionType::Function => meta_vars::FUNCTION_DEF_NAME,
            DefinitionType::NamedArrowFunction => meta_vars::NAMED_ARROW_FUNC_DEF_NAME,
            DefinitionType::NamedFunctionExpression => meta_vars::NAMED_FUNC_EXP_NAME,
            DefinitionType::NamedGeneratorFunctionExpression => {
                meta_vars::NAMED_GENERATOR_FUNC_DEF_NAME
            }
            DefinitionType::Interface => meta_vars::INTERFACE_DEF_NAME,
            DefinitionType::Namespace => meta_vars::NAMESPACE_DEF_NAME,
            DefinitionType::Type => meta_vars::TYPE_DEF_NAME,
        }
    }

    pub fn from_node_kind(node_kind: &str) -> Option<DefinitionType> {
        match node_kind {
            "class" => Some(DefinitionType::NamedClassExpression),
            "class_declaration" => Some(DefinitionType::Class),
            "method_definition" => Some(DefinitionType::Method),
            "function_declaration" => Some(DefinitionType::Function),
            "generator_function_declaration" => Some(DefinitionType::Function),
            "arrow_function" => Some(DefinitionType::NamedArrowFunction),
            "function_expression" => Some(DefinitionType::NamedFunctionExpression),
            "generator_function" => Some(DefinitionType::NamedGeneratorFunctionExpression),
            "interface_declaration" => Some(DefinitionType::Interface),
            "type_alias_declaration" => Some(DefinitionType::Type),
            "internal_module" => Some(DefinitionType::Namespace),
            _ => None,
        }
    }
}

/// Unified entry point for finding definitions with FQN computation
/// This function combines DefinitionExtractor functionality with FQN computation
/// and ensures all meta_vars are captured for each definition
pub fn find_definitions(
    matches: &[MatchWithNodes],
    js_node_fqn_map: &TypeScriptNodeFqnMap,
) -> Vec<DefinitionInfo> {
    let mut definitions = Vec::new();
    for match_item in matches {
        // Only process definition matches
        let match_kind = TypeScriptMatchKind::from_rule_id(&match_item.match_info.rule_id);
        if match_kind == TypeScriptMatchKind::Definition {
            // Extract definition based on the captured variables
            if let Some(def_info) = extract_definition_info(match_item, js_node_fqn_map) {
                definitions.push(def_info);
            }
        }
    }

    definitions
}

/// Create a FQN from a byte range and a NodeFqnMap (lookup)
fn from_node_fqn_map<'a>(range: Range, fqn_map: &TypeScriptNodeFqnMap<'a>) -> Option<Fqn<FQNPart>> {
    fqn_map
        .get(&range)
        .map(|(_name_node, fqn_parts_arc)| Fqn {
            parts: Arc::new((*fqn_parts_arc).iter().cloned().collect()),
        })
}

/// Extract definition information that combines DefinitionExtractor with FQN computation
/// and captures all variables
fn extract_definition_info(
    match_item: &MatchWithNodes,
    js_node_fqn_map: &TypeScriptNodeFqnMap,
) -> Option<DefinitionInfo> {
    let env = &match_item.match_info.meta_var_map;

    // Try each extractor until we find one that matches
    for extractor in DEFINITION_EXTRACTORS.iter() {
        if let Some(name) = (extractor.extractor)(env) {
            // Capture all variables for this definition type
            let mut captured_meta_vars = HashMap::new();

            // Capture the primary meta_vars for this extractor
            for env_var in &extractor.meta_vars {
                if let Some(env_node) = env.get(*env_var) {
                    captured_meta_vars.insert(env_var.to_string(), env_node.text.clone());
                }
            }

            // Capture any additional meta_vars that might be present
            for (key, env_node) in env {
                if !captured_meta_vars.contains_key(key) {
                    captured_meta_vars.insert(key.clone(), env_node.text.clone());
                }
            }

            // Try to find FQN for this definition
            let env_var_name = extractor.definition_type.as_env_var();
            let fqn = if let Some(env_node) = env.get(env_var_name) {
                let range = Range::new(
                    Position::new(env_node.range.0, env_node.range.1),
                    Position::new(env_node.range.2, env_node.range.3),
                    env_node.byte_offset,
                );
                from_node_fqn_map(range, js_node_fqn_map)
            } else {
                None
            };

            return Some(DefinitionInfo {
                definition_type: extractor.definition_type,
                name,
                fqn,
                match_info: match_item.match_info.clone(),
                captured_meta_vars,
            });
        }
    }

    None
}
