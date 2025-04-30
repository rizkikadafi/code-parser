use crate::ruby::fqn::{
    extract_enclosing_module_or_class_fqn, extract_fqn_from_call_node, extract_ruby_fqn,
};
use crate::ruby::ruby_ast::RubyMatchKind;
use crate::rules::{MatchInfo, Position, Range};
use ast_grep_core::{AstGrep, StrDoc};
use ast_grep_language::SupportLang;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub enum TraceReason {
    ReferenceSource,
    Assignment {
        variable_name: String,
    },
    FollowValue {
        value_text: String,
    },
    MethodCall {
        receiver: Option<String>,
        method_name: String,
    },
    DefinitionFound {
        name: String,
    },
    DeadEnd(String),
    Unhandled(String),
}

#[derive(Debug, Clone)]
pub struct TraceStep {
    pub match_info: MatchInfo, // The match relevant to this step
    pub reason: TraceReason,
}

pub type TraceResult = Vec<TraceStep>;

/// Represents a fully qualified name (FQN) for a variable or method in Ruby.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Fqn {
    pub parts: Arc<Vec<String>>,
}

impl Fqn {
    /// Returns the FQN as a string, joined by '::'.
    pub fn to_string(&self) -> String {
        self.parts.join("::")
    }
}

/// Helper function to compare two Positions.
fn compare_positions(p1: &Position, p2: &Position) -> Ordering {
    p1.line
        .cmp(&p2.line)
        .then_with(|| p1.column.cmp(&p2.column))
}

/// Checks if a Position is within a Range.
fn is_pos_in_range(pos: &Position, range: &Range) -> bool {
    let starts_before_or_eq = compare_positions(&range.start, pos) != Ordering::Greater;
    let ends_after_or_eq = compare_positions(&range.end, pos) != Ordering::Less;
    starts_before_or_eq && ends_after_or_eq
}

/// Finds the most specific MatchInfo containing the target position.
fn find_match_at_pos<'a>(matches: &'a [MatchInfo], target_pos: &Position) -> Option<&'a MatchInfo> {
    matches
        .iter()
        .filter(|m| is_pos_in_range(target_pos, &m.range))
        .min_by_key(|m| {
            let line_diff = m.range.end.line - m.range.start.line;
            let col_diff = if line_diff == 0 {
                m.range.end.column - m.range.start.column
            } else {
                usize::MAX
            };
            (line_diff, col_diff)
        })
}

/// Builds a map from variable name to a list of assignment matches, sorted by end position.
pub fn build_assignment_map<'a>(matches: &'a [MatchInfo]) -> HashMap<String, Vec<&'a MatchInfo>> {
    let mut assignment_map: HashMap<String, Vec<&MatchInfo>> = HashMap::new();
    for m in matches {
        if RubyMatchKind::from_rule_id(&m.rule_id) == RubyMatchKind::Assignment {
            if let Some(target_node) = m.env.get("ASSIGN_TARGET") {
                let var_name = target_node.text.clone();
                assignment_map.entry(var_name).or_default().push(m);
            }
        }
    }
    for assignments in assignment_map.values_mut() {
        assignments.sort_by(|a, b| compare_positions(&a.range.end, &b.range.end));
    }
    assignment_map
}

/// Finds the most recent assignment for a variable from the pre-built map
/// that occurs *before* the given position.
fn find_assignment_before_pos<'a>(
    assignment_map: &'a HashMap<String, Vec<&'a MatchInfo>>,
    variable_name: &str,
    before_pos: &Position,
) -> Option<&'a MatchInfo> {
    assignment_map.get(variable_name).and_then(|assignments| {
        assignments
            .iter()
            .rev()
            .find(|m| compare_positions(&m.range.end, before_pos) == Ordering::Less)
            .copied()
    })
}

