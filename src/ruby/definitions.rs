use crate::ruby::fqn::extract_ruby_fqn;
use crate::ruby::ruby_ast::RubyMatchKind;
use crate::rules::MatchInfo;
use ast_grep_core::{AstGrep, Node, StrDoc};
use ast_grep_language::SupportLang;
use std::collections::HashMap;
use std::sync::Arc;

// Import ByteRange type alias
use crate::ruby::index::ByteRange;
use crate::ruby::assignment_tracer::Fqn;

pub struct DefinitionMatch<'a> {
    pub match_info: &'a MatchInfo,
    pub fqn: Option<Fqn>,
    pub name_node: Option<Node<'a, StrDoc<SupportLang>>>,
}

/// Helper function for recursive DFS to compute FQNs and populate NodeIndex map.
/// Correctly handles scope push/pop and uses Arc for FQN parts.
fn compute_fqns_and_index_recursive<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut Vec<String>, // Mutable scope stack
    // Map: (start_byte, end_byte) -> (Cloned Node, Arc<Vec<String>>) for FQNs
    node_fqn_map: &mut HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    // Map: (start_byte, end_byte) -> Cloned Node for NodeIndex
    node_index_map: &mut HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    let node_range = (node.range().start, node.range().end);
    // General node indexing log (can be noisy, keep commented for now)
    // println!("Indexing Node: kind={}, range=({},{}), text=\"{}\"", node.kind(), node_range.0, node_range.1, node.text().chars().take(20).collect::<String>());
    node_index_map.insert(node_range, node.clone());

    let node_kind = node.kind();
    let mut is_new_scope = false;
    let mut name_for_scope: Option<String> = None;

    // --- 1. Check if this node defines a new scope (class or module) ---
    if node_kind == "class" || node_kind == "module" {
        if let Some(name_node) = node.field("name") {
            let name = name_node.text().to_string();
            name_for_scope = Some(name.clone());
            is_new_scope = true;

            let mut fqn_parts = current_scope.clone();
            fqn_parts.push(name.clone());
            let name_range = (name_node.range().start, name_node.range().end);
            // Log class/module name node range specifically
            node_index_map.entry(name_range).or_insert_with(|| name_node.clone());
            node_fqn_map.insert(name_range, (name_node.clone(), Arc::new(fqn_parts)));
        }
    }

    // --- 2. Check if this node is a method definition name ---
    let parent_opt = node.parent();
    if let Some(parent) = parent_opt {
        let parent_kind = parent.kind();
        if (parent_kind == "method" || parent_kind == "singleton_method")
            && parent.field("name").map_or(false, |n| n.node_id() == node.node_id())
        {
            let method_name = node.text().to_string();
            // Log method name node range specifically

            let mut fqn_parts = current_scope.clone();
            if parent_kind == "singleton_method" {
                if let Some(object_node) = parent.field("object") {
                    if object_node.kind() != "self" {
                         if object_node.kind() == "identifier" || object_node.kind() == "constant" {
                            fqn_parts.push(object_node.text().to_string());
                         } else {
                             fqn_parts.push(object_node.text().to_string());
                         }
                    }
                }
            }
            fqn_parts.push(method_name.clone()); // Add method name itself
            node_fqn_map.insert(node_range, (node.clone(), Arc::new(fqn_parts)));
        }
    }

    // --- 3. Push scope name *before* recursing children if this node is a class/module ---
    if is_new_scope {
        if let Some(name) = name_for_scope {
            current_scope.push(name);
        }
    }

    // --- 4. Recurse ---
    for child in node.children() {
        // Pass both maps down
        compute_fqns_and_index_recursive(child, current_scope, node_fqn_map, node_index_map);
    }

    // --- 5. Pop scope name *after* recursing children if this node defined a new scope ---
    if is_new_scope {
        current_scope.pop();
    }
}


