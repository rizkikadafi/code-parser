use crate::ruby::fqn::extract_ruby_fqn;
use crate::ruby::ruby_ast::RubyMatchKind;
use crate::rules::MatchInfo;
use ast_grep_core::{AstGrep, Node, StrDoc};
use ast_grep_language::SupportLang;
use std::collections::HashMap;

use crate::ruby::assignment_tracer::Fqn; // Correct import path

pub struct DefinitionMatch<'a> {
    pub match_info: &'a MatchInfo,
    pub fqn: Option<Fqn>,
    pub name_node: Option<Node<'a, StrDoc<SupportLang>>>, // Keep the name node for potential future use
}

// Manual Debug implementation
impl<'a> std::fmt::Debug for DefinitionMatch<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DefinitionMatch")
         .field("match_info", &self.match_info)
         .field("fqn", &self.fqn)
         // Skip name_node as it doesn't implement Debug
         // .field("name_node", &self.name_node)
         .finish()
    }
}

/// Finds all definition matches (class, module, method) and extracts their FQNs.
/// Optimized by pre-calculating a map from byte range to Node reference.
pub fn find_definitions<'a>(
    matches: &'a [MatchInfo],
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> Vec<DefinitionMatch<'a>> {
    let mut definition_results = Vec::new();

    // --- Optimization: Precompute Node Map ---
    // Map from byte range (start, end) to an owned Node.
    let mut node_map: HashMap<(usize, usize), Node<'a, StrDoc<SupportLang>>> = HashMap::new(); // Store owned Node
    for node in ast.root().dfs() {
        // Consider only storing nodes that can be definition names
        let kind = node.kind();
        if kind == "identifier" || kind == "constant" {
             let range = node.range();
             node_map.insert((range.start, range.end), node.clone()); // Clone the node
        }
        // Add other kinds if necessary based on rule patterns (e.g., maybe instance_variable for attrs?)
    }
    // --- End Optimization ---

    for m in matches {
        if RubyMatchKind::from_rule_id(&m.rule_id) == RubyMatchKind::Definition {
            let name_var = m
                .env
                .get("METHOD_DEF_NAME")
                .or_else(|| m.env.get("SINGLETON_METHOD_DEF_NAME"))
                .or_else(|| m.env.get("CLASS_DEF_NAME"))
                .or_else(|| m.env.get("MODULE_DEF_NAME"));

            if let Some(name_info) = name_var {
                let (start_byte, end_byte) = name_info.byte_offset;
                // --- Optimization: Use the map for O(1) lookup ---
                // Get a reference to the Node stored in the map.
                let name_node_opt = node_map.get(&(start_byte, end_byte));

                if let Some(name_node) = name_node_opt { // name_node is now &Node
                    let fqn_nodes = extract_ruby_fqn(name_node); // Pass the reference
                    let fqn = if fqn_nodes.is_empty() {
                        // Fallback to just the name if FQN extraction fails (should be rare for definitions)
                        Some(Fqn {
                            parts: vec![name_info.text.clone()],
                        })
                    } else {
                        Some(Fqn {
                            parts: fqn_nodes.iter().map(|n| n.text().to_string()).collect(),
                        })
                    };

                    definition_results.push(DefinitionMatch {
                        match_info: m,
                        fqn,
                        name_node: Some(name_node.clone()), // Clone the node if we need to store it owned
                    });
                } else {
                    // Node not found in map (Could happen if the map filtering was too strict or rule captured something unexpected)
                    // Log this potentially?
                    definition_results.push(DefinitionMatch {
                        match_info: m,
                        fqn: None,
                        name_node: None,
                    });
                }
            } else {
                // Name variable not found in env, store match without FQN/Node
                 definition_results.push(DefinitionMatch {
                    match_info: m,
                    fqn: None,
                    name_node: None,
                });
            }
        }
    }

    definition_results
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{SupportedLang, load_rules_from_yaml, parse_code};
    use crate::rules::run_rules;
    use crate::RUBY_RULES;
    use ast_grep_config::RuleConfig;
    use std::fs;

    // Helper to create the fixture directory if it doesn't exist
    fn ensure_fixture_dir() {
        if !fs::metadata("src/fixtures/ruby").is_ok() {
            fs::create_dir_all("src/fixtures/ruby").expect("Failed to create fixture directory");
        }
    }

    #[test]
    fn test_find_definitions_basic() {
        ensure_fixture_dir();
        let fixture_code = r#"
module MyModule
  class MyClass
    def initialize(name)
      @name = name
    end

    def self.class_method
      puts "Class method"
    end

    def instance_method
      puts "Instance method for #{@name}"
    end
  end

  module NestedModule
      def self.another_method; end
  end
end

def top_level_method(arg)
    puts arg
end
"#;
        let fixture_path = "src/fixtures/ruby/definitions_test_basic.rb";
        fs::write(fixture_path, fixture_code).expect("Unable to write fixture file");

        let lang = SupportedLang::Ruby;
        let rules: Vec<RuleConfig<SupportLang>> = load_rules_from_yaml(&RUBY_RULES, lang);
        let rule_refs: Vec<&RuleConfig<SupportLang>> = rules.iter().collect();
        let grep = parse_code(fixture_code, lang);
        let all_matches = run_rules(&grep, &rule_refs, Some(fixture_path));

        let definitions = find_definitions(&all_matches, &grep);

        println!("Found {} definitions:", definitions.len());
        let mut found_fqns = std::collections::HashSet::new();
        for def in &definitions {
             if let Some(fqn) = &def.fqn {
                 let fqn_str = fqn.to_string();
                 println!("  - FQN: {}, Matched: '{}'", fqn_str, def.match_info.matched.lines().next().unwrap_or("").trim());
                 found_fqns.insert(fqn_str);
             } else {
                 println!("  - FQN: None, Matched: '{}' (Rule: {})", def.match_info.matched.lines().next().unwrap_or("").trim(), def.match_info.rule_id);
             }
        }

        assert!(definitions.len() >= 6, "Expected at least 6 definitions"); // Module, Class, initialize, class_method, instance_method, nested_method, top_level

        // Check specific FQNs
        assert!(found_fqns.contains("MyModule"));
        assert!(found_fqns.contains("MyModule::MyClass"));
        assert!(found_fqns.contains("MyModule::MyClass::initialize"));
        assert!(found_fqns.contains("MyModule::MyClass::class_method")); // FQN includes class for singleton
        assert!(found_fqns.contains("MyModule::MyClass::instance_method"));
        assert!(found_fqns.contains("MyModule::NestedModule::another_method"));
        assert!(found_fqns.contains("top_level_method"));

        // Clean up fixture file
        // fs::remove_file(fixture_path).expect("Unable to remove fixture file");
    }

    #[test]
    fn test_find_definitions_sample_rb() {
        let fixture_path = "src/fixtures/ruby/sample.rb";
        let ruby_code = fs::read_to_string(fixture_path)
            .expect("Should have been able to read the sample file");

        let lang = SupportedLang::Ruby;
        let rules: Vec<RuleConfig<SupportLang>> = load_rules_from_yaml(&RUBY_RULES, lang);
        let rule_refs: Vec<&RuleConfig<SupportLang>> = rules.iter().collect();
        let grep = parse_code(&ruby_code, lang);
        let all_matches = run_rules(&grep, &rule_refs, Some(fixture_path));

        let definitions = find_definitions(&all_matches, &grep);

        println!("Found {} definitions in {}:", definitions.len(), fixture_path);
        let mut found_fqns = std::collections::HashSet::new();
        for def in &definitions {
             if let Some(fqn) = &def.fqn {
                 let fqn_str = fqn.to_string();
                 println!("  - FQN: {}, Matched: '{}'", fqn_str, def.match_info.matched.lines().next().unwrap_or("").trim());
                 found_fqns.insert(fqn_str);
             } else {
                 println!("  - FQN: None, Matched: '{}' (Rule: {})", def.match_info.matched.lines().next().unwrap_or("").trim(), def.match_info.rule_id);
             }
        }

        // Expected definitions in sample.rb
        assert!(found_fqns.contains("AuthenticationService"));
        assert!(found_fqns.contains("AuthenticationService::CredentialsChecker"));
        assert!(found_fqns.contains("AuthenticationService::CredentialsChecker::initialize"));
        assert!(found_fqns.contains("AuthenticationService::CredentialsChecker::valid_password?"));
        assert!(found_fqns.contains("AuthenticationService::authenticate"));
        assert!(found_fqns.contains("AuthenticationService::Utilities"));
        assert!(found_fqns.contains("AuthenticationService::Utilities::Audit"));
        assert!(found_fqns.contains("AuthenticationService::Utilities::Audit::log_event"));
        assert_eq!(definitions.len(), 8, "Expected exactly 8 definitions in sample.rb");
    }

    #[test]
    fn test_find_definitions_monolith_sample_1_rb() {
        let fixture_path = "src/fixtures/ruby/monolith_sample_1.rb";
        let ruby_code = fs::read_to_string(fixture_path)
            .expect("Should have been able to read the monolith_sample_1 file");

        let lang = SupportedLang::Ruby;
        let rules: Vec<RuleConfig<SupportLang>> = load_rules_from_yaml(&RUBY_RULES, lang);
        let rule_refs: Vec<&RuleConfig<SupportLang>> = rules.iter().collect();
        let grep = parse_code(&ruby_code, lang);
        let all_matches = run_rules(&grep, &rule_refs, Some(fixture_path));

        let definitions = find_definitions(&all_matches, &grep);

        println!("Found {} definitions in {}:", definitions.len(), fixture_path);
        let mut found_fqns = std::collections::HashSet::new();
        for def in &definitions {
             if let Some(fqn) = &def.fqn {
                 let fqn_str = fqn.to_string();
                 println!("  - FQN: {}, Matched: '{}'", fqn_str, def.match_info.matched.lines().next().unwrap_or("").trim());
                 found_fqns.insert(fqn_str);
             } else {
                 println!("  - FQN: None, Matched: '{}' (Rule: {})", def.match_info.matched.lines().next().unwrap_or("").trim(), def.match_info.rule_id);
             }
        }

        // Expected definitions in monolith_sample_1.rb
        assert!(found_fqns.contains("JwtController"));
        assert!(found_fqns.contains("JwtController::auth"));
        assert!(found_fqns.contains("JwtController::log_authentication_failed"));
        assert!(found_fqns.contains("JwtController::auth_user"));
        assert!(found_fqns.contains("JwtController::authenticate_project_or_user"));
        assert!(found_fqns.contains("JwtController::bypass_admin_mode!"));
        // Note: The rule might not pick up `auth_params` etc. if they aren't standard method defs
        // Add more specific checks as needed based on rule capabilities
        assert_eq!(definitions.len(), 10, "Expected exactly 10 definitions in monolith_sample_1.rb");

    }

} 