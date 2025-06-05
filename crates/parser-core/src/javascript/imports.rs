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