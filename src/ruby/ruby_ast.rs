use crate::rules::MatchInfo;
use once_cell::sync::Lazy;
use std::collections::HashMap;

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

pub struct RubyMatchSet<'a> {
    matches: &'a [MatchInfo],
}

impl<'a> RubyMatchSet<'a> {
    pub fn new(matches: &'a [MatchInfo]) -> Self {
        Self { matches }
    }

    pub fn filter_by_kind(&self, kind: RubyMatchKind) -> Vec<&'a MatchInfo> {
        self.matches
            .iter()
            .filter(|m| RubyMatchKind::from_rule_id(&m.rule_id) == kind)
            .collect()
    }

    /// Extracts all variable matches (variable name and matched text) from the set.
    pub fn extract_all_variable_matches(&self) -> Vec<(String, String)> {
        let mut vars = Vec::new();
        for m in self.matches {
            for (var, env_node) in &m.env {
                vars.push((var.clone(), env_node.text.clone()));
            }
        }
        vars
    }

    pub fn iter(&self) -> std::slice::Iter<'a, MatchInfo> {
        self.matches.iter()
    }
}
