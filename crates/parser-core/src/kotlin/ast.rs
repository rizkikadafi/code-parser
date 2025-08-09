use std::cmp::{max, min};
use std::collections::HashSet;
use std::sync::Arc;

use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use smallvec::{SmallVec, smallvec};

use crate::kotlin::imports::extract_import_declaration;
use crate::kotlin::symbols::conversion::{definition_to_symbol, import_to_symbol};
use crate::kotlin::symbols::table::KotlinSymbolTable;
use crate::kotlin::symbols::types::{Symbol, SymbolData, SymbolOrigin, SymbolType};
use crate::kotlin::types::{
    AstNode, AstParseResult, AstRootNode, KotlinDefinitionInfo, KotlinDefinitionType, KotlinFqn,
    KotlinFqnPart, KotlinFqnPartType, KotlinNodeFqnMap, node_types,
};
use crate::kotlin::utils::{get_child_by_any_kind, get_child_by_kind, get_children_by_kind};
use crate::utils::{Range, node_to_range};

const LAMBDA_TYPES: &[&str] = &[
    node_types::LAMBDA_LITERAL,
    node_types::ANONYMOUS_FUNCTION,
    node_types::CALLABLE_REFERENCE,
];

const REFERENCE_PARENT_TYPES: &[&str] = &[
    node_types::JUMP_EXPRESSION,
    node_types::PROPERTY,
    node_types::FUNCTION_VALUE_PARAMETERS,
    node_types::FUNCTION_BODY,
    node_types::STATEMENTS,
    node_types::PREFIX_EXPRESSION,
    node_types::VALUE_ARGUMENT,
    node_types::MULTIPLICATIVE_EXPRESSION,
    node_types::ADDITIVE_EXPRESSION,
    node_types::WHEN_SUBJECT,
    node_types::WHEN_ENTRY,
    node_types::WHEN_CONDITION,
    node_types::CONTROL_STRUCTURE_BODY,
    node_types::POSTFIX_EXPRESSION,
    node_types::EQUALITY_EXPRESSION,
    node_types::ASSIGNMENT,
    node_types::CONJUNCTION_EXPRESSION,
    node_types::ELVIS_EXPRESSION,
    node_types::INDEXING_SUFFIX,
    node_types::CHECK_EXPRESSION,
    node_types::IF_EXPRESSION,
    node_types::FOR_STATEMENT,
    node_types::WHILE_STATEMENT,
    node_types::DO_WHILE_STATEMENT,
    node_types::RANGE_EXPRESSION,
    node_types::COMPARISON_EXPRESSION,
    node_types::INTERPOLATED_EXPRESSION,
    node_types::AS_EXPRESSION,
    node_types::SOURCE_FILE,
    node_types::STRING_LITERAL,
    node_types::DISJUNCTION_EXPRESSION,
    node_types::PARENTHESIZED_EXPRESSION,
];

pub mod node_names {
    pub const COMPANION_OBJECT: &str = "Companion";
    pub const CONSTRUCTOR: &str = "<init>";
}

/// Use SmallVec for scope stack since Kotlin nesting is typically shallow
type ScopeStack = SmallVec<[KotlinFqnPart; 8]>;

fn parse_simple_node<'a>(
    node: AstNode<'a>,
    name_node: AstNode<'a>,
    node_type: KotlinFqnPartType,
    current_scope: &mut ScopeStack,
    parse_result: &mut AstParseResult,
) -> Option<KotlinFqnPart> {
    let range = node_to_range(&node);

    let mut fqn_parts = current_scope.clone();
    let fqn_part = KotlinFqnPart::new(node_type, name_node.text().to_string(), range);

    fqn_parts.push(fqn_part.clone());

    let definition = KotlinDefinitionInfo::new(
        KotlinDefinitionType::from_fqn_part_type(&fqn_part.node_type).unwrap(),
        fqn_part.node_name.clone(),
        Arc::new(fqn_parts),
        range,
    );

    let parent_scope = parse_result.symbol_table.get_scope(range.byte_offset.0);
    parse_result
        .symbol_table
        .add_symbol(definition_to_symbol(&definition, &parent_scope));
    parse_result.symbol_table.create_scope(
        range.byte_offset.0,
        range.byte_offset.1,
        Some(parent_scope),
    );

    parse_result.definitions.push(definition);
    Some(fqn_part)
}

fn parse_property_declaration_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    parse_result: &mut AstParseResult,
) -> Option<KotlinFqnPart> {
    if get_child_by_any_kind(node, LAMBDA_TYPES).is_some() {
        if let Some(variable_declaration) =
            get_child_by_kind(node, node_types::VARIABLE_DECLARATION)
        {
            if let Some(simple_identifier) =
                get_child_by_kind(&variable_declaration, node_types::SIMPLE_IDENTIFIER)
            {
                return parse_simple_node(
                    node.clone(),
                    simple_identifier,
                    KotlinFqnPartType::Lambda,
                    current_scope,
                    parse_result,
                );
            }
        }
    }

    if let Some(variable_declaration) = get_child_by_kind(node, node_types::VARIABLE_DECLARATION) {
        if let Some(simple_identifier) =
            get_child_by_kind(&variable_declaration, node_types::SIMPLE_IDENTIFIER)
        {
            let mut node_range = node_to_range(node);

            // Getters and setters are parsed as separate nodes, so we need to merge them into the property node.
            if let Some(next_node) = node.next() {
                if next_node.kind() == node_types::GETTER {
                    let getter_node_range = node_to_range(&next_node);
                    node_range.byte_offset.0 =
                        min(node_range.byte_offset.0, getter_node_range.byte_offset.0);
                    node_range.byte_offset.1 =
                        max(node_range.byte_offset.1, getter_node_range.byte_offset.1);

                    if let Some(setter_node) = next_node.next() {
                        if setter_node.kind() == node_types::SETTER {
                            let setter_node_range = node_to_range(&setter_node);
                            node_range.byte_offset.0 =
                                min(node_range.byte_offset.0, setter_node_range.byte_offset.0);
                            node_range.byte_offset.1 =
                                max(node_range.byte_offset.1, setter_node_range.byte_offset.1);
                        }
                    }
                }

                if next_node.kind() == node_types::SETTER {
                    let setter_node_range = node_to_range(&next_node);
                    node_range.byte_offset.0 =
                        min(node_range.byte_offset.0, setter_node_range.byte_offset.0);
                    node_range.byte_offset.1 =
                        max(node_range.byte_offset.1, setter_node_range.byte_offset.1);
                }
            }

            let fqn_part = KotlinFqnPart::new(
                KotlinFqnPartType::Property,
                simple_identifier.text().to_string(),
                node_range,
            );

            let mut fqn_parts = current_scope.clone();
            fqn_parts.push(fqn_part.clone());

            let definition = KotlinDefinitionInfo::new(
                KotlinDefinitionType::Property,
                fqn_part.node_name.clone(),
                Arc::new(fqn_parts),
                node_range,
            );

            let extension_type = parse_type_from_children(node);
            let property_type = parse_type_from_children(&variable_declaration);

            let parent_scope = parse_result
                .symbol_table
                .get_scope(node_range.byte_offset.0);

            let extension_type = match extension_type {
                Some(type_name) => parse_result
                    .symbol_table
                    .deep_lookup(&parent_scope, &type_name)
                    .map(|symbol| SymbolType::Symbol(symbol.id))
                    .or(Some(SymbolType::Unresolved(type_name))),
                None => None,
            };

            let property_type = match property_type {
                Some(type_name) => parse_result
                    .symbol_table
                    .deep_lookup(&parent_scope, &type_name)
                    .map(|symbol| SymbolType::Symbol(symbol.id))
                    .unwrap_or_else(|| SymbolType::Unresolved(type_name)),
                None => SymbolType::Unknown,
            };

            let mut symbol = definition_to_symbol(&definition, &parent_scope);

            // Only count properties inside functions, lambdas and constructors as definitions.
            if let Some(scope) = current_scope.last() {
                if !matches!(
                    scope.node_type,
                    KotlinFqnPartType::Function
                        | KotlinFqnPartType::Lambda
                        | KotlinFqnPartType::Constructor
                ) {
                    parse_result.definitions.push(definition);
                } else {
                    // If the property is inside a function, lambda or constructor, it's not a definition we're interested in.
                    symbol.origin = SymbolOrigin::Other;
                }
            } else {
                parse_result.definitions.push(definition);
            }

            symbol.set_extension_type(extension_type);
            if !matches!(property_type, SymbolType::Unknown) {
                symbol.set_property_type(property_type);
            } else if let Some(initializer) = node.children().last() {
                let initializer = parse_expression_node(&initializer, parse_result);
                symbol.set_initializer(initializer);
            }

            parse_result.symbol_table.add_symbol(symbol.clone());
            let scope = parse_result.symbol_table.create_scope(
                node_range.byte_offset.0,
                node_range.byte_offset.1,
                Some(parent_scope),
            );
            parse_result
                .symbol_table
                .associate_symbol_to_scope(symbol.id, scope);
        }
    }

    None
}

