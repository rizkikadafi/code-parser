use crate::definitions::{DefinitionInfo, DefinitionTypeInfo};
use crate::kotlin::fqn::{find_kotlin_fqn_for_node, KotlinFqn, KotlinNodeFqnMap};
use crate::kotlin::kotlin_ast::KotlinMatchKind;
use crate::rules::MatchWithNodes;
use crate::utils::{Position, Range};
use rustc_hash::FxHashMap;
use std::collections::HashMap;

/// Type-safe constants for capture variable names used in Kotlin rule definitions
pub mod meta_vars {
    pub const CLASS_DEF_NAME: &str = "CLASS_DEF_NAME";
    pub const FUNCTION_DEF_NAME: &str = "FUNCTION_DEF_NAME";
    pub const PROPERTY_DEF_NAME: &str = "PROPERTY_DEF_NAME";
    pub const COMPANION_OBJECT_DEF: &str = "COMPANION_OBJECT_DEF";
    pub const CONSTRUCTOR_DEF: &str = "CONSTRUCTOR_DEF";
    pub const PACKAGE_NAME: &str = "PACKAGE_NAME";
    pub const OBJECT_DEF_NAME: &str = "OBJECT_DEF_NAME";
    pub const ENUM_ENTRY_DEF_NAME: &str = "ENUM_ENTRY_DEF_NAME";
}

/// Configuration for extracting different types of definitions
/// Each extractor is configured with a specific definition type and extraction function
#[derive(Debug)]
struct DefinitionExtractor {
    /// The type of definition this extractor handles
    definition_type: KotlinDefinitionType,
    /// Function that extracts the definition name from captured meta variables
    extractor: fn(&FxHashMap<String, crate::rules::MetaVarNode>) -> Option<String>,
    /// List of meta_vars this extractor captures
    meta_vars: Vec<&'static str>,
}

/// Represents a Kotlin definition found in the code
/// This is now a type alias using the generic DefinitionInfo with Kotlin-specific types
pub type KotlinDefinitionInfo = DefinitionInfo<KotlinDefinitionType, KotlinFqn>;

/// Types of definitions that can be found in Kotlin code
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum KotlinDefinitionType {
    Package,
    Class,
    Function,
    Property,
    CompanionObject,
    Constructor,
    Object,
    EnumEntry,
}

impl DefinitionTypeInfo for KotlinDefinitionType {
    /// Convert KotlinDefinitionType to its string representation
    fn as_str(&self) -> &str {
        match self {
            KotlinDefinitionType::Package => "Package",
            KotlinDefinitionType::Class => "Class",
            KotlinDefinitionType::Function => "Function",
            KotlinDefinitionType::Property => "Property",
            KotlinDefinitionType::CompanionObject => "CompanionObject",
            KotlinDefinitionType::Constructor => "Constructor",
            KotlinDefinitionType::Object => "Object",
            KotlinDefinitionType::EnumEntry => "EnumEntry",
        }
    }
}

/// Unified entry point for finding definitions with FQN computation
/// This function combines DefinitionExtractor functionality with FQN computation
/// and ensures all meta_vars are captured for each definition
pub fn find_definitions(
    matches: &[MatchWithNodes],
    kotlin_node_fqn_map: &KotlinNodeFqnMap,
) -> Vec<KotlinDefinitionInfo> {
    let mut definitions = Vec::new();

    for match_item in matches {
        // Only process definition matches
        if KotlinMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != KotlinMatchKind::Definition
        {
            continue;
        }

        // Extract definition based on the captured variables
        if let Some(def_info) = extract_definition_info(match_item, kotlin_node_fqn_map) {
            definitions.push(def_info);
        }
    }

    definitions
}

