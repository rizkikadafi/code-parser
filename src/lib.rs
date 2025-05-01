use ast_grep_config::RuleConfig;
use ast_grep_core::{AstGrep, Node, StrDoc};
use ast_grep_language::SupportLang;
use once_cell::sync::Lazy;
use once_cell::sync::OnceCell;
use parser::{load_rules_from_yaml, parse_code, SupportedLang};
use rules::{run_rules, MatchInfo};
use crate::ruby::assignment_tracer::Fqn;
use crate::ruby::definitions::{find_definitions_and_build_index, DefinitionMatch};
use crate::ruby::index::{ByteRange, NodeIndex};
use crate::ruby::references::{find_references, ReferenceMatch};
use crate::ruby::ruby_ast::RubyMatchKind;
use std::collections::HashMap;

pub mod parser;
pub mod ruby;
pub mod rules;

pub const ASSIGNMENT_YAML: &str = include_str!("./ruby/rules/assignment.yaml");
pub const DEFINITIONS_YAML: &str = include_str!("./ruby/rules/definitions.yaml");
pub const REFERENCES_YAML: &str = include_str!("./ruby/rules/references.yaml");

pub static RUBY_RULES: Lazy<String> = Lazy::new(|| {
    format!(
        "{}\n---\n{}\n---\n{}",
        ASSIGNMENT_YAML,
        DEFINITIONS_YAML,
        REFERENCES_YAML
    )
});

type StaticNodeMap = HashMap<ByteRange, Node<'static, StrDoc<SupportLang>>>;
type StaticDefVec = Vec<DefinitionMatch<'static>>;

pub struct RubyAnalysisResult {
    ast: AstGrep<StrDoc<SupportLang>>,
    matches: Vec<MatchInfo>,
    cached_defs_and_index: OnceCell<(StaticDefVec, StaticNodeMap)>,
}

impl RubyAnalysisResult {
    pub fn analyze(code: &str, lang: SupportedLang) -> Self {
        let rules = load_rules_from_yaml(&RUBY_RULES, lang);
        let rule_refs: Vec<&RuleConfig<SupportLang>> = rules.iter().collect();
        let ast = parse_code(code, lang);
        let matches = run_rules(&ast, &rule_refs, None);
        Self {
            ast,
            matches,
            cached_defs_and_index: OnceCell::new(),
        }
    }

    fn compute_defs_and_index(&self) -> (StaticDefVec, StaticNodeMap) {
        let (definitions, node_index_map) = find_definitions_and_build_index(&self.matches, &self.ast);
        unsafe {
            let static_defs = std::mem::transmute::<Vec<DefinitionMatch<'_>>, StaticDefVec>(definitions);
            let static_map = std::mem::transmute::<HashMap<ByteRange, Node<'_, _>>, StaticNodeMap>(node_index_map);
            (static_defs, static_map)
        }
    }

    fn get_cached_data(&self) -> &(StaticDefVec, StaticNodeMap) {
        self.cached_defs_and_index.get_or_init(|| self.compute_defs_and_index())
    }

    pub fn get_definitions<'s>(&'s self) -> &[DefinitionMatch<'s>] {
        let (defs, _map) = self.get_cached_data();
        let slice_ref: &[DefinitionMatch<'static>] = defs.as_slice();
        unsafe { std::mem::transmute::<&[DefinitionMatch<'static>], &[DefinitionMatch<'s>]>(slice_ref) }
    }

    pub fn get_node_index<'s>(&'s self) -> NodeIndex<'s> {
        let (_defs, map) = self.get_cached_data();
        let map_ref = unsafe { std::mem::transmute::<&StaticNodeMap, &HashMap<ByteRange, Node<'s, _>>> (map) };
        NodeIndex::new_ref(map_ref)
    }

    pub fn get_references<'s>(
        &'s self,
        node_index: &NodeIndex<'s>,
        max_depth: usize,
    ) -> Vec<ReferenceMatch<'s>> {
        let refs = find_references(&self.matches, &self.ast, node_index, max_depth);
        unsafe {
            std::mem::transmute::<Vec<ReferenceMatch<'_>>, Vec<ReferenceMatch<'s>>>(refs)
        }
    }

    pub fn matches(&self) -> &[MatchInfo] {
        &self.matches
    }
    pub fn ast(&self) -> &AstGrep<StrDoc<SupportLang>> {
        &self.ast
    }
}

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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::collections::HashMap;

    use super::*;
    use crate::ruby::index::NodeIndex;

    #[test]
    fn it_works() {
        let ruby_code = fs::read_to_string("src/fixtures/ruby/sample.rb").unwrap();
        let analysis = RubyAnalysisResult::analyze(&ruby_code, SupportedLang::Ruby);

        let definitions = analysis.get_definitions();
        let node_index = analysis.get_node_index();
        let references = analysis.get_references(&node_index, 10);

        assert!(!definitions.is_empty(), "Should find definitions");
        assert!(!references.is_empty(), "Should find references");

        println!("Found {} definitions", definitions.len());
        println!("Found {} references", references.len());

        let auth_def = definitions.iter().find(|d| d.fqn.as_ref().map_or(false, |f| f.to_string() == "AuthenticationService"));
        assert!(auth_def.is_some(), "Should find AuthenticationService definition");

        let checker_ref = references.iter().find(|r| r.match_info.matched.contains("checker.valid_password?"));
        assert!(checker_ref.is_some(), "Should find checker.valid_password? reference");
        assert_eq!(checker_ref.unwrap().origin_fqn.as_ref().unwrap().to_string(), "CredentialsChecker::new::valid_password?");

        let all_matches = analysis.matches();
        let assignment_matches = filter_matches_by_kind(all_matches, RubyMatchKind::Assignment);
        println!("Assignment matches: {}", assignment_matches.len());
        let variables = extract_all_variable_matches(all_matches);
        println!("Variables extracted: {}", variables.len());
    }
}