fn parse_when_subject_node<'a>(node: &AstNode<'a>, parse_result: &mut AstParseResult) {
    let variable_declaration = match get_child_by_kind(node, node_types::VARIABLE_DECLARATION) {
        Some(n) => n,
        None => return, // If when subject is not a variable declaration, it will be handled when parsing expression nodes.
    };

    let simple_identifier =
        match get_child_by_kind(&variable_declaration, node_types::SIMPLE_IDENTIFIER) {
            Some(n) => n,
            None => return,
        };

    let node_range = node_to_range(node);
    let scope = parse_result
        .symbol_table
        .get_scope(node_range.byte_offset.0);

    let mut symbol = Symbol::new(
        simple_identifier.text().to_string(),
        node_range,
        scope.clone(),
        SymbolOrigin::Other,
        SymbolData::Property {
            property_type: SymbolType::Unknown,
            extension_of: None,
            initializer: None,
        },
    );

    let variable_type = match parse_type_from_children(&variable_declaration) {
        Some(type_name) => parse_result
            .symbol_table
            .deep_lookup(&scope, &type_name)
            .map(|symbol| SymbolType::Symbol(symbol.id))
            .or(Some(SymbolType::Unresolved(type_name))),
        None => None,
    };

    if let Some(variable_type) = variable_type {
        symbol.set_property_type(variable_type);
    } else {
        let equal_sign = match variable_declaration.next() {
            Some(n) => n,
            None => return,
        };

        let initializer = match equal_sign.next() {
            Some(n) => n,
            None => return,
        };

        let initializer = parse_expression_node(&initializer, parse_result);
        symbol.set_initializer(initializer);
    }

    parse_result.symbol_table.add_symbol(symbol);
}

fn parse_class_parameter_node<'a>(
    node: &AstNode<'a>,
    current_scope: &mut ScopeStack,
    parse_result: &mut AstParseResult,
) -> Option<KotlinFqnPart> {
    if get_child_by_any_kind(node, LAMBDA_TYPES).is_some() {
        return parse_simple_node(
            node.clone(),
            get_child_by_kind(node, node_types::SIMPLE_IDENTIFIER).unwrap(),
            KotlinFqnPartType::Lambda,
            current_scope,
            parse_result,
        );
    }

    let name_node = get_child_by_kind(node, node_types::SIMPLE_IDENTIFIER)?;

    let node_range = node_to_range(node);

    let mut fqn_parts = current_scope.clone();
    let fqn_part = KotlinFqnPart::new(
        KotlinFqnPartType::Property,
        name_node.text().to_string(),
        node_range,
    );
    fqn_parts.push(fqn_part.clone());

    let definition = KotlinDefinitionInfo::new(
        KotlinDefinitionType::from_fqn_part_type(&fqn_part.node_type).unwrap(),
        fqn_part.node_name.clone(),
        Arc::new(fqn_parts),
        node_range,
    );

    let parent_scope = parse_result
        .symbol_table
        .get_scope(node_range.byte_offset.0);

    let property_type = match parse_type_from_children(node) {
        Some(type_name) => parse_result
            .symbol_table
            .deep_lookup(&parent_scope, &type_name)
            .map(|symbol| SymbolType::Symbol(symbol.id))
            .unwrap_or_else(|| SymbolType::Unresolved(type_name)),
        None => return None, // A class parameter always has a type
    };

    let mut symbol = definition_to_symbol(&definition, &parent_scope);
    symbol.set_property_type(property_type);

    parse_result.symbol_table.add_symbol(symbol.clone());
    let scope = parse_result.symbol_table.create_scope(
        node_range.byte_offset.0,
        node_range.byte_offset.1,
        Some(parent_scope),
    );
    parse_result
        .symbol_table
        .associate_symbol_to_scope(symbol.id, scope);

    // Class parameters represent properties on the class when declared with val/var
    parse_result.definitions.push(definition);

    None
}

fn parse_class_declaration_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    parse_result: &mut AstParseResult,
) -> Option<KotlinFqnPart> {
    let mut fqn_parts = current_scope.clone();
    let mut class_type = KotlinFqnPartType::Class;

    if let Some(modifiers) = get_child_by_kind(node, node_types::MODIFIERS) {
        if let Some(class_modifier) = get_child_by_kind(&modifiers, node_types::CLASS_MODIFIER) {
            if class_modifier.text() == "data" {
                class_type = KotlinFqnPartType::DataClass;
            } else if class_modifier.text() == "value" {
                class_type = KotlinFqnPartType::ValueClass;
            } else if class_modifier.text() == "annotation" {
                class_type = KotlinFqnPartType::AnnotationClass;
            }
        }
    }

    if get_child_by_kind(node, node_types::ENUM_CLASS_BODY).is_some() {
        class_type = KotlinFqnPartType::Enum;
    }

    let class_name_node = get_child_by_kind(node, node_types::TYPE_IDENTIFIER)?;
    let class_keyword_length = class_name_node.range().start - node.range().start;

    let class_keyword = node.text()[0..class_keyword_length].to_string();

    // The interface keyword is not a modifier, so we need to handle it separately.
    if class_keyword.contains("interface") {
        class_type = KotlinFqnPartType::Interface;
    }

    let class_name = class_name_node.text().to_string();
    let class_range = node_to_range(node);

    let fqn_part = KotlinFqnPart::new(class_type, class_name.clone(), class_range);

    fqn_parts.push(fqn_part.clone());

    let definition = KotlinDefinitionInfo::new(
        KotlinDefinitionType::from_fqn_part_type(&fqn_part.node_type).unwrap(),
        fqn_part.node_name.clone(),
        Arc::new(fqn_parts),
        class_range,
    );

    // Associate the class symbol to the scope.
    let parent_scope = parse_result
        .symbol_table
        .get_scope(class_range.byte_offset.0);
    let mut class_symbol = definition_to_symbol(&definition, &parent_scope);

    let super_types = parse_super_types_node(node, parse_result);
    class_symbol.set_super_types(super_types);

    parse_result.symbol_table.add_symbol(class_symbol.clone());

    // Create a new scope for the class.
    let scope = parse_result.symbol_table.create_scope(
        class_range.byte_offset.0,
        class_range.byte_offset.1,
        Some(parent_scope),
    );
    parse_result
        .symbol_table
        .associate_symbol_to_scope(class_symbol.id, scope);

    parse_result.definitions.push(definition);

    Some(fqn_part)
}

