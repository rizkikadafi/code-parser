use rules::MatchInfo;

pub mod parser;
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


#[cfg(test)]
mod tests {
    use std::fs;

    use crate::parser::SupportedLang;

    use super::*;

}
