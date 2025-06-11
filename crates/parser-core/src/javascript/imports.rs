use crate::javascript::javascript_ast::JavaScriptMatchKind;
use crate::rules::MatchInfo;
use ast_grep_core::{Node, StrDoc};
use ast_grep_language::SupportLang;
use std::collections::HashMap;
use std::sync::Arc;

// Import ByteRange type alias
use crate::javascript::indexing::ByteRange;
// use crate::javascript::references::assignment_tracer::Fqn;

// Import NodeIndex for use in the public function return type and tests
use crate::javascript::indexing::NodeIndex;

pub struct Fqn {
    pub parts: Arc<Vec<String>>,
}

impl Fqn {
    /// Returns the FQN as a string, joined by '::'.
    pub fn to_string(&self) -> String {
        self.parts.join("::")
    }
}


pub struct DefinitionMatch<'a> {
    pub match_info: &'a MatchInfo,
    pub fqn: Option<Fqn>,
    pub name_node: Option<Node<'a, StrDoc<SupportLang>>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ImportType {
    Default,        // import React from 'react'
    Named,          // import { useState } from 'react'  
    NamedAlias,     // import { useState as hook } from 'react'
    Namespace,      // import * as React from 'react'
    SideEffect,     // import 'styles.css'
    RequireDefault, // const fs = require('fs')
    RequireNamed,   // const { readFile } = require('fs')
    RequireAlias,   // const { readFile: read } = require('fs')
    RequireSideEffect, // require('dotenv/config')
}

pub struct ImportMatch<'a> {
    pub match_info: &'a MatchInfo,
    pub import_type: ImportType,
    pub fqn: Option<Fqn>,              // Keep this! e.g., ["com.gitlab.example.logging", "Logger"]
    pub source_path: String,           // Raw import source: "com.gitlab.example.logging"
    pub local_name: Option<String>,    // Local identifier: "Logger"  
    pub original_name: Option<String>, // Original exported name (for aliases)
    pub name_node: Option<Node<'a, StrDoc<SupportLang>>>,
    pub source_node: Option<Node<'a, StrDoc<SupportLang>>>,
}

/// Finds import matches using precomputed FQN and NodeIndex maps.
pub fn find_imports<'a>(
    matches: &'a [MatchInfo],
    node_fqn_map: &'a HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    node_index: &'a NodeIndex<'a>,
) -> Vec<ImportMatch<'a>> {
    let mut import_results = Vec::new();

    for m in matches {
        if JavaScriptMatchKind::from_rule_id(&m.rule_id) == JavaScriptMatchKind::Import {
            // Extract source path (should be present in all import patterns)
            let source_path = m.env.get("SOURCE")
                .map(|s| s.text.clone())
                .unwrap_or_else(|| "unknown".to_string());

            // Get source node for FQN lookup
            let source_node = m.env.get("SOURCE")
                .and_then(|source_info| node_index.get(source_info.byte_offset));

            // Determine import type and extract relevant names
            let (import_type, local_name, original_name, name_node) = 
                determine_import_info(m, node_index);

            // Build FQN - prioritize name node, fallback to source node
            let (fqn, primary_node) = if let Some(name_info) = m.env.get("ALIAS")
                .or_else(|| m.env.get("DEFAULT_NAME"))
                .or_else(|| m.env.get("ORIGINAL"))
                .or_else(|| m.env.get("VAR_NAME"))
                .or_else(|| m.env.get("NAMESPACE_ALIAS"))
            {
                // Use name node for FQN lookup
                let byte_range = name_info.byte_offset;
                if let Some((node, fqn_parts_arc)) = node_fqn_map.get(&byte_range) {
                    (Some(Fqn { parts: Arc::clone(fqn_parts_arc) }), Some(node.clone()))
                } else {
                    println!("WARN: FQN not found for import name at range {:?}", byte_range);
                    (None, node_index.get(byte_range))
                }
            } else if let Some(source_info) = m.env.get("SOURCE") {
                // Fallback to source node for side-effect imports
                let byte_range = source_info.byte_offset;
                if let Some((node, fqn_parts_arc)) = node_fqn_map.get(&byte_range) {
                    (Some(Fqn { parts: Arc::clone(fqn_parts_arc) }), Some(node.clone()))
                } else {
                    println!("WARN: FQN not found for import source at range {:?}", byte_range);
                    (None, node_index.get(byte_range))
                }
            } else {
                (None, None)
            };

            import_results.push(ImportMatch {
                match_info: m,
                import_type,
                fqn,
                source_path,
                local_name,
                original_name,
                name_node: name_node.or(primary_node),
                source_node,
            });
        }
    }

    import_results
}