/// Create the definition extractors configuration with enhanced meta_var tracking
/// Each extractor is configured to handle a specific type of Kotlin definition
fn create_definition_extractors() -> Vec<DefinitionExtractor> {
    use meta_vars::*;

    vec![
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::Package,
            extractor: |env| env.get(PACKAGE_NAME).map(|node| node.text.clone()),
            meta_vars: vec![PACKAGE_NAME],
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::Class,
            extractor: |env| env.get(CLASS_DEF_NAME).map(|node| node.text.clone()),
            meta_vars: vec![CLASS_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::Function,
            extractor: |env| env.get(FUNCTION_DEF_NAME).map(|node| node.text.clone()),
            meta_vars: vec![FUNCTION_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::Property,
            extractor: |env| env.get(PROPERTY_DEF_NAME).map(|node| node.text.clone()),
            meta_vars: vec![PROPERTY_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::CompanionObject,
            extractor: |env| {
                if env.get(COMPANION_OBJECT_DEF).is_some() {
                    Some("Companion".to_string())
                } else {
                    None
                }
            },
            meta_vars: vec![COMPANION_OBJECT_DEF],
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::Constructor,
            extractor: |env| {
                if env.get(CONSTRUCTOR_DEF).is_some() {
                    Some("<init>".to_string())
                } else {
                    None
                }
            },
            meta_vars: vec![CONSTRUCTOR_DEF],
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::Object,
            extractor: |env| env.get(OBJECT_DEF_NAME).map(|node| node.text.clone()),
            meta_vars: vec![OBJECT_DEF_NAME],
        },
        DefinitionExtractor {
            definition_type: KotlinDefinitionType::EnumEntry,
            extractor: |env| env.get(ENUM_ENTRY_DEF_NAME).map(|node| node.text.clone()),
            meta_vars: vec![ENUM_ENTRY_DEF_NAME],
        },
    ]
}

/// Extract definition information that combines DefinitionExtractor with FQN computation
/// and captures all variables. This function handles the core logic of extracting
/// definition information from AST matches.
fn extract_definition_info(
    match_item: &MatchWithNodes,
    kotlin_node_fqn_map: &KotlinNodeFqnMap,
) -> Option<KotlinDefinitionInfo> {
    let env = &match_item.match_info.meta_var_map;

    // Try each extractor until we find one that matches
    for extractor in create_definition_extractors() {
        if let Some(name) = (extractor.extractor)(env) {
            // Capture all variables for this definition type
            let mut captured_meta_var = HashMap::new();

            // Capture the primary meta_vars for this extractor
            for meta_var in &extractor.meta_vars {
                if let Some(env_node) = env.get(*meta_var) {
                    captured_meta_var.insert(meta_var.to_string(), env_node.text.clone());
                }
            }

            // Capture any additional meta_vars that might be present
            for (key, env_node) in env {
                if !captured_meta_var.contains_key(key) {
                    captured_meta_var.insert(key.clone(), env_node.text.clone());
                }
            }

            // Try to find FQN for this definition
            let fqn = find_fqn_for_definition(&extractor.definition_type, env, kotlin_node_fqn_map);

            return Some(KotlinDefinitionInfo::new(
                extractor.definition_type,
                name,
                fqn,
                match_item.match_info.clone(),
            ));
        }
    }

    None
}

/// Find FQN for a definition by looking up its name node in the Kotlin FQN map
/// Returns the Kotlin FQN with metadata directly
fn find_fqn_for_definition(
    def_type: &KotlinDefinitionType,
    env: &FxHashMap<String, crate::rules::MetaVarNode>,
    kotlin_node_fqn_map: &KotlinNodeFqnMap,
) -> Option<KotlinFqn> {
    // Try to find the capture variable for this definition type
    let meta_var_name = match def_type {
        KotlinDefinitionType::Package => meta_vars::PACKAGE_NAME,
        KotlinDefinitionType::Class => meta_vars::CLASS_DEF_NAME,
        KotlinDefinitionType::Function => meta_vars::FUNCTION_DEF_NAME,
        KotlinDefinitionType::Property => meta_vars::PROPERTY_DEF_NAME,
        KotlinDefinitionType::CompanionObject => meta_vars::COMPANION_OBJECT_DEF,
        KotlinDefinitionType::Constructor => meta_vars::CONSTRUCTOR_DEF,
        KotlinDefinitionType::Object => meta_vars::OBJECT_DEF_NAME,
        KotlinDefinitionType::EnumEntry => meta_vars::ENUM_ENTRY_DEF_NAME,
    };

    // Get the environment node for this definition
    if let Some(env_node) = env.get(meta_var_name) {
        // Convert env_node range information to Range struct
        let range = Range::new(
            Position::new(env_node.range.0, env_node.range.1),
            Position::new(env_node.range.2, env_node.range.3),
            env_node.byte_offset,
        );

        // Look up the Kotlin FQN with metadata
        return find_kotlin_fqn_for_node(range, kotlin_node_fqn_map);
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kotlin::fqn::{build_fqn_and_node_indices, kotlin_fqn_to_string};
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::rules::{run_rules, RuleManager};

    /// Helper function to test a definition type with a code snippet
    fn test_definition_extraction(
        code: &str,
        expected_definitions: Vec<(&str, KotlinDefinitionType, &str)>, // (name, type, expected_fqn)
        description: &str,
    ) {
        println!("\n=== Testing: {} ===", description);
        println!("Code snippet:\n{}", code);

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(code, Some("test.kt")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Kotlin);
        let matches = run_rules(&parse_result.ast, Some("test.kt"), &rule_manager);

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        // print keys
        for key in kotlin_node_fqn_map.keys() {
            println!("Kotlin node FQN map key: {:?}", key);
        }

        let definitions = find_definitions(&matches, &kotlin_node_fqn_map);

        // print definitions
        for def in &definitions {
            println!("Definition: {:?}", def.match_info.matched);
        }

        println!("Found {} definitions:", definitions.len());
        for def in &definitions {
            let fqn_str = def
                .fqn
                .as_ref()
                .map(kotlin_fqn_to_string)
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
            let matching_defs: Vec<_> = definitions
                .iter()
                .filter(|d| d.name == expected_name && d.definition_type == expected_type)
                .collect();

            assert!(
                !matching_defs.is_empty(),
                "Could not find definition: {} of type {:?}",
                expected_name,
                expected_type
            );

            matching_defs
                .iter()
                .find(|d| {
                    let actual_fqn = d.fqn.as_ref().unwrap_or_else(|| {
                        panic!("Expected FQN for {}, but found None", expected_name)
                    });
                    let actual_fqn_str = kotlin_fqn_to_string(actual_fqn);
                    actual_fqn_str == expected_fqn
                })
                .unwrap_or_else(|| {
                    panic!(
                        "Found definition {} of type {:?} but with different FQN than expected '{}'",
                        expected_name, expected_type, expected_fqn
                    )
                });
        }
    }

    #[test]
    fn test_kotlin_code_with_package_definitions() {
        test_definition_extraction(
            r#"
            package com.example.test

            const val MY_CONSTANT = 1

            class MyClass {
                val myProperty = 1
            }
            "#,
            vec![
                (
                    "com.example.test",
                    KotlinDefinitionType::Package,
                    "com.example.test",
                ),
                (
                    "MyClass",
                    KotlinDefinitionType::Class,
                    "com.example.test.MyClass",
                ),
                (
                    "MY_CONSTANT",
                    KotlinDefinitionType::Property,
                    "com.example.test.MY_CONSTANT",
                ),
                (
                    "myProperty",
                    KotlinDefinitionType::Property,
                    "com.example.test.MyClass.myProperty",
                ),
            ],
            "Package with class and property",
        );
    }

    #[test]
    fn test_kotlin_code_with_class_definitions() {
        test_definition_extraction(
            r#"
            class MyClass(
                val myConstructorParameter: Int
            ) {
                val myProperty = 1

                fun myMethod() {
                    println("Hello, World!")
                }
            }
            "#,
            vec![
                ("MyClass", KotlinDefinitionType::Class, "MyClass"),
                (
                    "<init>",
                    KotlinDefinitionType::Constructor,
                    "MyClass.<init>",
                ),
                (
                    "myConstructorParameter",
                    KotlinDefinitionType::Property,
                    "MyClass.myConstructorParameter",
                ),
                (
                    "myProperty",
                    KotlinDefinitionType::Property,
                    "MyClass.myProperty",
                ),
                (
                    "myMethod",
                    KotlinDefinitionType::Function,
                    "MyClass.myMethod",
                ),
            ],
            "Basic class with property and method",
        );
    }

    #[test]
    fn test_kotlin_code_with_companion_object() {
        test_definition_extraction(
            r#"
            class MyClass {
                companion object {
                    val myProperty = 1

                    fun myMethod() {
                        println("Hello, World!")
                    }
                }
            }
            "#,
            vec![
                ("MyClass", KotlinDefinitionType::Class, "MyClass"),
                (
                    "Companion",
                    KotlinDefinitionType::CompanionObject,
                    "MyClass.Companion",
                ),
                (
                    "myProperty",
                    KotlinDefinitionType::Property,
                    "MyClass.Companion.myProperty",
                ),
                (
                    "myMethod",
                    KotlinDefinitionType::Function,
                    "MyClass.Companion.myMethod",
                ),
            ],
            "Class with companion object",
        );
    }

    #[test]
    fn test_kotlin_code_with_constructor() {
        test_definition_extraction(
            r#"
            open class MyClass {
                constructor(a: Int) {
                    println("Constructor with Int")
                }

                constructor(a: String) {
                    println("Constructor with String")
                }
            }
            "#,
            vec![
                ("MyClass", KotlinDefinitionType::Class, "MyClass"),
                (
                    "<init>",
                    KotlinDefinitionType::Constructor,
                    "MyClass.<init>",
                ),
                (
                    "<init>",
                    KotlinDefinitionType::Constructor,
                    "MyClass.<init>",
                ),
            ],
            "Class with multiple constructors",
        );
    }

    #[test]
    fn test_kotlin_code_with_nested_classes() {
        test_definition_extraction(
            r#"
            class OuterClass {
                data class InnerClass {
                    val myProperty = 1

                    fun innerMethod() {
                        println("Inner method")
                    }
                }
            }
            "#,
            vec![
                ("OuterClass", KotlinDefinitionType::Class, "OuterClass"),
                (
                    "InnerClass",
                    KotlinDefinitionType::Class,
                    "OuterClass.InnerClass",
                ),
                (
                    "myProperty",
                    KotlinDefinitionType::Property,
                    "OuterClass.InnerClass.myProperty",
                ),
                (
                    "innerMethod",
                    KotlinDefinitionType::Function,
                    "OuterClass.InnerClass.innerMethod",
                ),
            ],
            "Nested classes",
        );
    }

    #[test]
    fn test_kotlin_code_with_extension_functions() {
        test_definition_extraction(
            r#"
            fun String.display(): String {
                return "[$this]"
            }
            "#,
            vec![("display", KotlinDefinitionType::Function, "display")],
            "Extension functions",
        );
    }

    #[test]
    fn test_kotlin_code_with_interface_definitions() {
        test_definition_extraction(
            r#"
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
            "#,
            vec![
                ("Repository", KotlinDefinitionType::Class, "Repository"),
                (
                    "findById",
                    KotlinDefinitionType::Function,
                    "Repository.findById",
                ),
                ("save", KotlinDefinitionType::Function, "Repository.save"),
                (
                    "UserRepository",
                    KotlinDefinitionType::Class,
                    "UserRepository",
                ),
                (
                    "findById",
                    KotlinDefinitionType::Function,
                    "UserRepository.findById",
                ),
                (
                    "save",
                    KotlinDefinitionType::Function,
                    "UserRepository.save",
                ),
            ],
            "Interface with implementation",
        );
    }

    #[test]
    fn test_kotlin_code_with_object_declarations() {
        test_definition_extraction(
            r#"
            object MyObject {
                fun myMethod() {
                    println("Hello, World!")
                }
            }
            "#,
            vec![
                ("MyObject", KotlinDefinitionType::Object, "MyObject"),
                (
                    "myMethod",
                    KotlinDefinitionType::Function,
                    "MyObject.myMethod",
                ),
            ],
            "Object declaration",
        );
    }

    #[test]
    fn test_kotlin_code_with_annotation_classes() {
        test_definition_extraction(
            r#"
            annotation class MyAnnotation(
                val myProperty: Int
            )

            @MyAnnotation(1)
            class MyClass {
                fun myMethod() {
                    println("Hello, World!")
                }
            }
            "#,
            vec![
                ("MyAnnotation", KotlinDefinitionType::Class, "MyAnnotation"),
                (
                    "<init>",
                    KotlinDefinitionType::Constructor,
                    "MyAnnotation.<init>",
                ),
                (
                    "myProperty",
                    KotlinDefinitionType::Property,
                    "MyAnnotation.myProperty",
                ),
                ("MyClass", KotlinDefinitionType::Class, "MyClass"),
                (
                    "myMethod",
                    KotlinDefinitionType::Function,
                    "MyClass.myMethod",
                ),
            ],
            "Annotation class",
        );
    }

    #[test]
    fn test_kotlin_code_with_enum_entries() {
        test_definition_extraction(
            r#"
            enum class MyEnum(val myProperty: Int) {
                ENTRY1(1),
                ENTRY2(2)
            }
            "#,
            vec![
                ("MyEnum", KotlinDefinitionType::Class, "MyEnum"),
                ("<init>", KotlinDefinitionType::Constructor, "MyEnum.<init>"),
                (
                    "myProperty",
                    KotlinDefinitionType::Property,
                    "MyEnum.myProperty",
                ),
                ("ENTRY1", KotlinDefinitionType::EnumEntry, "MyEnum.ENTRY1"),
                ("ENTRY2", KotlinDefinitionType::EnumEntry, "MyEnum.ENTRY2"),
            ],
            "Enum class with entries",
        );
    }

    #[test]
    fn test_kotlin_code_with_extension_property() {
        test_definition_extraction(
            r#"
            val String.count: Int
                get() = length
            "#,
            vec![("count", KotlinDefinitionType::Property, "count")],
            "Extension property extraction",
        );
    }
}
