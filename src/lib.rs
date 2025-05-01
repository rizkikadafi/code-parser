#![deny(clippy::pedantic)]
#![deny(clippy::implicit_return)]
use crate::ruby::definitions::DefinitionMatch;
use crate::ruby::indexing::{ByteRange, NodeIndex};
use crate::ruby::references::compute_references::ReferenceMatch;
use crate::ruby::references::compute_references::find_references;
use crate::ruby::ruby_ast::RULES_CONFIG;
use crate::ruby::ruby_ast::RubyMatchKind;
use ast_grep_config::RuleConfig;
use ast_grep_core::{AstGrep, Node, StrDoc};
use ast_grep_language::SupportLang;
use once_cell::sync::Lazy;
use once_cell::sync::OnceCell;
use parser::{SupportedLang, load_rules_from_yaml, parse_code};
use ruby::definitions::find_definitions;
use rules::{MatchInfo, run_rules};
use std::collections::HashMap;

pub mod parser;
pub mod ruby;
pub mod rules;
pub mod utils;
type StaticNodeMap = HashMap<ByteRange, Node<'static, StrDoc<SupportLang>>>;
type StaticDefVec = Vec<DefinitionMatch<'static>>;

pub fn extract_all_variable_matches(matches: &[MatchInfo]) -> Vec<(String, String)> {
    let mut vars = Vec::new();
    for m in matches {
        for (var, env_node) in &m.env {
            vars.push((var.clone(), env_node.text.clone()));
        }
    }
    vars
}

pub fn filter_matches_by_kind<'a>(
    matches: &'a [MatchInfo],
    kind: RubyMatchKind,
) -> Vec<&'a MatchInfo> {
    matches
        .iter()
        .filter(|m| RubyMatchKind::from_rule_id(&m.rule_id) == kind)
        .collect()
}



// #[cfg(test)]
// mod tests {
//     use std::fs;
//     use std::collections::HashMap;

//     use super::*;
//     use crate::ruby::index::NodeIndex;

//     #[test]
//     fn it_works() {
//         let ruby_code = fs::read_to_string("src/fixtures/ruby/sample.rb").unwrap();
//         let analysis = RubyAnalysisResult::analyze(&ruby_code, SupportedLang::Ruby);

//         let definitions = analysis.get_definitions();
//         let node_index = analysis.get_node_index();
//         let references = analysis.get_references(&node_index, 10);

//         assert!(!definitions.is_empty(), "Should find definitions");
//         assert!(!references.is_empty(), "Should find references");

//         println!("Found {} definitions", definitions.len());
//         println!("Found {} references", references.len());

//         let auth_def = definitions.iter().find(|d| d.fqn.as_ref().map_or(false, |f| f.to_string() == "AuthenticationService"));
//         assert!(auth_def.is_some(), "Should find AuthenticationService definition");

//         let checker_ref = references.iter().find(|r| r.match_info.matched.contains("checker.valid_password?"));
//         assert!(checker_ref.is_some(), "Should find checker.valid_password? reference");
//         assert_eq!(checker_ref.unwrap().origin_fqn.as_ref().unwrap().to_string(), "CredentialsChecker::new::valid_password?");

//         let all_matches = analysis.matches();
//         let assignment_matches = filter_matches_by_kind(all_matches, RubyMatchKind::Assignment);
//         println!("Assignment matches: {}", assignment_matches.len());
//         let variables = extract_all_variable_matches(all_matches);
//         println!("Variables extracted: {}", variables.len());
//     }
// }
