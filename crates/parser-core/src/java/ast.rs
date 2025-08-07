use crate::{
    java::{
        imports::extract_import_declaration,
        types::{
            AstRootNode, JavaDefinitionInfo, JavaDefinitionType, JavaDefinitions, JavaFqn,
            JavaFqnPart, JavaFqnPartType, JavaImports,
        },
        utils::{get_child_by_kind, node_types},
    },
    utils::node_to_range,
};
use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use smallvec::{SmallVec, smallvec};
use std::sync::Arc;

type ScopeStack = SmallVec<[JavaFqnPart; 8]>;

fn process_simple_node(
    node: &Node<StrDoc<SupportLang>>,
    node_type: JavaFqnPartType,
) -> Option<JavaFqnPart> {
    let identifier_node = node.field("name")?;
    let name = identifier_node.text().into_owned();

    Some(JavaFqnPart {
        node_type,
        node_name: name,
        range: node_to_range(node),
        metadata: None,
    })
}

fn process_formal_parameter_list_node(node: &Node<StrDoc<SupportLang>>) -> Option<JavaFqnPart> {
    let record_declaration = node.parent()?;

    if record_declaration.kind().as_ref() != node_types::RECORD {
        return None;
    }

    let record_name = record_declaration.field("name")?;
    let record_name_text = record_name.text().into_owned();

    Some(JavaFqnPart {
        node_type: JavaFqnPartType::Constructor,
        node_name: record_name_text,
        range: node_to_range(node),
        metadata: None,
    })
}

fn process_field_declaration_node(node: &Node<StrDoc<SupportLang>>) -> Option<JavaFqnPart> {
    let variable_declarator = node.field("declarator")?;
    let is_lambda = get_child_by_kind(&variable_declarator, "lambda_expression").is_some();

    if !is_lambda {
        return None;
    }

    let lambda_expression = variable_declarator.field("name")?;
    let lambda_expression_text = lambda_expression.text().into_owned();

    Some(JavaFqnPart {
        node_type: JavaFqnPartType::Lambda,
        node_name: lambda_expression_text,
        range: node_to_range(node),
        metadata: None,
    })
}

fn process_local_variable_declaration_node(
    node: &Node<StrDoc<SupportLang>>,
) -> Option<JavaFqnPart> {
    let variable_declarator = node.field("declarator")?;
    let is_lambda = get_child_by_kind(&variable_declarator, "lambda_expression").is_some();

    if !is_lambda {
        return None;
    }

    let lambda_expression = variable_declarator.field("name")?;
    let lambda_expression_text = lambda_expression.text().into_owned();

    Some(JavaFqnPart {
        node_type: JavaFqnPartType::Lambda,
        node_name: lambda_expression_text,
        range: node_to_range(node),
        metadata: None,
    })
}

fn process_node(node: &Node<StrDoc<SupportLang>>) -> Option<JavaFqnPart> {
    match node.kind().as_ref() {
        node_types::CLASS => process_simple_node(node, JavaFqnPartType::Class),
        node_types::INTERFACE => process_simple_node(node, JavaFqnPartType::Interface),
        node_types::ENUM => process_simple_node(node, JavaFqnPartType::Enum),
        node_types::ENUM_CONSTANT => process_simple_node(node, JavaFqnPartType::EnumConstant),
        node_types::RECORD => process_simple_node(node, JavaFqnPartType::Record),
        node_types::ANNOTATION => process_simple_node(node, JavaFqnPartType::Annotation),
        node_types::ANNOTATION_DECLARATION => {
            process_simple_node(node, JavaFqnPartType::AnnotationDeclaration)
        }
        node_types::METHOD => process_simple_node(node, JavaFqnPartType::Method),
        node_types::CONSTRUCTOR => process_simple_node(node, JavaFqnPartType::Constructor),
        node_types::FORMAL_PARAMETER_LIST => process_formal_parameter_list_node(node),
        node_types::FIELD_DECLARATION => process_field_declaration_node(node),
        node_types::LOCAL_VARIABLE_DECLARATION => process_local_variable_declaration_node(node),
        _ => None,
    }
}

