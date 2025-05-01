use std::collections::HashSet;
use std::sync::Arc; // For tracking visited nodes during trace

use crate::ruby::references::assignment_tracer::{
    Fqn,
    TraceReason,
    TraceResult, // Import necessary types
    TraceStep,
    build_assignment_map,
};
// Import index types including FlowGraph
use crate::ruby::fqn::{extract_fqn_from_call_node, extract_ruby_fqn};
use crate::ruby::indexing::NodeIndex;
use crate::ruby::references::flow_graph::{FlowGraph, GraphNodeIndex, LineMatchIndex};
use crate::ruby::ruby_ast::RubyMatchKind;
use crate::rules::MatchInfo;
use ast_grep_core::{AstGrep, Node, StrDoc};
use ast_grep_language::SupportLang;

// Removed direct import of get_assignment_value_origin_fqn, trace_single_reference
// We will use graph methods instead.

#[derive(Debug, Clone)]
pub struct ReferenceMatch<'a> {
    pub match_info: &'a MatchInfo,
    pub origin_fqn: Option<Fqn>,
    // Optionally store the trace result if needed for debugging or further analysis
    // pub trace: Option<TraceResult>,
}

/// Performs data flow tracing using the pre-built FlowGraph.
pub fn trace_from_graph(
    start_node_index: GraphNodeIndex,
    graph: &FlowGraph, // Pass the graph
    max_depth: usize,
) -> TraceResult {
    let mut trace_result = Vec::new();
    let mut visited = HashSet::new();
    let mut queue = std::collections::VecDeque::new();

    if let Some(start_match) = graph.get_match_info(start_node_index) {
        trace_result.push(TraceStep {
            match_info: start_match.clone(), // Clone MatchInfo for the result
            reason: TraceReason::ReferenceSource, // Assume start is always a reference
        });
        queue.push_back((start_node_index, 0)); // (node_index, depth)
        visited.insert(start_node_index);
    } else {
        return trace_result; // Invalid start index
    }

    while let Some((current_index, depth)) = queue.pop_front() {
        if depth >= max_depth {
            if let Some(current_match) = graph.get_match_info(current_index) {
                trace_result.push(TraceStep {
                    match_info: current_match.clone(),
                    reason: TraceReason::DeadEnd("Max trace depth reached".to_string()),
                });
            }
            continue;
        }

        if let Some(edges) = graph.get_edges(current_index) {
            for &next_index in edges {
                if visited.insert(next_index) {
                    // If not already visited
                    if let Some(next_match) = graph.get_match_info(next_index) {
                        let next_kind = RubyMatchKind::from_rule_id(&next_match.rule_id);
                        let reason = match next_kind {
                            RubyMatchKind::Assignment => TraceReason::Assignment {
                                // Extract variable name from the assignment match env if needed
                                variable_name: next_match
                                    .env
                                    .get("ASSIGN_TARGET")
                                    .map_or_else(|| "?".to_string(), |n| n.text.clone()),
                            },
                            RubyMatchKind::Reference => TraceReason::FollowValue {
                                value_text: next_match.matched.clone(),
                            }, // Simplified reason
                            // Attempt to get FQN from definition if it's a definition node
                            RubyMatchKind::Definition => TraceReason::DefinitionFound {
                                name: next_match
                                    .env
                                    .get("CLASS_DEF_NAME")
                                    .or_else(|| next_match.env.get("MODULE_DEF_NAME"))
                                    .or_else(|| next_match.env.get("METHOD_DEF_NAME"))
                                    .or_else(|| next_match.env.get("SINGLETON_METHOD_DEF_NAME"))
                                    .map_or_else(|| "?".to_string(), |n| n.text.clone()),
                            },
                            RubyMatchKind::Other(_) => {
                                TraceReason::Unhandled("Reached other node".to_string())
                            }
                        };
                        trace_result.push(TraceStep {
                            match_info: next_match.clone(),
                            reason,
                        });

                        // Continue tracing regardless of node type for now
                        queue.push_back((next_index, depth + 1));
                    }
                }
                // Else: Cycle detected or already processed this path
            }
        } else {
            // Node has no outgoing edges, could be a dead end or a terminal value
            if let Some(current_match) = graph.get_match_info(current_index) {
                // Avoid adding redundant DeadEnd if the last reason was already DeadEnd
                if trace_result.last().map_or(true, |last_step| {
                    !matches!(last_step.reason, TraceReason::DeadEnd(_))
                }) {
                    trace_result.push(TraceStep {
                        match_info: current_match.clone(),
                        reason: TraceReason::DeadEnd("No further flow from node".to_string()),
                    });
                }
            }
        }
    }

    trace_result
}

