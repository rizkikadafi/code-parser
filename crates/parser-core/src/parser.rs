use ast_grep_config::{from_yaml_string, GlobalRules, RuleConfig};
use ast_grep_core::{AstGrep, Language, StrDoc};
pub use ast_grep_language::SupportLang;

/// SupportedLang is only for user-facing logic and conversions. All ast-grep APIs use SupportLang.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupportedLang {
    Ruby,
}

impl SupportedLang {
    pub fn to_support_lang(&self) -> SupportLang {
        match self {
            SupportedLang::Ruby => SupportLang::Ruby,
        }
    }
}

impl std::fmt::Display for SupportedLang {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SupportedLang::Ruby => write!(f, "Ruby"),
        }
    }
}

pub fn load_rules_from_yaml(yaml: &str, lang: SupportedLang) -> Vec<RuleConfig<SupportLang>> {
    let globals = GlobalRules::default();
    from_yaml_string::<SupportLang>(yaml, &globals)
        .expect("Failed to parse YAML rules")
        .into_iter()
        .filter(|rule| rule.language == lang.to_support_lang())
        .collect()
}

pub fn parse_code(code: &str, lang: SupportedLang) -> AstGrep<StrDoc<SupportLang>> {
    lang.to_support_lang().ast_grep(code)
}
