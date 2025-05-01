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

    use crate::{
        parser::SupportedLang,
        ruby::{
            analyzer::{self, RubyAnalyzer},
            ruby_ast::RULES_CONFIG,
        },
        rules::run_rules,
    };

    use super::*;

    #[test]
    fn it_works() {
        let ruby_code = fs::read_to_string("src/fixtures/ruby/sample.rb").unwrap();
        let parsed_code = parser::parse_code(&ruby_code, SupportedLang::Ruby);
        let rules = &RULES_CONFIG;
        let analyzer = RubyAnalyzer::new(&ruby_code, "sample.rb".to_string(), parsed_code, &rules);
        let matches = analyzer.matches();
        let analysis = analyzer.analyze(&matches);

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

        let all_matches = analyzer.matches();
        let assignment_matches = filter_matches_by_kind(&all_matches, RubyMatchKind::Assignment);
        println!("Assignment matches: {}", assignment_matches.len());
        let variables = extract_all_variable_matches(&all_matches);
        println!("Variables extracted: {}", variables.len());
    }
}
