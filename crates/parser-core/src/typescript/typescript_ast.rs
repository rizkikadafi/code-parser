use crate::parser::{SupportedLanguage, load_rules_from_yaml};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use std::{collections::HashMap, sync::LazyLock};

const RULES_SEPARATOR: &str = "\n---\n";
pub const DEFINITIONS_YAML: &str = include_str!("./rules/definitions.yaml");
pub const IMPORTS_YAML: &str = include_str!("./rules/imports.yaml");

pub static TYPESCRIPT_RULES: LazyLock<String> =
    LazyLock::new(|| [DEFINITIONS_YAML, IMPORTS_YAML].join(RULES_SEPARATOR));

pub static RULES_CONFIG: LazyLock<Vec<RuleConfig<SupportLang>>> =
    LazyLock::new(|| load_rules_from_yaml(&TYPESCRIPT_RULES, SupportedLanguage::TypeScript));

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum TypeScriptMatchKind {
    Assignment,
    Definition,
    Reference,
    Import,
    Other(String),
}

pub static RULE_ID_KIND_MAP: LazyLock<HashMap<&'static str, TypeScriptMatchKind>> =
    LazyLock::new(|| {
        let mut m = HashMap::new();
        m.insert("typescript-definitions", TypeScriptMatchKind::Definition);
        m.insert("typescript-imports", TypeScriptMatchKind::Import);
        m
    });

impl TypeScriptMatchKind {
    pub fn from_rule_id(rule_id: &str) -> Self {
        RULE_ID_KIND_MAP
            .get(rule_id)
            .cloned()
            .unwrap_or_else(|| TypeScriptMatchKind::Other(rule_id.to_string()))
    }
}
