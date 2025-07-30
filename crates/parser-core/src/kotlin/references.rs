use crate::{
    kotlin::{
        fqn::find_kotlin_fqn_for_node,
        kotlin_ast::KotlinMatchKind,
        symbols_table::{scope::Scope, table::KotlinSymbolTable, types::KotlinSymbolType},
        types::{
            KotlinFqn, KotlinNodeFqnMap, KotlinReferenceInfo, KotlinReferenceTarget,
            KotlinReferenceType, KotlinTargetResolution,
        },
    },
    references::ReferenceTarget,
    rules::{MatchWithNodes, MetaVarNode},
    utils::node_to_range,
};
use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use once_cell::sync::Lazy;
use rustc_hash::FxHashMap;

type AstNode<'a> = Node<'a, StrDoc<SupportLang>>;

/// Type-safe constants for capture variable names used in Kotlin reference rules
pub mod meta_vars {
    pub const FUNCTION_CALL_PATH: &str = "FUNCTION_CALL_PATH";
    pub const FUNCTION_CALL_NAME: &str = "FUNCTION_CALL_NAME";
    pub const FUNCTION_CALL: &str = "FUNCTION_CALL";
    pub const PROPERTY_REFERENCE_PATH: &str = "PROPERTY_REFERENCE_PATH";
    pub const PROPERTY_REFERENCE_NAME: &str = "PROPERTY_REFERENCE_NAME";
    pub const PROPERTY_REFERENCE: &str = "PROPERTY_REFERENCE";
}

/// Configuration for extracting different types of references
/// Each extractor is configured with a specific reference type and extraction function
#[derive(Debug)]
struct ReferenceExtractor {
    /// The type of reference this extractor handles
    reference_type: KotlinReferenceType,
    /// The function that extracts the reference name from the meta variable
    extract_name: fn(&FxHashMap<String, MetaVarNode>) -> Option<String>,
}

static REFERENCE_EXTRACTORS: Lazy<Vec<ReferenceExtractor>> = Lazy::new(|| {
    use meta_vars::*;

    vec![
        ReferenceExtractor {
            reference_type: KotlinReferenceType::MethodCall,
            extract_name: |env| env.get(FUNCTION_CALL_NAME).map(|node| node.text.clone()),
        },
        ReferenceExtractor {
            reference_type: KotlinReferenceType::PropertyReference,
            extract_name: |env| {
                env.get(PROPERTY_REFERENCE_NAME)
                    .map(|node| node.text.clone())
            },
        },
    ]
});

pub fn find_references(
    matches: &[MatchWithNodes],
    node_fqn_map: &KotlinNodeFqnMap,
    symbols: &KotlinSymbolTable,
) -> Vec<KotlinReferenceInfo> {
    let mut references = Vec::new();

    for match_item in matches {
        if KotlinMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != KotlinMatchKind::Reference
        {
            continue;
        }

        if let Some(reference_info) = extract_reference_info(match_item, node_fqn_map, symbols) {
            references.push(reference_info);
        }
    }

    references
}

fn extract_reference_info(
    match_item: &MatchWithNodes,
    node_fqn_map: &KotlinNodeFqnMap,
    symbols: &KotlinSymbolTable,
) -> Option<KotlinReferenceInfo> {
    let env = &match_item.match_info.meta_var_map;
    let raw_node = &match_item.raw_node;

    for extractor in &*REFERENCE_EXTRACTORS {
        let reference_name = match (extractor.extract_name)(env) {
            Some(name) => name,
            None => continue,
        };

        let mut reference_path = Vec::new();
        collect_navigation_path(raw_node, &mut reference_path);
        reference_path.pop();

        let closest_scope = get_closest_scope(raw_node, node_fqn_map);

        return Some(KotlinReferenceInfo {
            name: reference_name.clone(),
            range: match_item.match_info.range,
            reference_type: extractor.reference_type,
            target: resolve_reference_target(&reference_path, closest_scope, symbols),
            metadata: None,
        });
    }

    None
}