/// Helper function to determine import type and extract names
fn determine_import_info<'a>(
    match_info: &'a MatchInfo,
    node_index: &'a NodeIndex<'a>,
) -> (ImportType, Option<String>, Option<String>, Option<Node<'a, StrDoc<SupportLang>>>) {
    let env = &match_info.env;

    // Check for aliased imports first (highest priority)
    if let Some(alias_info) = env.get("ALIAS") {
        let local_name = Some(alias_info.text.clone());
        let original_name = env.get("ORIGINAL").map(|o| o.text.clone());
        let name_node = node_index.get(alias_info.byte_offset);
        
        let import_type = if env.contains_key("VAR_NAME") {
            ImportType::RequireAlias
        } else {
            ImportType::NamedAlias
        };
        
        return (import_type, local_name, original_name, name_node);
    }

    // Check for namespace imports
    if let Some(namespace_info) = env.get("NAMESPACE_ALIAS") {
        let local_name = Some(namespace_info.text.clone());
        let name_node = node_index.get(namespace_info.byte_offset);
        return (ImportType::Namespace, local_name, None, name_node);
    }

    // Check for default imports
    if let Some(default_info) = env.get("DEFAULT_NAME") {
        let local_name = Some(default_info.text.clone());
        let name_node = node_index.get(default_info.byte_offset);
        return (ImportType::Default, local_name, None, name_node);
    }

    // Check for named imports or require destructuring
    if let Some(original_info) = env.get("ORIGINAL") {
        let local_name = Some(original_info.text.clone());
        let original_name = Some(original_info.text.clone());
        let name_node = node_index.get(original_info.byte_offset);
        
        let import_type = if env.contains_key("VAR_NAME") {
            ImportType::RequireNamed
        } else {
            ImportType::Named
        };
        
        return (import_type, local_name, original_name, name_node);
    }

    // Check for simple require assignment
    if let Some(var_info) = env.get("VAR_NAME") {
        let local_name = Some(var_info.text.clone());
        let name_node = node_index.get(var_info.byte_offset);
        return (ImportType::RequireDefault, local_name, None, name_node);
    }

    // Side-effect import (no local binding)
    let import_type = if match_info.rule_id.contains("require") {
        ImportType::RequireSideEffect
    } else {
        ImportType::SideEffect
    };
    
    (import_type, None, None, None)
}



#[cfg(test)]
mod js_import_tests {
    use super::*;
    use crate::parser::{parse_code, SupportedLang};
    use crate::javascript::indexing::build_fqn_and_node_indices;
    use crate::javascript::javascript_ast::RULES_CONFIG;
    use crate::rules::run_rules;
    use ast_grep_config::RuleConfig;
    use ast_grep_core::AstGrep;
    use std::fs;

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
        let lang = SupportedLang::JavaScript;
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
    fn js_test_imports() {
        // ensure_fixture_dir();
        let code_path = "src/fixtures/javascript/sample.js";
        let code_str = fs::read_to_string(code_path)
            .expect("Unable to read file");
        // fs::write(fixture_path, fixture_code).expect("Unable to write fixture file");

        // Use the helper to get owned data
        let (all_matches, node_fqn_map, node_index_map) =
            run_test_analysis(&code_str, code_path);
        
        for m in all_matches {
            println!("Found JS import: {:?}", m.matched);

        }

        // // Leak the owned data to get 'static references
        // let leaked_matches: &'static Vec<MatchInfo> = Box::leak(Box::new(all_matches));
        // let leaked_fqn_map: &'static HashMap<_, _> = Box::leak(Box::new(node_fqn_map));
        // let leaked_node_index_map: &'static HashMap<_, _> = Box::leak(Box::new(node_index_map));

        // // Create NodeIndex struct from the leaked map
        // let node_index = crate::javascript::indexing::NodeIndex::new_ref(leaked_node_index_map);

        // // Call the modified find_definitions function
        // let imports = find_imports(leaked_matches, leaked_fqn_map, &node_index);
        // println!("imports len {:?}", imports.len());

        // for i in imports {
        //     println!("Found JS import: {:?}", i.fqn.map(|f| f.to_string()));
        // }
    }
}



