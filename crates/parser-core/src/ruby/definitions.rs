use crate::ruby::ruby_ast::RubyMatchKind;
use crate::rules::MatchInfo;
use ast_grep_core::{Node, StrDoc};
use ast_grep_language::SupportLang;
use std::collections::HashMap;
use std::sync::Arc;

// Import ByteRange type alias
use crate::ruby::indexing::ByteRange;
use crate::ruby::references::assignment_tracer::Fqn;

// Import NodeIndex for use in the public function return type and tests
use crate::ruby::indexing::NodeIndex;

pub struct DefinitionMatch<'a> {
    pub match_info: &'a MatchInfo,
    pub fqn: Option<Fqn>,
    pub name_node: Option<Node<'a, StrDoc<SupportLang>>>,
}

/// Finds definition matches using precomputed FQN and NodeIndex maps.
pub fn find_definitions<'a>(
    matches: &'a [MatchInfo],
    node_fqn_map: &'a HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    node_index: &'a NodeIndex<'a>, // Accept NodeIndex struct
) -> Vec<DefinitionMatch<'a>> {
    let mut definition_results = Vec::new();

    // Process matches to create DefinitionMatch results using the precomputed FQN map
    for m in matches {
        // We still need to check the rule ID to know *if* it's a definition match
        if RubyMatchKind::from_rule_id(&m.rule_id) == RubyMatchKind::Definition {
            // Find the variable holding the name in the match environment
            let name_var = m
                .env
                .get("METHOD_DEF_NAME")
                .or_else(|| m.env.get("SINGLETON_METHOD_DEF_NAME"))
                .or_else(|| m.env.get("CLASS_DEF_NAME"))
                .or_else(|| m.env.get("MODULE_DEF_NAME"));

            if let Some(name_info) = name_var {
                let byte_range = name_info.byte_offset; // (start, end) tuple

                // --- Use the FQN map for lookup ---
                if let Some((name_node, fqn_parts_arc)) = node_fqn_map.get(&byte_range) {
                    let fqn = Some(Fqn {
                        parts: Arc::clone(fqn_parts_arc),
                    }); // Clone Arc

                    definition_results.push(DefinitionMatch {
                        match_info: m,
                        fqn,
                        name_node: Some(name_node.clone()),
                    });
                } else {
                    println!(
                        "WARN: FQN not found in map for definition match at range {:?}",
                        byte_range
                    );
                    // Try getting node from the passed NodeIndex struct
                    let node_from_index = node_index.get(byte_range);
                    definition_results.push(DefinitionMatch {
                        match_info: m,
                        fqn: None,
                        name_node: node_from_index,
                    });
                }
            } else {
                // This case might indicate a definition rule matched but didn't capture the name correctly.
                println!(
                    "WARN: Definition rule '{}' matched but no name variable found.",
                    m.rule_id
                );
                definition_results.push(DefinitionMatch {
                    match_info: m,
                    fqn: None,
                    name_node: None, // Cannot determine name node
                });
            }
        }
    }

    definition_results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{parse_code, SupportedLang};
    use crate::ruby::indexing::build_fqn_and_node_indices;
    use crate::ruby::ruby_ast::RULES_CONFIG;
    use crate::rules::run_rules;
    use ast_grep_config::RuleConfig;
    use ast_grep_core::AstGrep;
    use std::collections::HashSet;
    use std::fs;
    // Import NodeIndex for the test helper

    // Helper to create the fixture directory if it doesn't exist
    fn ensure_fixture_dir() {
        if !fs::metadata("src/fixtures/ruby").is_ok() {
            fs::create_dir_all("src/fixtures/ruby").expect("Failed to create fixture directory");
        }
    }

    // Helper to run analysis for tests
    // Returns owned data derived from a leaked AST ('static lifetime)
    fn run_test_analysis(
        fixture_code: &str,
        fixture_path: &str,
    ) -> (
        Vec<MatchInfo>, // Contains Node<'static> implicitly
        HashMap<ByteRange, (Node<'static, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
        HashMap<ByteRange, Node<'static, StrDoc<SupportLang>>>,
    ) {
        let lang = SupportedLang::Ruby;
        let rules: &'static Vec<RuleConfig<SupportLang>> = &*RULES_CONFIG;
        let rule_refs: Vec<&RuleConfig<SupportLang>> = rules.iter().collect();
        let grep = parse_code(fixture_code, lang);
        let leaked_grep: &'static AstGrep<StrDoc<SupportLang>> = Box::leak(Box::new(grep));

        // 1. Build indices first using the leaked grep ('static nodes)
        let (node_fqn_map, node_index_map) = build_fqn_and_node_indices(leaked_grep);

        // 2. Run rules using the leaked grep ('static matches)
        let all_matches = run_rules(leaked_grep, &rule_refs, Some(fixture_path));

        // Log the keys found in the map before returning (optional debug)
        // let mut sorted_keys: Vec<_> = node_index_map.keys().collect();
        // sorted_keys.sort();
        // println!("NodeIndex Map Keys (Sorted): {:?}", sorted_keys);

        // Return the owned maps and matches
        (all_matches, node_fqn_map, node_index_map)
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

        // Use the helper to get owned data
        let (all_matches, node_fqn_map, node_index_map) =
            run_test_analysis(fixture_code, fixture_path);

        // Leak the owned data to get 'static references
        let leaked_matches: &'static Vec<MatchInfo> = Box::leak(Box::new(all_matches));
        let leaked_fqn_map: &'static HashMap<_, _> = Box::leak(Box::new(node_fqn_map));
        let leaked_node_index_map: &'static HashMap<_, _> = Box::leak(Box::new(node_index_map));

        // Create NodeIndex struct from the leaked map
        let node_index = crate::ruby::indexing::NodeIndex::new_ref(leaked_node_index_map);

        // Call the modified find_definitions function
        let definitions = find_definitions(leaked_matches, leaked_fqn_map, &node_index);

        // --- Assertions about node_index (now using the locally created one) ---
        assert!(
            node_index.get((8, 16)).is_some(),
            "NodeIndex should contain MyModule range (8, 16)"
        );
        assert!(
            node_index.get((25, 32)).is_some(),
            "NodeIndex should contain MyClass range (25, 32)"
        );
        assert!(
            node_index.get((41, 51)).is_some(),
            "NodeIndex should contain initialize range (41, 51)"
        );
        // Add check for the method name node itself within initialize
        // Assuming initialize name node range is (41, 51) based on prior log/structure
        let init_name_node = node_index.get((41, 51));
        assert!(
            init_name_node.is_some(),
            "NodeIndex should contain the node for 'initialize' name"
        );
        if let Some(node) = init_name_node {
            assert_eq!(
                node.text(),
                "initialize",
                "Text of node at (41, 51) should be 'initialize'"
            );
            assert!(
                node.kind() == "identifier" || node.kind() == "method_name",
                "Kind should be identifier or method_name"
            );
        }
        assert!(
            node_index.get((265, 279)).is_some(),
            "NodeIndex should contain another_method range (265, 279)"
        );
        let module_node = node_index.get((8, 16)).unwrap();
        assert_eq!(module_node.text(), "MyModule");
        // --- End assertions about node_index ---

        let mut found_fqns = std::collections::HashSet::new();
        for def in &definitions {
            if let Some(fqn) = &def.fqn {
                let fqn_str = fqn.to_string();
                println!(
                    "  - FQN: {}, Matched: '{}'",
                    fqn_str,
                    def.match_info.matched.lines().next().unwrap_or("").trim()
                );
                found_fqns.insert(fqn_str);
            } else {
                println!(
                    "  - FQN: None, Matched: '{}' (Rule: {})",
                    def.match_info.matched.lines().next().unwrap_or("").trim(),
                    def.match_info.rule_id
                );
            }
        }

        let expected_fqns: HashSet<String> = [
            "MyModule",
            "MyModule::MyClass",
            "MyModule::MyClass::initialize",
            // For singleton methods defined with `def self.method_name` or `def ClassName.method_name`
            // within a scope, the FQN should ideally reflect that.
            // If the receiver is `self`, it belongs to the current scope.
            // If the receiver is explicit (e.g., `def MyClass.class_method`), include it.
            // Our current logic adds the *lexical* scope first, then the receiver if not `self`, then the method.
            "MyModule::MyClass::class_method", // Expecting lexical scope + method for `def self.class_method`
            "MyModule::MyClass::instance_method",
            "MyModule::NestedModule",
            "MyModule::NestedModule::another_method", // Expecting lexical scope + method for `def self.another_method`
            "top_level_method",                       // Top level methods have no scope prefix
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();

        for expected in expected_fqns.iter() {
            assert!(found_fqns.contains(expected), "Missing FQN: {}", expected);
        }
        for found in found_fqns.iter() {
            assert!(
                expected_fqns.contains(found),
                "Unexpected FQN found: {}",
                found
            );
        }

        assert_eq!(
            found_fqns.len(),
            expected_fqns.len(),
            "Mismatch between found ({}) and expected ({}) FQN counts",
            found_fqns.len(),
            expected_fqns.len()
        );

        // fs::remove_file(fixture_path).expect("Unable to remove fixture file");
    }

    #[test]
    fn test_find_definitions_sample_rb() {
        let fixture_path = "src/fixtures/ruby/sample.rb";
        let ruby_code = fs::read_to_string(fixture_path)
            .expect("Should have been able to read the sample file");

        // Use the helper to get owned data
        let (all_matches, node_fqn_map, node_index_map) =
            run_test_analysis(&ruby_code, fixture_path);

        // Leak the owned data to get 'static references
        let leaked_matches: &'static Vec<MatchInfo> = Box::leak(Box::new(all_matches));
        let leaked_fqn_map: &'static HashMap<_, _> = Box::leak(Box::new(node_fqn_map));
        let leaked_node_index_map: &'static HashMap<_, _> = Box::leak(Box::new(node_index_map));

        // Create NodeIndex struct from the leaked map
        let node_index = crate::ruby::indexing::NodeIndex::new_ref(leaked_node_index_map);

        // Call find_definitions
        let definitions = find_definitions(leaked_matches, leaked_fqn_map, &node_index);

        println!(
            "Found {} definitions in {}:",
            definitions.len(),
            fixture_path
        );
        let mut found_fqns = std::collections::HashSet::new();
        for def in &definitions {
            if let Some(fqn) = &def.fqn {
                let fqn_str = fqn.to_string();
                println!(
                    "  - FQN: {}, Matched: '{}'",
                    fqn_str,
                    def.match_info.matched.lines().next().unwrap_or("").trim()
                );
                found_fqns.insert(fqn_str);
            } else {
                println!(
                    "  - FQN: None, Matched: '{}' (Rule: {})",
                    def.match_info.matched.lines().next().unwrap_or("").trim(),
                    def.match_info.rule_id
                );
            }
        }

        let expected_fqns: HashSet<String> = [
            "AuthenticationService",
            "AuthenticationService::CredentialsChecker",
            "AuthenticationService::CredentialsChecker::initialize",
            "AuthenticationService::CredentialsChecker::valid_password?",
            // Singleton method `def self.authenticate` within `AuthenticationService`
            "AuthenticationService::authenticate",
            "AuthenticationService::Utilities",
            "AuthenticationService::Utilities::Audit",
            // Singleton method `def self.log_event` within `Audit`
            "AuthenticationService::Utilities::Audit::log_event",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();

        for expected in expected_fqns.iter() {
            assert!(found_fqns.contains(expected), "Missing FQN: {}", expected);
        }
        for found in found_fqns.iter() {
            assert!(
                expected_fqns.contains(found),
                "Unexpected FQN found in sample.rb: {}",
                found
            );
        }
        assert_eq!(
            found_fqns.len(),
            expected_fqns.len(),
            "Mismatch between found ({}) and expected ({}) FQN counts in sample.rb",
            found_fqns.len(),
            expected_fqns.len()
        );
    }

    #[test]
    fn test_find_definitions_monolith_sample_1_rb() {
        let fixture_path = "src/fixtures/ruby/monolith_sample_1.rb";
        let ruby_code = fs::read_to_string(fixture_path)
            .expect("Should have been able to read the monolith_sample_1 file");

        // Use the helper to get owned data
        let (all_matches, node_fqn_map, node_index_map) =
            run_test_analysis(&ruby_code, fixture_path);

        // Leak the owned data to get 'static references
        let leaked_matches: &'static Vec<MatchInfo> = Box::leak(Box::new(all_matches));
        let leaked_fqn_map: &'static HashMap<_, _> = Box::leak(Box::new(node_fqn_map));
        let leaked_node_index_map: &'static HashMap<_, _> = Box::leak(Box::new(node_index_map));

        // Create NodeIndex struct from the leaked map
        let node_index = crate::ruby::indexing::NodeIndex::new_ref(leaked_node_index_map);

        // Call find_definitions
        let definitions = find_definitions(leaked_matches, leaked_fqn_map, &node_index);

        println!(
            "Found {} definitions in {}:",
            definitions.len(),
            fixture_path
        );
        let mut found_fqns = std::collections::HashSet::new();
        for def in &definitions {
            if let Some(fqn) = &def.fqn {
                let fqn_str = fqn.to_string();
                println!(
                    "  - FQN: {}, Matched: '{}'",
                    fqn_str,
                    def.match_info.matched.lines().next().unwrap_or("").trim()
                );
                found_fqns.insert(fqn_str);
            } else {
                println!(
                    "  - FQN: None, Matched: '{}' (Rule: {})",
                    def.match_info.matched.lines().next().unwrap_or("").trim(),
                    def.match_info.rule_id
                );
            }
        }

        // Expected definitions in monolith_sample_1.rb
        // Note: `private`/`protected` are keywords, not definition names.
        // `attr_reader`, `delegate` etc. aren't standard defs captured by our rules yet.
        let expected_fqns: HashSet<String> = [
            "JwtController",
            "JwtController::auth",
            "JwtController::authenticate_project_or_user", // No `private` in FQN
            "JwtController::log_authentication_failed",    // No `private` in FQN
            "JwtController::render_access_denied",         // Implicitly private due to position
            "JwtController::auth_params",                  // Implicitly private
            "JwtController::additional_params",            // Implicitly private
            "JwtController::scopes_param",                 // Implicitly private
            "JwtController::auth_user",                    // Implicitly private
            "JwtController::bypass_admin_mode!",           // Implicitly private (block arg `&`)
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();

        for expected in expected_fqns.iter() {
            assert!(found_fqns.contains(expected), "Missing FQN: {}", expected);
        }
        for found in found_fqns.iter() {
            assert!(
                expected_fqns.contains(found),
                "Unexpected FQN found in monolith_sample_1.rb: {}",
                found
            );
        }
        assert_eq!(
            found_fqns.len(),
            expected_fqns.len(),
            "Mismatch between found ({}) and expected ({}) FQN counts in monolith_sample_1.rb",
            found_fqns.len(),
            expected_fqns.len()
        );
    }
}
