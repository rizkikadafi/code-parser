use crate::ruby::ruby_ast::RubyMatchKind;
use rules::MatchInfo;

pub mod parser;
pub mod ruby;
pub mod rules;
pub mod utils;

pub fn extract_all_variable_matches(matches: &[MatchInfo]) -> Vec<(String, String)> {
    let mut vars = Vec::new();
    for m in matches {
        for (var, env_node) in &m.env {
            vars.push((var.clone(), env_node.text.clone()));
        }
    }
    vars
}

pub fn filter_matches_by_kind(matches: &[MatchInfo], kind: RubyMatchKind) -> Vec<&MatchInfo> {
    matches
        .iter()
        .filter(|m| RubyMatchKind::from_rule_id(&m.rule_id) == kind)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use ast_grep_config::RuleConfig;
    use ast_grep_language::SupportLang;

    use crate::{
        parser::SupportedLang,
        ruby::{analyzer::RubyAnalyzer, ruby_ast::RULES_CONFIG},
        rules::run_rules,
    };

    use super::*;

    #[test]
    fn it_works() {
        let ruby_code = fs::read_to_string("src/fixtures/ruby/sample.rb").unwrap();
        let parsed_code = parser::parse_code(&ruby_code, SupportedLang::Ruby);
        let rules = &RULES_CONFIG;
        let rule_refs: Vec<&RuleConfig<SupportLang>> = rules.iter().collect();
        let matches = run_rules(&parsed_code, &rule_refs, Some("sample.rb"));
        let analyzer = RubyAnalyzer::new(parsed_code, &matches);
        let analysis = analyzer.analyze();

        let definitions = analysis.definitions;
        let references = analysis.references;

        assert!(!definitions.is_empty(), "Should find definitions");
        assert!(!references.is_empty(), "Should find references");

        println!("Found {} definitions", definitions.len());
        println!("Found {} references", references.len());

        let auth_def = definitions
            .iter()
            .find(|d| d.fqn.clone() == "AuthenticationService");
        assert!(
            auth_def.is_some(),
            "Should find AuthenticationService definition"
        );

        let checker_ref = references
            .iter()
            .find(|r| r.match_info.matched.contains("checker.valid_password?"));
        assert!(
            checker_ref.is_some(),
            "Should find checker.valid_password? reference"
        );
        assert_eq!(
            checker_ref
                .unwrap()
                .origin_fqn
                .as_ref()
                .unwrap()
                .to_string(),
            "CredentialsChecker::new::valid_password?"
        );

        let assignment_matches = filter_matches_by_kind(&matches, RubyMatchKind::Assignment);
        println!("Assignment matches: {}", assignment_matches.len());
        let variables = extract_all_variable_matches(&matches);
        println!("Variables extracted: {}", variables.len());
    }
}
