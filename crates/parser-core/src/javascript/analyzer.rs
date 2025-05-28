// In lib.rs or a new analyzer.rs

use ast_grep_config::RuleConfig;
use ast_grep_core::{AstGrep, StrDoc};
use ast_grep_language::SupportLang;
use std::sync::Arc;

use crate::rules::{run_rules, MatchInfo};

use super::definitions::find_definitions;
use super::indexing::{build_fqn_and_node_indices, NodeIndex};
// use super::references::compute_references::find_references;

pub struct DefinitionInfo {
    pub fqn: String,
    pub match_info: MatchInfo,
}

pub struct ReferenceInfo {
    pub fqn: String,
    pub match_info: MatchInfo,
    pub origin_fqn: Option<String>,
}

pub struct AnalysisResult {
    pub definitions: Vec<DefinitionInfo>,
    pub references: Vec<ReferenceInfo>,
}

pub struct Fqn {
    pub parts: Arc<Vec<String>>,
}

impl Fqn {
    /// Returns the FQN as a string, joined by '::'.
    pub fn to_string(&self) -> String {
        self.parts.join("::")
    }
}

pub struct JavaScriptAnalyzer<'a> {
    // Original Source Code
    code: &'a str,
    // file path
    file_path: String,
    // AstGrep instance
    ast: AstGrep<StrDoc<SupportLang>>,
    // Store loaded rules (can be shared)
    rules: &'static Vec<RuleConfig<SupportLang>>,
}

impl<'a> JavaScriptAnalyzer<'a> {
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
        run_rules(&self.ast, &rule_refs, Some(&self.file_path))
    }

    /// Returns the full analysis results (definitions and references) (computed lazily).
    pub fn analyze(&self, matches: &Vec<MatchInfo>) -> AnalysisResult {
        self.compute_analysis(matches)
    }

    // --- Internal Computation Logic ---

    /// Computes the full AnalysisResult. This is where the core logic resides.
    fn compute_analysis(&self, matches: &Vec<MatchInfo>) -> AnalysisResult {
        let (node_fqn_map, node_index_map) = build_fqn_and_node_indices(&self.ast);
        let node_index = NodeIndex::new_ref(&node_index_map);
        let definitions = find_definitions(matches, &node_fqn_map, &node_index);
        // let references = find_references(matches, &self.ast, &node_index, 10);
        let references = Vec::new();

        let definitions = definitions
            .iter()
            .map(|d| DefinitionInfo {
                fqn: d.fqn.as_ref().map_or("".to_string(), |fqn| fqn.to_string()),
                match_info: d.match_info.clone(),
            })
            .collect();
        // let references = references
        //     .iter()
        //     .map(|r| ReferenceInfo {
        //         fqn: r
        //             .origin_fqn
        //             .as_ref()
        //             .map_or("".to_string(), |fqn| fqn.to_string()),
        //         match_info: r.match_info.clone(),
        //         origin_fqn: r.origin_fqn.as_ref().map(|fqn| fqn.to_string()),
        //     })
        //     .collect();

        AnalysisResult {
            definitions,
            references,
        }
    }
}
