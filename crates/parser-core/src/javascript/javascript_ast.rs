use crate::parser::{load_rules_from_yaml, SupportedLanguage};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use std::{collections::HashMap, sync::LazyLock};

pub const DEFINITIONS_YAML: &str = include_str!("./rules/definitions.yaml");
pub const IMPORTS_YAML: &str = include_str!("./rules/imports.yaml");

pub static JAVASCRIPT_RULES: LazyLock<String> = LazyLock::new(|| {
    format!(
        "{}\n---\n{}",
        DEFINITIONS_YAML, IMPORTS_YAML
    )
});

pub static RULES_CONFIG: LazyLock<Vec<RuleConfig<SupportLang>>> =
    LazyLock::new(|| load_rules_from_yaml(&JAVASCRIPT_RULES, SupportedLanguage::JavaScript));

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum JavaScriptMatchKind {
    Assignment,
    Definition,
    Reference,
    Import,
    Other(String),
}

pub static RULE_ID_KIND_MAP: LazyLock<HashMap<&'static str, JavaScriptMatchKind>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    m.insert("javascript-definitions", JavaScriptMatchKind::Definition);
    m.insert("javascript-imports", JavaScriptMatchKind::Import);
    m
});

impl JavaScriptMatchKind {
    pub fn from_rule_id(rule_id: &str) -> Self {
        RULE_ID_KIND_MAP
            .get(rule_id)
            .cloned()
            .unwrap_or_else(|| JavaScriptMatchKind::Other(rule_id.to_string()))
    }
}

// validation that all rule IDs are captured correctly
#[cfg(test)]
mod compile_time_tests {
    use super::*;

    #[test]
    fn test_all_rule_ids_are_mapped() {
        // Force lazy initialization
        let rules = &*RULES_CONFIG;
        let kind_map = &*RULE_ID_KIND_MAP;

        for rule in rules {
            let rule_id = &rule.id;
            assert!(
                kind_map.contains_key(rule_id.as_str()),
                "Rule ID '{}' is not mapped in RULE_ID_KIND_MAP",
                rule_id
            );
        }
    }

    #[test]
    fn test_required_patterns_are_present() {
        // Force lazy initialization
        let _rules = &*RULES_CONFIG;

        // Verify each YAML file contains expected content
        // assert!(
        //     ASSIGNMENT_YAML.len() > 0,
        //     "ASSIGNMENT_YAML is empty"
        // );
        assert!(
            DEFINITIONS_YAML.len() > 0,
            "DEFINITIONS_YAML is empty"
        );
        // assert!(
        //     REFERENCES_YAML.len() > 0,
        //     "REFERENCES_YAML is empty"
        // );
        assert!(
            IMPORTS_YAML.len() > 0,
            "IMPORTS_YAML is empty"
        );
    }

    #[test]
    fn test_rule_loading_works() {
        // Force lazy initialization and verify rules load successfully
        let rules = &*RULES_CONFIG;
        assert!(!rules.is_empty(), "No rules loaded");

        // Verify we have all expected rules
        let rule_ids: Vec<String> = rules.iter().map(|r| r.id.clone()).collect();
        assert!(rule_ids.contains(&"javascript-definitions".to_string()));
        assert!(rule_ids.contains(&"javascript-imports".to_string()));
    }

    #[test]
    fn test_lazy_loading() {
        // Rules are loaded only when first accessed
        println!("Accessing RULES_CONFIG for the first time...");
        let rules = &*RULES_CONFIG;
        println!("Loaded {} rules", rules.len());

        for rule in rules {
            println!("  - Rule ID: {}", rule.id);
            println!("    Language: {:?}", rule.language);
            let kind = JavaScriptMatchKind::from_rule_id(&rule.id);
            println!("    Kind: {:?}", kind);
        }

        // Show total size of all YAML files
        println!(
            "Total YAML length: {} chars",
            DEFINITIONS_YAML.len() + IMPORTS_YAML.len()
        );

        // Demonstrate that subsequent accesses use cached data
        println!("Accessing RULES_CONFIG again (should be instant)...");
        let rules_again = &*RULES_CONFIG;
        assert_eq!(rules.len(), rules_again.len());
        println!("Still {} rules (cached)", rules_again.len());
    }
}
