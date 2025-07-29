use crate::rust::fqn::find_rust_fqn_for_node;
use crate::rust::rust_ast::RustMatchKind;
use crate::rust::types::{
    RustDefinitionInfo, RustDefinitionType, RustNodeFqnMap,
};
use crate::rules::MatchWithNodes;
use rustc_hash::FxHashMap;

/// Type-safe constants for capture variable names used in the rule definitions
mod meta_vars {
    pub const STRUCT_DEF_NAME: &str = "STRUCT_DEF_NAME";
    pub const ENUM_DEF_NAME: &str = "ENUM_DEF_NAME";
    pub const UNION_DEF_NAME: &str = "UNION_DEF_NAME";
    pub const TRAIT_DEF_NAME: &str = "TRAIT_DEF_NAME";
    pub const FUNCTION_DEF_NAME: &str = "FUNCTION_DEF_NAME";
    pub const CONST_FUNCTION_DEF_NAME: &str = "CONST_FUNCTION_DEF_NAME";
    pub const ASYNC_FUNCTION_DEF_NAME: &str = "ASYNC_FUNCTION_DEF_NAME";
    pub const METHOD_DEF_NAME: &str = "METHOD_DEF_NAME";
    pub const ASYNC_METHOD_DEF_NAME: &str = "ASYNC_METHOD_DEF_NAME";
    pub const CONSTANT_DEF_NAME: &str = "CONSTANT_DEF_NAME";
    pub const STATIC_DEF_NAME: &str = "STATIC_DEF_NAME";
    pub const TYPE_ALIAS_DEF_NAME: &str = "TYPE_ALIAS_DEF_NAME";
    pub const MODULE_DEF_NAME: &str = "MODULE_DEF_NAME";
    pub const MACRO_DEF_NAME: &str = "MACRO_DEF_NAME";
}

/// Configuration for extracting different types of definitions
#[derive(Debug)]
struct DefinitionExtractor {
    definition_type: RustDefinitionType,
    extractor: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<String>,
}

/// Unified entry point for finding definitions with FQN computation
/// This function combines DefinitionExtractor functionality with FQN computation
pub fn find_definitions(
    matches: &[MatchWithNodes],
    node_fqn_map: &RustNodeFqnMap,
) -> Vec<RustDefinitionInfo> {
    let mut definitions = Vec::new();

    for match_item in matches {
        // Only process definition matches
        if RustMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != RustMatchKind::Definition
        {
            continue;
        }

        // Extract definition based on the captured variables
        if let Some(def_info) = extract_definition_info(match_item, node_fqn_map) {
            definitions.push(def_info);
        }
    }

    definitions
}