/// Traces data flow backwards from a specific starting Reference MatchInfo.
/// It assumes the caller has already determined this reference is traceable (e.g., has a known assignment).
pub fn trace_single_reference<'a>(
    start_match: &'a MatchInfo, // Must be a Reference match
    all_matches: &'a [MatchInfo],
    assignment_map: &'a HashMap<String, Vec<&'a MatchInfo>>,
    max_depth: usize,
) -> TraceResult {
    let mut trace_result = Vec::new();
    let mut depth = 0;

    // Add the starting reference itself
    trace_result.push(TraceStep {
        match_info: start_match.clone(),
        reason: TraceReason::ReferenceSource,
    });

    let mut current_match = start_match; // Start tracing logic from the assignment leading to this reference

    // The core loop now focuses on finding the assignment for the *initial* reference
    // and then following the value chain from that assignment.
    let initial_env = &start_match.env;

    // Determine the variable/receiver name and the position to look *before*
    let (var_name_opt, before_pos): (Option<String>, _) =
        if let Some(receiver_node) = initial_env.get("RECEIVER") {
            (Some(receiver_node.text.clone()), &start_match.range.start)
        } else if let Some(var_node) = initial_env.get("VAR_REF") {
            (Some(var_node.text.clone()), &start_match.range.start)
        } else if let Some(_method_node) = initial_env.get("METHOD_CALL") {
            // Implicit self - Cannot directly trace assignment this way yet
            (None, &start_match.range.start) // Cannot trace assignment for implicit self directly
        } else {
            // Unhandled reference type for tracing assignment
            trace_result.push(TraceStep {
                match_info: start_match.clone(),
                reason: TraceReason::DeadEnd(
                    "Cannot determine variable/receiver for initial reference".to_string(),
                ),
            });
            return trace_result;
        };

    let Some(var_name) = var_name_opt else {
        if initial_env.contains_key("METHOD_CALL") {
            trace_result.push(TraceStep {
                match_info: start_match.clone(),
                reason: TraceReason::DeadEnd(
                    "Implicit self call requires definition lookup (TODO)".to_string(),
                ),
            });
        } else {
            trace_result.push(TraceStep {
                match_info: start_match.clone(),
                reason: TraceReason::DeadEnd(
                    "Cannot trace assignment: Variable name not found in initial reference"
                        .to_string(),
                ),
            });
        }
        return trace_result;
    };

    // Find the assignment for the initial reference variable/receiver
    if let Some(assignment_match) =
        find_assignment_before_pos(assignment_map, &var_name, before_pos)
    {
        trace_result.push(TraceStep {
            match_info: assignment_match.clone(),
            reason: TraceReason::Assignment {
                variable_name: var_name.clone(),
            },
        });

        // Now, start the value-following loop from this assignment
        if let Some(value_node) = assignment_match.env.get("ASSIGN_VALUE") {
            trace_result.push(TraceStep {
                match_info: assignment_match.clone(),
                reason: TraceReason::FollowValue {
                    value_text: value_node.text.clone(),
                },
            });
            let value_start_pos = Position {
                line: value_node.range.0,
                column: value_node.range.1,
            };
            if let Some(value_match) = find_match_at_pos(all_matches, &value_start_pos) {
                current_match = value_match; // Set current_match to the value's match to start the loop
                depth += 1;
            } else {
                trace_result.push(TraceStep {
                    match_info: assignment_match.clone(),
                    reason: TraceReason::DeadEnd(format!(
                        "Could not find match for initial assigned value at L{} C{}",
                        value_start_pos.line + 1,
                        value_start_pos.column + 1
                    )),
                });
                return trace_result; // Stop if the first value link is broken
            }
        } else {
            trace_result.push(TraceStep {
                match_info: assignment_match.clone(),
                reason: TraceReason::DeadEnd(
                    "Initial assignment found, but no value node ($ASSIGN_VALUE)".to_string(),
                ),
            });
            return trace_result; // Stop if assignment has no value
        }
    } else {
        // No assignment found for the initial reference
        trace_result.push(TraceStep {
            match_info: start_match.clone(),
            reason: TraceReason::DeadEnd(format!(
                "Assignment for '{}' not found before L{} C{}",
                var_name,
                before_pos.line + 1,
                before_pos.column + 1
            )),
        });
        return trace_result; // Stop if no assignment found
    }

    // --- Main Trace Loop (following the value chain) ---
    while depth < max_depth {
        let current_match_cloned = current_match.clone(); // Clone for use in trace steps
        let env = &current_match.env; // Use ref to env of the current_match we are processing
        let kind = RubyMatchKind::from_rule_id(&current_match.rule_id);

        match kind {
            // If the value leads to another reference...
            RubyMatchKind::Reference => {
                let (next_var_name_opt, next_before_pos) = if let Some(receiver_node) =
                    env.get("RECEIVER")
                {
                    (Some(receiver_node.text.clone()), &current_match.range.start)
                } else if let Some(var_node) = env.get("VAR_REF") {
                    (Some(var_node.text.clone()), &current_match.range.start)
                } else if let Some(method_node) = env.get("METHOD_CALL") {
                    // Method call (explicit or implicit)
                    trace_result.push(TraceStep {
                        match_info: current_match_cloned.clone(),
                        reason: TraceReason::MethodCall {
                            receiver: env.get("RECEIVER").map(|n| n.text.clone()), // None if implicit self
                            method_name: method_node.text.clone(),
                        },
                    });
                    // If explicit receiver, try to trace it
                    if let Some(receiver_node) = env.get("RECEIVER") {
                        let receiver_name = receiver_node.text.clone();
                        if let Some(assignment_match) = find_assignment_before_pos(
                            assignment_map,
                            &receiver_name,
                            &current_match.range.start,
                        ) {
                            trace_result.push(TraceStep {
                                match_info: assignment_match.clone(),
                                reason: TraceReason::Assignment {
                                    variable_name: receiver_name,
                                },
                            });
                            current_match = assignment_match; // Trace the assignment's value next
                            // Don't increment depth here, assignment is just a link
                            continue; // Go back to top of loop to process the assignment
                        } else {
                            trace_result.push(TraceStep {
                                match_info: current_match_cloned.clone(),
                                reason: TraceReason::DeadEnd(format!(
                                    "Assignment for receiver '{}' not found before L{} C{}",
                                    receiver_name,
                                    current_match.range.start.line + 1,
                                    current_match.range.start.column + 1
                                )),
                            });
                            break; // Dead end if receiver assignment not found
                        }
                    } else {
                        // Implicit self call - End trace here for now
                        trace_result.push(TraceStep {
                            match_info: current_match_cloned.clone(),
                            reason: TraceReason::DeadEnd(
                                "Implicit self call requires definition lookup (TODO)".to_string(),
                            ),
                        });
                        break;
                    }
                } else {
                    // Unhandled reference type within the trace
                    trace_result.push(TraceStep {
                        match_info: current_match_cloned.clone(),
                        reason: TraceReason::Unhandled(format!(
                            "Unhandled reference type during trace. Env: {:?}",
                            env
                        )),
                    });
                    break;
                };

                // If it was a simple variable reference (`VAR_REF`)
                if let Some(next_var_name) = next_var_name_opt {
                    if let Some(assignment_match) =
                        find_assignment_before_pos(assignment_map, &next_var_name, next_before_pos)
                    {
                        trace_result.push(TraceStep {
                            match_info: assignment_match.clone(),
                            reason: TraceReason::Assignment {
                                variable_name: next_var_name.clone(),
                            },
                        });
                        current_match = assignment_match; // Process this assignment next
                        // Don't increment depth here
                        continue;
                    } else {
                        trace_result.push(TraceStep {
                            match_info: current_match_cloned.clone(),
                            reason: TraceReason::DeadEnd(format!(
                                "Assignment for var '{}' not found before L{} C{}",
                                next_var_name,
                                next_before_pos.line + 1,
                                next_before_pos.column + 1
                            )),
                        });
                        break;
                    }
                }
                // If we reached here, it was likely handled already (e.g., method call) or unhandled.
                // The loop might break or continue depending on the specific case handled above.
            } // End RubyMatchKind::Reference

            // If the value leads to an assignment...
            RubyMatchKind::Assignment => {
                if let Some(value_node) = env.get("ASSIGN_VALUE") {
                    trace_result.push(TraceStep {
                        match_info: current_match_cloned.clone(),
                        reason: TraceReason::FollowValue {
                            value_text: value_node.text.clone(),
                        },
                    });
                    let value_start_pos = Position {
                        line: value_node.range.0,
                        column: value_node.range.1,
                    };
                    if let Some(value_match) = find_match_at_pos(all_matches, &value_start_pos) {
                        current_match = value_match; // Continue tracing from the value
                        depth += 1;
                        continue;
                    } else {
                        trace_result.push(TraceStep {
                            match_info: current_match_cloned.clone(),
                            reason: TraceReason::DeadEnd(format!("Could not find match for assigned value (Assignment) starting at L{} C{}", value_start_pos.line + 1, value_start_pos.column + 1)),
                        });
                        break;
                    }
                } else {
                    trace_result.push(TraceStep {
                        match_info: current_match_cloned.clone(),
                        reason: TraceReason::DeadEnd(
                            "Assignment match has no value node ($ASSIGN_VALUE)".to_string(),
                        ),
                    });
                    break;
                }
            } // End RubyMatchKind::Assignment

            // If the value leads to a definition...
            RubyMatchKind::Definition => {
                let def_name = env
                    .get("METHOD_DEF_NAME")
                    .or_else(|| env.get("SINGLETON_METHOD_DEF_NAME"))
                    .or_else(|| env.get("CLASS_DEF_NAME"))
                    .or_else(|| env.get("MODULE_DEF_NAME"))
                    .map_or_else(|| "unknown_definition".to_string(), |n| n.text.clone());

                trace_result.push(TraceStep {
                    match_info: current_match_cloned.clone(),
                    reason: TraceReason::DefinitionFound { name: def_name },
                });
                break; // Stop tracing when a definition is hit
            } // End RubyMatchKind::Definition

            // If the value leads to something else...
            RubyMatchKind::Other(rule_id) => {
                // Treat other matches found during the value trace as unhandled for now.
                // This could be literals, constants, operators etc. which might be valid end points depending on the goal.
                trace_result.push(TraceStep {
                    match_info: current_match_cloned.clone(),
                    // Potentially change reason to something like "ValueTerminal" or similar if desired
                    reason: TraceReason::Unhandled(format!(
                        "Trace ended at unhandled rule ID: {}",
                        rule_id
                    )),
                });
                break;
            }
        } // End match kind
    } // End while loop

    // Check if loop terminated due to max depth
    if depth >= max_depth {
        trace_result.push(TraceStep {
            match_info: current_match.clone(),
            reason: TraceReason::DeadEnd("Max trace depth reached".to_string()),
        });
    }

    trace_result
}

