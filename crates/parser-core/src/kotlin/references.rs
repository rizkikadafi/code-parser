use crate::{
    kotlin::{
        fqn::find_kotlin_fqn_for_node,
        kotlin_ast::KotlinMatchKind,
        symbols_table::{
            scope::Scope,
            table::KotlinSymbolTable,
            types::{KotlinSymbol, KotlinSymbolData, KotlinSymbolOrigin},
        },
        types::{
            KotlinExpressionPartType, KotlinFqn, KotlinNodeFqnMap, KotlinReferenceInfo,
            KotlinReferenceTarget, KotlinReferenceType, KotlinTargetResolution,
        },
    },
    references::ReferenceTarget,
    rules::MatchWithNodes,
    utils::node_to_range,
};
use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;

type AstNode<'a> = Node<'a, StrDoc<SupportLang>>;
type ExpressionSegment = (String, KotlinExpressionPartType);

/// Type-safe constants for capture variable names used in Kotlin reference rules
pub mod meta_vars {
    pub const FUNCTION_CALL: &str = "FUNCTION_CALL";
    pub const PROPERTY_REFERENCE: &str = "PROPERTY_REFERENCE";
}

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
    let raw_node = &match_item.raw_node;

    let mut reference_path = Vec::new();
    collect_call_segments(raw_node, &mut reference_path);

    if reference_path.is_empty() {
        return None;
    }

    let reference_type: KotlinReferenceType;
    if match_item
        .env_nodes
        .contains_key(meta_vars::PROPERTY_REFERENCE)
    {
        reference_type = KotlinReferenceType::PropertyReference;
    } else if match_item.env_nodes.contains_key(meta_vars::FUNCTION_CALL) {
        reference_type = KotlinReferenceType::MethodCall;
    } else {
        return None;
    }

    Some(KotlinReferenceInfo {
        name: reference_path.last().unwrap().0.to_string(),
        range: match_item.match_info.range,
        reference_type,
        target: resolve_reference_target(
            &reference_path,
            get_closest_scope(raw_node, node_fqn_map),
            symbols,
        ),
        metadata: None,
    })
}

fn resolve_reference_target(
    reference_path: &[ExpressionSegment],
    closest_scope: Option<KotlinFqn>,
    symbols: &KotlinSymbolTable,
) -> KotlinReferenceTarget {
    if reference_path.is_empty() {
        return ReferenceTarget::Unresolved();
    }

    let mut current_scope = Scope::from(closest_scope);
    let mut resolved_segments = Vec::new();

    for segment in reference_path {
        let found_symbols = resolve_segment_symbols(segment, &current_scope, symbols);

        match found_symbols.len() {
            0 => break, // Cannot resolve this segment, stop
            1 => {
                let symbol = found_symbols[0];

                if symbol.origin.is_unknown() {
                    return ReferenceTarget::Unresolved();
                }

                resolved_segments.push(symbol);

                // Update scope for next iteration
                if let Some(fqn) = &symbol.fqn {
                    current_scope = Scope::Fqn(fqn.clone());
                }
            }
            _ => {
                // Ambiguous - multiple symbols found
                let targets = found_symbols
                    .into_iter()
                    .filter(|symbol| !symbol.origin.is_unknown()) //
                    .map(symbol_to_target_resolution)
                    .collect();

                return ReferenceTarget::Ambiguous(targets);
            }
        }
    }

    // Return result based on resolution status
    match resolved_segments.len() {
        0 => ReferenceTarget::Unresolved(),
        1 => ReferenceTarget::Resolved(symbol_to_target_resolution(resolved_segments[0])),
        _ => {
            // Return the last segment as the resolved target
            let last_segment = resolved_segments.last().unwrap();
            ReferenceTarget::Resolved(symbol_to_target_resolution(last_segment))
        }
    }
}

/// Resolves all possible symbols for a given segment in the current scope
fn resolve_segment_symbols<'a>(
    segment: &ExpressionSegment,
    current_scope: &Scope,
    symbols: &'a KotlinSymbolTable,
) -> Vec<&'a KotlinSymbol> {
    let mut found_symbols = Vec::new();

    // Use the comprehensive resolve_symbol function for all segments
    if let Some(symbol) = resolve_symbol(segment, current_scope, symbols) {
        found_symbols.push(symbol);
    }

    found_symbols
}

