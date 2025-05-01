use crate::{parser::{load_rules_from_yaml, SupportedLang}, rules::MatchInfo};
use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use once_cell::sync::Lazy;
use std::collections::HashMap;

pub const ASSIGNMENT_YAML: &str = include_str!("./rules/assignment.yaml");
pub const DEFINITIONS_YAML: &str = include_str!("./rules/definitions.yaml");
pub const REFERENCES_YAML: &str = include_str!("./rules/references.yaml");

pub static RUBY_RULES: Lazy<String> = Lazy::new(|| {
    format!(
        "{}\n---\n{}\n---\n{}",
        ASSIGNMENT_YAML,
        DEFINITIONS_YAML,
        REFERENCES_YAML
    )
});

pub static RULES_CONFIG: Lazy<Vec<RuleConfig<SupportLang>>> = Lazy::new(|| {
    load_rules_from_yaml(&RUBY_RULES, SupportedLang::Ruby)
});

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum RubyMatchKind {
    Assignment,
    Definition,
    Reference,
    Other(String),
}

pub static RULE_ID_KIND_MAP: Lazy<HashMap<&'static str, RubyMatchKind>> = Lazy::new(|| {
    let mut m = HashMap::new();
    m.insert("ruby-assignment", RubyMatchKind::Assignment);
    m.insert("ruby-definitions", RubyMatchKind::Definition);
    m.insert("ruby-references", RubyMatchKind::Reference);
    m
});

impl RubyMatchKind {
    pub fn from_rule_id(rule_id: &str) -> Self {
        RULE_ID_KIND_MAP
            .get(rule_id)
            .cloned()
            .unwrap_or_else(|| RubyMatchKind::Other(rule_id.to_string()))
    }
}

