use crate::fqn::{FQNPart, Fqn};
use crate::rules::MatchWithNodes;
use crate::typescript::types::TypeScriptNodeFqnMap;
use crate::typescript::types::{TypeScriptDefinitionInfo, TypeScriptDefinitionType};
use crate::typescript::typescript_ast::TypeScriptMatchKind;
use crate::utils::{Position, Range};

use rustc_hash::FxHashMap;
use std::sync::Arc;
use std::sync::LazyLock;

/// Configuration for extracting different types of definitions
#[derive(Debug)]
struct DefinitionExtractor {
    definition_type: TypeScriptDefinitionType,
    extractor: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<String>,
}

static DEFINITION_EXTRACTORS: LazyLock<Vec<DefinitionExtractor>> = LazyLock::new(|| {
    use crate::typescript::types::ts_meta_vars::*;
    vec![
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::Function,
            extractor: |env| env.get(FUNCTION_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::Class,
            extractor: |env| env.get(CLASS_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::NamedClassExpression,
            extractor: |env| env.get(CLASS_EXPR_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::Method,
            extractor: |env| env.get(METHOD_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::NamedArrowFunction,
            extractor: |env| {
                env.get(NAMED_ARROW_FUNC_DEF_NAME)
                    .map(|node| node.text.clone())
            },
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::NamedFunctionExpression,
            extractor: |env| env.get(NAMED_FUNC_EXP_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::NamedGeneratorFunctionExpression,
            extractor: |env| {
                env.get(NAMED_GENERATOR_FUNC_DEF_NAME)
                    .map(|node| node.text.clone())
            },
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::NamedCallExpression,
            extractor: |env| env.get(NAMED_CALL_EXP_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::Interface,
            extractor: |env| env.get(INTERFACE_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::Namespace,
            extractor: |env| env.get(NAMESPACE_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::Type,
            extractor: |env| env.get(TYPE_DEF_NAME).map(|node| node.text.clone()),
        },
        DefinitionExtractor {
            definition_type: TypeScriptDefinitionType::Enum,
            extractor: |env| env.get(ENUM_DEF_NAME).map(|node| node.text.clone()),
        },
    ]
});

/// Unified entry point for finding definitions with FQN computation
/// This function combines DefinitionExtractor functionality with FQN computation
/// and ensures all meta_vars are captured for each definition
pub fn find_definitions(
    matches: &[MatchWithNodes],
    js_node_fqn_map: &TypeScriptNodeFqnMap,
) -> Vec<TypeScriptDefinitionInfo> {
    let mut definitions = Vec::new();
    for match_item in matches {
        // Only process definition matches
        let match_kind = TypeScriptMatchKind::from_rule_id(&match_item.match_info.rule_id);
        if match_kind == TypeScriptMatchKind::Definition {
            // Extract definition based on the captured variables
            if let Some(def_info) = extract_definition_info(match_item, js_node_fqn_map) {
                definitions.push(def_info);
            }
        }
    }

    definitions
}

/// Create a FQN from a byte range and a NodeFqnMap (lookup)
fn from_node_fqn_map<'a>(range: Range, fqn_map: &TypeScriptNodeFqnMap<'a>) -> Option<Fqn<FQNPart>> {
    fqn_map.get(&range).map(|(_name_node, fqn_parts_arc)| Fqn {
        parts: Arc::new((*fqn_parts_arc).iter().cloned().collect()),
    })
}

/// Extract definition information that combines DefinitionExtractor with FQN computation
/// and captures all variables
fn extract_definition_info(
    match_item: &MatchWithNodes,
    js_node_fqn_map: &TypeScriptNodeFqnMap,
) -> Option<TypeScriptDefinitionInfo> {
    let env = &match_item.match_info.meta_var_map;

    // Try each extractor until we find one that matches
    for extractor in DEFINITION_EXTRACTORS.iter() {
        if let Some(name) = (extractor.extractor)(env) {
            // Try to find FQN for this definition
            let env_var_name = extractor.definition_type.as_env_var();
            let fqn = if let Some(env_node) = env.get(env_var_name) {
                let range = Range::new(
                    Position::new(env_node.range.0, env_node.range.1),
                    Position::new(env_node.range.2, env_node.range.3),
                    env_node.byte_offset,
                );
                from_node_fqn_map(range, js_node_fqn_map)
            } else {
                None
            };

            return Some(TypeScriptDefinitionInfo {
                definition_type: extractor.definition_type,
                name,
                fqn,
                match_info: match_item.match_info.clone(),
            });
        }
    }

    None
}

#[cfg(test)]
mod definition_tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::{RuleManager, run_rules};
    use crate::typescript::fqn::{build_fqn_and_node_indices, typescript_fqn_to_string};

    /// Helper function to test a definition type with a code snippet
    fn test_definition_extraction(
        code: &str,
        expected_definitions: Vec<(&str, TypeScriptDefinitionType, &str)>, // (name, type, expected_fqn)
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some("test.ts"), &rule_manager);

        let typescript_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let definitions = find_definitions(&matches, &typescript_node_fqn_map);

        println!("Found {} definitions:", definitions.len());
        for def in &definitions {
            let fqn_str = def
                .fqn
                .as_ref()
                .map(typescript_fqn_to_string)
                .unwrap_or_else(|| "None".to_string());
            println!("  {:?}: {} -> {}", def.definition_type, def.name, fqn_str);
        }

        assert_eq!(
            definitions.len(),
            expected_definitions.len(),
            "Expected {} definitions, found {}",
            expected_definitions.len(),
            definitions.len()
        );

        for (expected_name, expected_type, expected_fqn) in expected_definitions {
            let matching_def = definitions
                .iter()
                .find(|d| d.name == expected_name && d.definition_type == expected_type)
                .unwrap_or_else(|| {
                    panic!("Could not find definition: {expected_name} of type {expected_type:?}")
                });

            let actual_fqn = matching_def
                .fqn
                .as_ref()
                .unwrap_or_else(|| panic!("Expected FQN for {expected_name}, but found None"));
            let actual_fqn_str = typescript_fqn_to_string(actual_fqn);
            assert_eq!(
                actual_fqn_str, expected_fqn,
                "FQN mismatch for {expected_name}: expected '{expected_fqn}', got '{actual_fqn_str}'"
            );
        }
        println!("✅ All assertions passed for: {description}\n");
    }

    #[test]
    fn test_named_call_expression_extraction() {
        test_definition_extraction(
            "
              export const POST = withSession(async ({ session }) => {
                const [user, _] = await Promise.all([
                  prisma.user.update({
                    where: {
                      id: session.user.id,
                    },
                    data: {
                      subscribed: true,
                    },
                    select: {
                      id: true,
                      name: true,
                      email: true,
                      subscribed: true,
                    },
                  }),
                  subscribe({ email: session.user.email, name: session.user.name }),
                ]);

                return NextResponse.json(user);
              });",
            vec![(
                "POST",
                TypeScriptDefinitionType::NamedCallExpression,
                "POST",
            )],
            "Named call expression extraction",
        );
    }
}