pub fn extract_ast_information(ast: &AstRootNode) -> (JavaDefinitions, JavaImports) {
    let mut definitions: JavaDefinitions = Vec::with_capacity(128);
    let mut imports: JavaImports = Vec::with_capacity(32);
    let mut current_scope: ScopeStack = smallvec![];

    if let Some(package_declaration) = get_child_by_kind(&ast.root(), node_types::PACKAGE) {
        if let Some(package_name) =
            get_child_by_kind(&package_declaration, node_types::SCOPED_IDENTIFIER)
        {
            current_scope.push(JavaFqnPart {
                node_type: JavaFqnPartType::Package,
                node_name: package_name.text().to_string(),
                range: node_to_range(&package_name),
                metadata: None,
            });
        }
    }

    let mut stack: Vec<Option<Node<StrDoc<SupportLang>>>> = Vec::with_capacity(128);
    stack.push(Some(ast.root()));

    while let Some(node_option) = stack.pop() {
        if let Some(node) = node_option {
            let node_kind = node.kind();
            if node_kind == node_types::IMPORT_DECLARATION {
                if let Some(import) = extract_import_declaration(&node) {
                    imports.push(import);
                }
            } else if let Some(fqn_part) = process_node(&node) {
                current_scope.push(fqn_part.clone());
                stack.push(None);

                // add all children to the stack in reverse order
                push_children_reverse(&node, &mut stack);

                let fqn_part_type = fqn_part.node_type;
                let fqn_part_name = fqn_part.node_name;

                let range = node_to_range(&node);
                definitions.push(JavaDefinitionInfo::new(
                    JavaDefinitionType::from_fqn_part_type(&fqn_part_type).unwrap(),
                    fqn_part_name,
                    Arc::new(current_scope.clone()),
                    range,
                ));
            } else {
                // add all children to the stack in reverse order
                push_children_reverse(&node, &mut stack);
            }
        } else {
            // pop the current scope
            current_scope.pop();
        }
    }

    (definitions, imports)
}

/// Helper function to add children to stack in reverse order
fn push_children_reverse<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    stack: &mut Vec<Option<Node<'a, StrDoc<SupportLang>>>>,
) {
    let children: Vec<_> = node.children().collect();
    stack.reserve(children.len());
    for child in children.into_iter().rev() {
        stack.push(Some(child));
    }
}