fn resolve_reference_target_v2(
    reference_path: &[String],
    closest_scope: Option<KotlinFqn>,
    symbols: &KotlinSymbolTable,
) -> KotlinReferenceTarget {
    // If there's no reference path, we can't resolve anything
    if reference_path.is_empty() {
        return ReferenceTarget::Unresolved();
    }

    let resolved_segments: Vec<KotlinTargetResolution> = Vec::new();
    let current_scope = Scope::from(closest_scope);

    // Try to resolve each segment of the reference path
    for segment in reference_path {
        let symbol = symbols.lookup(segment, &current_scope);

        // If we can't find the symbol, we can't resolve anything. Stop here.
        if symbol.is_none() {
            break;
        }

        let symbol = symbol.unwrap();
    }

    todo!()
}

fn resolve_reference_target(
    reference_path: &[String],
    closest_scope: Option<KotlinFqn>,
    symbols: &KotlinSymbolTable,
) -> KotlinReferenceTarget {
    // If there's no reference path, we can't resolve anything
    if reference_path.is_empty() {
        return ReferenceTarget::Unresolved();
    }

    // Use the closest scope, or create a minimal root scope if none provided
    let starting_scope = Scope::from(closest_scope);

    // Try to resolve each segment of the reference path
    let mut resolved_segments: Vec<KotlinTargetResolution> = Vec::new();
    let mut current_scope = starting_scope;

    for (i, segment_name) in reference_path.iter().enumerate() {
        if let Some(symbol) = symbols.lookup(segment_name, &current_scope) {
            // Store the resolved symbol for this segment
            match &symbol.read(|data| data.resolved_type.clone()) {
                KotlinSymbolType::Definition(def_info) => {
                    resolved_segments.push(KotlinTargetResolution::Definition(def_info.clone()));

                    // Search the next segment in the definition's scope.
                    current_scope = Scope::from(def_info.fqn.clone().unwrap());
                }
                KotlinSymbolType::Import(import_info) => {
                    resolved_segments
                        .push(KotlinTargetResolution::ImportedSymbol(import_info.clone()));
                }
                _ => {
                    if i == 0 {
                        // If we can't resolve the first segment, it's completely unresolved
                        return ReferenceTarget::Unresolved();
                    } else {
                        // If we resolved some segments but not this one, it's ambiguous
                        return ReferenceTarget::Ambiguous(resolved_segments);
                    }
                }
            }
        } else if i == 0 {
            // If we can't resolve the first segment, it's completely unresolved
            return ReferenceTarget::Unresolved();
        } else {
            // If we resolved some segments but not this one, it's ambiguous
            return ReferenceTarget::Ambiguous(resolved_segments);
        }
    }

    // If we successfully resolved all segments, return the final resolved target
    if let Some(final_resolution) = resolved_segments.last() {
        ReferenceTarget::Resolved(final_resolution.clone())
    } else {
        // This shouldn't happen if reference_path is not empty, but handle it gracefully
        ReferenceTarget::Unresolved()
    }
}

/// Recursively collects path segments from a navigation expression
fn collect_navigation_path(node: &AstNode, path_segments: &mut Vec<String>) {
    for child in node.children() {
        match child.kind().as_ref() {
            "simple_identifier" => path_segments.push(child.text().to_string()),
            "navigation_expression" => collect_navigation_path(&child, path_segments),
            _ => collect_navigation_path_from_grandchildren(&child, path_segments),
        }
    }
}

/// Helper function to collect identifiers from grandchildren nodes
fn collect_navigation_path_from_grandchildren(node: &AstNode, path_segments: &mut Vec<String>) {
    for grandchild in node.children() {
        match grandchild.kind().as_ref() {
            "simple_identifier" => path_segments.push(grandchild.text().to_string()),
            "navigation_expression" => collect_navigation_path(&grandchild, path_segments),
            _ => {} // Continue to other children
        }
    }
}

// Helper function to get the closest scope to a node
fn get_closest_scope(raw_node: &AstNode, node_fqn_map: &KotlinNodeFqnMap) -> Option<KotlinFqn> {
    let mut current_node = Some(raw_node.clone());

    while let Some(node) = current_node {
        if node.kind() == "class_declaration"
            || node.kind() == "object_declaration"
            || node.kind() == "function_declaration"
        {
            let range = node_to_range(&node);
            let fqn = find_kotlin_fqn_for_node(range, node_fqn_map);

            if fqn.is_some() {
                return fqn;
            }
        }

        current_node = node.parent();
    }

    None
}

