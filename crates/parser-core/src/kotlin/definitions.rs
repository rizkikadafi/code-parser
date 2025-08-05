use crate::kotlin::types::{
    KotlinDefinitionInfo, KotlinDefinitionType, KotlinFqnPartType, KotlinNodeFqnMap,
};

impl KotlinDefinitionType {
    fn from_fqn_part_type(fqn_part_type: &KotlinFqnPartType) -> Option<Self> {
        match fqn_part_type {
            KotlinFqnPartType::Class => Some(Self::Class),
            KotlinFqnPartType::DataClass => Some(Self::DataClass),
            KotlinFqnPartType::ValueClass => Some(Self::ValueClass),
            KotlinFqnPartType::Interface => Some(Self::Interface),
            KotlinFqnPartType::Enum => Some(Self::Enum),
            KotlinFqnPartType::Object => Some(Self::Object),
            KotlinFqnPartType::Function => Some(Self::Function),
            KotlinFqnPartType::Constructor => Some(Self::Constructor),
            KotlinFqnPartType::Property => Some(Self::Property),
            KotlinFqnPartType::Lambda => Some(Self::Lambda),
            KotlinFqnPartType::EnumEntry => Some(Self::EnumEntry),
            KotlinFqnPartType::CompanionObject => Some(Self::CompanionObject),
            KotlinFqnPartType::AnnotationClass => Some(Self::AnnotationClass),
            KotlinFqnPartType::Package => None,
        }
    }
}

pub fn find_definitions(fqn_map: &KotlinNodeFqnMap) -> Vec<KotlinDefinitionInfo> {
    let mut definitions = Vec::new();

    for (_range, (_node, fqn)) in fqn_map.iter() {
        if let Some(last_fqn_part) = fqn.last() {
            if let Some(definition_type) =
                KotlinDefinitionType::from_fqn_part_type(&last_fqn_part.node_type)
            {
                definitions.push(KotlinDefinitionInfo::new(
                    definition_type,
                    last_fqn_part.node_name.clone(),
                    fqn.clone(),
                    last_fqn_part.range,
                ));
            }
        }
    }
    definitions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kotlin::fqn::{build_fqn_and_node_indices, kotlin_fqn_to_string};
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};

    /// Helper function to test a definition type with a code snippet
    fn test_definition_extraction(
        code: &str,
        expected_definitions: Vec<(&str, KotlinDefinitionType, &str)>, // (name, type, expected_fqn)
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(code, Some("test.kt")).unwrap();

        let kotlin_node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);

        // print keys
        for key in kotlin_node_fqn_map.keys() {
            println!("Kotlin node FQN map key: {key:?}");
        }

        let definitions = find_definitions(&kotlin_node_fqn_map);

        // print definitions
        for def in &definitions {
            println!("Definition: {:?}", def.name);
        }

        println!("Found {} definitions:", definitions.len());
        for def in &definitions {
            let fqn_str = kotlin_fqn_to_string(&def.fqn);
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
                "Could not find definition: {expected_name} of type {expected_type:?}"
            );

            matching_defs
                .iter()
                .find(|d| {
                    let actual_fqn = &d.fqn;
                    let actual_fqn_str = kotlin_fqn_to_string(actual_fqn);
                    actual_fqn_str == expected_fqn
                })
                .unwrap_or_else(|| {
                    panic!(
                        "Found definition {expected_name} of type {expected_type:?} but with different FQN than expected '{expected_fqn}'"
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
                    KotlinDefinitionType::DataClass,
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
                ("Repository", KotlinDefinitionType::Interface, "Repository"),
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
                (
                    "MyAnnotation",
                    KotlinDefinitionType::AnnotationClass,
                    "MyAnnotation",
                ),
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
                ("MyEnum", KotlinDefinitionType::Enum, "MyEnum"),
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

    #[test]
    fn test_kotlin_code_with_nested_functions() {
        test_definition_extraction(
            r#"
            fun main() {
                val myProperty = 1

                fun myMethod() {
                    val myMethodProperty = 1
                }

                class MyClass {
                    val myClassProperty = 1
                }

                println(myProperty)
            }
            "#,
            vec![
                ("main", KotlinDefinitionType::Function, "main"),
                ("myMethod", KotlinDefinitionType::Function, "main.myMethod"),
                ("MyClass", KotlinDefinitionType::Class, "main.MyClass"),
                (
                    "myClassProperty",
                    KotlinDefinitionType::Property,
                    "main.MyClass.myClassProperty",
                ),
            ],
            "Nested functions",
        );
    }

    #[test]
    fn test_kotlin_code_with_lambda_declarations() {
        test_definition_extraction(
            r#"
             val declaredLambda = { a, b -> 
                val result = a + b
                println(result)
            }
            val referencedLambda = ::println
            val anonymousFunction = fun (a: Int) { println(a) }

            data class LambdaAsClassParameter(
                val anonymousClassFunction: Int = {}
            )
            "#,
            vec![
                (
                    "declaredLambda",
                    KotlinDefinitionType::Lambda,
                    "declaredLambda",
                ),
                (
                    "referencedLambda",
                    KotlinDefinitionType::Lambda,
                    "referencedLambda",
                ),
                (
                    "anonymousFunction",
                    KotlinDefinitionType::Lambda,
                    "anonymousFunction",
                ),
                (
                    "LambdaAsClassParameter",
                    KotlinDefinitionType::DataClass,
                    "LambdaAsClassParameter",
                ),
                (
                    "<init>",
                    KotlinDefinitionType::Constructor,
                    "LambdaAsClassParameter.<init>",
                ),
                (
                    "anonymousClassFunction",
                    KotlinDefinitionType::Lambda,
                    "LambdaAsClassParameter.anonymousClassFunction",
                ),
            ],
            "Lambda declarations",
        );
    }

    #[test]
    fn test_kotlin_code_with_value_class() {
        test_definition_extraction(
            r#"
            @JvmInline
            value class UserId(val id: String)
            "#,
            vec![
                ("UserId", KotlinDefinitionType::ValueClass, "UserId"),
                ("id", KotlinDefinitionType::Property, "UserId.id"),
                ("<init>", KotlinDefinitionType::Constructor, "UserId.<init>"),
            ],
            "Value class with property",
        );
    }

    #[test]
    fn test_ignores_uncallable_lambdas() {
        test_definition_extraction(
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
            "#,
            vec![
                ("Runner", KotlinDefinitionType::Class, "Runner"),
                ("<init>", KotlinDefinitionType::Constructor, "Runner.<init>"),
                ("run", KotlinDefinitionType::Property, "Runner.run"),
                ("main", KotlinDefinitionType::Function, "main"),
                ("foo", KotlinDefinitionType::Function, "foo"),
                ("y", KotlinDefinitionType::Lambda, "foo.y"),
            ],
            "Ignores lambdas that can't be referenced (e.g., map { ... })",
        );
    }
}
