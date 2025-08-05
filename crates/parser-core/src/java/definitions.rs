use crate::java::types::{JavaDefinitionInfo, JavaDefinitionType, JavaFqnPartType, JavaNodeFqnMap};

impl JavaDefinitionType {
    fn from_fqn_part_type(fqn_part_type: &JavaFqnPartType) -> Option<Self> {
        match fqn_part_type {
            JavaFqnPartType::Class => Some(Self::Class),
            JavaFqnPartType::Interface => Some(Self::Interface),
            JavaFqnPartType::Enum => Some(Self::Enum),
            JavaFqnPartType::Record => Some(Self::Record),
            JavaFqnPartType::Annotation => Some(Self::Annotation),
            JavaFqnPartType::Method => Some(Self::Method),
            JavaFqnPartType::Constructor => Some(Self::Constructor),
            JavaFqnPartType::Lambda => Some(Self::Lambda),
            JavaFqnPartType::EnumConstant => Some(Self::EnumConstant),
            JavaFqnPartType::AnnotationDeclaration => Some(Self::AnnotationDeclaration),
            JavaFqnPartType::Package => None,
        }
    }
}

pub fn find_definitions(fqn_map: &JavaNodeFqnMap) -> Vec<JavaDefinitionInfo> {
    let mut definitions = Vec::new();

    for (_range, (_node, fqn)) in fqn_map.iter() {
        if let Some(last_fqn_part) = fqn.last() {
            if let Some(definition_type) =
                JavaDefinitionType::from_fqn_part_type(&last_fqn_part.node_type)
            {
                definitions.push(JavaDefinitionInfo::new(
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
    use crate::java::fqn::build_fqn_index;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};

    /// Helper function to test a definition type with a code snippet
    fn test_definition_extraction(
        code: &str,
        expected_definitions: Vec<(&str, JavaDefinitionType, &str)>, // (name, type, expected_fqn)
        description: &str,
    ) {
        println!("\n=== Testing: {description} ===");
        println!("Code snippet:\n{code}");

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(code, Some("test.java")).unwrap();

        let java_node_fqn_map = build_fqn_index(&parse_result.ast);
        let definitions = find_definitions(&java_node_fqn_map);

        println!("Found {} definitions:", definitions.len());
        for def in &definitions {
            let fqn_str = def
                .fqn
                .iter()
                .map(|part| part.node_name.clone())
                .collect::<Vec<_>>()
                .join(".");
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
                    let actual_fqn_str = actual_fqn
                        .iter()
                        .map(|part| part.node_name.clone())
                        .collect::<Vec<_>>()
                        .join(".");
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
    fn test_java_code_with_package_definitions() {
        test_definition_extraction(
            r#"
            package com.example.test;

            public class MyClass {
                private int myField = 1;

                public void myMethod() {
                    System.out.println("Hello, World!");
                }
            }
            "#,
            vec![
                (
                    "MyClass",
                    JavaDefinitionType::Class,
                    "com.example.test.MyClass",
                ),
                (
                    "myMethod",
                    JavaDefinitionType::Method,
                    "com.example.test.MyClass.myMethod",
                ),
            ],
            "Package with class and method",
        );
    }

    #[test]
    fn test_java_code_with_class_definitions() {
        test_definition_extraction(
            r#"
            public class MyClass {
                private int myField = 1;

                public MyClass() {
                    // constructor
                }

                public void myMethod() {
                    System.out.println("Hello, World!");
                }
            }
            "#,
            vec![
                ("MyClass", JavaDefinitionType::Class, "MyClass"),
                (
                    "MyClass",
                    JavaDefinitionType::Constructor,
                    "MyClass.MyClass",
                ),
                ("myMethod", JavaDefinitionType::Method, "MyClass.myMethod"),
            ],
            "Basic class with constructor and method",
        );
    }

    #[test]
    fn test_java_code_with_interface_definitions() {
        test_definition_extraction(
            r#"
            public interface Repository<T> {
                T findById(String id);
                T save(T entity);
            }

            public class UserRepository implements Repository<User> {
                @Override
                public User findById(String id) {
                    return new User(id);
                }

                @Override
                public User save(User entity) {
                    return entity;
                }
            }
            "#,
            vec![
                ("Repository", JavaDefinitionType::Interface, "Repository"),
                (
                    "findById",
                    JavaDefinitionType::Method,
                    "Repository.findById",
                ),
                ("save", JavaDefinitionType::Method, "Repository.save"),
                (
                    "UserRepository",
                    JavaDefinitionType::Class,
                    "UserRepository",
                ),
                (
                    "findById",
                    JavaDefinitionType::Method,
                    "UserRepository.findById",
                ),
                ("save", JavaDefinitionType::Method, "UserRepository.save"),
            ],
            "Interface with implementation",
        );
    }

    #[test]
    fn test_java_code_with_enum_definitions() {
        test_definition_extraction(
            r#"
            public enum Status {
                ACTIVE("active"),
                INACTIVE("inactive");

                private final String value;

                Status(String value) {
                    this.value = value;
                }

                public String getValue() {
                    return value;
                }
            }
            "#,
            vec![
                ("Status", JavaDefinitionType::Enum, "Status"),
                ("ACTIVE", JavaDefinitionType::EnumConstant, "Status.ACTIVE"),
                (
                    "INACTIVE",
                    JavaDefinitionType::EnumConstant,
                    "Status.INACTIVE",
                ),
                ("Status", JavaDefinitionType::Constructor, "Status.Status"),
                ("getValue", JavaDefinitionType::Method, "Status.getValue"),
            ],
            "Enum class with entries",
        );
    }

    #[test]
    fn test_java_code_with_record_definitions() {
        test_definition_extraction(
            r#"
            public record Person(String name, int age) {
                public Person {
                    if (age < 0) {
                        throw new IllegalArgumentException("Age cannot be negative");
                    }
                }

                public String getDisplayName() {
                    return name + " (" + age + ")";
                }
            }
            "#,
            vec![
                ("Person", JavaDefinitionType::Record, "Person"),
                ("Person", JavaDefinitionType::Constructor, "Person.Person"),
                (
                    "getDisplayName",
                    JavaDefinitionType::Method,
                    "Person.getDisplayName",
                ),
            ],
            "Record class with compact constructor",
        );
    }

    #[test]
    fn test_java_code_with_annotation_definitions() {
        test_definition_extraction(
            r#"
            @Target(ElementType.TYPE)
            @Retention(RetentionPolicy.RUNTIME)
            public @interface MyAnnotation {
                String value() default "";
                int count() default 0;
            }

            @MyAnnotation(value = "test", count = 5)
            public class AnnotatedClass {
                public void myMethod() {
                    System.out.println("Hello, World!");
                }
            }
            "#,
            vec![
                (
                    "MyAnnotation",
                    JavaDefinitionType::Annotation,
                    "MyAnnotation",
                ),
                (
                    "value",
                    JavaDefinitionType::AnnotationDeclaration,
                    "MyAnnotation.value",
                ),
                (
                    "count",
                    JavaDefinitionType::AnnotationDeclaration,
                    "MyAnnotation.count",
                ),
                (
                    "AnnotatedClass",
                    JavaDefinitionType::Class,
                    "AnnotatedClass",
                ),
                (
                    "myMethod",
                    JavaDefinitionType::Method,
                    "AnnotatedClass.myMethod",
                ),
            ],
            "Annotation class",
        );
    }

    #[test]
    fn test_java_code_with_nested_classes() {
        test_definition_extraction(
            r#"
            public class OuterClass {
                public class InnerClass {
                    public void innerMethod() {
                        System.out.println("Hello from inner class!");
                    }
                }
            }
            "#,
            vec![
                ("OuterClass", JavaDefinitionType::Class, "OuterClass"),
                (
                    "InnerClass",
                    JavaDefinitionType::Class,
                    "OuterClass.InnerClass",
                ),
                (
                    "innerMethod",
                    JavaDefinitionType::Method,
                    "OuterClass.InnerClass.innerMethod",
                ),
            ],
            "Nested classes",
        );
    }

    #[test]
    fn test_java_code_with_lambda_definitions() {
        test_definition_extraction(
            r#"
             public class Main {
                static Function<Void> STATIC_CALLABLE = () -> {};
                Runnable fieldCallable = () -> {};
            
                public void main() {
                    BiFunction<Integer, String, Void> mainCallable = (i, s) -> {};
                }
            }
            "#,
            vec![
                ("Main", JavaDefinitionType::Class, "Main"),
                (
                    "STATIC_CALLABLE",
                    JavaDefinitionType::Lambda,
                    "Main.STATIC_CALLABLE",
                ),
                (
                    "fieldCallable",
                    JavaDefinitionType::Lambda,
                    "Main.fieldCallable",
                ),
                ("main", JavaDefinitionType::Method, "Main.main"),
                (
                    "mainCallable",
                    JavaDefinitionType::Lambda,
                    "Main.main.mainCallable",
                ),
            ],
            "Lambda definitions",
        );
    }
}