// UTILS
//Clean up source path by removing quotes
pub fn clean_source_path(raw_source: &str) -> String {
    raw_source.trim_matches(|c| c == '"' || c == '\'' || c == '`').to_string()
}

/// Handle various import patterns and build FQNs for imported identifiers
pub fn handle_import_fqns<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    node_fqn_map: &mut HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    node_index_map: &mut HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    let node_kind = node.kind();

    match node_kind.as_ref() {
        // Handle import statements
        "import_statement" => {
            if let Some(source_node) = node.field("source") {
                let source_path = clean_source_path(source_node.text().into_owned().as_str());
                
                // Handle different import clause types
                if let Some(import_clause) = node.children().find(|n| n.kind() == "import_clause") {
                    handle_import_clause(import_clause, &source_path, node_fqn_map, node_index_map);
                } else {
                    // Side effect import: import 'module'
                    let fqn_parts = vec!["@import".to_string(), source_path.clone()];
                    let source_range = (source_node.range().start, source_node.range().end);
                    node_fqn_map.insert(source_range, (source_node.clone(), Arc::new(fqn_parts)));
                }
            }
        },
        
        // Handle require() calls in variable declarations
        "variable_declarator" => {
            handle_require_declarator(node, node_fqn_map, node_index_map);
        },
        
        // Handle standalone require() calls
        "call_expression" => {
            if let Some(function_node) = node.field("function") {
                if function_node.text() == "require" {
                    if let Some(args_node) = node.field("arguments") {
                        if let Some(source_node) = args_node.children().find(|n| n.kind() == "string") {
                            let source_path = clean_source_path(source_node.text().into_owned().as_str());
                            let fqn_parts = vec!["@require".to_string(), source_path];
                            let source_range = (source_node.range().start, source_node.range().end);
                            node_fqn_map.insert(source_range, (source_node.clone(), Arc::new(fqn_parts)));
                        }
                    }
                }
            }
        },
        
        _ => {}
    }
}

/// Handle import clause (named imports, default imports, namespace imports)
pub fn handle_import_clause<'a>(
    import_clause: Node<'a, StrDoc<SupportLang>>,
    source_path: &str,
    node_fqn_map: &mut HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    node_index_map: &mut HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    for child in import_clause.children() {
        match child.kind().as_ref() {
            // Default import: import DEFAULT from 'source'
            "identifier" => {
                let import_name = child.text().to_string();
                let fqn_parts = vec!["@import".to_string(), source_path.to_string(), "@default".to_string(), import_name];
                let name_range = (child.range().start, child.range().end);
                node_fqn_map.insert(name_range, (child.clone(), Arc::new(fqn_parts)));
            },
            
            // Named imports: import { name1, name2 as alias } from 'source'
            "named_imports" => {
                handle_named_imports(child, source_path, node_fqn_map, node_index_map);
            },
            
            // Namespace import: import * as ns from 'source'
            "namespace_import" => {
                if let Some(identifier) = child.children().find(|n| n.kind() == "identifier") {
                    let namespace_name = identifier.text().to_string();
                    let fqn_parts = vec!["@import".to_string(), source_path.to_string(), "@namespace".to_string(), namespace_name];
                    let name_range = (identifier.range().start, identifier.range().end);
                    node_fqn_map.insert(name_range, (identifier.clone(), Arc::new(fqn_parts)));
                }
            },
            
            _ => {}
        }
    }
}