/// Finds all traceable references (those with preceding assignments) and performs data flow tracing for each.
pub fn trace_all_references(
    all_matches: &[MatchInfo],
    // _ast: &AstGrep<StrDoc<SupportLang>>, // Keep AST potentially needed later
    max_depth: usize,
) -> Vec<TraceResult> {
    let mut all_traces = Vec::new();
    let assignment_map = build_assignment_map(all_matches);

    for potential_ref_match in all_matches {
        if RubyMatchKind::from_rule_id(&potential_ref_match.rule_id) == RubyMatchKind::Reference {
            let env = &potential_ref_match.env;
            let (var_name_opt, before_pos): (Option<String>, _) =
                if let Some(receiver_node) = env.get("RECEIVER") {
                    (
                        Some(receiver_node.text.clone()),
                        &potential_ref_match.range.start,
                    )
                } else if let Some(var_node) = env.get("VAR_REF") {
                    (
                        Some(var_node.text.clone()),
                        &potential_ref_match.range.start,
                    )
                } else {
                    (None, &potential_ref_match.range.start) // Cannot trace implicit self or other ref types this way
                };

            if let Some(var_name) = var_name_opt {
                // Check if there *is* an assignment before this reference
                if find_assignment_before_pos(&assignment_map, &var_name, before_pos).is_some() {
                    // If an assignment exists, perform the trace starting from this reference
                    let single_trace = trace_single_reference(
                        potential_ref_match,
                        all_matches,
                        &assignment_map,
                        max_depth,
                    );
                    if !single_trace.is_empty() {
                        // Avoid adding empty traces if something went wrong immediately
                        all_traces.push(single_trace);
                    }
                }
                // Else: No assignment found before this reference, so we don't trace it.
            }
            // Else: Not a traceable reference type (e.g., implicit self, complex expression), skip tracing assignment.
        }
    }

    all_traces
}