fn parse_object_declaration_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    parse_result: &mut AstParseResult,
) -> Option<KotlinFqnPart> {
    let object_name_node = get_child_by_kind(node, node_types::TYPE_IDENTIFIER)?;
    let object_name = object_name_node.text().to_string();
    let object_range = node_to_range(node);

    let mut fqn_parts = current_scope.clone();
    let fqn_part = KotlinFqnPart::new(KotlinFqnPartType::Object, object_name.clone(), object_range);
    fqn_parts.push(fqn_part.clone());

    let definition = KotlinDefinitionInfo::new(
        KotlinDefinitionType::Object,
        fqn_part.node_name.clone(),
        Arc::new(fqn_parts),
        object_range,
    );

    let parent_scope = parse_result
        .symbol_table
        .get_scope(object_range.byte_offset.0);
    let mut object_symbol = definition_to_symbol(&definition, &parent_scope);

    let super_types = parse_super_types_node(node, parse_result);
    object_symbol.set_super_types(super_types);

    parse_result.symbol_table.add_symbol(object_symbol.clone());

    let scope = parse_result.symbol_table.create_scope(
        object_range.byte_offset.0,
        object_range.byte_offset.1,
        Some(parent_scope),
    );
    parse_result
        .symbol_table
        .associate_symbol_to_scope(object_symbol.id, scope);

    parse_result.definitions.push(definition);

    Some(fqn_part)
}

fn parse_companion_object_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    parse_result: &mut AstParseResult,
) -> Option<KotlinFqnPart> {
    let companion_object_name = node_names::COMPANION_OBJECT;
    let companion_object_range = node_to_range(node);

    let mut fqn_parts = current_scope.clone();
    let fqn_part = KotlinFqnPart::new(
        KotlinFqnPartType::CompanionObject,
        companion_object_name.to_string(),
        companion_object_range,
    );
    fqn_parts.push(fqn_part.clone());

    let definition = KotlinDefinitionInfo::new(
        KotlinDefinitionType::CompanionObject,
        fqn_part.node_name.clone(),
        Arc::new(fqn_parts),
        companion_object_range,
    );

    let parent_scope = parse_result
        .symbol_table
        .get_scope(companion_object_range.byte_offset.0);
    let mut companion_object_symbol = definition_to_symbol(&definition, &parent_scope);

    let super_types = parse_super_types_node(node, parse_result);
    companion_object_symbol.set_super_types(super_types);

    parse_result
        .symbol_table
        .add_symbol(companion_object_symbol.clone());

    let scope = parse_result.symbol_table.create_scope(
        companion_object_range.byte_offset.0,
        companion_object_range.byte_offset.1,
        Some(parent_scope),
    );
    parse_result
        .symbol_table
        .associate_symbol_to_scope(companion_object_symbol.id, scope);

    parse_result.definitions.push(definition);

    Some(fqn_part)
}

fn parse_function_declaration_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    parse_result: &mut AstParseResult,
) -> Option<KotlinFqnPart> {
    let function_name_node = get_child_by_kind(node, node_types::SIMPLE_IDENTIFIER)?;
    let function_name = function_name_node.text().to_string();
    let function_range = node_to_range(node);

    let mut fqn_parts = current_scope.clone();
    let fqn_part = KotlinFqnPart::new(
        KotlinFqnPartType::Function,
        function_name.clone(),
        function_range,
    );
    fqn_parts.push(fqn_part.clone());

    let definition = KotlinDefinitionInfo::new(
        KotlinDefinitionType::Function,
        fqn_part.node_name.clone(),
        Arc::new(fqn_parts),
        function_range,
    );

    let parent_scope = parse_result
        .symbol_table
        .get_scope(function_range.byte_offset.0);
    let mut function_symbol = definition_to_symbol(&definition, &parent_scope);

    let (extension_type, return_type) = parse_function_extension_and_return_type_node(node);
    let extension_type = match extension_type {
        Some(type_name) => parse_result
            .symbol_table
            .deep_lookup(&parent_scope, &type_name)
            .map(|symbol| SymbolType::Symbol(symbol.id))
            .or(Some(SymbolType::Unresolved(type_name))),
        None => None,
    };

    let return_type = match return_type {
        Some(type_name) => parse_result
            .symbol_table
            .deep_lookup(&parent_scope, &type_name)
            .map(|symbol| SymbolType::Symbol(symbol.id))
            .or(Some(SymbolType::Unresolved(type_name))),
        None => None,
    };

    function_symbol.set_extension_type(extension_type);
    if let Some(return_type) = return_type {
        function_symbol.set_return_type(return_type);
    } else if let Some(function_body) = get_child_by_kind(node, node_types::FUNCTION_BODY) {
        if get_child_by_kind(&function_body, node_types::STATEMENTS).is_some() {
            function_symbol.set_return_type(SymbolType::Unit);
        } else if let Some(expression) = function_body.children().last() {
            let initializer = parse_expression_node(&expression, parse_result);
            function_symbol.set_initializer(initializer);
        }
    }

    parse_result
        .symbol_table
        .add_symbol(function_symbol.clone());

    let scope = parse_result.symbol_table.create_scope(
        function_range.byte_offset.0,
        function_range.byte_offset.1,
        Some(parent_scope),
    );
    parse_result
        .symbol_table
        .associate_symbol_to_scope(function_symbol.id, scope);

    parse_result.definitions.push(definition);

    Some(fqn_part)
}

fn parse_function_extension_and_return_type_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
) -> (Option<String>, Option<String>) {
    let mut extension_type: Option<String> = None;
    let mut return_type: Option<String> = None;
    let mut passed_parameters = false;

    for child in node.children() {
        if child.kind().as_ref() == node_types::FUNCTION_VALUE_PARAMETERS {
            passed_parameters = true;
            continue;
        }

        let extracted_type = parse_type_node(&child);

        if let Some(type_str) = extracted_type {
            if !passed_parameters {
                extension_type = Some(type_str);
            } else {
                return_type = Some(type_str);
            }
        }
    }

    (extension_type, return_type)
}

fn parse_function_value_parameters_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    parse_result: &mut AstParseResult,
) {
    let scope = parse_result.symbol_table.get_scope(node.range().start);

    for parameter in get_children_by_kind(node, node_types::PARAMETER) {
        let parameter_name = match get_child_by_kind(&parameter, node_types::SIMPLE_IDENTIFIER) {
            Some(node) => node.text().to_string(),
            None => continue,
        };

        let parameter_range = node_to_range(&parameter);

        let parameter_type = parse_type_from_children(&parameter);
        let resolve_parameter_type = match parameter_type {
            Some(type_name) => parse_result
                .symbol_table
                .deep_lookup(&scope, &type_name)
                .map(|symbol| SymbolType::Symbol(symbol.id))
                .unwrap_or_else(|| SymbolType::Unresolved(type_name)),
            None => continue, // Parameters should always have a type.
        };

        let parameter_symbol = Symbol::parameter(
            parameter_name,
            parameter_range,
            scope.clone(),
            resolve_parameter_type,
        );
        parse_result.symbol_table.add_symbol(parameter_symbol);
    }
}

fn parse_secondary_constructor_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    parse_result: &mut AstParseResult,
) -> Option<KotlinFqnPart> {
    let constructor_name = node_names::CONSTRUCTOR;
    let constructor_range = node_to_range(node);

    let mut fqn_parts = current_scope.clone();
    let fqn_part = KotlinFqnPart::new(
        KotlinFqnPartType::Constructor,
        constructor_name.to_string(),
        constructor_range,
    );
    fqn_parts.push(fqn_part.clone());

    let definition = KotlinDefinitionInfo::new(
        KotlinDefinitionType::Constructor,
        fqn_part.node_name.clone(),
        Arc::new(fqn_parts),
        constructor_range,
    );

    let parent_scope = parse_result
        .symbol_table
        .get_scope(constructor_range.byte_offset.0);
    parse_result.symbol_table.create_scope(
        constructor_range.byte_offset.0,
        constructor_range.byte_offset.1,
        Some(parent_scope),
    );

    parse_result.definitions.push(definition);

    Some(fqn_part)
}