/// Finds all reference matches and attempts to resolve their origin FQN using the FlowGraph.
/// Requires a pre-built NodeIndex.
pub fn find_references<'a>(
    matches: &'a [MatchInfo],
    ast: &'a AstGrep<StrDoc<SupportLang>>, // Keep AST for total_lines calculation
    node_index: &'a NodeIndex<'a>,         // Accept pre-built NodeIndex
    max_depth: usize,
) -> Vec<ReferenceMatch<'a>> {
    let mut reference_results = Vec::new();

    // --- Build indices (excluding NodeIndex) and graph ---
    let assignment_map = build_assignment_map(matches);
    let total_lines = ast.root().text().lines().count();
    let line_index = LineMatchIndex::build(matches, total_lines);
    // Pass the provided node_index to the graph builder
    let graph = FlowGraph::build(matches, &assignment_map, &line_index, node_index);
    // --- End build ---

    for m in matches {
        if RubyMatchKind::from_rule_id(&m.rule_id) == RubyMatchKind::Reference {
            let mut resolved_fqn: Option<Fqn> = None;

            if let Some(start_node_index) = graph.get_node_index_for_match(m) {
                // 1. Trace using the graph
                let trace_result = trace_from_graph(start_node_index, &graph, max_depth);

                // 2. Find the first assignment node in the trace result
                let first_assignment_step = trace_result
                    .iter()
                    .find(|step| matches!(step.reason, TraceReason::Assignment { .. }));

                if let Some(assignment_step) = first_assignment_step {
                    // Get the graph node index for this assignment match
                    if let Some(assignment_node_index) =
                        graph.get_node_index_for_match(&assignment_step.match_info)
                    {
                        // 3. Get the cached/computed FQN for the assignment's value origin
                        resolved_fqn = graph.get_cached_assignment_fqn(assignment_node_index);
                    }
                }

                // 4. Append method name if original reference was a call and FQN was resolved
                if resolved_fqn.is_some() {
                    let (start_byte, end_byte) = m.range.byte_offset;
                    // Use the provided node_index here
                    if let Some(original_ref_node) = node_index.get((start_byte, end_byte)) {
                        if original_ref_node.kind() == "call"
                            || original_ref_node.kind() == "command_call"
                        {
                            if let Some(method_name_node) = original_ref_node
                                .field("method")
                                .or_else(|| original_ref_node.field("message"))
                            {
                                let method_name = method_name_node.text().to_string();
                                if let Some(ref mut fqn) = resolved_fqn {
                                    if fqn.parts.last().map(|s| s.as_str()) != Some(&method_name) {
                                        let mut new_parts = (*fqn.parts).clone();
                                        new_parts.push(method_name);
                                        *fqn = Fqn {
                                            parts: Arc::new(new_parts),
                                        };
                                    }
                                }
                            }
                        }
                    }
                }

                // 5. Fallback: If graph trace didn't yield an FQN (e.g., trace hit dead end before assignment)
                if resolved_fqn.is_none() {
                    let (start_byte, end_byte) = m.range.byte_offset;
                    // Use the provided node_index here
                    if let Some(reference_node) = node_index.get((start_byte, end_byte)) {
                        // Try extracting as a call node first
                        resolved_fqn =
                            extract_fqn_from_call_node(&reference_node).map(|parts| Fqn {
                                parts: Arc::new(parts),
                            });

                        // If not a call or call extraction failed, try general FQN extraction
                        if resolved_fqn.is_none() {
                            let fqn_nodes = extract_ruby_fqn(&reference_node);
                            if !fqn_nodes.is_empty() {
                                resolved_fqn = Some(Fqn {
                                    parts: Arc::new(
                                        fqn_nodes.iter().map(|n| n.text().to_string()).collect(),
                                    ),
                                });
                            }
                        }
                    }
                }
                // Fallback 6: Constant path
                if resolved_fqn.is_none() && m.matched.contains("::") {
                    resolved_fqn = Some(Fqn {
                        parts: Arc::new(m.matched.split("::").map(String::from).collect()),
                    });
                }
            } else {
                // Reference match `m` not found in graph's location map? Should not happen.
                // Use fallback directly
                let (start_byte, end_byte) = m.range.byte_offset;
                // ... (duplicate fallback logic - TODO: refactor fallback) ...
                // Use the provided node_index here
                if let Some(reference_node) = node_index.get((start_byte, end_byte)) {
                    resolved_fqn = extract_fqn_from_call_node(&reference_node).map(|parts| Fqn {
                        parts: Arc::new(parts),
                    });
                    if resolved_fqn.is_none() {
                        let fqn_nodes = extract_ruby_fqn(&reference_node);
                        if !fqn_nodes.is_empty() {
                            resolved_fqn = Some(Fqn {
                                parts: Arc::new(
                                    fqn_nodes.iter().map(|n| n.text().to_string()).collect(),
                                ),
                            });
                        }
                    }
                }
                if resolved_fqn.is_none() && m.matched.contains("::") {
                    resolved_fqn = Some(Fqn {
                        parts: Arc::new(m.matched.split("::").map(String::from).collect()),
                    });
                }
            }

            reference_results.push(ReferenceMatch {
                match_info: m,
                origin_fqn: resolved_fqn,
            });
        }
    }

    reference_results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{SupportedLang, load_rules_from_yaml, parse_code};
    use crate::ruby::indexing::build_fqn_and_node_indices;
    use crate::ruby::ruby_ast::RULES_CONFIG;
    use crate::rules::run_rules;
    use ast_grep_config::RuleConfig;
    use std::collections::HashMap;
    use std::fs;
    // Import find_definitions_and_build_index to get NodeIndex for tests
    // Import ByteRange type alias
    use crate::ruby::indexing::ByteRange;
    // Import main analysis struct

    // Helper (same as in definitions.rs)
    fn ensure_fixture_dir() {
        if !fs::metadata("src/fixtures/ruby").is_ok() {
            fs::create_dir_all("src/fixtures/ruby").expect("Failed to create fixture directory");
        }
    }

    // Removed run_ref_test_analysis helper

    #[test]
    fn test_find_references_tracing() {
        ensure_fixture_dir();
        let fixture_code = r#"
module Service
  class Runner
    def execute
      puts "Executing..."
    end
  end
end

module Client
    def self.build
        Service::Runner.new
    end
end

runner_instance = Client.build
runner_instance.execute # Reference 1: Should trace to Service::Runner#execute

raw_runner = Service::Runner.new
raw_runner.execute      # Reference 2: Should trace to Service::Runner#execute

Service::Runner.new.execute # Reference 3: Direct call, should resolve to Service::Runner#execute

BUILDER = Client
builder_runner = BUILDER.build
builder_runner.execute # Reference 4: Should trace through constant to Service::Runner#execute

$global_runner = Service::Runner.new
$global_runner.execute # Reference 5: Should trace global var to Service::Runner#execute

# Untraceable / Direct
puts "hello" # Reference 6: Built-in, likely no FQN or just 'puts'
Math.sqrt(4) # Reference 7: Standard library, should resolve to Math::sqrt
"#;
        let fixture_path = "src/fixtures/ruby/references_test_tracing.rb";
        fs::write(fixture_path, fixture_code).expect("Unable to write fixture file");

        // Perform analysis directly in the test
        let parsed_code = parse_code(fixture_code, SupportedLang::Ruby);

        let rule_refs: Vec<&RuleConfig<SupportLang>> = RULES_CONFIG.iter().collect();

        let matches = run_rules(&parsed_code, &rule_refs, None);

        let (node_fqn_map, node_index_map) = build_fqn_and_node_indices(&parsed_code);
        let node_index = NodeIndex::new_ref(&node_index_map);
        let references = find_references(&matches, &parsed_code, &node_index, 10);

        println!("Found {} references:", references.len());
        let mut resolved_map = std::collections::HashMap::new();

        for (i, refer) in references.iter().enumerate() {
            let matched_text = refer.match_info.matched.lines().next().unwrap_or("").trim();
            let line = refer.match_info.range.start.line;
            let key = format!("L{}: {}", line, matched_text);
            let fqn_str = refer
                .origin_fqn
                .as_ref()
                .map(|f| f.to_string())
                .unwrap_or_else(|| "None".to_string());
            println!(
                "  - Ref {}: Matched: '{}' @ L{} -> Resolved FQN: {}",
                i + 1,
                matched_text,
                line,
                fqn_str
            );
            resolved_map.insert(key, fqn_str);
        }

        assert!(references.len() >= 7, "Expected at least 7 references");

        // Assertions remain the same
        assert_eq!(
            resolved_map
                .get("L16: runner_instance.execute")
                .map(|s| s.as_str()),
            Some("Client::build::execute"),
            "Reference 1"
        );
        assert_eq!(
            resolved_map
                .get("L19: raw_runner.execute")
                .map(|s| s.as_str()),
            Some("Service::Runner::new::execute"),
            "Reference 2"
        ); // Traces assignment value origin + appends method
        assert_eq!(
            resolved_map
                .get("L21: Service::Runner.new.execute")
                .map(|s| s.as_str()),
            Some("Service::Runner::new::execute"),
            "Reference 3"
        ); // Direct call node FQN
        assert_eq!(
            resolved_map
                .get("L25: builder_runner.execute")
                .map(|s| s.as_str()),
            Some("BUILDER::build::execute"),
            "Reference 4"
        );
        assert_eq!(
            resolved_map
                .get("L28: $global_runner.execute")
                .map(|s| s.as_str()),
            Some("Service::Runner::new::execute"),
            "Reference 5"
        );
        assert_eq!(
            resolved_map.get("L31: puts \"hello\"").map(|s| s.as_str()),
            Some("puts"),
            "Reference 6"
        ); // Direct FQN extraction for simple call
        assert_eq!(
            resolved_map.get("L32: Math.sqrt(4)").map(|s| s.as_str()),
            Some("Math::sqrt"),
            "Reference 7"
        ); // Direct call node FQN

        // fs::remove_file(fixture_path).expect("Unable to remove fixture file");
    }

    #[test]
    fn test_find_references_rails_like() {
        ensure_fixture_dir();
        let fixture_code = r#"
class ApplicationController < ActionController::Base
  def set_user
    @user = User.find(params[:id])
  end
end

class UsersController < ApplicationController
  before_action :set_user, only: [:show, :edit]

  def show
    # @user is set by before_action calling set_user
    render json: @user # Ref 1: @user usage - tracing assignment might be complex
  end

  def create
    @user = User.new(user_params) # Assignment
    if @user.save # Ref 2: @user usage - should trace to User.new
       # ...
    end
  end

  private

def user_params
    params.require(:user).permit(:name, :email) # Ref 3: Direct call
  end
end

# Simulate model
module User
  def self.find(id); end
  def self.new(params); end
  def save; end
end

module ActionController; class Base; end; end
module ActionDispatch; end
"#;
        let fixture_path = "src/fixtures/ruby/references_test_rails.rb";
        fs::write(fixture_path, fixture_code).expect("Unable to write fixture file");

        // Perform analysis directly in the test
        let parsed_code = parse_code(fixture_code, SupportedLang::Ruby);
        let rule_refs: Vec<&RuleConfig<SupportLang>> = RULES_CONFIG.iter().collect();
        let matches = run_rules(&parsed_code, &rule_refs, None);

        let (node_fqn_map, node_index_map) = build_fqn_and_node_indices(&parsed_code);
        let node_index = NodeIndex::new_ref(&node_index_map);
        let references = find_references(&matches, &parsed_code, &node_index, 10);

        println!("Found {} references:", references.len());
        let mut resolved_map = std::collections::HashMap::new();
        for (i, refer) in references.iter().enumerate() {
            let matched_text = refer.match_info.matched.lines().next().unwrap_or("").trim();
            let line = refer.match_info.range.start.line;
            let key = format!("L{}: {}", line, matched_text);
            let fqn_str = refer
                .origin_fqn
                .as_ref()
                .map(|f| f.to_string())
                .unwrap_or_else(|| "None".to_string());
            println!(
                "  - Ref {}: Matched: '{}' @ L{} -> Resolved FQN: {}",
                i + 1,
                matched_text,
                line,
                fqn_str
            );
            resolved_map.insert(key, fqn_str);
        }

        let ref1_fqn = resolved_map
            .get("L12: render json: @user")
            .map(|s| s.as_str())
            .unwrap_or("None");
        println!("Ref 1 (@user in show) FQN: {}", ref1_fqn);
        assert_eq!(
            resolved_map.get("L17: @user.save").map(|s| s.as_str()),
            Some("User::new::save"),
            "Reference 2"
        );
        assert_eq!(
            resolved_map
                .get("L25: params.require(:user).permit(:name, :email)")
                .map(|s| s.as_str()),
            Some("params::require::permit"),
            "Reference 3"
        );

        // fs::remove_file(fixture_path).expect("Unable to remove fixture file");
    }

    #[test]
    fn test_find_references_sample_rb() {
        ensure_fixture_dir();
        let ruby_code = fs::read_to_string("src/fixtures/ruby/sample.rb")
            .expect("Should have been able to read the sample file");
        let fixture_path = "src/fixtures/ruby/sample.rb";

        // Perform analysis directly in the test
        let parsed_code = parse_code(&ruby_code, SupportedLang::Ruby);
        let rule_refs: Vec<&RuleConfig<SupportLang>> = RULES_CONFIG.iter().collect();
        let matches = run_rules(&parsed_code, &rule_refs, None);

        let (node_fqn_map, node_index_map) = build_fqn_and_node_indices(&parsed_code);
        let node_index = NodeIndex::new_ref(&node_index_map);
        let references = find_references(&matches, &parsed_code, &node_index, 10);

        println!("Found {} references from sample.rb:", references.len());
        let mut resolved_map = std::collections::HashMap::new();

        for refer in &references {
            let matched_text = refer.match_info.matched.lines().next().unwrap_or("").trim();
            let line = refer.match_info.range.start.line;
            let key = format!("L{}: {}", line, matched_text);
            let fqn_str = refer
                .origin_fqn
                .as_ref()
                .map(|f| f.to_string())
                .unwrap_or_else(|| "None".to_string());
            println!(
                "  - Matched: '{}' @ L{} -> Resolved FQN: {}",
                matched_text, line, fqn_str
            );
            resolved_map.insert(key, fqn_str);
        }

        assert!(!references.is_empty(), "Expected at least one reference");

        let checker_ref_opt = references.iter().find(|refer| {
            refer.match_info.range.start.line == 24
                && refer.match_info.range.start.column == 7
                && refer.match_info.matched.contains("checker.valid_password?")
        });
        assert!(
            checker_ref_opt.is_some(),
            "Could not find reference for 'checker.valid_password?'"
        );
        if let Some(checker_ref) = checker_ref_opt {
            println!("Verifying checker reference...");
            let fqn = checker_ref.origin_fqn.as_ref();
            assert!(fqn.is_some(), "Expected FQN for checker.valid_password?");
            // Expect FQN derived from assignment value (CredentialsChecker.new) + method (valid_password?)
            assert_eq!(
                fqn.unwrap().to_string(),
                "CredentialsChecker::new::valid_password?",
                "Incorrect FQN for checker reference"
            );
        }

        let audit_ref_opt = references.iter().find(|refer| {
            refer.match_info.range.start.line == 27
                && refer.match_info.matched.contains("audit_logger.log_event")
        });
        assert!(
            audit_ref_opt.is_some(),
            "Could not find reference for 'audit_logger.log_event'"
        );
        if let Some(audit_ref) = audit_ref_opt {
            println!("Verifying audit_logger reference...");
            let fqn = audit_ref.origin_fqn.as_ref();
            assert!(fqn.is_some(), "Expected FQN for audit_logger.log_event");
            // Expect FQN derived from assignment value (AuthenticationService::Utilities::Audit.new) + method (log_event)
            assert_eq!(
                fqn.unwrap().to_string(),
                "AuthenticationService::Utilities::Audit::new::log_event",
                "Incorrect FQN for audit_logger reference"
            );
        }
    }

    #[test]
    fn test_find_references_monolith_sample_1_rb() {
        ensure_fixture_dir();
        let ruby_code = fs::read_to_string("src/fixtures/ruby/monolith_sample_1.rb")
            .expect("Should have been able to read the monolith_sample_1 file");
        let fixture_path = "src/fixtures/ruby/monolith_sample_1.rb";

        // Perform analysis directly in the test
        let parsed_code = parse_code(&ruby_code, SupportedLang::Ruby);
        let rule_refs: Vec<&RuleConfig<SupportLang>> = RULES_CONFIG.iter().collect();
        let matches = run_rules(&parsed_code, &rule_refs, None);

        let (node_fqn_map, node_index_map) = build_fqn_and_node_indices(&parsed_code);
        let node_index = NodeIndex::new_ref(&node_index_map);
        let references = find_references(&matches, &parsed_code, &node_index, 10);

        println!(
            "Found {} references from monolith_sample_1.rb:",
            references.len()
        );
        let mut resolved_map = std::collections::HashMap::new();

        for refer in &references {
            let matched_text = refer.match_info.matched.lines().next().unwrap_or("").trim();
            let line = refer.match_info.range.start.line;
            let key = format!("L{}: {}", line, matched_text);
            let fqn_str = refer
                .origin_fqn
                .as_ref()
                .map(|f| f.to_string())
                .unwrap_or_else(|| "None".to_string());
            println!(
                "  - Matched: '{}' @ L{} -> Resolved FQN: {}",
                matched_text, line, fqn_str
            );
            resolved_map.insert(key, fqn_str);
        }

        // Test FQN for @authentication_result usage (e.g., .type)
        let auth_result_type_ref = resolved_map.get("L46: @authentication_result.type");
        assert!(
            auth_result_type_ref.is_some(),
            "Could not find reference match for @authentication_result.type"
        );
        // Expect FQN derived from assignment value (Gitlab::Auth.find_for_git_client) + method (type)
        assert_eq!(
            auth_result_type_ref.unwrap(),
            "Gitlab::Auth::find_for_git_client::type",
            "Incorrect FQN for @authentication_result.type"
        );

        // Test FQN for service assignment usage (service.new...)
        let service_new_ref = resolved_map
            .get("L27: service.new(@authentication_result.project, auth_user, auth_params)");
        assert!(
            service_new_ref.is_some(),
            "Could not find reference match for service.new(...)"
        );
        // Expect FQN derived from assignment value (SERVICES element access -> JwtController::SERVICES) + method (new)
        assert_eq!(
            service_new_ref.unwrap(),
            "JwtController::SERVICES::new",
            "Incorrect FQN for service.new"
        );

        // Test FQN for scopes.flat_map
        let scopes_ref = resolved_map.get("L117: scopes.flat_map(&:split)");
        assert!(
            scopes_ref.is_some(),
            "Could not find reference match for scopes.flat_map"
        );
        // Expect FQN derived from assignment value (Array(...)) + method (flat_map)
        assert_eq!(
            scopes_ref.unwrap(),
            "Array::flat_map",
            "Incorrect FQN for scopes.flat_map"
        );
    }
}