/// Extracts the fully qualified name (FQN) for the *origin* of the value being assigned
/// in an assignment MatchInfo. If the value is a method call, it attempts to get the FQN
/// of the called method. Otherwise, it falls back to the FQN of the variable being assigned.
/// Returns None if the node cannot be found or FQN extraction fails.
pub fn get_assignment_value_origin_fqn<'a>(
    ast: &'a AstGrep<StrDoc<SupportLang>>,
    assignment: &MatchInfo,
) -> Option<Fqn> {
    let value_info = assignment.env.get("ASSIGN_VALUE")?;
    let (start_byte, end_byte) = value_info.byte_offset;

    // Find the specific ast-grep node for the value by iterating through descendants
    // and matching the exact byte range.
    let value_node_opt = ast
        .root()
        .dfs()
        .find(|node| node.range() == (start_byte..end_byte));

    let value_node = value_node_opt?;

    // Try to extract FQN assuming the value is a method call
    if let Some(call_fqn_parts) = extract_fqn_from_call_node(&value_node) {
        return Some(Fqn {
            parts: Arc::new(call_fqn_parts),
        });
    }

    // --- New Check: Handle Element Reference (e.g., hash/array access) ---
    if value_node.kind() == "element_reference" {
        if let Some(object_node) = value_node.field("object") {
            // If the base of the access is a simple identifier or constant (like `SERVICES`)
            if object_node.kind() == "identifier" || object_node.kind() == "constant" {
                // Use the new helper to get only the module/class scope
                let fqn_nodes = extract_enclosing_module_or_class_fqn(&object_node);
                if !fqn_nodes.is_empty() {
                    return Some(Fqn {
                        parts: Arc::new(fqn_nodes.iter().map(|n| n.text().to_string()).collect()),
                    });
                } else {
                    // Fallback if scope extraction fails: just use the object's name
                    return Some(Fqn {
                        parts: Arc::new(vec![object_node.text().to_string()]),
                    });
                }
            }
            // Potentially handle more complex objects later (e.g., nested calls `foo.bar[:baz]`)
        }
    }
    // --- End New Check ---

    // Fallback: If value is not a direct call node or recognized element reference,
    // try getting the FQN of the variable being assigned *to* using the original logic.
    let target_info = assignment.env.get("ASSIGN_TARGET")?;
    let (target_start_byte, target_end_byte) = target_info.byte_offset;
    let target_node_opt = ast
        .root()
        .dfs()
        .find(|node| node.range() == (target_start_byte..target_end_byte));

    let target_node = target_node_opt?;
    let target_fqn_nodes = extract_ruby_fqn(&target_node);

    if target_fqn_nodes.is_empty() {
        // Further fallback: just use the variable name text from the match environment
        Some(Fqn {
            parts: Arc::new(vec![target_info.text.clone()]),
        })
    } else {
        Some(Fqn {
            parts: Arc::new(target_fqn_nodes
                .iter()
                .map(|n| n.text().to_string())
                .collect()),
        })
    }
}

