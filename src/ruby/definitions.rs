use crate::ruby::fqn::extract_ruby_fqn;
use crate::ruby::ruby_ast::RubyMatchKind;
use crate::rules::MatchInfo;
use ast_grep_core::{AstGrep, Node, StrDoc};
use ast_grep_language::SupportLang;
use std::collections::HashMap;

use crate::ruby::assignment_tracer::Fqn;

pub struct DefinitionMatch<'a> {
    pub match_info: &'a MatchInfo,
    pub fqn: Option<Fqn>,
    pub name_node: Option<Node<'a, StrDoc<SupportLang>>>,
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

/// Helper function for recursive DFS to compute FQNs.
/// Correctly handles scope push/pop.
fn compute_fqns_recursive<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut Vec<String>, // Mutable scope stack
    // Map: (start_byte, end_byte) -> (Cloned Node, FQN parts Vec<String>)
    node_fqn_map: &mut HashMap<(usize, usize), (Node<'a, StrDoc<SupportLang>>, Vec<String>)>,
) {
    let node_kind = node.kind();
    let mut is_new_scope = false;
    let mut name_for_scope: Option<String> = None;

    // --- 1. Check if this node defines a new scope (class or module) ---
    if node_kind == "class" || node_kind == "module" {
        if let Some(name_node) = node.field("name") {
            let name = name_node.text().to_string();
            name_for_scope = Some(name.clone());
            is_new_scope = true;

            // --- Store FQN for the class/module name node itself ---
            let mut fqn_parts = current_scope.clone(); // FQN is based on scope *before* pushing own name
            fqn_parts.push(name.clone());
            let range = name_node.range();
            node_fqn_map.insert((range.start, range.end), (name_node.clone(), fqn_parts));
            // --- End Store FQN for class/module name ---
        }
    }

    // --- 2. Check if this node is a method definition name ---
    // This logic needs to be separate because the scope is determined by the parent class/module
    let parent_opt = node.parent();
    if let Some(parent) = parent_opt {
        let parent_kind = parent.kind();
        if (parent_kind == "method" || parent_kind == "singleton_method")
            && parent.field("name").map_or(false, |n| n.node_id() == node.node_id())
        {
            // This node is a method name identifier/constant
            let method_name = node.text().to_string();
            let mut fqn_parts = current_scope.clone(); // Use the current scope passed down

            // Handle singleton method receiver (like ClassName.method_name)
            if parent_kind == "singleton_method" {
                if let Some(object_node) = parent.field("object") {
                    // Prepend receiver name unless it's 'self'
                    if object_node.kind() != "self" {
                        // Check if the object is a simple identifier or constant
                         if object_node.kind() == "identifier" || object_node.kind() == "constant" {
                            // Add the receiver's name directly. FQN resolution for complex receivers is harder.
                            fqn_parts.push(object_node.text().to_string());
                         } else {
                             // For complex receivers (like calls `foo.bar.define_method`), just use text for now.
                             // A more robust solution might involve resolving the receiver's type.
                             fqn_parts.push(object_node.text().to_string());
                         }
                    }
                    // If receiver is 'self', the method belongs to the current lexical scope (class/module)
                    // so we don't add 'self' explicitly.
                }
            }

            fqn_parts.push(method_name); // Add method name itself

            let range = node.range();
            node_fqn_map.insert((range.start, range.end), (node.clone(), fqn_parts));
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
        compute_fqns_recursive(child, current_scope, node_fqn_map);
    }

    // --- 5. Pop scope name *after* recursing children if this node defined a new scope ---
    if is_new_scope {
        current_scope.pop();
    }
}


/// Finds all definition matches (class, module, method) and extracts their FQNs.
/// Optimized by pre-calculating FQNs during a single initial DFS pass.
pub fn find_definitions<'a>(
    matches: &'a [MatchInfo],
    ast: &'a AstGrep<StrDoc<SupportLang>>,
) -> Vec<DefinitionMatch<'a>> {
    let mut definition_results = Vec::new();

    // --- Optimization: Precompute Node & FQN Map ---
    // Map: (start_byte, end_byte) -> (Cloned Node, FQN parts Vec<String>)
    let mut node_fqn_map: HashMap<(usize, usize), (Node<'a, StrDoc<SupportLang>>, Vec<String>)> = HashMap::new();
    let mut initial_scope: Vec<String> = Vec::new(); // Start with an empty mutable scope
    compute_fqns_recursive(ast.root(), &mut initial_scope, &mut node_fqn_map); // Pass mutable scope
    // --- End Optimization ---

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

                // --- Optimization: Use the map for O(1) lookup of Node & FQN ---
                if let Some((name_node, fqn_parts)) = node_fqn_map.get(&byte_range) {
                    // FQN is already computed
                    let fqn = Some(Fqn { parts: fqn_parts.clone() }); // Clone Vec<String>

                    definition_results.push(DefinitionMatch {
                        match_info: m,
                        fqn,
                        // Clone the node again if we need to store it owned in DefinitionMatch
                        name_node: Some(name_node.clone()),
                    });
                } else {
                    // Node/FQN not found in map for this specific definition match's name range.
                    // This might indicate an issue with the initial DFS FQN computation
                    // or that the rule matched something not captured by our DFS logic.
                    // Log this potentially?
                    definition_results.push(DefinitionMatch {
                        match_info: m,
                        fqn: None,
                        name_node: None,
                    });
                }
            } else {
                // Name variable not found in env (rule matched but didn't capture name?),
                // store match without FQN/Node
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
    use std::collections::HashSet;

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

        // Check specific FQNs - NOW EXPECTING CORRECT FULLY QUALIFIED NAMES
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

        for expected in expected_fqns.iter() { // Iterate over expected FQNs
            assert!(found_fqns.contains(expected), "Missing FQN: {}", expected);
        }
         // Also check the reverse - no unexpected FQNs found
         for found in found_fqns.iter() {
             assert!(expected_fqns.contains(found), "Unexpected FQN found: {}", found);
         }

        // Assert count after checking individual FQNs might be more robust
        assert_eq!(found_fqns.len(), expected_fqns.len(), "Mismatch between found ({}) and expected ({}) FQN counts", found_fqns.len(), expected_fqns.len());
        // Original count check (might be redundant now):
        // assert_eq!(definitions.len(), 8, "Expected exactly 8 definitions, found {}", definitions.len());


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
         // Original assertion:
         // assert_eq!(definitions.len(), 8, "Expected exactly 8 definitions in sample.rb, found {}", definitions.len());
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
         // Original assertion:
         // assert_eq!(definitions.len(), 10, "Expected exactly 10 definitions in monolith_sample_1.rb, found {}", definitions.len());
    }

} 