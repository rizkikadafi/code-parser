use crate::parser::{load_rules_from_yaml, SupportedLanguage};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use std::{collections::HashMap, sync::LazyLock};

pub const DEFINITIONS_YAML: &str = include_str!("./rules/definitions.yaml");

pub static JAVASCRIPT_RULES: LazyLock<String> = LazyLock::new(|| {
    format!(
        "{}\n",
        DEFINITIONS_YAML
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