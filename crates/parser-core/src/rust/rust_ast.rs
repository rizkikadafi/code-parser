use crate::parser::{SupportedLanguage, load_rules_from_yaml};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use once_cell::sync::Lazy;
use rustc_hash::FxHashMap;

pub const IMPORTS_YAML: &str = include_str!("./rules/imports.yaml");

pub static RUST_RULES: Lazy<String> = Lazy::new(|| IMPORTS_YAML.to_string());

pub static RULES_CONFIG: Lazy<Vec<RuleConfig<SupportLang>>> =
    Lazy::new(|| load_rules_from_yaml(&RUST_RULES, SupportedLanguage::Rust));

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum RustMatchKind {
    Definition,
    Import,
    Other(String),
}

pub static RULE_ID_KIND_MAP: Lazy<FxHashMap<&'static str, RustMatchKind>> = Lazy::new(|| {
    let mut m = FxHashMap::default();
    m.insert("rust-definitions", RustMatchKind::Definition);
    m.insert("rust-imports", RustMatchKind::Import);
    m
});

impl RustMatchKind {
    pub fn from_rule_id(rule_id: &str) -> Self {
        RULE_ID_KIND_MAP
            .get(rule_id)
            .cloned()
            .unwrap_or_else(|| RustMatchKind::Other(rule_id.to_string()))
    }
}
