use std::collections::BTreeMap;

use ast_grep_config::{CombinedScan, RuleConfig};
use ast_grep_core::{
    AstGrep, StrDoc,
    meta_var::{MetaVarEnv, MetaVariable},
};
use ast_grep_language::SupportLang;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Clone)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Serialize, Clone)]
pub struct Range {
    pub start: Position,
    pub end: Position,
    pub byte_offset: (usize, usize),
}

#[derive(Debug, Serialize, Clone)]
pub struct MatchInfo {
    pub rule_id: String,
    pub range: Range,
    pub matched: String,
    pub file: Option<String>,
    pub language: Option<String>,
    pub env: BTreeMap<String, EnvNode>,
}

pub fn run_rules(
    grep: &AstGrep<StrDoc<SupportLang>>,
    rules: &[&RuleConfig<SupportLang>],
    file: Option<&str>,
) -> Vec<MatchInfo> {
    let mut results = Vec::new();
    let combined = CombinedScan::new(rules.to_vec());
    let scan_result = combined.scan(grep, false);
    for (rule, matches) in scan_result.matches {
        for m in matches {
            let range = m.range();
            let start_pos = m.start_pos();
            let end_pos = m.end_pos();
            let node = m.get_node();
            let env = env_to_map(&m.get_env());
            results.push(MatchInfo {
                env,
                rule_id: rule.id.clone(),
                range: Range {
                    start: Position {
                        line: start_pos.line(),
                        column: start_pos.column(&node),
                    },
                    end: Position {
                        line: end_pos.line(),
                        column: end_pos.column(&node),
                    },
                    byte_offset: (range.start, range.end),
                },
                matched: m.text().to_string(),
                file: file.map(|f| f.to_string()),
                language: Some(format!("{:?}", m.lang())),
            });
        }
    }
    results
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct EnvNode {
    pub text: String,
    pub range: (usize, usize, usize, usize),
    pub byte_offset: (usize, usize),
}

// This function is used to extract the matched variables from the AST and return a map of the variable name to the node.
fn env_to_map(env: &MetaVarEnv<StrDoc<SupportLang>>) -> BTreeMap<String, EnvNode> {
    let mut map = BTreeMap::new();
    for id in env.get_matched_variables() {
        match id {
            MetaVariable::Capture(name, _) => {
                if let Some(node) = env.get_match(&name) {
                    let node_range = node.range();
                    let range = (
                        node.start_pos().line(),
                        node.start_pos().column(&node),
                        node.end_pos().line(),
                        node.end_pos().column(&node),
                    );
                    map.insert(
                        name.clone(),
                        EnvNode {
                            text: node.text().to_string(),
                            range,
                            byte_offset: (node_range.start, node_range.end),
                        },
                    );
                } else if let Some(bytes) = env.get_transformed(&name) {
                    let node = EnvNode {
                        text: bytes.iter().map(|b| *b as char).collect(),
                        range: (0, 0, 0, 0),
                        byte_offset: (0, 0),
                    };
                    map.insert(name.clone(), node);
                }
            }
            MetaVariable::MultiCapture(name) => {
                let nodes = env.get_multiple_matches(&name);
                let (Some(first), Some(last)) = (nodes.first(), nodes.last()) else {
                    continue;
                };
                let start = first.start_pos();
                let end = last.end_pos();
                let start_byte = first.range().start;
                let end_byte = last.range().end;

                let text = nodes.iter().map(|n| n.text()).collect();
                let node = EnvNode {
                    text,
                    range: (
                        start.line(),
                        start.column(first),
                        end.line(),
                        end.column(last),
                    ),
                    byte_offset: (start_byte, end_byte),
                };
                map.insert(name.clone(), node);
            }
            // ignore anonymous
            _ => continue,
        }
    }
    map
}