/// Convert a Java FQN to its string representation
/// The parts are joined by '.' to form the full FQN string
pub fn java_fqn_to_string(fqn: &JavaFqn) -> String {
    fqn.iter()
        .map(|part| part.node_name.clone())
        .collect::<Vec<_>>()
        .join(".")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        java::types::JavaImportType,
        parser::{GenericParser, LanguageParser, SupportedLanguage},
    };

    #[test]
    fn test_java_code_outside_a_package() {
        let java_code = r#"
        public class MyClass {
            private int myField = 1;

            public void myMethod() {
                System.out.println("Hello, World!");
            }
        }

        public class Main {
            public static void main(String[] args) {
                MyClass obj = new MyClass();
                obj.myMethod();
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (java_node_fqn_map, _) = extract_ast_information(&parse_result.ast);

        assert_eq!(java_node_fqn_map.len(), 4);

        validate_definition_exists(
            &java_node_fqn_map,
            "MyClass",
            "MyClass",
            JavaDefinitionType::Class,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "myMethod",
            "MyClass.myMethod",
            JavaDefinitionType::Method,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "Main",
            "Main",
            JavaDefinitionType::Class,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "main",
            "Main.main",
            JavaDefinitionType::Method,
        );
    }

    #[test]
    fn test_java_code_in_a_package() {
        let java_code = r#"
        package com.example.test;

        public class MyClass {
            private int myField = 1;

            public MyClass() {
                // constructor
            }

            public void myMethod() {
                System.out.println("Hello, World!");
            }
        }

        public class Main {
            public static void main(String[] args) {
                MyClass obj = new MyClass();
                obj.myMethod();
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (java_node_fqn_map, _) = extract_ast_information(&parse_result.ast);

        assert_eq!(java_node_fqn_map.len(), 5);

        validate_definition_exists(
            &java_node_fqn_map,
            "MyClass",
            "com.example.test.MyClass",
            JavaDefinitionType::Class,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "MyClass",
            "com.example.test.MyClass.MyClass",
            JavaDefinitionType::Constructor,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "myMethod",
            "com.example.test.MyClass.myMethod",
            JavaDefinitionType::Method,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "Main",
            "com.example.test.Main",
            JavaDefinitionType::Class,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "main",
            "com.example.test.Main.main",
            JavaDefinitionType::Method,
        );
    }

    #[test]
    fn test_includes_declarations_inside_methods() {
        let java_code = r#"
        public class Main {
            public static void main(String[] args) {
                int myLocalVariable = 1;

                class LocalClass {
                    private int localClassField = 1;
                }

                System.out.println(myLocalVariable);
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (java_node_fqn_map, _) = extract_ast_information(&parse_result.ast);

        assert_eq!(java_node_fqn_map.len(), 3);

        validate_definition_exists(
            &java_node_fqn_map,
            "Main",
            "Main",
            JavaDefinitionType::Class,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "main",
            "Main.main",
            JavaDefinitionType::Method,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "LocalClass",
            "Main.main.LocalClass",
            JavaDefinitionType::Class,
        );
    }

    #[test]
    fn test_nested_classes_are_included_in_fqn() {
        let java_code = r#"
        public class OuterClass {
            public class InnerClass {
                public void innerMethod() {
                    System.out.println("Hello from inner class!");
                }
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (java_node_fqn_map, _) = extract_ast_information(&parse_result.ast);

        assert_eq!(java_node_fqn_map.len(), 3);

        validate_definition_exists(
            &java_node_fqn_map,
            "OuterClass",
            "OuterClass",
            JavaDefinitionType::Class,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "InnerClass",
            "OuterClass.InnerClass",
            JavaDefinitionType::Class,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "innerMethod",
            "OuterClass.InnerClass.innerMethod",
            JavaDefinitionType::Method,
        );
    }

    #[test]
    fn test_interface_definitions_are_included_in_fqn() {
        let java_code = r#"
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
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (java_node_fqn_map, _) = extract_ast_information(&parse_result.ast);

        assert_eq!(java_node_fqn_map.len(), 6);

        validate_definition_exists(
            &java_node_fqn_map,
            "Repository",
            "Repository",
            JavaDefinitionType::Interface,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "findById",
            "Repository.findById",
            JavaDefinitionType::Method,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "save",
            "Repository.save",
            JavaDefinitionType::Method,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "UserRepository",
            "UserRepository",
            JavaDefinitionType::Class,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "findById",
            "UserRepository.findById",
            JavaDefinitionType::Method,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "save",
            "UserRepository.save",
            JavaDefinitionType::Method,
        );
    }

    #[test]
    fn test_enum_definitions_are_included_in_fqn() {
        let java_code = r#"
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
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (java_node_fqn_map, _) = extract_ast_information(&parse_result.ast);

        assert_eq!(java_node_fqn_map.len(), 5);

        validate_definition_exists(
            &java_node_fqn_map,
            "Status",
            "Status",
            JavaDefinitionType::Enum,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "ACTIVE",
            "Status.ACTIVE",
            JavaDefinitionType::EnumConstant,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "INACTIVE",
            "Status.INACTIVE",
            JavaDefinitionType::EnumConstant,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "Status",
            "Status.Status",
            JavaDefinitionType::Constructor,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "getValue",
            "Status.getValue",
            JavaDefinitionType::Method,
        );
    }

    #[test]
    fn test_record_definitions_are_included_in_fqn() {
        let java_code = r#"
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
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (java_node_fqn_map, _) = extract_ast_information(&parse_result.ast);

        assert_eq!(java_node_fqn_map.len(), 3);

        validate_definition_exists(
            &java_node_fqn_map,
            "Person",
            "Person",
            JavaDefinitionType::Record,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "Person",
            "Person.Person",
            JavaDefinitionType::Constructor,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "getDisplayName",
            "Person.getDisplayName",
            JavaDefinitionType::Method,
        );
    }

    #[test]
    fn test_annotation_definitions_are_included_in_fqn() {
        let java_code = r#"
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
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (java_node_fqn_map, _) = extract_ast_information(&parse_result.ast);

        assert_eq!(java_node_fqn_map.len(), 5);

        validate_definition_exists(
            &java_node_fqn_map,
            "MyAnnotation",
            "MyAnnotation",
            JavaDefinitionType::Annotation,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "value",
            "MyAnnotation.value",
            JavaDefinitionType::AnnotationDeclaration,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "count",
            "MyAnnotation.count",
            JavaDefinitionType::AnnotationDeclaration,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "AnnotatedClass",
            "AnnotatedClass",
            JavaDefinitionType::Class,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "myMethod",
            "AnnotatedClass.myMethod",
            JavaDefinitionType::Method,
        );
    }

    #[test]
    fn test_method_overloading_have_the_same_fqn() {
        let java_code = r#"
        public class MyClass {
            public void myMethod(int a) {
                System.out.println("int: " + a);
            }

            public void myMethod(String a) {
                System.out.println("String: " + a);
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (java_node_fqn_map, _) = extract_ast_information(&parse_result.ast);

        assert_eq!(java_node_fqn_map.len(), 3);

        validate_definition_exists(
            &java_node_fqn_map,
            "MyClass",
            "MyClass",
            JavaDefinitionType::Class,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "myMethod",
            "MyClass.myMethod",
            JavaDefinitionType::Method,
        );
    }

    #[test]
    fn test_constructors_are_included_in_fqn() {
        let java_code = r#"
        public class MyClass {
            private int value;

            public MyClass() {
                this.value = 0;
            }

            public MyClass(int value) {
                this.value = value;
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (java_node_fqn_map, _) = extract_ast_information(&parse_result.ast);

        assert_eq!(java_node_fqn_map.len(), 3);

        validate_definition_exists(
            &java_node_fqn_map,
            "MyClass",
            "MyClass",
            JavaDefinitionType::Class,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "MyClass",
            "MyClass.MyClass",
            JavaDefinitionType::Constructor,
        );
    }

    #[test]
    fn test_handles_class_with_modifiers() {
        let java_code = r#"
        public final class MyClass {
            private static final int MY_CONSTANT = 42;
            public String myField = "test";
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (java_node_fqn_map, _) = extract_ast_information(&parse_result.ast);

        assert_eq!(java_node_fqn_map.len(), 1);

        validate_definition_exists(
            &java_node_fqn_map,
            "MyClass",
            "MyClass",
            JavaDefinitionType::Class,
        );
    }

    #[test]
    fn test_static_nested_classes_are_included_in_fqn() {
        let java_code = r#"
        public class OuterClass {
            public static class StaticInnerClass {
                public void staticInnerMethod() {
                    System.out.println("Hello from static inner class!");
                }
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (java_node_fqn_map, _) = extract_ast_information(&parse_result.ast);

        assert_eq!(java_node_fqn_map.len(), 3);

        validate_definition_exists(
            &java_node_fqn_map,
            "OuterClass",
            "OuterClass",
            JavaDefinitionType::Class,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "StaticInnerClass",
            "OuterClass.StaticInnerClass",
            JavaDefinitionType::Class,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "staticInnerMethod",
            "OuterClass.StaticInnerClass.staticInnerMethod",
            JavaDefinitionType::Method,
        );
    }

    #[test]
    fn test_abstract_classes_are_included_in_fqn() {
        let java_code = r#"
        public abstract class AbstractClass {
            protected abstract void abstractMethod();
            
            public void concreteMethod() {
                System.out.println("Concrete method");
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (java_node_fqn_map, _) = extract_ast_information(&parse_result.ast);

        assert_eq!(java_node_fqn_map.len(), 3);

        validate_definition_exists(
            &java_node_fqn_map,
            "AbstractClass",
            "AbstractClass",
            JavaDefinitionType::Class,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "abstractMethod",
            "AbstractClass.abstractMethod",
            JavaDefinitionType::Method,
        );
        validate_definition_exists(
            &java_node_fqn_map,
            "concreteMethod",
            "AbstractClass.concreteMethod",
            JavaDefinitionType::Method,
        );
    }

    #[test]
    fn test_lambda_expressions_are_included_in_fqn() {
        let java_code = r#"
        public class Main {
            static Function<Void> STATIC_CALLABLE = () -> {};
            Runnable fieldCallable = () -> {};
            
            public void main() {
                BiFunction<Integer, String, Void> mainCallable = (i, s) -> {};
            }
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (definitions, _) = extract_ast_information(&parse_result.ast);

        assert_eq!(definitions.len(), 5);

        validate_definition_exists(&definitions, "Main", "Main", JavaDefinitionType::Class);
        validate_definition_exists(
            &definitions,
            "fieldCallable",
            "Main.fieldCallable",
            JavaDefinitionType::Lambda,
        );
        validate_definition_exists(
            &definitions,
            "STATIC_CALLABLE",
            "Main.STATIC_CALLABLE",
            JavaDefinitionType::Lambda,
        );
        validate_definition_exists(
            &definitions,
            "main",
            "Main.main",
            JavaDefinitionType::Method,
        );
        validate_definition_exists(
            &definitions,
            "mainCallable",
            "Main.main.mainCallable",
            JavaDefinitionType::Lambda,
        );
    }

    #[test]
    fn test_imports_are_included_in_fqn() {
        let java_code = r#"
        import java.util.List;
        import static java.util.List.of;
        import java.io.*;
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Java);
        let parse_result = parser.parse(java_code, Some("test.java")).unwrap();

        let (_, imports) = extract_ast_information(&parse_result.ast);

        validate_import_exists(&imports, "java.util", "List", JavaImportType::Import);
        validate_import_exists(
            &imports,
            "java.util.List",
            "of",
            JavaImportType::StaticImport,
        );
        validate_import_exists(&imports, "java.io", "*", JavaImportType::WildcardImport);
    }

    fn validate_definition_exists(
        definitions: &JavaDefinitions,
        name: &str,
        fqn: &str,
        expected_type: JavaDefinitionType,
    ) {
        let definition = definitions.iter().find(|definition| {
            definition.name == name && java_fqn_to_string(&definition.fqn) == fqn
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
        imports: &JavaImports,
        path: &str,
        symbol: &str,
        expected_type: JavaImportType,
    ) {
        let import = imports.iter().find(|import| {
            import.import_path == path && import.identifier.as_ref().unwrap().name == symbol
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
}