/// Resolves a symbol by searching through the scope hierarchy, including super types and extension types
fn resolve_symbol<'a>(
    segment: &ExpressionSegment,
    current_scope: &Scope,
    symbols: &'a KotlinSymbolTable,
) -> Option<&'a KotlinSymbol> {
    let (name, part_type) = segment;

    // Check current scope
    if let Some(symbol) = symbols.lookup_strictly_in_scope(name, current_scope) {
        return Some(symbol);
    }

    // Check parent scope (lexical)
    if let Some(parent_scope) = current_scope.parent() {
        if let Some(symbol) = resolve_symbol(segment, &parent_scope, symbols) {
            return Some(symbol);
        }
    }

    // If we're in a class scope, check inheritance chain (super types and extension types)
    if let Scope::Fqn(fqn) = current_scope {
        if let Some(scope_symbol) = symbols.lookup_by_fqn(fqn) {
            match &scope_symbol.data {
                KotlinSymbolData::Class { super_types } => {
                    // Check super types
                    for super_type_id in super_types {
                        if let Some(super_symbol) = symbols.get_symbol(*super_type_id) {
                            if let Some(super_symbol_fqn) = &super_symbol.fqn {
                                if let Some(symbol) = resolve_symbol(
                                    segment,
                                    &Scope::from(super_symbol_fqn.clone()),
                                    symbols,
                                ) {
                                    return Some(symbol);
                                }
                            }
                        }
                    }
                }
                KotlinSymbolData::Function { extension_of, .. } => {
                    // Check extension type
                    if let Some(extension_id) = extension_of {
                        if let Some(extension_symbol) = symbols.get_symbol(*extension_id) {
                            if let Some(extension_fqn) = &extension_symbol.fqn {
                                if let Some(symbol) = resolve_symbol(
                                    segment,
                                    &Scope::from(extension_fqn.clone()),
                                    symbols,
                                ) {
                                    return Some(symbol);
                                }
                            }
                        }
                    }
                }
                KotlinSymbolData::Property { extension_of, .. } => {
                    // Check extension type
                    if let Some(extension_id) = extension_of {
                        if let Some(extension_symbol) = symbols.get_symbol(*extension_id) {
                            if let Some(extension_fqn) = &extension_symbol.fqn {
                                if let Some(symbol) = resolve_symbol(
                                    segment,
                                    &Scope::from(extension_fqn.clone()),
                                    symbols,
                                ) {
                                    return Some(symbol);
                                }
                            }
                        }
                    }
                }
                _ => {} // Other symbol types don't have inheritance/extension relationships
            }
        }
    }

    None
}

fn symbol_to_target_resolution(symbol: &KotlinSymbol) -> KotlinTargetResolution {
    match &symbol.origin {
        KotlinSymbolOrigin::Definition { definition_info } => {
            KotlinTargetResolution::Definition(definition_info.clone())
        }
        KotlinSymbolOrigin::Import { import_info, .. } => {
            // Create a basic imported symbol info for compatibility
            // This is a simplified version - in a real implementation you'd want to store more details
            KotlinTargetResolution::ImportedSymbol(import_info.clone())
        }
        _ => panic!("Expected Definition or Import origin for symbol"),
    }
}

/// Recursively collects path segments from a navigation expression
pub fn collect_call_segments(node: &AstNode, segments: &mut Vec<ExpressionSegment>) {
    match node.kind().as_ref() {
        "call_expression" => handle_call_expression(node, segments),
        "navigation_expression" => handle_navigation_expression(node, segments),
        "indexing_expression" => handle_indexing_expression(node, segments),
        "simple_identifier" => {
            segments.push((
                node.text().to_string(),
                KotlinExpressionPartType::Identifier,
            ));
        }
        _ => collect_from_children(node, segments),
    }
}