/// Handle named imports within import statement
fn handle_named_imports<'a>(
    named_imports: Node<'a, StrDoc<SupportLang>>,
    source_path: &str,
    node_fqn_map: &mut HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    node_index_map: &mut HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    for child in named_imports.children() {
        if child.kind() == "import_specifier" {
            // Check if it has an alias
            if let Some(alias_node) = child.field("alias") {
                // Aliased import: import { original as alias } from 'source'
                if let Some(name_node) = child.field("name") {
                    let original_name = name_node.text().to_string();
                    let alias_name = alias_node.text().to_string();
                    let fqn_parts = vec!["@import".to_string(), source_path.to_string(), original_name, "@as".to_string(), alias_name];
                    let alias_range = (alias_node.range().start, alias_node.range().end);
                    node_fqn_map.insert(alias_range, (alias_node.clone(), Arc::new(fqn_parts)));
                }
            } else if let Some(name_node) = child.field("name") {
                // Regular named import: import { name } from 'source'
                let import_name = name_node.text().to_string();
                let fqn_parts = vec!["@import".to_string(), source_path.to_string(), import_name];
                let name_range = (name_node.range().start, name_node.range().end);
                node_fqn_map.insert(name_range, (name_node.clone(), Arc::new(fqn_parts)));
            }
        }
    }
}

/// Handle destructured require patterns
pub fn handle_destructured_require<'a>(
    object_pattern: Node<'a, StrDoc<SupportLang>>,
    source_path: &str,
    node_fqn_map: &mut HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    node_index_map: &mut HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    for child in object_pattern.children() {
        match child.kind().as_ref() {
            // Shorthand: { name }
            "shorthand_property_identifier_pattern" => {
                let name = child.text().to_string();
                let fqn_parts = vec!["@require".to_string(), source_path.to_string(), name];
                let name_range = (child.range().start, child.range().end);
                node_fqn_map.insert(name_range, (child.clone(), Arc::new(fqn_parts)));
            },
            
            // Aliased: { original: alias }
            "pair_pattern" => {
                if let Some(key_node) = child.field("key") {
                    if let Some(value_node) = child.field("value") {
                        let original_name = key_node.text().to_string();
                        let alias_name = value_node.text().to_string();
                        let fqn_parts = vec!["@require".to_string(), source_path.to_string(), original_name, "@as".to_string(), alias_name];
                        let value_range = (value_node.range().start, value_node.range().end);
                        node_fqn_map.insert(value_range, (value_node.clone(), Arc::new(fqn_parts)));
                    }
                }
            },
            
            _ => {}
        }
    }
}

/// Extract source string from require/import call
pub fn get_require_source<'a>(call_node: Node<'a, StrDoc<SupportLang>>) -> Option<Node<'a, StrDoc<SupportLang>>> {
    if let Some(args_node) = call_node.field("arguments") {
        args_node.children().find(|n| n.kind() == "string")
    } else {
        None
    }
}

/// Handle require() calls in variable declarations
pub fn handle_require_declarator<'a>(
    declarator: Node<'a, StrDoc<SupportLang>>,
    node_fqn_map: &mut HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    node_index_map: &mut HashMap<ByteRange, Node<'a, StrDoc<SupportLang>>>,
) {
    if let Some(value_node) = declarator.field("value") {
        // Handle await require() or direct require()
        let call_node = if value_node.kind() == "await_expression" {
            value_node.children().find(|n| n.kind() == "call_expression")
        } else if value_node.kind() == "call_expression" {
            Some(value_node)
        } else {
            None
        };

        if let Some(call) = call_node {
            if let Some(function_node) = call.field("function") {
                if function_node.text() == "require" || function_node.text() == "import" {
                    if let Some(source_node) = get_require_source(call) {
                        let source_path = clean_source_path(source_node.text().into_owned().as_str());
                        
                        if let Some(name_node) = declarator.field("name") {
                            match name_node.kind().as_ref() {
                                // Single variable: const var = require('source')
                                "identifier" => {
                                    let var_name = name_node.text().to_string();
                                    let fqn_parts = vec!["@require".to_string(), source_path, var_name];
                                    let name_range = (name_node.range().start, name_node.range().end);
                                    node_fqn_map.insert(name_range, (name_node.clone(), Arc::new(fqn_parts)));
                                },
                                
                                // Destructured: const { a, b: alias } = require('source')
                                "object_pattern" => {
                                    handle_destructured_require(name_node, &source_path, node_fqn_map, node_index_map);
                                },
                                
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }
}