fn parse_primary_constructor_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    parse_result: &mut AstParseResult,
) {
    let constructor_name = node_names::CONSTRUCTOR;
    let constructor_range = node_to_range(node);

    let mut fqn_parts = current_scope.clone();
    let fqn_part = KotlinFqnPart::new(
        KotlinFqnPartType::Constructor,
        constructor_name.to_string(),
        constructor_range,
    );
    fqn_parts.push(fqn_part.clone());

    let definition = KotlinDefinitionInfo::new(
        KotlinDefinitionType::Constructor,
        fqn_part.node_name.clone(),
        Arc::new(fqn_parts),
        constructor_range,
    );

    parse_result.definitions.push(definition);
}

fn parse_super_types_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    parse_result: &mut AstParseResult,
) -> Vec<SymbolType> {
    let mut resolved_super_types = Vec::new();

    if let Some(delegation_specifier) = get_child_by_kind(node, node_types::DELEGATION_SPECIFIER) {
        // Extract interface super types
        for user_type in get_children_by_kind(&delegation_specifier, node_types::USER_TYPE) {
            let type_identifier = match get_child_by_kind(&user_type, node_types::TYPE_IDENTIFIER) {
                Some(node) => node,
                None => continue,
            };

            // Look up super types in the root scope where they should be defined
            let symbol_scope = parse_result
                .symbol_table
                .get_scope(type_identifier.range().start);
            if let Some(symbol) = parse_result
                .symbol_table
                .deep_lookup(&symbol_scope, &type_identifier.text())
            {
                resolved_super_types.push(SymbolType::Symbol(symbol.id));
            } else {
                resolved_super_types
                    .push(SymbolType::Unresolved(type_identifier.text().to_string()));
            }
        }

        // Extract constructor super types
        for constructor in get_children_by_kind(&delegation_specifier, "constructor_invocation") {
            let user_type = match get_child_by_kind(&constructor, "user_type") {
                Some(node) => node,
                None => continue,
            };

            let type_identifier = match get_child_by_kind(&user_type, "type_identifier") {
                Some(node) => node,
                None => continue,
            };

            // Look up super types in the root scope where they should be defined
            let symbol_scope = parse_result
                .symbol_table
                .get_scope(type_identifier.range().start);
            if let Some(symbol) = parse_result
                .symbol_table
                .deep_lookup(&symbol_scope, &type_identifier.text())
            {
                resolved_super_types.push(SymbolType::Symbol(symbol.id));
            } else {
                resolved_super_types
                    .push(SymbolType::Unresolved(type_identifier.text().to_string()));
            }
        }
    }

    resolved_super_types
}

fn parse_type_from_children(node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    if let Some(function_type) = get_child_by_kind(node, node_types::FUNCTION_TYPE) {
        return Some(function_type.text().to_string()); // FIXME: Properly handle lambda types.
    }

    let type_node = match get_child_by_kind(node, node_types::NULLABLE_TYPE) {
        Some(nullable_type) => nullable_type,
        None => node.clone(),
    };

    match get_child_by_kind(&type_node, node_types::USER_TYPE) {
        Some(user_type) => get_child_by_kind(&user_type, node_types::TYPE_IDENTIFIER)
            .map(|type_identifier| type_identifier.text().to_string()),
        None => None,
    }
}

fn parse_type_node(node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    match node.kind().as_ref() {
        node_types::USER_TYPE => match get_child_by_kind(node, node_types::TYPE_IDENTIFIER) {
            Some(type_identifier) => return Some(type_identifier.text().to_string()),
            None => None,
        },
        node_types::NULLABLE_TYPE => {
            if let Some(user_type) = get_child_by_kind(node, node_types::USER_TYPE) {
                get_child_by_kind(&user_type, node_types::TYPE_IDENTIFIER)
                    .map(|type_identifier| type_identifier.text().to_string())
            } else {
                None
            }
        }
        _ => None,
    };

    None
}

fn parse_expression_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    parse_result: &mut AstParseResult,
) -> Option<SymbolType> {
    match node.kind().as_ref() {
        // f(...)
        node_types::CALL_EXPRESSION => {
            parse_result.visited_nodes.insert(node.node_id());

            if let Some(target) = node.children().next() {
                match target.kind().as_ref() {
                    node_types::NAVIGATION_EXPRESSION => {
                        return parse_navigation_expression_as_call_target(&target, parse_result);
                    }
                    _ => {
                        // Ensure any nested expressions in call arguments are also parsed
                        for child in node.children().skip(1) {
                            parse_expression_subtree(&child, parse_result);
                        }
                        // For direct identifier calls, resolve the identifier to a symbol
                        // without creating an intermediate identifier reference node.
                        let receiver = match target.kind().as_ref() {
                            node_types::SIMPLE_IDENTIFIER | node_types::INTERPOLATED_IDENTIFIER => {
                                let scope =
                                    parse_result.symbol_table.get_scope(target.range().start);
                                parse_result
                                    .symbol_table
                                    .deep_lookup(&scope, target.text().as_ref())
                                    .map(|s| SymbolType::Symbol(s.id))
                                    .unwrap_or_else(|| {
                                        SymbolType::Unresolved(target.text().to_string())
                                    })
                            }
                            _ => parse_expression_node(&target, parse_result)?,
                        };

                        let name = format!("__call@<{},{}>", node.range().start, node.range().end);
                        let data = SymbolData::Call {
                            receiver,
                            resolved_type: None,
                        };
                        return Some(create_expression_symbol(parse_result, name, data, node));
                    }
                }
            }
            None
        }
        // a.b.c
        node_types::NAVIGATION_EXPRESSION => {
            parse_result.visited_nodes.insert(node.node_id());

            let mut children = node.children();
            let first = children.next()?;
            let mut current = parse_expression_node(&first, parse_result)?;

            for child in children {
                match child.kind().as_ref() {
                    // .b or .c part
                    node_types::NAVIGATION_SUFFIX => {
                        if let Some(ident) =
                            get_child_by_kind(&child, node_types::SIMPLE_IDENTIFIER)
                        {
                            let member = SymbolType::Unresolved(ident.text().to_string());
                            let name = format!(
                                "__member_access@<{},{}>",
                                child.range().start,
                                child.range().end
                            );
                            let data = SymbolData::MemberAccess {
                                receiver: current,
                                member,
                                resolved_type: None,
                            };
                            current = create_expression_symbol(parse_result, name, data, &child);
                        }
                    }
                    // Nested expressions inside navigation; fold them into the chain
                    _ => {
                        if let Some(next) = parse_expression_node(&child, parse_result) {
                            current = next;
                        }
                    }
                }
            }

            Some(current)
        }
        // a[b]
        node_types::INDEXING_EXPRESSION => {
            parse_result.visited_nodes.insert(node.node_id());

            if let Some(target) = node.children().next() {
                let receiver = parse_expression_node(&target, parse_result)?;
                let name = format!("__index@<{},{}>", node.range().start, node.range().end);
                let data = SymbolData::Index {
                    receiver,
                    resolved_type: None,
                };
                return Some(create_expression_symbol(parse_result, name, data, node));
            }
            None
        }
        // (expr)
        node_types::PARENTHESIZED_EXPRESSION => {
            parse_result.visited_nodes.insert(node.node_id());

            if let Some(child) = node.children().next() {
                return parse_expression_node(&child, parse_result);
            }
            None
        }
        // a plus b plus c -> a.plus(b).plus(c)
        node_types::INFIX_EXPRESSION => {
            parse_result.visited_nodes.insert(node.node_id());

            let mut children = node.children();
            let caller = children.next()?;
            let function = children.next()?; // expected simple_identifier
            let argument = children.next()?;

            parse_expression_node(&argument, parse_result);

            let receiver = parse_expression_node(&caller, parse_result)?;
            if function.kind().as_ref() != node_types::SIMPLE_IDENTIFIER {
                return None;
            }

            let member = SymbolType::Unresolved(function.text().to_string());
            let name = format!(
                "__member_call@<{},{}>",
                node.range().start,
                node.range().end
            );
            let data = SymbolData::MemberCall {
                receiver,
                member,
                resolved_type: None,
            };
            Some(create_expression_symbol(parse_result, name, data, node))
        }
        node_types::INTERPOLATION_EXPRESSION => {
            parse_result.visited_nodes.insert(node.node_id());

            if let Some(child) = node.children().next() {
                return parse_expression_node(&child, parse_result);
            }
            None
        }
        // base identifier and interpolated identifier
        node_types::SIMPLE_IDENTIFIER | node_types::INTERPOLATED_IDENTIFIER => {
            parse_result.visited_nodes.insert(node.node_id());

            // Try to resolve against current scope, falling back to unresolved
            let scope = parse_result.symbol_table.get_scope(node.range().start);
            let resolved = parse_result
                .symbol_table
                .deep_lookup(&scope, node.text().as_ref())
                .map(|s| SymbolType::Symbol(s.id))
                .unwrap_or_else(|| SymbolType::Unresolved(node.text().to_string()));

            let data = SymbolData::Identifier {
                receiver: resolved.clone(),
                resolved_type: None,
            };
            // Use unique internal name so we don't overwrite real symbols like properties
            let name = format!("__ident@<{},{}>", node.range().start, node.range().end);
            Some(create_expression_symbol(parse_result, name, data, node))
        }
        _ => None,
    }
}