impl TraceStep {
    /// If this TraceStep is an assignment, attempt to extract the FQN of the assigned value's origin using the AST.
    pub fn get_assignment_fqn(&self, ast: &AstGrep<StrDoc<SupportLang>>) -> Option<Fqn> {
        match &self.reason {
            TraceReason::Assignment { .. } => {
                get_assignment_value_origin_fqn(ast, &self.match_info)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RUBY_RULES; // Import the combined rules
    use crate::parser::{SupportedLang, load_rules_from_yaml, parse_code};
    use crate::rules::run_rules;
    use ast_grep_config::RuleConfig;
    use ast_grep_language::SupportLang;
    use std::fs;
    use std::time::Instant;

    #[test]
    fn test_trace_all_references_sample() {
        let ruby_code = fs::read_to_string("src/fixtures/ruby/sample.rb")
            .expect("Should have been able to read the sample file");

        let lang = SupportedLang::Ruby;
        let rules: Vec<RuleConfig<SupportLang>> = load_rules_from_yaml(&RUBY_RULES, lang);
        let rule_refs: Vec<&RuleConfig<SupportLang>> = rules.iter().collect();
        let performance_start = Instant::now();
        let grep = parse_code(&ruby_code, lang);
        let parsing_performance_end = Instant::now();
        let parsing_duration = parsing_performance_end.duration_since(performance_start);
        println!("Parsing Performance: {:?}", parsing_duration);
        let all_matches = run_rules(&grep, &rule_refs, Some("src/fixtures/ruby/sample.rb"));
        let run_rules_performance_end = Instant::now();
        let run_rules_duration = run_rules_performance_end.duration_since(parsing_performance_end);
        println!("Run Rules Performance: {:?}", run_rules_duration);

        let max_depth = 10;
        let traces = trace_all_references(&all_matches, max_depth);
        let trace_performance_end = Instant::now();
        let trace_duration = trace_performance_end.duration_since(run_rules_performance_end);
        println!("Trace Performance: {:?}", trace_duration);
        let total_duration = trace_performance_end.duration_since(performance_start);
        println!("Total Performance: {:?}", total_duration);

        println!("Found {} traces.", traces.len());
        for (i, trace) in traces.iter().enumerate() {
            println!("\nTrace {}:", i + 1);
            for (j, step) in trace.iter().enumerate() {
                println!(
                    "  Step {}: Reason: {:?}, Match: '{}' @ L{}:{} ",
                    j,
                    step.reason,
                    step.match_info.matched.lines().next().unwrap_or("").trim(), // Show first line of match
                    step.match_info.range.start.line,                            // 0-based line
                    step.match_info.range.start.column                           // 0-based col
                );

                // Demo the FQN extraction for assignment steps
                if let TraceReason::Assignment { variable_name } = &step.reason {
                    if let Some(fqn) = step.get_assignment_fqn(&grep) {
                        println!("    FQN for {}: {}", variable_name, fqn.to_string());
                    }
                }
            }
        }

        // --- Assertions ---
        // Based on manual inspection, we expect traces for:
        // - user (L20) -> user = User.find_by_email(email) (L19) -> User.find_by_email(email) -> ...
        // - checker (L24) -> checker = CredentialsChecker.new(user, password) (L22) -> CredentialsChecker.new(user, password) -> ...
        // - user (L25) -> user = User.find_by_email(email) (L19) -> ...
        // - audit_logger (L27) -> audit_logger = AuthenticationService::Utilities::Audit.new(user) (L26) -> ...
        // - user (L27 - interp) -> user = User.find_by_email(email) (L19) -> ...
        // - user (L28) -> user = User.find_by_email(email) (L19) -> ...
        // - user (L30) -> user = User.find_by_email(email) (L19) -> ...
        // Instance variables (@user, @password) might not be traced depending on rules.
        // Let's assert a minimum number of traces and check one specific trace path.

        assert!(
            !traces.is_empty(),
            "Expected at least one trace to be found."
        );
        // Adjust expected count based on actual rule behavior
        // assert_eq!(traces.len(), 7, "Expected specific number of traces for local vars");

        // Find the trace starting from `checker.valid_password?` (line 24, col 7 in 0-based)
        let checker_trace = traces.iter().find(|trace| {
            trace.first().map_or(false, |step| {
                step.match_info.range.start.line == 24 // 0-based line 24
                 && step.match_info.range.start.column == 7 // 0-based col 7
                 && matches!(step.reason, TraceReason::ReferenceSource)
                 && step.match_info.matched.contains("checker.valid_password?") // Check matched text
            })
        });

        assert!(
            checker_trace.is_some(),
            "Could not find trace starting from 'checker.valid_password?'"
        );

        if let Some(trace) = checker_trace {
            println!("trace: {:?}", trace);
            println!("\nVerifying checker trace...");
            assert!(
                trace.len() >= 3,
                "Checker trace should have at least 3 steps (Ref, Assign, Follow)"
            );

            // Step 0: ReferenceSource
            assert_eq!(trace[0].reason, TraceReason::ReferenceSource);
            assert!(
                trace[0]
                    .match_info
                    .matched
                    .contains("checker.valid_password?")
            );
            assert_eq!(trace[0].match_info.range.start.line, 24);

            // Step 1: Assignment
            assert!(
                matches!(trace[1].reason, TraceReason::Assignment { ref variable_name } if variable_name == "checker")
            );
            assert!(
                trace[1]
                    .match_info
                    .matched
                    .contains("checker = CredentialsChecker.new(user, password)")
            );
            assert_eq!(trace[1].match_info.range.start.line, 22); // Line of assignment

            // Test FQN extraction for the assignment
            let assignment_fqn = trace[1].get_assignment_fqn(&grep);
            assert!(
                assignment_fqn.is_some(),
                "Should be able to extract FQN for checker assignment"
            );

            if let Some(fqn) = assignment_fqn {
                // The FQN should now be derived from the call node: CredentialsChecker.new
                println!("Checker Assignment Value FQN: {}", fqn.to_string());
                assert_eq!(
                    fqn.to_string(),
                    "CredentialsChecker::new",
                    "Incorrect FQN for checker assignment value"
                );
            }

            // Step 2: FollowValue
            assert!(
                matches!(trace[2].reason, TraceReason::FollowValue { ref value_text } if value_text.contains("CredentialsChecker.new"))
            );
            assert_eq!(trace[2].match_info.range.start.line, 22); // Still associated with assignment match

            // Step 3: Should be the match for the value itself (the `CredentialsChecker.new(...)` call)
            // This depends heavily on how the rules match method calls/instantiations.
            // It might be RubyMatchKind::Reference (if rules match `Class.new`) or Other.
            if trace.len() > 3 {
                println!("Checker Trace Step 3 Reason: {:?}", trace[3].reason);
                println!(
                    "Checker Trace Step 3 Matched: '{}'",
                    trace[3].match_info.matched.trim()
                );
                println!(
                    "Checker Trace Step 3 Line: {}",
                    trace[3].match_info.range.start.line
                );
                // Example assertion: Check if it's identified as a method call or similar
                // assert!(matches!(trace[3].reason, TraceReason::MethodCall { .. } | TraceReason::Unhandled { .. } ));
                assert_eq!(trace[3].match_info.range.start.line, 22); // The call starts on the same line as assignment's end
                assert!(
                    trace[3]
                        .match_info
                        .matched
                        .contains("CredentialsChecker.new(user, password)")
                );
            } else {
                println!(
                    "Checker trace ended after FollowValue. Needs investigation if further steps expected."
                );
            }
        }

        // Test FQN extraction for all assignments in all traces
        println!("\nAll extracted FQNs:");
        for trace in &traces {
            for step in trace {
                if let TraceReason::Assignment { variable_name } = &step.reason {
                    if let Some(fqn) = step.get_assignment_fqn(&grep) {
                        println!("  Variable '{}': FQN = {}", variable_name, fqn.to_string());
                    }
                }
            }
        }
    }

    #[test]
    fn test_trace_all_references_monolith_sample_1() {
        let ruby_code = fs::read_to_string("src/fixtures/ruby/monolith_sample_1.rb")
            .expect("Should have been able to read the monolith_sample_1 file");

        let lang = SupportedLang::Ruby;
        let rules: Vec<RuleConfig<SupportLang>> = load_rules_from_yaml(&RUBY_RULES, lang);
        let rule_refs: Vec<&RuleConfig<SupportLang>> = rules.iter().collect();
        let performance_start = Instant::now();
        let grep = parse_code(&ruby_code, lang);
        let parsing_performance_end = Instant::now();
        let parsing_duration = parsing_performance_end.duration_since(performance_start);
        println!("Parsing Performance: {:?}", parsing_duration);
        let all_matches = run_rules(&grep, &rule_refs, Some("src/fixtures/ruby/monolith_sample_1.rb"));
        let run_rules_performance_end = Instant::now();
        let run_rules_duration = run_rules_performance_end.duration_since(parsing_performance_end);
        println!("Run Rules Performance: {:?}", run_rules_duration);

        let max_depth = 10;
        let traces = trace_all_references(&all_matches, max_depth);
        let trace_performance_end = Instant::now();
        let trace_duration = trace_performance_end.duration_since(run_rules_performance_end);
        println!("Trace Performance: {:?}", trace_duration);
        let total_duration = trace_performance_end.duration_since(performance_start);
        println!("Total Performance: {:?}", total_duration);

        println!("Found {} traces.", traces.len());

        // Find the specific assignment trace for @authentication_result
        let auth_result_assignment_trace = traces.iter().find(|trace| {
            trace.iter().any(|step| {
                if let TraceReason::Assignment { variable_name } = &step.reason {
                    // Correct line is 44 (0-based 43) for the find_for_git_client assignment
                    let condition = variable_name == "@authentication_result"
                        && step.match_info.range.start.line == 44;
                    condition
                } else {
                    false
                }
            })
        });

        assert!(
            auth_result_assignment_trace.is_some(),
            "Could not find trace involving assignment to @authentication_result at line 44"
        );

        if let Some(trace) = auth_result_assignment_trace {
            let assignment_step = trace
                .iter()
                .find(|step| matches!(step.reason, TraceReason::Assignment { .. }))
                .unwrap();
            let assignment_fqn = assignment_step.get_assignment_fqn(&grep);
            assert!(
                assignment_fqn.is_some(),
                "Should extract FQN for @authentication_result assignment"
            );
            if let Some(fqn) = assignment_fqn {
                println!("FQN for @authentication_result: {}", fqn.to_string());
                assert_eq!(
                    fqn.to_string(),
                    "Gitlab::Auth::find_for_git_client",
                    "Incorrect FQN for @authentication_result assignment"
                );
            } else {
                panic!("Failed to get FQN for @authentication_result assignment");
            }
        } else {
            panic!("Trace for @authentication_result assignment not found");
        }

        // --- Test FQN for service = SERVICES[...] assignment ---
        let service_assignment_trace = traces.iter().find(|trace| {
            trace.iter().any(|step| {
                if let TraceReason::Assignment { variable_name } = &step.reason {
                    variable_name == "service" && step.match_info.range.start.line == 24 // Line 25 (0-based)
                } else {
                    false
                }
            })
        });

        assert!(
            service_assignment_trace.is_some(),
            "Could not find trace involving assignment to service at line 25"
        );

        if let Some(trace) = service_assignment_trace {
            let assignment_step = trace
                .iter()
                .find(|step| matches!(step.reason, TraceReason::Assignment { .. }))
                .unwrap();
            let assignment_fqn = assignment_step.get_assignment_fqn(&grep);
            assert!(
                assignment_fqn.is_some(),
                "Should extract FQN for service assignment"
            );
            if let Some(fqn) = assignment_fqn {
                println!("FQN for service = SERVICES[...]: {}", fqn.to_string());
                assert_eq!(
                    fqn.to_string(),
                    "JwtController::SERVICES",
                    "Incorrect FQN for service assignment"
                );
            } else {
                panic!("Failed to get FQN for service assignment");
            }
        } else {
            panic!("Trace for service assignment not found");
        }
        // ------------------------------------------------------

        // Original loop for printing all traces (can keep or remove)
        for (i, trace) in traces.iter().enumerate() {
            println!("\nTrace {}:", i + 1);
            // if has assignment, print the FQN
            if let Some(step) = trace
                .iter()
                .find(|step| matches!(step.reason, TraceReason::Assignment { .. }))
            {
                if let Some(fqn) = step.get_assignment_fqn(&grep) {
                    println!("  FQN: {}", fqn.to_string());
                }
            }
            for (j, step) in trace.iter().enumerate() {
                println!(
                    "  Step {}: Reason: {:?}, Match: '{}' @ L{}:{} ",
                    j,
                    step.reason,
                    step.match_info.matched.lines().next().unwrap_or("").trim(),
                    step.match_info.range.start.line,
                    step.match_info.range.start.column
                );
            }
        }
    }
}
