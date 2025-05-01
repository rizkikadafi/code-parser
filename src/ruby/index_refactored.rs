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
struct DefinitionInfo {
    fqn: String,
}

struct ReferenceInfo {
    fqn: String,
}

struct AnalysisResult {
    definitions: Vec<DefinitionInfo>,
    references: Vec<ReferenceInfo>,
}

pub struct RubyAnalyzer {
    // Original Source Code
    code: String,
    // file path
    file_path: String,
    // AstGrep instance
    ast: AstGrep<StrDoc<SupportLang>>,
    // Store loaded rules (can be shared)
    rules: &'static Vec<RuleConfig<SupportLang>>,
}

impl RubyAnalyzer {
    /// Creates a new analyzer by parsing the code.
    pub fn new(
        code: String,
        file_path: String,
        ast: AstGrep<StrDoc<SupportLang>>,
        rules: &'static Vec<RuleConfig<SupportLang>>,
    ) -> Result<Self, TSParseError> {
        Ok(Self {
            code,
            file_path,
            ast,
            rules,
        })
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
        
        AnalysisResult {
            definitions: vec![],
            references: vec![],
        }
    }
    

}