fn handle_call_expression(node: &AstNode, segments: &mut Vec<ExpressionSegment>) {
    // First collect the target being called
    if let Some(target) = node.children().next() {
        collect_call_segments(&target, segments);

        // Add the call itself - find the identifier being called
        add_call_segment_for_target(&target, segments);
    }
}

fn handle_navigation_expression(node: &AstNode, segments: &mut Vec<ExpressionSegment>) {
    for child in node.children() {
        match child.kind().as_ref() {
            "simple_identifier" => {
                segments.push((
                    child.text().to_string(),
                    KotlinExpressionPartType::Identifier,
                ));
            }
            "navigation_expression" => handle_navigation_expression(&child, segments),
            "call_expression" => handle_call_expression(&child, segments),
            "navigation_suffix" => handle_navigation_suffix(&child, segments),
            _ => collect_from_children(&child, segments),
        }
    }
}

fn handle_indexing_expression(node: &AstNode, segments: &mut Vec<ExpressionSegment>) {
    // First collect the target being indexed
    if let Some(target) = node.children().next() {
        collect_call_segments(&target, segments);

        // Add the indexing operation
        segments.push((target.text().to_string(), KotlinExpressionPartType::Index));
    }
}

fn handle_navigation_suffix(node: &AstNode, segments: &mut Vec<ExpressionSegment>) {
    for child in node.children() {
        if child.kind().as_ref() == "simple_identifier" {
            segments.push((child.text().to_string(), KotlinExpressionPartType::Property));
        }
    }
}

fn add_call_segment_for_target(target: &AstNode, segments: &mut Vec<ExpressionSegment>) {
    match target.kind().as_ref() {
        "simple_identifier" => {
            segments.push((target.text().to_string(), KotlinExpressionPartType::Call));
        }
        "navigation_expression" => {
            // Find the last identifier in the navigation chain
            if let Some(last_identifier) = find_last_identifier(target) {
                segments.push((last_identifier, KotlinExpressionPartType::Call));
            }
        }
        _ => {
            // Fallback: use the entire target text
            segments.push((target.text().to_string(), KotlinExpressionPartType::Call));
        }
    }
}

fn find_last_identifier(node: &AstNode) -> Option<String> {
    let mut last_identifier = None;

    for child in node.children() {
        match child.kind().as_ref() {
            "navigation_suffix" => {
                for grandchild in child.children() {
                    if grandchild.kind().as_ref() == "simple_identifier" {
                        last_identifier = Some(grandchild.text().to_string());
                    }
                }
            }
            "simple_identifier" => {
                if last_identifier.is_none() {
                    last_identifier = Some(child.text().to_string());
                }
            }
            _ => {}
        }
    }

    last_identifier
}

fn collect_from_children(node: &AstNode, segments: &mut Vec<ExpressionSegment>) {
    for child in node.children() {
        collect_call_segments(&child, segments);
    }
}

// Helper function to get the closest scope to a node
fn get_closest_scope(raw_node: &AstNode, node_fqn_map: &KotlinNodeFqnMap) -> Option<KotlinFqn> {
    let mut current_node = Some(raw_node.clone());

    while let Some(node) = current_node {
        if node.kind() == "class_declaration"
            || node.kind() == "object_declaration"
            || node.kind() == "function_declaration"
            || node.kind() == "property_declaration"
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
            // Explicit imports
import kotlin.collections.List
import kotlin.collections.MutableMap
import kotlin.collections.HashMap
import kotlin.math.PI
import kotlin.math.sqrt
import kotlin.random.Random
import java.time.LocalDate

/**
 * Data class with explicit types
 */
data class Person(
    val id: Long,
    val name: String,
    val age: Int,
    val email: String?
)

/**
 * Class with explicit types
 */
class PersonService {
    
    private val storage: MutableMap<Long, Person> = HashMap<Long, Person>()
    private val random: Random = Random.Default
    
    fun save(person: Person): Person {
        val newId: Long = random.nextLong(1000L, 9999L)
        val savedPerson: Person = person.copy(id = newId)
        storage[savedPerson.id] = savedPerson
        return savedPerson
    }
    
    fun findById(id: Long): Person? {
        val result: Person? = storage[id]
        return result
    }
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