/// Pretty prints references in a tree-like format
fn pretty_print_references(references: &[KotlinReferenceInfo]) {
    println!("🔍 Reference Analysis Results");
    println!("═══════════════════════════════");

    if references.is_empty() {
        println!("  📝 No references found");
        return;
    }

    for (i, reference) in references.iter().enumerate() {
        let is_last = i == references.len() - 1;
        let prefix = if is_last { "└── " } else { "├── " };

        println!("{}📍 {}", prefix, reference.name);

        let continuation = if is_last { "    " } else { "│   " };

        // Print reference type
        println!(
            "{}├── 🏷️  Type: {:?}",
            continuation, reference.reference_type
        );

        // Print target resolution
        println!("{continuation}└── 🎯 Target:");
        print_target_resolution(&reference.target, &format!("{continuation}    "));
    }

    println!("\n📊 Summary: Found {} reference(s)", references.len());
}

/// Helper to print target resolution with proper indentation
fn print_target_resolution(target: &KotlinReferenceTarget, indent: &str) {
    use crate::references::ReferenceTarget;

    match target {
        ReferenceTarget::Resolved(resolution) => {
            println!("{indent}✅ Resolved:");
            print_resolution_details(resolution, &format!("{indent}  "));
        }
        ReferenceTarget::Ambiguous(resolutions) => {
            println!(
                "{}⚠️  Ambiguous ({} possible targets):",
                indent,
                resolutions.len()
            );
            for (i, resolution) in resolutions.iter().enumerate() {
                let is_last = i == resolutions.len() - 1;
                let sub_prefix = if is_last { "└── " } else { "├── " };
                println!("{indent}  {sub_prefix}");
                print_resolution_details(
                    resolution,
                    &format!("{}  {}  ", indent, if is_last { " " } else { "│" }),
                );
            }
        }
        ReferenceTarget::Unresolved() => {
            println!("{indent}❌ Unresolved");
        }
    }
}

/// Helper to print resolution details
fn print_resolution_details(resolution: &KotlinTargetResolution, indent: &str) {
    match resolution {
        KotlinTargetResolution::Definition(def) => {
            println!("{}🏗️  Definition: {}", indent, def.name);
            if let Some(fqn) = &def.fqn {
                let fqn_string: Vec<String> =
                    fqn.iter().map(|part| part.node_name.clone()).collect();
                println!("{}   📦 FQN: {}", indent, fqn_string.join("::"));
            }
            println!("{}   🏷️  Type: {:?}", indent, def.definition_type);
        }
        KotlinTargetResolution::ImportedSymbol(import) => {
            println!("{}📥 Import: {}", indent, import.import_path);
            if let Some(identifier) = &import.identifier {
                if let Some(alias) = &identifier.alias {
                    println!("{}   🏷️  Alias: {} -> {}", indent, alias, identifier.name);
                } else {
                    println!("{}   🏷️  Name: {}", indent, identifier.name);
                }
            }
            println!("{}   📦 Type: {:?}", indent, import.import_type);
        }
        KotlinTargetResolution::PartialResolution(segments) => {
            println!(
                "{}🔗 Partial Resolution ({} segments):",
                indent,
                segments.parts.len()
            );
            for (i, segment) in segments.parts.iter().enumerate() {
                let is_last = i == segments.parts.len() - 1;
                let sub_prefix = if is_last { "└── " } else { "├── " };
                println!("{}  {}{}", indent, sub_prefix, segment.name);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kotlin::definitions::find_definitions;
    use crate::kotlin::fqn::build_fqn_and_node_indices;
    use crate::kotlin::imports::find_imports;
    use crate::kotlin::symbols::build_symbol_table;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};

    #[test]
    fn test_reference_extraction_runs() {
        let code = r#"
            class MyOtherClass(val myProperty)
            data class MyDataClass(val otherClass: MyOtherClass)
            
            fun main(dataClass: MyDataClass) {
                println(dataClass.otherClass.myProperty)
            }
        "#;

        println!("Testing reference extraction with code");

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(code, Some("test.kt")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Kotlin);
        let matches = run_rules(&parse_result.ast, Some("test.kt"), &rule_manager);

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let definitions = find_definitions(&matches, &kotlin_node_fqn_map);
        let imports = find_imports(&matches);
        let symbols = build_symbol_table(&matches, &kotlin_node_fqn_map, &definitions, &imports);

        // Just run the function to make sure it doesn't panic
        let references = find_references(&matches, &kotlin_node_fqn_map, &symbols);

        pretty_print_references(&references);
    }
}
