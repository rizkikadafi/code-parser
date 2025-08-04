use once_cell::sync::Lazy;
use rustc_hash::FxHashMap;

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum RubyMatchKind {
    Definition,
    Other(String),
}

pub static RULE_ID_KIND_MAP: Lazy<FxHashMap<&'static str, RubyMatchKind>> = Lazy::new(|| {
    
    // No longer using YAML-based rules
    FxHashMap::default()
});

impl RubyMatchKind {
    pub fn from_rule_id(rule_id: &str) -> Self {
        RULE_ID_KIND_MAP
            .get(rule_id)
            .cloned()
            .unwrap_or_else(|| RubyMatchKind::Other(rule_id.to_string()))
    }
}
