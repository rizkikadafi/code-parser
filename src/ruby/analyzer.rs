// In lib.rs or a new analyzer.rs

use ast_grep_config::RuleConfig;
use ast_grep_core::source::TSParseError;
use ast_grep_core::{AstGrep, Node, StrDoc};
use ast_grep_language::SupportLang;
use once_cell::sync::OnceCell;
use std::collections::HashMap;
use std::sync::Arc;

use crate::parser::{SupportedLang, load_rules_from_yaml};
use crate::ruby::ruby_ast::RULES_CONFIG;
use crate::rules::{MatchInfo, run_rules};

use super::definitions::{self, find_definitions};
use super::indexing::{NodeIndex, build_fqn_and_node_indices};
use super::references::assignment_tracer::build_assignment_map;
use super::references::compute_references::find_references;

pub struct DefinitionInfo {
    pub fqn: String,
    pub match_info: MatchInfo,
}

pub struct ReferenceInfo {
    pub fqn: String,
    pub match_info: MatchInfo,
}

pub struct AnalysisResult {
    pub definitions: Vec<DefinitionInfo>,
    pub references: Vec<ReferenceInfo>,
}

pub struct RubyAnalyzer<'a> {
    // Original Source Code
    code: &'a str,
    // file path
    file_path: String,
    // AstGrep instance
    ast: AstGrep<StrDoc<SupportLang>>,
    // Store loaded rules (can be shared)
    rules: &'static Vec<RuleConfig<SupportLang>>,
}

impl<'a> RubyAnalyzer<'a> {
    /// Creates a new analyzer by parsing the code.
    pub fn new(
        code: &'a str,
        file_path: String,
        ast: AstGrep<StrDoc<SupportLang>>,
        rules: &'static Vec<RuleConfig<SupportLang>>,
    ) -> Self {
        Self {
            code,
            file_path,
            ast,
            rules,
        }
    }

    /// Provides access to the underlying AstGrep instance.
    pub fn ast(&self) -> &AstGrep<StrDoc<SupportLang>> {
        &self.ast
    }

    /// Returns the raw ast-grep matches found by running the rules
    pub fn matches(&self) -> Vec<MatchInfo> {
        let rule_refs: Vec<&RuleConfig<SupportLang>> = self.rules.iter().collect();
        return run_rules(&self.ast, &rule_refs, Some(&self.file_path));
    }

    /// Returns the full analysis results (definitions and references) (computed lazily).
    pub fn analyze(&self, matches: &Vec<MatchInfo>) -> AnalysisResult {
        return self.compute_analysis(matches);
    }

    // --- Internal Computation Logic ---

    /// Computes the full AnalysisResult. This is where the core logic resides.
    fn compute_analysis(&self, matches: &Vec<MatchInfo>) -> AnalysisResult {
        let (node_fqn_map, node_index_map) = build_fqn_and_node_indices(&self.ast);
        let node_index = NodeIndex::new_ref(&node_index_map);
        let definitions = find_definitions(&matches, &node_fqn_map, &node_index);
        let references = find_references(&matches, &self.ast, &node_index, 10);

        let definitions = definitions
            .iter()
            .map(|d| DefinitionInfo {
                fqn: d.fqn.as_ref().map_or("".to_string(), |fqn| fqn.to_string()),
                match_info: d.match_info.clone(),
            })
            .collect();
        let references = references
            .iter()
            .map(|r| ReferenceInfo {
                fqn: r
                    .origin_fqn
                    .as_ref()
                    .map_or("".to_string(), |fqn| fqn.to_string()),
                match_info: r.match_info.clone(),
            })
            .collect();

        AnalysisResult {
            definitions,
            references,
        }
    }
}