/// Finds all definition matches (class, module, method), extracts their FQNs,
/// and builds the NodeIndex map in a single pass.
pub fn find_definitions_and_build_index<'a>(
    matches: &'a [MatchInfo],
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> (
    Vec<DefinitionMatch<'a>>,
    HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    let mut definition_results = Vec::new();
    let mut node_fqn_map: HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)> = HashMap::new();
    let mut node_index_map: HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>> = HashMap::new();
    let mut initial_scope: Vec<String> = Vec::new(); // Start with an empty mutable scope

    // Perform the combined DFS pass
    compute_fqns_and_index_recursive(
        ast.root(),
        &mut initial_scope,
        &mut node_fqn_map,
        &mut node_index_map,
    );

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
                    let fqn = Some(Fqn { parts: Arc::clone(fqn_parts_arc) }); // Clone Arc

                    definition_results.push(DefinitionMatch {
                        match_info: m,
                        fqn,
                        name_node: Some(name_node.clone()),
                    });
                } else {
                    println!("WARN: FQN not found in map for definition match at range {:?}", byte_range);
                    definition_results.push(DefinitionMatch {
                        match_info: m,
                        fqn: None,
                        name_node: node_index_map.get(&byte_range).cloned(), // Try getting node from index map
                    });
                }
            } else {
                // This case might indicate a definition rule matched but didn't capture the name correctly.
                println!("WARN: Definition rule '{}' matched but no name variable found.", m.rule_id);
                 definition_results.push(DefinitionMatch {
                    match_info: m,
                    fqn: None,
                    name_node: None, // Cannot determine name node
                });
            }
        }
    }

    (definition_results, node_index_map)
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{SupportedLang, load_rules_from_yaml, parse_code};
    use crate::rules::run_rules;
    use crate::RUBY_RULES;
    use ast_grep_config::RuleConfig;
    use std::fs;
    use std::collections::HashSet;
    // Import NodeIndex for the test helper
    use crate::ruby::index::NodeIndex;

    // Helper to create the fixture directory if it doesn't exist
    fn ensure_fixture_dir() {
        if !fs::metadata("src/fixtures/ruby").is_ok() {
            fs::create_dir_all("src/fixtures/ruby").expect("Failed to create fixture directory");
        }
    }

    // Helper to run analysis for tests
    fn run_test_analysis(fixture_code: &str, fixture_path: &str) -> (Vec<DefinitionMatch<'static>>, NodeIndex<'static>) {
        let lang = SupportedLang::Ruby;
        let rules: Vec<RuleConfig<SupportLang>> = load_rules_from_yaml(&RUBY_RULES, lang);
        let leaked_rules: &'static Vec<RuleConfig<SupportLang>> = Box::leak(Box::new(rules));
        let rule_refs: Vec<&RuleConfig<SupportLang>> = leaked_rules.iter().collect();
        let grep = parse_code(fixture_code, lang);
        let leaked_grep: &'static AstGrep<StrDoc<SupportLang>> = Box::leak(Box::new(grep));
        let all_matches = run_rules(leaked_grep, &rule_refs, Some(fixture_path));
        let leaked_matches: &'static Vec<MatchInfo> = Box::leak(Box::new(all_matches));

        // Call the modified function
        let (definitions, node_index_map) = find_definitions_and_build_index(leaked_matches, leaked_grep);

        // Log the keys found in the map before creating NodeIndex
        let mut sorted_keys: Vec<_> = node_index_map.keys().collect();
        sorted_keys.sort();

        // Leak the map itself to provide a stable reference for NodeIndex::new_ref
        let leaked_map: &'static HashMap<ByteRange, Node<'static, _>> = Box::leak(Box::new(node_index_map));
        let node_index = crate::ruby::index::NodeIndex::new_ref(leaked_map);

        (definitions, node_index)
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

        // Use the helper
        let (definitions, node_index) = run_test_analysis(fixture_code, fixture_path);

        // --- Assertions about node_index (using correct ranges) ---
        assert!(node_index.get((8, 16)).is_some(), "NodeIndex should contain MyModule range (8, 16)");
        assert!(node_index.get((25, 32)).is_some(), "NodeIndex should contain MyClass range (25, 32)");
        assert!(node_index.get((41, 51)).is_some(), "NodeIndex should contain initialize range (41, 51)");
        assert!(node_index.get((265, 279)).is_some(), "NodeIndex should contain another_method range (265, 279)");
        let module_node = node_index.get((8, 16)).unwrap();
        assert_eq!(module_node.text(), "MyModule");
        // --- End assertions about node_index ---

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
            "top_level_method", // Top level methods have no scope prefix
        ].iter().map(|s| s.to_string()).collect();

        for expected in expected_fqns.iter() {
            assert!(found_fqns.contains(expected), "Missing FQN: {}", expected);
        }
         for found in found_fqns.iter() {
             assert!(expected_fqns.contains(found), "Unexpected FQN found: {}", found);
         }

        assert_eq!(found_fqns.len(), expected_fqns.len(), "Mismatch between found ({}) and expected ({}) FQN counts", found_fqns.len(), expected_fqns.len());

        // fs::remove_file(fixture_path).expect("Unable to remove fixture file");
    }

    #[test]
    fn test_find_definitions_sample_rb() {
        let fixture_path = "src/fixtures/ruby/sample.rb";
        let ruby_code = fs::read_to_string(fixture_path)
            .expect("Should have been able to read the sample file");

        let (definitions, _node_index) = run_test_analysis(&ruby_code, fixture_path);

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
        ].iter().map(|s| s.to_string()).collect();

        for expected in expected_fqns.iter() {
            assert!(found_fqns.contains(expected), "Missing FQN: {}", expected);
        }
        for found in found_fqns.iter() {
            assert!(expected_fqns.contains(found), "Unexpected FQN found in sample.rb: {}", found);
        }
         assert_eq!(found_fqns.len(), expected_fqns.len(), "Mismatch between found ({}) and expected ({}) FQN counts in sample.rb", found_fqns.len(), expected_fqns.len());
    }

    #[test]
    fn test_find_definitions_monolith_sample_1_rb() {
        let fixture_path = "src/fixtures/ruby/monolith_sample_1.rb";
        let ruby_code = fs::read_to_string(fixture_path)
            .expect("Should have been able to read the monolith_sample_1 file");

        let (definitions, _node_index) = run_test_analysis(&ruby_code, fixture_path);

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
        // Note: `private`/`protected` are keywords, not definition names.
        // `attr_reader`, `delegate` etc. aren't standard defs captured by our rules yet.
        let expected_fqns: HashSet<String> = [
             "JwtController",
             "JwtController::auth",
             "JwtController::authenticate_project_or_user", // No `private` in FQN
             "JwtController::log_authentication_failed",   // No `private` in FQN
             "JwtController::render_access_denied",        // Implicitly private due to position
             "JwtController::auth_params",                 // Implicitly private
             "JwtController::additional_params",           // Implicitly private
             "JwtController::scopes_param",                // Implicitly private
             "JwtController::auth_user",                   // Implicitly private
             "JwtController::bypass_admin_mode!",          // Implicitly private (block arg `&`)
        ].iter().map(|s| s.to_string()).collect();

        for expected in expected_fqns.iter() {
            assert!(found_fqns.contains(expected), "Missing FQN: {}", expected);
        }
        for found in found_fqns.iter() {
            assert!(expected_fqns.contains(found), "Unexpected FQN found in monolith_sample_1.rb: {}", found);
        }
         assert_eq!(found_fqns.len(), expected_fqns.len(), "Mismatch between found ({}) and expected ({}) FQN counts in monolith_sample_1.rb", found_fqns.len(), expected_fqns.len());
    }

} 