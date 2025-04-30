use ast_grep_config::RuleConfig;
use ast_grep_language::SupportLang;
use once_cell::sync::Lazy;
use parser::SupportedLang;
use parser::load_rules_from_yaml;
use parser::parse_code;
use rules::MatchInfo;
use rules::run_rules;

pub mod parser;
pub mod ruby;
pub mod rules;

pub const ASSIGNMENT_YAML: &str = include_str!("./ruby/rules/assignment.yaml");
pub const DEFINITIONS_YAML: &str = include_str!("./ruby/rules/definitions.yaml");
pub const REFERENCES_YAML: &str = include_str!("./ruby/rules/references.yaml");

pub static RUBY_RULES: Lazy<String> = Lazy::new(|| {
    format!(
        "{}\n---\n{}\n---\n{}",
        ASSIGNMENT_YAML, DEFINITIONS_YAML, REFERENCES_YAML
    )
});

pub fn parse_and_run_rules(code: &str, rules: &str, lang: SupportedLang) -> Vec<MatchInfo> {
    let ruby_rules = load_rules_from_yaml(rules, lang);
    let ruby_rule_refs: Vec<&RuleConfig<SupportLang>> = ruby_rules.iter().collect();
    let ruby_ast = parse_code(code, lang);
    let ruby_matches = run_rules(&ruby_ast, &ruby_rule_refs[..], None);
    return ruby_matches;
}

/// Extracts all variable matches (variable name and matched text) from a slice of MatchInfo.
pub fn extract_all_variable_matches(matches: &[MatchInfo]) -> Vec<(String, String)> {
    let mut vars = Vec::new();
    for m in matches {
        for (var, env_node) in &m.env {
            vars.push((var.clone(), env_node.text.clone()));
        }
    }
    vars
}

use crate::ruby::ruby_ast::RubyMatchKind;

pub fn filter_matches_by_kind<'a>(
    matches: &'a [MatchInfo],
    kind: RubyMatchKind,
) -> Vec<&'a MatchInfo> {
    matches
        .iter()
        .filter(|m| RubyMatchKind::from_rule_id(&m.rule_id) == kind)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn it_works() {
        let ruby_code = fs::read_to_string("src/fixtures/ruby/sample.rb").unwrap();
        let result = parse_and_run_rules(&ruby_code, &RUBY_RULES, SupportedLang::Ruby);
        let assignment_matches = filter_matches_by_kind(&result, RubyMatchKind::Assignment);
        let definition_matches = filter_matches_by_kind(&result, RubyMatchKind::Definition);
        let reference_matches = filter_matches_by_kind(&result, RubyMatchKind::Reference);
        println!("Assignment matches: {:?}", assignment_matches);
        println!("Definition matches: {:?}", definition_matches);
        println!("Reference matches: {:?}", reference_matches);
        let variables = extract_all_variable_matches(&result);
        println!("Variables: {:?}", variables);
    }
}