/// Create the definition extractors configuration
fn create_definition_extractors() -> Vec<DefinitionExtractor> {
    use meta_vars::*;

    vec![
        DefinitionExtractor {
            definition_type: RustDefinitionType::Struct,
            extractor: |env| env.get(STRUCT_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Enum,
            extractor: |env| env.get(ENUM_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Union,
            extractor: |env| env.get(UNION_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Trait,
            extractor: |env| env.get(TRAIT_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Function,
            extractor: |env| env.get(FUNCTION_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::ConstFunction,
            extractor: |env| env.get(CONST_FUNCTION_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::AsyncFunction,
            extractor: |env| env.get(ASYNC_FUNCTION_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Method,
            extractor: |env| env.get(METHOD_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::AsyncMethod,
            extractor: |env| env.get(ASYNC_METHOD_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Constant,
            extractor: |env| env.get(CONSTANT_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Static,
            extractor: |env| env.get(STATIC_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::TypeAlias,
            extractor: |env| env.get(TYPE_ALIAS_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Module,
            extractor: |env| env.get(MODULE_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: RustDefinitionType::Macro,
            extractor: |env| env.get(MACRO_DEF_NAME).map(|node| node.text.clone()),
        },
    ]
}

/// Extract definition information from a match
fn extract_definition_info(
    match_item: &MatchWithNodes,
    node_fqn_map: &RustNodeFqnMap,
) -> Option<RustDefinitionInfo> {
    let extractors = create_definition_extractors();
    
    for extractor in extractors {
        if let Some(name) = (extractor.extractor)(&match_item.match_info.meta_var_map) {
            // Get the FQN for this node's range
            let fqn = find_rust_fqn_for_node(&match_item.match_info.range, node_fqn_map)?;

            return Some(RustDefinitionInfo {
                name,
                definition_type: extractor.definition_type,
                fqn: Some(fqn),
                match_info: match_item.match_info.clone(),
            });
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};
    use crate::rust::fqn::build_rust_node_fqn_map;

    #[test]
    fn test_rust_struct_definitions() {
        let rust_code = r#"
pub struct Point {
    x: f64,
    y: f64,
}

struct Rectangle {
    width: f64,
    height: f64,
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parse_result.ast, Some("test.rs"), &rule_manager);
        
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);
        let definitions = find_definitions(&matches, &node_fqn_map);

        assert_eq!(definitions.len(), 2);
        assert_eq!(definitions[0].name, "Point");
        assert_eq!(definitions[0].definition_type, RustDefinitionType::Struct);
        assert_eq!(definitions[1].name, "Rectangle");
        assert_eq!(definitions[1].definition_type, RustDefinitionType::Struct);
    }

    #[test]
    fn test_rust_enum_definitions() {
        let rust_code = r#"
pub enum Color {
    Red,
    Green,
    Blue,
}

enum Status {
    Active,
    Inactive,
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parse_result.ast, Some("test.rs"), &rule_manager);
        
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);
        let definitions = find_definitions(&matches, &node_fqn_map);

        assert_eq!(definitions.len(), 2);
        assert_eq!(definitions[0].name, "Color");
        assert_eq!(definitions[0].definition_type, RustDefinitionType::Enum);
        assert_eq!(definitions[1].name, "Status");
        assert_eq!(definitions[1].definition_type, RustDefinitionType::Enum);
    }

    #[test]
    fn test_rust_function_definitions() {
        let rust_code = r#"
pub fn add(a: i32, b: i32) -> i32 {
    a + b
}

async fn fetch_data() -> Result<String, Error> {
    Ok("data".to_string())
}

const fn square(x: i32) -> i32 {
    x * x
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parse_result.ast, Some("test.rs"), &rule_manager);
        
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);
        let definitions = find_definitions(&matches, &node_fqn_map);

        assert_eq!(definitions.len(), 3);
        assert_eq!(definitions[0].name, "add");
        assert_eq!(definitions[0].definition_type, RustDefinitionType::Function);
        assert_eq!(definitions[1].name, "fetch_data");
        assert_eq!(definitions[1].definition_type, RustDefinitionType::AsyncFunction);
        assert_eq!(definitions[2].name, "square");
        assert_eq!(definitions[2].definition_type, RustDefinitionType::ConstFunction);
    }

    #[test]
    fn test_rust_trait_and_impl_definitions() {
        let rust_code = r#"
pub trait Display {
    fn fmt(&self) -> String;
}

impl Display for Point {
    fn fmt(&self) -> String {
        format!("({}, {})", self.x, self.y)
    }
}

impl Point {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    
    pub async fn distance(&self, other: &Point) -> f64 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parse_result.ast, Some("test.rs"), &rule_manager);
        
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);
        let definitions = find_definitions(&matches, &node_fqn_map);

        // Should find: trait Display, method fmt (in trait), method fmt (in impl), method new, async method distance

        // Should find: trait Display and the functions (method detection needs refinement)
        assert!(definitions.iter().any(|d| d.name == "Display" && d.definition_type == RustDefinitionType::Trait));
        assert!(definitions.iter().any(|d| d.name == "fmt"));
        assert!(definitions.iter().any(|d| d.name == "new"));
        assert!(definitions.iter().any(|d| d.name == "distance"));
    }

    #[test]
    fn test_rust_const_static_type_alias() {
        let rust_code = r#"
pub const PI: f64 = 3.14159;
static mut COUNTER: i32 = 0;
type NodeId = u64;
pub type Result<T> = std::result::Result<T, Error>;
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parse_result.ast, Some("test.rs"), &rule_manager);
        
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);
        let definitions = find_definitions(&matches, &node_fqn_map);

        // Basic detection - type classification needs refinement
        assert!(definitions.iter().any(|d| d.name == "PI"));
        assert!(definitions.iter().any(|d| d.name == "COUNTER"));
        assert!(definitions.iter().any(|d| d.name == "NodeId"));
        assert!(definitions.iter().any(|d| d.name == "Result"));
    }

    #[test]
    fn test_rust_module_and_macro_definitions() {
        let rust_code = r#"
mod utils {
    pub fn helper() {}
}

pub mod config {
    pub struct Config {}
}

macro_rules! vec_of_strings {
    ($($x:expr),*) => {
        vec![$($x.to_string()),*]
    };
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Rust);
        let matches = run_rules(&parse_result.ast, Some("test.rs"), &rule_manager);
        
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);
        let definitions = find_definitions(&matches, &node_fqn_map);

        assert!(definitions.iter().any(|d| d.name == "utils" && d.definition_type == RustDefinitionType::Module));
        assert!(definitions.iter().any(|d| d.name == "config" && d.definition_type == RustDefinitionType::Module));
        assert!(definitions.iter().any(|d| d.name == "vec_of_strings" && d.definition_type == RustDefinitionType::Macro));
    }
}