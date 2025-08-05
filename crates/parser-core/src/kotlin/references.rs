use crate::{
    kotlin::{
        kotlin_ast::KotlinMatchKind,
        symbols_table::{
            scope::Scope,
            table::KotlinSymbolTable,
            types::{KotlinSymbol, KotlinSymbolData, KotlinSymbolOrigin},
        },
        types::{
            KotlinExpression, KotlinExpressionPart, KotlinExpressionPartType, KotlinReferenceInfo,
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

pub fn find_references(
    matches: &[MatchWithNodes],
    symbols: &KotlinSymbolTable,
) -> Vec<KotlinReferenceInfo> {
    let mut references = Vec::new();

    for match_item in matches {
        if KotlinMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != KotlinMatchKind::Reference
        {
            continue;
        }

        let extracted_references = extract_reference_info(&match_item.raw_node, symbols);
        references.extend(extracted_references);
    }

    references
}

fn extract_reference_info(node: &AstNode, symbols: &KotlinSymbolTable) -> Vec<KotlinReferenceInfo> {
    let mut reference_path = Vec::new();
    collect_call_segments(node, &mut reference_path);

    if reference_path.is_empty() {
        return Vec::new();
    }

    let mut references = Vec::new();
    let closest_scope = get_closest_scope(node, symbols);

    // For method chaining, create individual r{eferences for each call in the chain
    for i in 0..reference_path.len() {
        let segment = &reference_path[i];
        let partial_path = &reference_path[0..=i];
        let target = resolve_reference_target(partial_path, closest_scope.clone(), symbols);

        // We don't include references to unresolved symbols for non-call segments.
        if matches!(target, ReferenceTarget::Unresolved())
            && segment.1 != KotlinExpressionPartType::Call
        {
            continue;
        }

        references.push(KotlinReferenceInfo {
            name: segment.0.clone(),
            range: node_to_range(node),
            reference_type: match segment.1 {
                KotlinExpressionPartType::Call => KotlinReferenceType::MethodCall,
                _ => KotlinReferenceType::PropertyReference,
            },
            target,
            metadata: None,
        });
    }

    references
}

fn resolve_reference_target(
    reference_path: &[ExpressionSegment],
    closest_scope: Option<Scope>,
    symbols: &KotlinSymbolTable,
) -> KotlinReferenceTarget {
    if reference_path.is_empty() {
        return ReferenceTarget::Unresolved();
    }

    let mut current_scope = closest_scope.unwrap_or_else(|| Scope::Root);
    let mut resolved_segments = Vec::new();

    for segment in reference_path {
        let found_symbols = resolve_segment_symbols(segment, &current_scope, symbols);

        match found_symbols.len() {
            0 => break, // Cannot resolve this segment, stop
            1 => {
                let symbol = found_symbols[0];

                if symbol.origin.is_unknown() {
                    // Allow parameters with unknown origins to continue, as they have valid type information
                    if !symbol.data.is_parameter() && !symbol.data.is_property() {
                        return ReferenceTarget::Unresolved();
                    }
                }

                // If the reference is only to a parameter, just ignore it.
                if symbol.data.is_parameter()
                    && reference_path.len() == 1
                    && resolved_segments.is_empty()
                {
                    return ReferenceTarget::Unresolved();
                }

                // Update scope for next iteration
                // For properties/variables/functions, use their type's scope instead of their own scope
                match &symbol.data {
                    KotlinSymbolData::Property { type_ref, .. } => {
                        if let Some(type_symbol) = symbols.get_symbol(*type_ref) {
                            // An imported symbol is the end of the chain, so we don't want to use it's scope for the next segment.
                            if type_symbol.origin.is_import() {
                                resolved_segments.push(symbol);
                                break;
                            }

                            if let Some(type_fqn) = &type_symbol.fqn {
                                current_scope = Scope::Fqn(type_fqn.clone());
                            }
                        }
                    }
                    KotlinSymbolData::Parameter { type_ref, .. } => {
                        // Look up the type symbol and use its scope
                        if let Some(type_symbol) = symbols.get_symbol(*type_ref) {
                            // An imported symbol is the end of the chain, so we don't want to use it's scope for the next segment.
                            if type_symbol.origin.is_import() {
                                resolved_segments.push(type_symbol);
                                break;
                            }

                            if let Some(type_fqn) = &type_symbol.fqn {
                                current_scope = Scope::Fqn(type_fqn.clone());
                            }
                        }
                    }
                    KotlinSymbolData::Function { return_type, .. } => {
                        // For functions, use the return type's scope for method chaining
                        if let Some(return_type_symbol) = symbols.get_symbol(*return_type) {
                            if let Some(return_type_fqn) = &return_type_symbol.fqn {
                                // An imported symbol is the end of the chain, so we don't want to use it's scope for the next segment.
                                if return_type_symbol.origin.is_import() {
                                    resolved_segments.push(symbol);
                                    break;
                                }

                                current_scope = Scope::Fqn(return_type_fqn.clone());
                            }
                        }
                    }
                    _ => {
                        // For other symbol types, use their own FQN
                        if let Some(fqn) = &symbol.fqn {
                            current_scope = Scope::Fqn(fqn.clone());
                        }
                    }
                }

                // Push the symbol to the resolved segments, so we can use it for the next segment
                resolved_segments.push(symbol);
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
        len if len == reference_path.len() => {
            // All segments resolved - but check if it's actually meaningful
            let last_segment = resolved_segments.last().unwrap();
            let target_resolution = symbol_to_target_resolution(last_segment);

            // Check if this is a meaningful resolution
            let is_meaningful = match &target_resolution {
                KotlinTargetResolution::Definition(_)
                | KotlinTargetResolution::ImportedSymbol(_) => true,
                KotlinTargetResolution::PartialResolution(expr) => {
                    // Check if any part in the partial resolution has an actual target
                    expr.parts.iter().any(|part| {
                        matches!(
                            part.target.as_ref(),
                            Some(ReferenceTarget::Resolved(
                                KotlinTargetResolution::Definition(_)
                                    | KotlinTargetResolution::ImportedSymbol(_)
                            ))
                        )
                    })
                }
            };

            if is_meaningful {
                ReferenceTarget::Resolved(target_resolution)
            } else {
                // Single segment with no meaningful resolution should be unresolved
                ReferenceTarget::Unresolved()
            }
        }
        _ => {
            // Partial resolution - some segments resolved, some not
            let mut expression_parts = Vec::new();
            let mut has_actual_resolutions = false;

            // Add resolved parts
            for (i, symbol) in resolved_segments.iter().enumerate() {
                let segment = &reference_path[i];
                let target_resolution = symbol_to_target_resolution(symbol);

                // Check if this is an actual resolution (not just a partial resolution for unknown origin)
                let is_actual_resolution = match &target_resolution {
                    KotlinTargetResolution::Definition(_)
                    | KotlinTargetResolution::ImportedSymbol(_) => true,
                    KotlinTargetResolution::PartialResolution(expr) => {
                        // Check if any part in the partial resolution has an actual target
                        expr.parts.iter().any(|part| {
                            matches!(
                                part.target.as_ref(),
                                Some(ReferenceTarget::Resolved(
                                    KotlinTargetResolution::Definition(_)
                                        | KotlinTargetResolution::ImportedSymbol(_)
                                ))
                            )
                        })
                    }
                };

                if is_actual_resolution {
                    has_actual_resolutions = true;
                }

                expression_parts.push(KotlinExpressionPart {
                    name: segment.0.clone(),
                    part_type: segment.1,
                    target: Some(ReferenceTarget::Resolved(target_resolution)),
                });
            }

            // Add unresolved parts
            for segment in &reference_path[resolved_segments.len()..] {
                expression_parts.push(KotlinExpressionPart {
                    name: segment.0.clone(),
                    part_type: segment.1,
                    target: Some(ReferenceTarget::Unresolved()),
                });
            }

            // If no segments have actual resolutions, return unresolved
            if !has_actual_resolutions {
                return ReferenceTarget::Unresolved();
            }

            ReferenceTarget::Resolved(KotlinTargetResolution::PartialResolution(
                KotlinExpression {
                    parts: expression_parts,
                },
            ))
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
    resolve_symbol(segment, current_scope, symbols, &mut found_symbols);

    found_symbols
}

/// Resolves a symbol by searching through the scope hierarchy, including super types and extension types
fn resolve_symbol<'a>(
    segment: &ExpressionSegment,
    current_scope: &Scope,
    symbols: &'a KotlinSymbolTable,
    found_symbols: &mut Vec<&'a KotlinSymbol>,
) -> bool {
    let (name, _part_type) = segment;

    // Check current scope
    if let Some(symbol) = symbols.lookup_strictly_in_scope(name, current_scope) {
        found_symbols.push(symbol);
        return true;
    }

    // Check inheritance chain and extension types
    if let Scope::Fqn(fqn) = current_scope {
        if let Some(scope_symbol) = symbols.lookup_by_fqn(fqn) {
            match &scope_symbol.data {
                KotlinSymbolData::Class { super_types } => {
                    // Check super types
                    let mut imported_super_types = Vec::with_capacity(super_types.len());
                    for super_type_id in super_types {
                        if let Some(super_symbol) = symbols.get_symbol(*super_type_id) {
                            if super_symbol.origin.is_import() {
                                imported_super_types.push(super_symbol);
                                continue;
                            }

                            if let Some(super_symbol_fqn) = &super_symbol.fqn {
                                if resolve_symbol(
                                    segment,
                                    &Scope::from(super_symbol_fqn.clone()),
                                    symbols,
                                    found_symbols,
                                ) {
                                    return true;
                                }
                            }
                        }
                    }

                    found_symbols.extend(imported_super_types);
                }
                KotlinSymbolData::Function { extension_of, .. } => {
                    // Check extension type
                    if let Some(extension_id) = extension_of {
                        if let Some(extension_symbol) = symbols.get_symbol(*extension_id) {
                            if let Some(extension_fqn) = &extension_symbol.fqn {
                                if resolve_symbol(
                                    segment,
                                    &Scope::from(extension_fqn.clone()),
                                    symbols,
                                    found_symbols,
                                ) {
                                    return true;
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
                                if resolve_symbol(
                                    segment,
                                    &Scope::from(extension_fqn.clone()),
                                    symbols,
                                    found_symbols,
                                ) {
                                    return true;
                                }
                            }
                        }
                    }
                }
                _ => {} // Other symbol types don't have inheritance/extension relationships
            }
        }
    }

    // Check parent scope after checking the extension types or super types (lexical)
    if let Some(parent_scope) = symbols.get_scope_parent(current_scope) {
        return resolve_symbol(segment, parent_scope, symbols, found_symbols);
    }

    false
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
        KotlinSymbolOrigin::Unknown => {
            // Handle parameters and other symbols with unknown origins
            // Create a partial resolution with just this segment
            KotlinTargetResolution::PartialResolution(KotlinExpression {
                parts: vec![KotlinExpressionPart {
                    name: symbol.name.clone(),
                    part_type: match &symbol.data {
                        KotlinSymbolData::Parameter { .. } => KotlinExpressionPartType::Identifier,
                        KotlinSymbolData::Property { .. } => KotlinExpressionPartType::Property,
                        KotlinSymbolData::Function { .. } => KotlinExpressionPartType::Call,
                        _ => KotlinExpressionPartType::Identifier,
                    },
                    target: None, // Unknown origin, so no specific target
                }],
            })
        }
    }
}

/// Recursively collects path segments from a navigation expression
pub fn collect_call_segments(node: &AstNode, segments: &mut Vec<ExpressionSegment>) {
    match node.kind().as_ref() {
        "call_expression" => handle_call_expression(node, segments),
        "navigation_expression" => handle_navigation_expression(node, segments),
        "indexing_expression" => handle_indexing_expression(node, segments),
        "parenthesized_expression" => handle_parenthesized_expression(node, segments),
        "infix_expression" => handle_infix_expression(node, segments),
        "simple_identifier" | "interpolated_identifier" => {
            segments.push((
                node.text().to_string(),
                KotlinExpressionPartType::Identifier,
            ));
        }
        _ => collect_from_children(node, segments),
    }
}

fn handle_infix_expression(node: &AstNode, segments: &mut Vec<ExpressionSegment>) {
    // An infix expression is always of the form: caller simple_identifier argument
    // The arguments are captured as their own segments.
    let caller = node.children().next();
    let function = node.children().nth(1);

    if caller.is_none() || function.is_none() {
        return;
    }

    let caller = caller.unwrap();
    let function = function.unwrap();

    collect_call_segments(&caller, segments);
    segments.push((function.text().to_string(), KotlinExpressionPartType::Call));
}

fn handle_parenthesized_expression(node: &AstNode, segments: &mut Vec<ExpressionSegment>) {
    let child = node.children().next();

    if child.is_none() {
        return;
    }

    let child = child.unwrap();
    // Only collect segments from the child if it's a resolvable expression without type inference.
    match child.kind().as_ref() {
        "call_expression"
        | "navigation_expression"
        | "indexing_expression"
        | "parenthesized_expression"
        | "simple_identifier" => {
            collect_call_segments(&child, segments);
        }
        _ => (),
    }
}

fn handle_call_expression(node: &AstNode, segments: &mut Vec<ExpressionSegment>) {
    // First collect the target being called
    if let Some(target) = node.children().next() {
        match target.kind().as_ref() {
            "simple_identifier" => {
                // For simple identifiers, add as a call
                segments.push((target.text().to_string(), KotlinExpressionPartType::Call));
            }
            "navigation_expression" => {
                // For navigation expressions, collect all segments normally
                // The last segment should be marked as a call instead of identifier
                collect_call_segments(&target, segments);

                // Change the last segment type from Identifier to Call
                if let Some(last_segment) = segments.last_mut() {
                    if last_segment.1 == KotlinExpressionPartType::Identifier {
                        last_segment.1 = KotlinExpressionPartType::Call;
                    }
                }
            }
            _ => {
                // For other node types, collect normally and add call segment
                collect_call_segments(&target, segments);
                add_call_segment_for_target(&target, segments);
            }
        }
    }
}

fn handle_navigation_expression(node: &AstNode, segments: &mut Vec<ExpressionSegment>) {
    // Check if this navigation expression is the target of a call expression
    let is_call_target = node
        .parent()
        .map(|parent| parent.kind().as_ref() == "call_expression")
        .unwrap_or(false);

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
            "navigation_suffix" => {
                if is_call_target {
                    // If this navigation expression is the target of a call,
                    // the last identifier should be treated as a call
                    handle_navigation_suffix_as_call(&child, segments);
                } else {
                    handle_navigation_suffix(&child, segments);
                }
            }
            "parenthesized_expression" => handle_parenthesized_expression(&child, segments),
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

fn handle_navigation_suffix_as_call(node: &AstNode, segments: &mut Vec<ExpressionSegment>) {
    for child in node.children() {
        if child.kind().as_ref() == "simple_identifier" {
            segments.push((child.text().to_string(), KotlinExpressionPartType::Call));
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
fn get_closest_scope(raw_node: &AstNode, symbols: &KotlinSymbolTable) -> Option<Scope> {
    let scope_node = raw_node.clone();
    let range = node_to_range(&scope_node);

    symbols.find_scope_by_range(range.byte_offset.0, range.byte_offset.1)
}

/// Pretty prints references in a clean, human-readable format
fn pretty_print_references(references: &[KotlinReferenceInfo]) {
    println!("Reference Analysis Results");
    println!("==========================");

    if references.is_empty() {
        println!("  No references found");
        return;
    }

    for (i, reference) in references.iter().enumerate() {
        let is_last = i == references.len() - 1;
        let prefix = if is_last { "└─ " } else { "├─ " };

        println!(
            "{}{} ({})",
            prefix,
            reference.name,
            format_reference_type(reference.reference_type)
        );

        let continuation = if is_last { "   " } else { "│  " };
        print_target_resolution(&reference.target, continuation);

        if !is_last {
            println!("│");
        }
    }

    println!("\nSummary: {} reference(s) found", references.len());
}

fn format_reference_type(ref_type: KotlinReferenceType) -> &'static str {
    match ref_type {
        KotlinReferenceType::MethodCall => "method call",
        KotlinReferenceType::PropertyReference => "property",
    }
}

/// Helper to print target resolution with proper indentation
fn print_target_resolution(target: &KotlinReferenceTarget, indent: &str) {
    use crate::references::ReferenceTarget;

    match target {
        ReferenceTarget::Resolved(resolution) => {
            print_resolution_details(resolution, indent);
        }
        ReferenceTarget::Ambiguous(resolutions) => {
            println!("{}-> AMBIGUOUS ({} targets):", indent, resolutions.len());
            for (i, resolution) in resolutions.iter().enumerate() {
                let is_last = i == resolutions.len() - 1;
                let sub_prefix = if is_last { "   └─ " } else { "   ├─ " };
                println!("{indent}{sub_prefix}");
                print_resolution_details(
                    resolution,
                    &format!("{}   {}", indent, if is_last { "   " } else { "│  " }),
                );
            }
        }
        ReferenceTarget::Unresolved() => {
            println!("{indent}-> UNRESOLVED");
        }
    }
}

/// Helper to print resolution details
fn print_resolution_details(resolution: &KotlinTargetResolution, indent: &str) {
    match resolution {
        KotlinTargetResolution::Definition(def) => {
            println!(
                "{}-> DEFINITION: {} ({})",
                indent,
                def.name,
                format_definition_type(def.definition_type)
            );

            let fqn_string: Vec<String> =
                def.fqn.iter().map(|part| part.node_name.clone()).collect();
            println!("{}   at {}", indent, fqn_string.join("::"));
        }
        KotlinTargetResolution::ImportedSymbol(import) => {
            println!("{}-> IMPORT: {}", indent, import.import_path);
            if let Some(identifier) = &import.identifier {
                if let Some(alias) = &identifier.alias {
                    println!("{}   as {} (alias for {})", indent, alias, identifier.name);
                } else {
                    println!("{}   name: {}", indent, identifier.name);
                }
            }
        }
        KotlinTargetResolution::PartialResolution(segments) => {
            println!("{}-> PARTIAL ({} segments):", indent, segments.parts.len());
            for (i, segment) in segments.parts.iter().enumerate() {
                let is_last = i == segments.parts.len() - 1;
                let sub_prefix = if is_last { "└─ " } else { "├─ " };
                let status = if let Some(target) = &segment.target {
                    match target {
                        crate::references::ReferenceTarget::Resolved(_) => "✓",
                        crate::references::ReferenceTarget::Unresolved() => "✗",
                        crate::references::ReferenceTarget::Ambiguous(_) => "?",
                    }
                } else {
                    "?"
                };
                println!("{}   {}{} {}", indent, sub_prefix, segment.name, status);
            }
        }
    }
}

fn format_definition_type(def_type: crate::kotlin::types::KotlinDefinitionType) -> &'static str {
    match def_type {
        crate::kotlin::types::KotlinDefinitionType::Class => "class",
        crate::kotlin::types::KotlinDefinitionType::DataClass => "data class",
        crate::kotlin::types::KotlinDefinitionType::ValueClass => "value class",
        crate::kotlin::types::KotlinDefinitionType::Interface => "interface",
        crate::kotlin::types::KotlinDefinitionType::Enum => "enum",
        crate::kotlin::types::KotlinDefinitionType::EnumEntry => "enum entry",
        crate::kotlin::types::KotlinDefinitionType::AnnotationClass => "annotation class",
        crate::kotlin::types::KotlinDefinitionType::Function => "function",
        crate::kotlin::types::KotlinDefinitionType::Property => "property",
        crate::kotlin::types::KotlinDefinitionType::CompanionObject => "companion object",
        crate::kotlin::types::KotlinDefinitionType::Constructor => "constructor",
        crate::kotlin::types::KotlinDefinitionType::Object => "object",
        crate::kotlin::types::KotlinDefinitionType::Lambda => "lambda",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        LanguageParser,
        kotlin::{
            fqn::kotlin_fqn_to_string,
            types::{KotlinDefinitionInfo, KotlinDefinitionType, KotlinImportedSymbolInfo},
        },
    };

    impl KotlinReferenceTarget {
        fn get_resolved_definition(&self) -> KotlinDefinitionInfo {
            match self {
                KotlinReferenceTarget::Resolved(resolution) => match resolution {
                    KotlinTargetResolution::Definition(def) => def.clone(),
                    _ => panic!("Expected a definition, got {resolution:?}."),
                },
                _ => panic!("Expected a definition, got {self:?}."),
            }
        }

        fn get_resolved_import(&self) -> KotlinImportedSymbolInfo {
            match self {
                KotlinReferenceTarget::Resolved(resolution) => match resolution {
                    KotlinTargetResolution::ImportedSymbol(import) => import.clone(),
                    _ => panic!("Expected an imported symbol, got {resolution:?}."),
                },
                _ => panic!("Expected an imported symbol, got {self:?}."),
            }
        }

        fn get_ambiguous_resolutions(&self) -> Vec<KotlinTargetResolution> {
            match self {
                KotlinReferenceTarget::Ambiguous(resolutions) => resolutions.clone(),
                _ => panic!("Expected an ambiguous resolution, got {self:?}."),
            }
        }

        fn get_partial_resolution(&self) -> Option<&KotlinExpression> {
            match self {
                KotlinReferenceTarget::Resolved(resolution) => match resolution {
                    KotlinTargetResolution::PartialResolution(partial_resolution) => {
                        Some(partial_resolution)
                    }
                    _ => None,
                },
                _ => None,
            }
        }

        fn is_unresolved(&self) -> bool {
            matches!(self, KotlinReferenceTarget::Unresolved())
        }
    }

    impl KotlinTargetResolution {
        fn get_resolved_definition(&self) -> KotlinDefinitionInfo {
            match self {
                KotlinTargetResolution::Definition(def) => def.clone(),
                _ => panic!("Expected a definition, got {self:?}."),
            }
        }

        fn get_imported_symbol(&self) -> KotlinImportedSymbolInfo {
            match self {
                KotlinTargetResolution::ImportedSymbol(import) => import.clone(),
                _ => panic!("Expected an imported symbol, got {self:?}."),
            }
        }
    }

    fn resolve_references_for_code(code: &str) -> Vec<KotlinReferenceInfo> {
        let parser = crate::parser::GenericParser::default_for_language(
            crate::parser::SupportedLanguage::Kotlin,
        );
        let parse_result = parser.parse(code, Some("test.kt")).unwrap();
        let rule_manager = crate::rules::RuleManager::new(crate::parser::SupportedLanguage::Kotlin);
        let matches = crate::rules::run_rules(&parse_result.ast, Some("test.kt"), &rule_manager);

        let kotlin_node_fqn_map = crate::kotlin::fqn::build_fqn_and_node_indices(&parse_result.ast);
        let definitions =
            crate::kotlin::definitions::find_definitions(&matches, &kotlin_node_fqn_map);
        let imports = crate::kotlin::imports::find_imports(&matches);
        let symbols = crate::kotlin::symbols::build_symbol_table(
            &matches,
            &kotlin_node_fqn_map,
            &definitions,
            &imports,
        );

        find_references(&matches, &symbols)
    }

    #[test]
    fn test_call_imported_symbols() {
        let references = resolve_references_for_code(
            r#"
            import kotlin.io.File
            import kotlin.io.println
            import kotlin.io.ROOT_PATH

            fun main() {
                File(ROOT_PATH)
                println("Hello, world!")
            }
        "#,
        );

        assert_eq!(references.len(), 3);
        let println = find_single_reference_by_name(&references, "println");
        assert_eq!(println.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            println.target.get_resolved_import().import_path,
            "kotlin.io.println"
        );

        let root_path = find_single_reference_by_name(&references, "ROOT_PATH");
        assert_eq!(
            root_path.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            root_path.target.get_resolved_import().import_path,
            "kotlin.io.ROOT_PATH"
        );

        let file = find_single_reference_by_name(&references, "File");
        assert_eq!(file.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            file.target.get_resolved_import().import_path,
            "kotlin.io.File"
        );
    }

    #[test]
    fn test_references_code_from_extension_function_type() {
        let references = resolve_references_for_code(
            r#"
            data class A(val foo: String = "foo") {
                fun bar() = "bar"
            }

            fun A.execute() {
                println(foo + bar())
            }

            fun main() {
                A().execute()
            }
        "#,
        );

        assert_eq!(references.len(), 5);

        let a = find_single_reference_by_name(&references, "A");
        assert_eq!(
            a.reference_type,
            KotlinReferenceType::MethodCall,
            "A should be a method call"
        );
        assert_eq!(
            a.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::DataClass,
            "A should be a data class"
        );

        let foo = find_single_reference_by_name(&references, "foo");
        assert_eq!(
            foo.reference_type,
            KotlinReferenceType::PropertyReference,
            "foo should be a property reference"
        );
        assert_eq!(
            foo.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property,
            "foo should be a property"
        );

        let bar = find_single_reference_by_name(&references, "bar");
        assert_eq!(
            bar.reference_type,
            KotlinReferenceType::MethodCall,
            "bar should be a method call"
        );
        assert_eq!(
            bar.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function,
            "bar should be a function"
        );

        let execute = find_single_reference_by_name(&references, "execute");
        assert_eq!(
            execute.reference_type,
            KotlinReferenceType::MethodCall,
            "execute should be a method call"
        );
        assert_eq!(
            execute.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function,
            "execute should be a function"
        );

        let println = find_single_reference_by_name(&references, "println");
        assert_eq!(
            println.reference_type,
            KotlinReferenceType::MethodCall,
            "println should be a method call"
        );
        assert!(
            println.target.is_unresolved(),
            "println should be unresolved"
        );
    }

    #[test]
    fn test_references_code_from_extension_property_type() {
        let references = resolve_references_for_code(
            r#"
            data class ServerInfo(val name: String) {
                fun randomPort() = 999
            }

            val ServerInfo.host: String = "$name:${randomPort()}"

            fun main() {
                ServerInfo("localhost").host
            }
        "#,
        );

        assert_eq!(references.len(), 4);

        let host = find_single_reference_by_name(&references, "host");
        assert_eq!(host.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            host.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let server_info = find_single_reference_by_name(&references, "ServerInfo");
        assert_eq!(server_info.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            server_info.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::DataClass
        );

        let name = find_single_reference_by_name(&references, "name");
        assert_eq!(name.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            name.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let random_port = find_single_reference_by_name(&references, "randomPort");
        assert_eq!(random_port.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            random_port.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );
    }

    #[test]
    fn test_reference_to_base_class() {
        let references = resolve_references_for_code(
            r#"
            open class Base(val baseAttribute: String) {
                fun baseMethod() = "B"
            }

            class BaseImpl: Base

            fun main(baseImpl: BaseImpl) {
                baseImpl.baseAttribute
                baseImpl.baseMethod()
            }
        "#,
        );

        assert_eq!(references.len(), 2); // We don't include references to symbols declared in the same scope

        let base_method = find_single_reference_by_name(&references, "baseMethod");
        assert_eq!(base_method.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            base_method.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        let base_attribute = find_single_reference_by_name(&references, "baseAttribute");
        assert_eq!(
            base_attribute.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            base_attribute
                .target
                .get_resolved_definition()
                .definition_type,
            KotlinDefinitionType::Property
        );
    }

    #[test]
    fn test_chain_of_method_calls() {
        let references = resolve_references_for_code(
            r#"
            class A {
                fun doB(): B {
                    return B()
                }
            }

            class B {
                fun doC(): C {
                    return C()
                }
            }

            class C {
                fun print() = println("C")
            }

            fun main(a: A) {
                a.doB().doC().print()
            }
        "#,
        );

        assert_eq!(references.len(), 6);

        let b = find_single_reference_by_name(&references, "B");
        assert_eq!(b.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            b.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Class
        );

        let c = find_single_reference_by_name(&references, "C");
        assert_eq!(c.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            c.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Class
        );

        let println = find_single_reference_by_name(&references, "println");
        assert_eq!(println.reference_type, KotlinReferenceType::MethodCall);
        assert!(println.target.is_unresolved());

        let do_b = find_single_reference_by_name(&references, "doB");
        assert_eq!(do_b.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            do_b.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        let do_c = find_single_reference_by_name(&references, "doC");
        assert_eq!(do_c.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            do_c.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        let print = find_single_reference_by_name(&references, "print");
        assert_eq!(print.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            print.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );
    }

    #[test]
    fn test_chain_of_property_reference() {
        let references = resolve_references_for_code(
            r#"
            data class AContent(val foo: String, val bar: String)
            class A(val content: AContent)

            class AFactory {
                fun createA(): A {
                    return A("foo")
                }
            }

            val factorySingleton: AFactory = AFactory()

            fun main() {
                factorySingleton.createA().content.foo
            }
        "#,
        );

        assert_eq!(references.len(), 6);

        let factory_singleton = find_single_reference_by_name(&references, "factorySingleton");
        assert_eq!(
            factory_singleton.reference_type,
            KotlinReferenceType::PropertyReference
        );

        let create_a = find_single_reference_by_name(&references, "createA");
        assert_eq!(create_a.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            create_a.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        let content = find_single_reference_by_name(&references, "content");
        assert_eq!(
            content.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            content.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let foo = find_single_reference_by_name(&references, "foo");
        assert_eq!(foo.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            foo.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let a_factory = find_single_reference_by_name(&references, "AFactory");
        assert_eq!(a_factory.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            a_factory.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Class
        );

        let a = find_single_reference_by_name(&references, "A");
        assert_eq!(a.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            a.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Class
        );
    }

    #[test]
    fn test_partial_resolutions_with_imports() {
        let references = resolve_references_for_code(
            r#"
            import kotlin.io.UI
            import kotlin.io.Process

            fun main(process: Process) {
                process.start()
                UI.println("Process started! ${process.pid}")
            }
        "#,
        );

        assert_eq!(references.len(), 4);

        let ui = find_single_reference_by_name(&references, "UI");
        assert_eq!(ui.reference_type, KotlinReferenceType::PropertyReference);

        let println = find_single_reference_by_name(&references, "println");
        assert_eq!(println.reference_type, KotlinReferenceType::MethodCall);
        let println_partial_resolution = println.target.get_partial_resolution();
        assert!(println_partial_resolution.is_some());
        assert_eq!(println_partial_resolution.unwrap().parts.len(), 2);
        assert_eq!(println_partial_resolution.unwrap().parts[0].name, "UI");
        assert_eq!(
            println_partial_resolution.unwrap().parts[0]
                .target
                .clone()
                .unwrap()
                .get_resolved_import()
                .import_path,
            "kotlin.io.UI"
        );
        assert_eq!(println_partial_resolution.unwrap().parts[1].name, "println");
        assert!(
            println_partial_resolution.unwrap().parts[1]
                .target
                .clone()
                .unwrap()
                .is_unresolved()
        );

        let pid = find_single_reference_by_name(&references, "pid");
        assert_eq!(pid.reference_type, KotlinReferenceType::PropertyReference);

        let start = find_single_reference_by_name(&references, "start");
        assert_eq!(start.reference_type, KotlinReferenceType::MethodCall);
    }

    #[test]
    fn test_complex_partial_resolution() {
        let references = resolve_references_for_code(
            r#"
            import kotlin.Disposable

            class Web(val disposable: Disposable)

            @Inject
            lateinit var react: Web

            fun main() {
                react.disposable.dispose()
            }
        "#,
        );

        assert_eq!(references.len(), 3);

        let react = find_single_reference_by_name(&references, "react");
        assert_eq!(react.reference_type, KotlinReferenceType::PropertyReference);

        let disposable = find_single_reference_by_name(&references, "disposable");
        assert_eq!(
            disposable.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            disposable.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let dispose = find_single_reference_by_name(&references, "dispose");
        assert_eq!(dispose.reference_type, KotlinReferenceType::MethodCall);
        let dispose_partial_resolution = dispose.target.get_partial_resolution();
        assert!(dispose_partial_resolution.is_some());
        assert_eq!(dispose_partial_resolution.unwrap().parts.len(), 3);
        assert_eq!(dispose_partial_resolution.unwrap().parts[0].name, "react");
        assert_eq!(
            dispose_partial_resolution.unwrap().parts[0]
                .target
                .clone()
                .unwrap()
                .get_resolved_definition()
                .definition_type,
            KotlinDefinitionType::Property
        );
        assert_eq!(
            dispose_partial_resolution.unwrap().parts[1].name,
            "disposable"
        );
        assert_eq!(
            dispose_partial_resolution.unwrap().parts[1]
                .target
                .clone()
                .unwrap()
                .get_resolved_definition()
                .definition_type,
            KotlinDefinitionType::Property
        );
        assert_eq!(dispose_partial_resolution.unwrap().parts[2].name, "dispose");
        assert!(
            dispose_partial_resolution.unwrap().parts[2]
                .target
                .clone()
                .unwrap()
                .is_unresolved()
        );
    }

    #[test]
    fn test_references_in_math_comparison_range_expressions() {
        let references = resolve_references_for_code(
            r#"
            data class Calculator(val x: Int, val y: Int) {
                fun add() = x + y
                fun multiply() = x * y
                fun isPositive() = x > 0 && y > 0
            }

            fun processRange(calc: Calculator, range: IntRange) {
                val sum = calc.add() + calc.multiply()
                val isValid = calc.x in range && calc.y >= 0
                val comparison = calc.x > calc.y || calc.isPositive()
            }
        "#,
        );

        assert_eq!(references.len(), 13);

        let add = find_single_reference_by_name(&references, "add");
        assert_eq!(add.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            add.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        let multiply = find_single_reference_by_name(&references, "multiply");
        assert_eq!(multiply.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            multiply.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        let is_positive = find_single_reference_by_name(&references, "isPositive");
        assert_eq!(is_positive.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            is_positive.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        // We should have multiple x and y references
        let x_references: Vec<_> = references.iter().filter(|r| r.name == "x").collect();
        assert_eq!(x_references.len(), 5);
        for x_ref in x_references {
            assert_eq!(x_ref.reference_type, KotlinReferenceType::PropertyReference);
        }

        let y_references: Vec<_> = references.iter().filter(|r| r.name == "y").collect();
        assert_eq!(y_references.len(), 5);
        for y_ref in y_references {
            assert_eq!(y_ref.reference_type, KotlinReferenceType::PropertyReference);
        }
    }

    #[test]
    fn test_references_with_infix_function() {
        let references = resolve_references_for_code(
            r#"
            import kotlin.math.sqrt

            data class Point(val x: Int, val y: Int) {
                infix fun distanceTo(other: Point): Double {
                    val dx: Int = x - other.x
                    val dy: Int = y - other.y
                    return sqrt((dx * dx + dy * dy).toDouble())
                }
            }

            fun main() {
                val p1: Point = Point(0, 0)
                val p2: Point = Point(3, 4)
                val distance = p1 distanceTo p2
            }
        "#,
        );

        assert_eq!(references.len(), 9);

        let point = find_single_reference_by_name(&references, "Point");

        assert_eq!(point.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            point.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::DataClass
        );

        let sqrt = find_single_reference_by_name(&references, "sqrt");
        assert_eq!(sqrt.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            sqrt.target.get_resolved_import().import_path,
            "kotlin.math.sqrt"
        );

        let distance_to = find_single_reference_by_name(&references, "distanceTo");
        assert_eq!(distance_to.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            distance_to.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        let x_references: Vec<_> = references.iter().filter(|r| r.name == "x").collect();
        assert_eq!(x_references.len(), 2);
        for x_ref in x_references {
            assert_eq!(x_ref.reference_type, KotlinReferenceType::PropertyReference);
        }

        let y_references: Vec<_> = references.iter().filter(|r| r.name == "y").collect();
        assert_eq!(y_references.len(), 2);
        for y_ref in y_references {
            assert_eq!(y_ref.reference_type, KotlinReferenceType::PropertyReference);
        }
    }

    #[test]
    fn test_references_with_elvis_operator() {
        let references = resolve_references_for_code(
            r#"
            data class User(val name: String?, val email: String?) {
                fun getDisplayName() = name ?: "Anonymous"
                fun getContactInfo() = email ?: "No email"
            }

            fun processUser(user: User?) {
                val displayName = user?.name ?: "Unknown"
                val contact = user?.getContactInfo() ?: "No contact"
                val safeUser = user ?: User("Default", null)
            }
        "#,
        );

        assert_eq!(references.len(), 5);

        let name = find_single_reference_by_name(&references, "name");
        assert_eq!(name.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            name.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let email = find_single_reference_by_name(&references, "email");
        assert_eq!(email.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            email.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let get_contact_info = find_single_reference_by_name(&references, "getContactInfo");
        assert_eq!(
            get_contact_info.reference_type,
            KotlinReferenceType::MethodCall
        );
        assert_eq!(
            get_contact_info
                .target
                .get_resolved_definition()
                .definition_type,
            KotlinDefinitionType::Function
        );

        let user_constructor = find_single_reference_by_name(&references, "User");
        assert_eq!(
            user_constructor.reference_type,
            KotlinReferenceType::MethodCall
        );
        assert_eq!(
            user_constructor
                .target
                .get_resolved_definition()
                .definition_type,
            KotlinDefinitionType::DataClass
        );
    }

    #[test]
    fn test_references_in_when_statement_without_type_inference() {
        let references = resolve_references_for_code(
            r#"
            import kotlin.db.MySQLDatabase
            import kotlin.db.PostgreSQLDatabase

            data class Config(val database: String)

            class DatabaseFactory {
                fun createDatabase(config: Config) = when (config.database) {
                    "MySQL" -> MySQLDatabase()
                    "PostgreSQL" -> PostgreSQLDatabase()
                    else -> throw IllegalArgumentException("Invalid database type")
                }
            }
        "#,
        );

        let database = find_single_reference_by_name(&references, "database");
        assert_eq!(
            database.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            database.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let mysql = find_single_reference_by_name(&references, "MySQLDatabase");
        assert_eq!(mysql.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            mysql.target.get_resolved_import().import_path,
            "kotlin.db.MySQLDatabase"
        );

        let postgresql = find_single_reference_by_name(&references, "PostgreSQLDatabase");
        assert_eq!(postgresql.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            postgresql.target.get_resolved_import().import_path,
            "kotlin.db.PostgreSQLDatabase"
        );

        let exception = find_single_reference_by_name(&references, "IllegalArgumentException");
        assert_eq!(exception.reference_type, KotlinReferenceType::MethodCall);
        assert!(exception.target.is_unresolved());
    }

    #[test]
    fn test_references_in_for_loop_without_type_inference() {
        let references = resolve_references_for_code(
            r#"
            data class User(val name: String, val age: Int, val id: String)

            val allUsers: List<User> = listOf(User("Alice", 25), User("Bob", 30), User("Charlie", 35))

            fun main() {
                for (forUser: User in allUsers) {
                    println(forUser.name)
                }

                var i = 0
                while (i < allUsers.size) {
                    val whileUser: User = allUsers[i]
                    println(whileUser.age)
                    i++
                }

                i = 0
                do {
                    val doWhileUser: User = allUsers[i]
                    println(doWhileUser.id)
                    i++
                } while(i < allUsers.size)
            }
        "#,
        );

        let user_references: Vec<_> = references.iter().filter(|r| r.name == "User").collect();
        assert_eq!(user_references.len(), 3);
        for user_ref in user_references {
            assert_eq!(user_ref.reference_type, KotlinReferenceType::MethodCall);
            assert_eq!(
                user_ref.target.get_resolved_definition().definition_type,
                KotlinDefinitionType::DataClass
            );
        }

        let all_users = find_single_reference_by_name(&references, "allUsers");
        assert_eq!(
            all_users.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            all_users.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let name = find_single_reference_by_name(&references, "name");
        assert_eq!(name.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            name.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let age = find_single_reference_by_name(&references, "age");
        assert_eq!(age.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            age.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let id = find_single_reference_by_name(&references, "id");
        assert_eq!(id.reference_type, KotlinReferenceType::PropertyReference);
        assert_eq!(
            id.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );
    }

    #[test]
    fn test_resolves_extended_class_call_before_going_up_the_scope_chain() {
        let references = resolve_references_for_code(
            r#"
            class Test {
                fun myFun() = Unit
            }

            fun myFun() = Unit

            fun Test.foo() {
                myFun()
            }
        "#,
        );

        let my_fun = find_single_reference_by_name(&references, "myFun");
        assert_eq!(my_fun.reference_type, KotlinReferenceType::MethodCall);

        assert_eq!(
            my_fun.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );

        assert_eq!(
            kotlin_fqn_to_string(&my_fun.target.get_resolved_definition().fqn),
            "Test.myFun"
        );
    }

    #[test]
    fn test_it_resolves_the_super_type_symbols_before_the_parent_scope() {
        let references = resolve_references_for_code(
            r#"
            fun foo() = Unit

            interface Foo {
                fun foo() = Unit
            }

            class Bar : Foo {
                fun bar() = foo()
            }
        "#,
        );

        let foo = find_single_reference_by_name(&references, "foo");
        assert_eq!(foo.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            foo.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Function
        );
        assert_eq!(
            kotlin_fqn_to_string(&foo.target.get_resolved_definition().fqn),
            "Foo.foo"
        );
    }

    #[test]
    fn test_it_handles_ambiguous_imported_references_from_super_class() {
        let references = resolve_references_for_code(
            r#"
            import kotlin.log.info
            import kotlin.log.Logger

            class Foo : Logger {
                // There is two possible resolutions for this reference:
                // 1. info is a function in the Logger class
                // 2. info relates to the imported info function
                fun foo() = info("Foo")
            }
        "#,
        );

        let info = find_single_reference_by_name(&references, "info");
        assert_eq!(info.reference_type, KotlinReferenceType::MethodCall);

        let ambiguous_resolutions = info.target.get_ambiguous_resolutions();
        assert_eq!(ambiguous_resolutions.len(), 2);

        assert_eq!(
            ambiguous_resolutions[0].get_imported_symbol().import_path,
            "kotlin.log.Logger"
        );

        assert_eq!(
            ambiguous_resolutions[1].get_imported_symbol().import_path,
            "kotlin.log.info"
        );
    }

    #[test]
    fn test_it_handles_ambiguous_local_references_from_super_class() {
        let references = resolve_references_for_code(
            r#"
            import kotlin.log.Logger

            fun info(message: String) = println(message)

            class Foo : Logger {
                // There is two possible resolutions for this reference:
                // 1. info is a function in the Logger class
                // 2. info relates to the imported info function
                fun foo() = info("Foo")
            }
        "#,
        );

        let info = find_single_reference_by_name(&references, "info");
        assert_eq!(info.reference_type, KotlinReferenceType::MethodCall);

        let ambiguous_resolutions = info.target.get_ambiguous_resolutions();
        assert_eq!(ambiguous_resolutions.len(), 2);

        assert_eq!(
            ambiguous_resolutions[0].get_imported_symbol().import_path,
            "kotlin.log.Logger"
        );

        assert_eq!(
            ambiguous_resolutions[1].get_resolved_definition().name,
            "info"
        );
    }

    #[test]
    fn test_it_handles_references_in_getter_and_setter() {
        let kotlin_code = r#"
        data class Config(val createdAt: String) {
            var databaseType: String
                get() = databaseType
                set(value) {
                    databaseType = value
                }
            }
        }

        val Config.information: String
            get() = "Config created at $createdAt. Database type: $databaseType"
        "#;

        let references = resolve_references_for_code(kotlin_code);

        pretty_print_references(&references);

        let database_type = find_single_reference_by_name(&references, "databaseType");
        assert_eq!(
            database_type.reference_type,
            KotlinReferenceType::PropertyReference
        );

        let created_at = find_single_reference_by_name(&references, "createdAt");
        assert_eq!(
            created_at.reference_type,
            KotlinReferenceType::PropertyReference
        );
    }

    #[test]
    fn test_it_handles_shadowed_declarations_in_nested_statements() {
        let kotlin_code = r#"
        data class User(val name: String)
        data class Shadow(val shadow: String)
        
        fun main() {
            val user: User = User("John")

            if (user.name == "John") {
                val user: Shadow = Shadow("Hello")
                println(user.shadow)
            }
        }
        "#;

        let references = resolve_references_for_code(kotlin_code);

        pretty_print_references(&references);

        let user = find_single_reference_by_name(&references, "User");
        assert_eq!(user.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            user.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::DataClass
        );
        assert_eq!(user.target.get_resolved_definition().name, "User");

        let shadow = find_single_reference_by_name(&references, "Shadow");
        assert_eq!(shadow.reference_type, KotlinReferenceType::MethodCall);
        assert_eq!(
            shadow.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::DataClass
        );
        assert_eq!(shadow.target.get_resolved_definition().name, "Shadow");

        let user_name = find_single_reference_by_name(&references, "name");
        assert_eq!(
            user_name.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            user_name.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );

        let shadow_name = find_single_reference_by_name(&references, "shadow");
        assert_eq!(
            shadow_name.reference_type,
            KotlinReferenceType::PropertyReference
        );
        assert_eq!(
            shadow_name.target.get_resolved_definition().definition_type,
            KotlinDefinitionType::Property
        );
    }

    fn find_single_reference_by_name<'a>(
        references: &'a [KotlinReferenceInfo],
        name: &str,
    ) -> &'a KotlinReferenceInfo {
        let found_reference = references.iter().find(|reference| reference.name == name);

        if found_reference.is_none() {
            panic!("Reference not found: {name}");
        }

        found_reference.unwrap()
    }
}