fn parse_expression_subtree<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    parse_result: &mut AstParseResult,
) {
    for child in node.children() {
        let parsed = parse_expression_node(&child, parse_result);
        if parsed.is_none() {
            // Recurse into wrappers/containers (e.g., value_arguments)
            parse_expression_subtree(&child, parse_result);
        }
    }
}

fn parse_navigation_expression_as_call_target<'b>(
    nav_node: &Node<'b, StrDoc<SupportLang>>,
    parse_result: &mut AstParseResult,
) -> Option<SymbolType> {
    let mut children = nav_node.children();
    let first = children.next()?;
    let mut current = parse_expression_node(&first, parse_result)?;

    // Collect identifiers from suffixes in order
    let mut suffix_idents: Vec<Node<StrDoc<SupportLang>>> = Vec::new();
    let mut other_children: Vec<Node<StrDoc<SupportLang>>> = Vec::new();
    for child in children {
        if child.kind().as_ref() == node_types::NAVIGATION_SUFFIX {
            if let Some(ident) = get_child_by_kind(&child, node_types::SIMPLE_IDENTIFIER) {
                suffix_idents.push(ident);
            }
        } else {
            other_children.push(child);
        }
    }

    // Re-collect to know length
    let mut children = nav_node.children();
    let _ = children.next(); // skip first
    let mut idents: Vec<Node<StrDoc<SupportLang>>> = Vec::new();
    for child in children {
        if child.kind().as_ref() == node_types::NAVIGATION_SUFFIX {
            if let Some(ident) = get_child_by_kind(&child, node_types::SIMPLE_IDENTIFIER) {
                idents.push(ident);
            }
        }
    }

    let total = idents.len();
    for (i, ident) in idents.into_iter().enumerate() {
        let member = SymbolType::Unresolved(ident.text().to_string());
        if i + 1 == total {
            // Last -> MemberCall
            let name = format!("__member_call@{}", ident.range().start);
            let data = SymbolData::MemberCall {
                receiver: current,
                member,
                resolved_type: None,
            };
            current = create_expression_symbol(parse_result, name, data, &ident);
        } else {
            // Intermediate -> MemberAccess
            let name = format!("__member_access@{}", ident.range().start);
            let data = SymbolData::MemberAccess {
                receiver: current,
                member,
                resolved_type: None,
            };
            current = create_expression_symbol(parse_result, name, data, &ident);
        }
    }

    Some(current)
}

fn create_expression_symbol(
    parse_result: &mut AstParseResult,
    name: String,
    data: SymbolData,
    at_node: &Node<StrDoc<SupportLang>>,
) -> SymbolType {
    let range = node_to_range(at_node);
    let scope = parse_result.symbol_table.get_scope(range.byte_offset.0);
    let symbol = Symbol::new(name, range, scope, SymbolOrigin::Other, data);
    let symbol_id = symbol.id;

    parse_result.symbol_table.add_symbol(symbol);
    parse_result.references.push(symbol_id);

    SymbolType::Symbol(symbol_id)
}

fn parse_try_expression_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    parse_result: &mut AstParseResult,
) {
    let try_node_range = node_to_range(node);
    let parent_scope = parse_result
        .symbol_table
        .get_scope(try_node_range.byte_offset.0);

    if let Some(statements) = get_child_by_kind(node, node_types::STATEMENTS) {
        let statements_range = node_to_range(&statements);
        parse_result.symbol_table.create_scope(
            statements_range.byte_offset.0,
            statements_range.byte_offset.1,
            Some(parent_scope.clone()),
        );
    }

    if let Some(catch_block) = get_child_by_kind(node, node_types::CATCH_BLOCK) {
        let catch_block_range = node_to_range(&catch_block);
        parse_result.symbol_table.create_scope(
            catch_block_range.byte_offset.0,
            catch_block_range.byte_offset.1,
            Some(parent_scope.clone()),
        );
    }

    if let Some(finally_block) = get_child_by_kind(node, node_types::FINALLY_BLOCK) {
        let finally_block_range = node_to_range(&finally_block);
        parse_result.symbol_table.create_scope(
            finally_block_range.byte_offset.0,
            finally_block_range.byte_offset.1,
            Some(parent_scope.clone()),
        );
    }
}

fn parse_for_statement_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    parse_result: &mut AstParseResult,
) {
    if let Some(variable_declaration) = get_child_by_kind(node, node_types::VARIABLE_DECLARATION) {
        let simple_identifier =
            match get_child_by_kind(&variable_declaration, node_types::SIMPLE_IDENTIFIER) {
                Some(n) => n,
                None => return,
            };

        let node_range = node_to_range(node);
        let scope = parse_result
            .symbol_table
            .get_scope(node_range.byte_offset.0);

        let mut symbol = Symbol::new(
            simple_identifier.text().to_string(),
            node_range,
            scope.clone(),
            SymbolOrigin::Other,
            SymbolData::Property {
                property_type: SymbolType::Unknown,
                extension_of: None,
                initializer: None,
            },
        );

        let variable_type = match parse_type_from_children(&variable_declaration) {
            Some(type_name) => parse_result
                .symbol_table
                .deep_lookup(&scope, &type_name)
                .map(|symbol| SymbolType::Symbol(symbol.id))
                .or(Some(SymbolType::Unresolved(type_name))),
            None => None,
        };

        if let Some(variable_type) = variable_type {
            symbol.set_property_type(variable_type);
        }

        parse_result.symbol_table.add_symbol(symbol);
    }

    parse_expression_subtree(node, parse_result);
}

fn parse_scope_creation_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    parse_result: &mut AstParseResult,
) {
    let node_range = node_to_range(node);
    let parent_scope = parse_result
        .symbol_table
        .get_scope(node_range.byte_offset.0);

    parse_result.symbol_table.create_scope(
        node_range.byte_offset.0,
        node_range.byte_offset.1,
        Some(parent_scope),
    );
}

