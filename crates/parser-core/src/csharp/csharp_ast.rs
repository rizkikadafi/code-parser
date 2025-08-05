use once_cell::sync::Lazy;
use rustc_hash::FxHashMap;

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum CSharpMatchKind {
    Definition,
    Other(String),
}

pub static RULE_ID_KIND_MAP: Lazy<FxHashMap<&'static str, CSharpMatchKind>> = Lazy::new(|| {
    let mut m = FxHashMap::default();
    m.insert("csharp-definitions", CSharpMatchKind::Definition);
    m
});

impl CSharpMatchKind {
    pub fn from_rule_id(rule_id: &str) -> Self {
        RULE_ID_KIND_MAP
            .get(rule_id)
            .cloned()
            .unwrap_or_else(|| CSharpMatchKind::Other(rule_id.to_string()))
    }
}
