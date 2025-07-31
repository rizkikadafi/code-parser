use crate::typescript::types::TypeScriptDefinitionInfo;
use crate::typescript::types::TypeScriptNodeFqnMap;

pub fn find_definitions(js_node_fqn_map: &TypeScriptNodeFqnMap) -> Vec<TypeScriptDefinitionInfo> {
    let mut definitions = Vec::new();
    for (_range, (node, fqn)) in js_node_fqn_map.iter() {
        let last_fqn_part = fqn.last().unwrap();
        let definition_type = last_fqn_part.node_type;
        definitions.push(TypeScriptDefinitionInfo::new(
            definition_type,
            node.text().to_string(),
            Some(fqn.clone()),
            last_fqn_part.range,
        ));
    }

    definitions
}

#[cfg(test)]
mod definition_tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::typescript::fqn::{build_fqn_and_node_indices, typescript_fqn_to_string};
    use crate::typescript::types::TypeScriptDefinitionType;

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
        // let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        // let matches = run_rules(&parse_result.ast, Some("test.ts"), &rule_manager);

        let typescript_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let definitions = find_definitions(&typescript_node_fqn_map);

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