fn parse_reference_expression_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    parse_result: &mut AstParseResult,
) {
    if let Some(parent) = node.parent() {
        if REFERENCE_PARENT_TYPES.contains(&parent.kind().as_ref()) {
            parse_expression_node(node, parse_result);
        }
    }
}

// Process a node and returns the FQN part if the node creates a scope
// Passes the current scope and the node_fqn_map because some node may create multiple fqn parts (ex: destructuring declarations)
fn parse_node<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    parse_result: &mut AstParseResult,
) -> Option<KotlinFqnPart> {
    match node.kind().as_ref() {
        node_types::CLASS => parse_class_declaration_node(node, current_scope, parse_result),
        node_types::OBJECT => parse_object_declaration_node(node, current_scope, parse_result),
        node_types::FUNCTION => parse_function_declaration_node(node, current_scope, parse_result),
        node_types::FUNCTION_VALUE_PARAMETERS => {
            parse_function_value_parameters_node(node, parse_result);
            None
        }
        node_types::CLASS_PARAMETER => {
            parse_class_parameter_node(node, current_scope, parse_result)
        }
        node_types::ENUM_ENTRY => {
            parse_simple_node(
                node.clone(),
                get_child_by_kind(node, node_types::SIMPLE_IDENTIFIER).unwrap(),
                KotlinFqnPartType::EnumEntry,
                current_scope,
                parse_result,
            );
            None
        }
        node_types::PROPERTY => parse_property_declaration_node(node, current_scope, parse_result),
        node_types::COMPANION_OBJECT => parse_companion_object_node(node, current_scope, parse_result),
        node_types::PRIMARY_CONSTRUCTOR => {
            parse_primary_constructor_node(node, current_scope, parse_result);
            None
        }
        node_types::SECONDARY_CONSTRUCTOR => parse_secondary_constructor_node(
            node,
            current_scope,
            parse_result,
        ),
        node_types::TRY_EXPRESSION => {
            parse_try_expression_node(node, parse_result);
            None
        },
        node_types::WHEN_SUBJECT => {
            parse_when_subject_node(node, parse_result);
            None
        },
        node_types::WHEN_EXPRESSION // when expression can contain a variable declaration before the when block.
        | node_types::CONTROL_STRUCTURE_BODY => {
            parse_scope_creation_node(node, parse_result);
            None
        }
        node_types::FOR_STATEMENT => {
            parse_for_statement_node(node, parse_result);
            None
        }
        node_types::CALL_EXPRESSION
        | node_types::INDEXING_EXPRESSION
        | node_types::PARENTHESIZED_EXPRESSION
        | node_types::INFIX_EXPRESSION
        | node_types::SIMPLE_IDENTIFIER
        | node_types::NAVIGATION_EXPRESSION
        | node_types::INTERPOLATED_IDENTIFIER
        | node_types::INTERPOLATION_EXPRESSION => {
            parse_reference_expression_node(node, parse_result);
            None
        }
        _ => None,
    }
}

/// Build FQN and node indices by traversing the AST
/// This function handles the core logic of building FQNs for all nodes in the AST
pub(in crate::kotlin) fn parse_ast_information(ast: &AstRootNode) -> AstParseResult {
    // a map of ranges to nodes with their fqns
    let definitions = Vec::with_capacity(128);
    let imports = Vec::with_capacity(32);
    let symbol_table = KotlinSymbolTable::new();
    let references = Vec::new();
    let visited_nodes = HashSet::new();

    let mut parse_result = AstParseResult {
        definitions,
        imports,
        symbol_table,
        references,
        visited_nodes,
    };

    // a stack of fqn parts for the current scope
    let mut current_scope: ScopeStack = smallvec![];

    if let Some(package_declaration) = get_child_by_kind(&ast.root(), node_types::PACKAGE) {
        if let Some(package_name) = get_child_by_kind(&package_declaration, node_types::IDENTIFIER)
        {
            current_scope.push(KotlinFqnPart::new(
                KotlinFqnPartType::Package,
                package_name.text().to_string(),
                node_to_range(&package_name),
            ));
        }
    }

    // a stack of nodes to process and their known fqn parts
    let mut stack: Vec<Option<Node<StrDoc<SupportLang>>>> = Vec::with_capacity(128);

    stack.push(Some(ast.root()));

    while let Some(node_option) = stack.pop() {
        if let Some(node) = node_option {
            if !parse_result.visited_nodes.insert(node.node_id()) {
                continue;
            }

            let node_kind = node.kind();

            if node_kind == node_types::IMPORT_HEADER {
                if let Some(import) = extract_import_declaration(&node) {
                    parse_result
                        .symbol_table
                        .add_symbol(import_to_symbol(&import));
                    parse_result.imports.push(import);
                }
                continue;
            }

            // Ignore anything declared declared inside an anonymous function or lambda.
            if node_kind == node_types::LAMBDA_LITERAL
                || node_kind == node_types::ANONYMOUS_FUNCTION
            {
                if let Some(scope) = current_scope.last() {
                    if scope.node_type != KotlinFqnPartType::Property {
                        continue;
                    }
                }
            }

            let children: Vec<_> = node.children().collect();

            if let Some(new_scope) = parse_node(&node, &mut current_scope, &mut parse_result) {
                current_scope.push(new_scope);
                stack.push(None);
            }

            push_children_reverse(children, &mut stack);
        } else {
            // None indicates the end of a scope
            current_scope.pop();
        }
    }

    parse_result
}

/// Helper function to add children to stack in reverse order
fn push_children_reverse<'a>(
    children: Vec<Node<'a, StrDoc<SupportLang>>>,
    stack: &mut Vec<Option<Node<'a, StrDoc<SupportLang>>>>,
) {
    for child in children.into_iter().rev() {
        stack.push(Some(child));
    }
}

/// Find FQN for a node by looking up its range in the FQN map
pub fn find_kotlin_fqn_for_node<'a>(
    range: Range,
    node_fqn_map: &KotlinNodeFqnMap<'a>,
) -> Option<KotlinFqn> {
    node_fqn_map.get(&range).map(|(_, fqn)| fqn.clone())
}

