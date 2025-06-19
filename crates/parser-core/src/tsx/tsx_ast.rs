use crate::parser::{load_rules_from_yaml, SupportedLanguage};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use std::{collections::HashMap, sync::LazyLock};

pub const DEFINITIONS_YAML: &str = include_str!("./rules/definitions.yaml");

pub static TSX_RULES: LazyLock<String> = LazyLock::new(|| format!("{}\n", DEFINITIONS_YAML));

pub static RULES_CONFIG: LazyLock<Vec<RuleConfig<SupportLang>>> =
    LazyLock::new(|| load_rules_from_yaml(&TSX_RULES, SupportedLanguage::Tsx));

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum TsxMatchKind {
    Assignment,
    Definition,
    Reference,
    Import,
    Other(String),
}

pub static RULE_ID_KIND_MAP: LazyLock<HashMap<&'static str, TsxMatchKind>> =
    LazyLock::new(|| {
        let mut m = HashMap::new();
        m.insert("tsx-definitions", TsxMatchKind::Definition);
        m
    });

impl TsxMatchKind {
    pub fn from_rule_id(rule_id: &str) -> Self {
        RULE_ID_KIND_MAP
            .get(rule_id)
            .cloned()
            .unwrap_or_else(|| TsxMatchKind::Other(rule_id.to_string()))
    }
}