/// Convert a Kotlin FQN to its string representation
/// The parts are joined by '.' to form the full FQN string
pub fn kotlin_fqn_to_string(fqn: &KotlinFqn) -> String {
    fqn.iter()
        .map(|part| part.node_name.clone())
        .collect::<Vec<_>>()
        .join(".")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        kotlin::types::{KotlinDefinitions, KotlinImportType, KotlinImports},
        parser::{GenericParser, LanguageParser, SupportedLanguage},
    };

    #[test]
    fn test_kotlin_code_outside_a_package() {
        let kotlin_code = r#"
        class MyClass {
            val myProperty = 1;

            fun myMethod() {
                println("Hello, World!")
            }
        }

        fun main() {
            MyClass().myMethod()
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 4);

        validate_definition_exists(
            &definitions,
            "MyClass",
            "MyClass",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &definitions,
            "myProperty",
            "MyClass.myProperty",
            KotlinDefinitionType::Property,
        );
        validate_definition_exists(
            &definitions,
            "myMethod",
            "MyClass.myMethod",
            KotlinDefinitionType::Function,
        );
        validate_definition_exists(&definitions, "main", "main", KotlinDefinitionType::Function);
    }

    #[test]
    fn test_kotlin_code_in_a_package_are_included_in_definitions() {
        let kotlin_code = r#"
        package com.example.test;

        const val MY_CONSTANT = 1;
        val myFileProperty = 2;

        class MyClass(
            val myConstructorProperty1: Int = 1,
            val myConstructorProperty2: Int
        ) {
            val myProperty = 1;

            fun myMethod() {
                println("Hello, World!")
            }
        }

        fun main() {
            MyClass().myMethod()
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 9);

        validate_definition_exists(
            &definitions,
            "MyClass",
            "com.example.test.MyClass",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &definitions,
            "<init>",
            "com.example.test.MyClass.<init>",
            KotlinDefinitionType::Constructor,
        );
        validate_definition_exists(
            &definitions,
            "myConstructorProperty1",
            "com.example.test.MyClass.myConstructorProperty1",
            KotlinDefinitionType::Property,
        );
        validate_definition_exists(
            &definitions,
            "myConstructorProperty2",
            "com.example.test.MyClass.myConstructorProperty2",
            KotlinDefinitionType::Property,
        );
        validate_definition_exists(
            &definitions,
            "myProperty",
            "com.example.test.MyClass.myProperty",
            KotlinDefinitionType::Property,
        );
        validate_definition_exists(
            &definitions,
            "myMethod",
            "com.example.test.MyClass.myMethod",
            KotlinDefinitionType::Function,
        );
        validate_definition_exists(
            &definitions,
            "main",
            "com.example.test.main",
            KotlinDefinitionType::Function,
        );
        validate_definition_exists(
            &definitions,
            "MY_CONSTANT",
            "com.example.test.MY_CONSTANT",
            KotlinDefinitionType::Property,
        );
        validate_definition_exists(
            &definitions,
            "myFileProperty",
            "com.example.test.myFileProperty",
            KotlinDefinitionType::Property,
        );
    }

    #[test]
    fn test_includes_declarations_inside_functions_are_included_in_definitions() {
        let kotlin_code = r#"
        fun main() {
            val myProperty = 1;

            fun myMethod() {
                val myMethodProperty = 1;
            }

            class MyClass {
                val myClassProperty = 1;
            }

            println(myProperty)
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 4);

        validate_definition_exists(&definitions, "main", "main", KotlinDefinitionType::Function);
        validate_definition_exists(
            &definitions,
            "myMethod",
            "main.myMethod",
            KotlinDefinitionType::Function,
        );
        validate_definition_exists(
            &definitions,
            "MyClass",
            "main.MyClass",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &definitions,
            "myClassProperty",
            "main.MyClass.myClassProperty",
            KotlinDefinitionType::Property,
        );
    }

    #[test]
    fn test_nested_classes_are_included_in_definitions() {
        let kotlin_code = r#"
        class MyClass {
            class MyNestedClass {
                fun myMethod() {
                    println("Hello, World!")
                }
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 3);

        validate_definition_exists(
            &definitions,
            "MyClass",
            "MyClass",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &definitions,
            "MyNestedClass",
            "MyClass.MyNestedClass",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &definitions,
            "myMethod",
            "MyClass.MyNestedClass.myMethod",
            KotlinDefinitionType::Function,
        );
    }

    #[test]
    fn test_companion_objects_are_included_in_definitions() {
        let kotlin_code = r#"
        class MyClass {
            companion object {
                fun myMethod() {
                    println("Hello, World!")
                }
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 3);

        validate_definition_exists(
            &definitions,
            "MyClass",
            "MyClass",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &definitions,
            "Companion",
            "MyClass.Companion",
            KotlinDefinitionType::CompanionObject,
        );
        validate_definition_exists(
            &definitions,
            "myMethod",
            "MyClass.Companion.myMethod",
            KotlinDefinitionType::Function,
        );
    }

    #[test]
    fn test_operator_functions_are_included_in_definitions() {
        let kotlin_code = r#"
        class MyClass {
            operator fun plus(other: MyClass) = MyClass()
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 2);

        validate_definition_exists(
            &definitions,
            "MyClass",
            "MyClass",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &definitions,
            "plus",
            "MyClass.plus",
            KotlinDefinitionType::Function,
        );
    }

    #[test]
    fn test_function_overloading_have_the_same_definitions() {
        let kotlin_code = r#"
        class MyClass {
            fun myMethod(a: Int) = 1
            fun myMethod(a: String) = 2
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 3);

        validate_definition_exists(
            &definitions,
            "MyClass",
            "MyClass",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &definitions,
            "myMethod",
            "MyClass.myMethod",
            KotlinDefinitionType::Function,
        );
    }

    #[test]
    fn test_secondary_constructors_are_included_in_definitions() {
        let kotlin_code = r#"
        class MyClass {
            constructor(a: Int) = This()
            constructor(a: String) = This()
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 3);

        validate_definition_exists(
            &definitions,
            "MyClass",
            "MyClass",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &definitions,
            "<init>",
            "MyClass.<init>",
            KotlinDefinitionType::Constructor,
        );
    }

    #[test]
    fn test_handles_class_with_modifiers() {
        let kotlin_code = r#"
        data class MyClass(
            val myProperty: Int
        )
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 3);

        validate_definition_exists(
            &definitions,
            "MyClass",
            "MyClass",
            KotlinDefinitionType::DataClass,
        );
        validate_definition_exists(
            &definitions,
            "myProperty",
            "MyClass.myProperty",
            KotlinDefinitionType::Property,
        );
        validate_definition_exists(
            &definitions,
            "<init>",
            "MyClass.<init>",
            KotlinDefinitionType::Constructor,
        );
    }

    #[test]
    fn test_interface_definitions_are_included_in_definitions() {
        let kotlin_code = r#"
        interface Repository<T> {
            fun findById(id: String): T
            fun save(entity: T): T
        }

        class UserRepository : Repository<User> {
            override fun findById(id: String): User {
                return User(id)
            }

            override fun save(entity: User): User {
                return entity
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 6);

        validate_definition_exists(
            &definitions,
            "Repository",
            "Repository",
            KotlinDefinitionType::Interface,
        );
        validate_definition_exists(
            &definitions,
            "findById",
            "Repository.findById",
            KotlinDefinitionType::Function,
        );
        validate_definition_exists(
            &definitions,
            "save",
            "Repository.save",
            KotlinDefinitionType::Function,
        );
        validate_definition_exists(
            &definitions,
            "UserRepository",
            "UserRepository",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &definitions,
            "findById",
            "UserRepository.findById",
            KotlinDefinitionType::Function,
        );
        validate_definition_exists(
            &definitions,
            "save",
            "UserRepository.save",
            KotlinDefinitionType::Function,
        );
    }

    #[test]
    fn object_declarations_are_included_in_definitions() {
        let kotlin_code = r#"
        object MyObject {
            fun myMethod() {
                println("Hello, World!")
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 2);

        validate_definition_exists(
            &definitions,
            "MyObject",
            "MyObject",
            KotlinDefinitionType::Object,
        );
        validate_definition_exists(
            &definitions,
            "myMethod",
            "MyObject.myMethod",
            KotlinDefinitionType::Function,
        );
    }

    #[test]
    fn annotation_classes_are_included_in_definitions() {
        let kotlin_code = r#"
        @Target(AnnotationTarget.CLASS)
        annotation class MyAnnotation(
            val myProperty: Int
        )

        @MyAnnotation(1)
        class MyClass {
            fun myMethod() {
                println("Hello, World!")
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 5);

        validate_definition_exists(
            &definitions,
            "MyAnnotation",
            "MyAnnotation",
            KotlinDefinitionType::AnnotationClass,
        );
        validate_definition_exists(
            &definitions,
            "myProperty",
            "MyAnnotation.myProperty",
            KotlinDefinitionType::Property,
        );
        validate_definition_exists(
            &definitions,
            "<init>",
            "MyAnnotation.<init>",
            KotlinDefinitionType::Constructor,
        );
        validate_definition_exists(
            &definitions,
            "MyClass",
            "MyClass",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &definitions,
            "myMethod",
            "MyClass.myMethod",
            KotlinDefinitionType::Function,
        );
    }

    #[test]
    fn enum_entries_are_included_in_fqn() {
        let kotlin_code = r#"
        enum class MyEnum(val myProperty: Int) {
            ENTRY1(1),
            ENTRY2(2)
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 5);

        validate_definition_exists(&definitions, "MyEnum", "MyEnum", KotlinDefinitionType::Enum);
        validate_definition_exists(
            &definitions,
            "<init>",
            "MyEnum.<init>",
            KotlinDefinitionType::Constructor,
        );
        validate_definition_exists(
            &definitions,
            "myProperty",
            "MyEnum.myProperty",
            KotlinDefinitionType::Property,
        );
        validate_definition_exists(
            &definitions,
            "ENTRY1",
            "MyEnum.ENTRY1",
            KotlinDefinitionType::EnumEntry,
        );
        validate_definition_exists(
            &definitions,
            "ENTRY2",
            "MyEnum.ENTRY2",
            KotlinDefinitionType::EnumEntry,
        );
    }

    #[test]
    fn extension_properties_are_included_in_fqn() {
        let kotlin_code = r#"
        val String.count: Int
            get() = length
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 1);

        validate_definition_exists(
            &definitions,
            "count",
            "count",
            KotlinDefinitionType::Property,
        );
    }

    #[test]
    fn extension_methods_are_included_in_definitions() {
        let kotlin_code = r#"
        fun String.capitalizeFirst(): String {
            return this.replaceFirstChar { it.uppercase() }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 1);

        validate_definition_exists(
            &definitions,
            "capitalizeFirst",
            "capitalizeFirst",
            KotlinDefinitionType::Function,
        );
    }

    #[test]
    fn test_lambda_declarations_are_included_in_definitions() {
        let kotlin_code = r#"
        val declaredLambda = { a, b -> 
            val result = a + b
            println(result)
        }
        val referencedLambda = ::println
        val anonymousFunction = fun (a: Int) { println(a) }

        data class LambdaAsClassParameter(
            val anonymousClassFunction: Int = {}
        )
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 6);

        validate_definition_exists(
            &definitions,
            "declaredLambda",
            "declaredLambda",
            KotlinDefinitionType::Lambda,
        );
        validate_definition_exists(
            &definitions,
            "referencedLambda",
            "referencedLambda",
            KotlinDefinitionType::Lambda,
        );
        validate_definition_exists(
            &definitions,
            "anonymousFunction",
            "anonymousFunction",
            KotlinDefinitionType::Lambda,
        );
        validate_definition_exists(
            &definitions,
            "LambdaAsClassParameter",
            "LambdaAsClassParameter",
            KotlinDefinitionType::DataClass,
        );
        validate_definition_exists(
            &definitions,
            "<init>",
            "LambdaAsClassParameter.<init>",
            KotlinDefinitionType::Constructor,
        );
        validate_definition_exists(
            &definitions,
            "anonymousClassFunction",
            "LambdaAsClassParameter.anonymousClassFunction",
            KotlinDefinitionType::Lambda,
        );
    }

    #[test]
    fn test_value_classes_are_included_in_definitions() {
        let kotlin_code = r#"
        @JvmInline
        value class MyValueClass(val value: Int)
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 3);

        validate_definition_exists(
            &definitions,
            "MyValueClass",
            "MyValueClass",
            KotlinDefinitionType::ValueClass,
        );

        validate_definition_exists(
            &definitions,
            "<init>",
            "MyValueClass.<init>",
            KotlinDefinitionType::Constructor,
        );

        validate_definition_exists(
            &definitions,
            "value",
            "MyValueClass.value",
            KotlinDefinitionType::Property,
        );
    }

    #[test]
    fn test_nested_functions_are_included_in_definitions() {
        let kotlin_code = r#"
        fun main() {
            fun nestedFunction() {
                println("Hello, World!")
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 2);

        validate_definition_exists(&definitions, "main", "main", KotlinDefinitionType::Function);

        validate_definition_exists(
            &definitions,
            "nestedFunction",
            "main.nestedFunction",
            KotlinDefinitionType::Function,
        );
    }

    #[test]
    fn test_ignores_uncallable_lambdas_in_definitions() {
        let kotlin_code = r#"
            r#"
            class Runner(val run: () -> Unit)

            fun main() {
                Runner(fun() {
                    class C {}
                    interface I {}
                    fun f() {}
                    val v = 1
                })

                Runner({
                    class C {}
                    interface I {}
                    fun f() {}
                    val v = 1
                })
            }

            fun foo() {
                val x = listOf(1, 2, 3).map { it * 2 }
                val y = { z: Int -> z + 1 }
                val result = y(5)
            }
            "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { definitions, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 6);

        validate_definition_exists(
            &definitions,
            "Runner",
            "Runner",
            KotlinDefinitionType::Class,
        );
        validate_definition_exists(
            &definitions,
            "<init>",
            "Runner.<init>",
            KotlinDefinitionType::Constructor,
        );
        validate_definition_exists(
            &definitions,
            "run",
            "Runner.run",
            KotlinDefinitionType::Property,
        );
        validate_definition_exists(&definitions, "main", "main", KotlinDefinitionType::Function);
        validate_definition_exists(&definitions, "foo", "foo", KotlinDefinitionType::Function);
        validate_definition_exists(&definitions, "y", "foo.y", KotlinDefinitionType::Lambda);
    }

    #[test]
    fn test_imports_are_extracted_correctly() {
        let kotlin_code = r#"
        import kotlin.io.println
        import kotlin.io.File as DiskFile
        import kotlin.mysql.*
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { imports, .. } = parse_ast_information(&parse_result.ast);

        assert_eq!(imports.len(), 3);

        validate_import_exists(
            &imports,
            "kotlin.io",
            "println",
            None,
            KotlinImportType::Import,
        );
        validate_import_exists(
            &imports,
            "kotlin.io",
            "File",
            Some("DiskFile"),
            KotlinImportType::AliasedImport,
        );
        validate_import_exists(
            &imports,
            "kotlin.mysql",
            "*",
            None,
            KotlinImportType::WildcardImport,
        );
    }

    fn validate_definition_exists(
        definitions: &KotlinDefinitions,
        name: &str,
        fqn: &str,
        expected_type: KotlinDefinitionType,
    ) {
        let definition = definitions.iter().find(|definition| {
            definition.name == name && kotlin_fqn_to_string(&definition.fqn) == fqn
        });
        assert!(
            definition.is_some(),
            "Definition with name {name} and FQN {fqn} not found"
        );

        let definition = definition.unwrap();
        let definition_type = definition.definition_type;

        assert_eq!(
            definition_type, expected_type,
            "Definition type for definition {name} does not match expected value"
        );
    }

    fn validate_import_exists(
        imports: &KotlinImports,
        path: &str,
        symbol: &str,
        alias: Option<&str>,
        expected_type: KotlinImportType,
    ) {
        let import = imports.iter().find(|import| {
            import.import_path == path
                && import.identifier.as_ref().unwrap().name == symbol
                && import.identifier.as_ref().unwrap().alias == alias.map(|a| a.to_string())
        });
        assert!(
            import.is_some(),
            "Import with path {path} and symbol {symbol} not found"
        );

        let import = import.unwrap();
        let import_type = import.import_type;
        assert_eq!(
            import_type, expected_type,
            "Import type for import {path} does not match expected value"
        );
    }

    #[test]
    fn test_dump_symbol_table() {
        let kotlin_code = r#"
        package demo

        import kotlin.io.println

        data class User(val name: String) : Disposable {
            fun getName() = name
        }

        fun main() {
            when (val u = User("n")) {
                is User -> u.getName()
                else -> return
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();

        let AstParseResult { symbol_table, .. } = parse_ast_information(&parse_result.ast);
        let dump = symbol_table.dump();
        println!("{dump}");

        assert!(!dump.is_empty());
    }
}
