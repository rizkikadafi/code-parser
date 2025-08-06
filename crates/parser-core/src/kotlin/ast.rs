use std::sync::Arc;

use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;
use smallvec::{SmallVec, smallvec};

use crate::kotlin::imports::extract_import_declaration;
use crate::kotlin::types::{
    AstNode, AstRootNode, KotlinDefinitionInfo, KotlinDefinitionType, KotlinDefinitions, KotlinFqn,
    KotlinFqnPart, KotlinFqnPartType, KotlinImports, KotlinNodeFqnMap, node_types,
};
use crate::kotlin::utils::{get_child_by_any_kind, get_child_by_kind};
use crate::utils::{Range, node_to_range};

const LAMBDA_TYPES: &[&str] = &[
    node_types::LAMBDA_LITERAL,
    node_types::ANONYMOUS_FUNCTION,
    node_types::CALLABLE_REFERENCE,
];

pub mod node_names {
    pub const COMPANION_OBJECT: &str = "Companion";
    pub const CONSTRUCTOR: &str = "<init>";
}

/// Use SmallVec for scope stack since Kotlin nesting is typically shallow
type ScopeStack = SmallVec<[KotlinFqnPart; 8]>;

fn process_simple_node<'a>(
    node: AstNode<'a>,
    name_node: AstNode<'a>,
    node_type: KotlinFqnPartType,
    current_scope: &mut ScopeStack,
    definitions: &mut KotlinDefinitions,
) -> Option<KotlinFqnPart> {
    let range = node_to_range(&node);

    let mut fqn_parts = current_scope.clone();
    let fqn_part = KotlinFqnPart::new(node_type, name_node.text().to_string(), range);

    fqn_parts.push(fqn_part.clone());
    definitions.push(KotlinDefinitionInfo::new(
        KotlinDefinitionType::from_fqn_part_type(&fqn_part.node_type).unwrap(),
        fqn_part.node_name.clone(),
        Arc::new(fqn_parts),
        range,
    ));

    Some(fqn_part)
}

fn process_property_declaration_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    definitions: &mut KotlinDefinitions,
) -> Option<KotlinFqnPart> {
    if get_child_by_any_kind(&node, LAMBDA_TYPES).is_some() {
        if let Some(variable_declaration) =
            get_child_by_kind(&node, node_types::VARIABLE_DECLARATION)
        {
            if let Some(simple_identifier) =
                get_child_by_kind(&variable_declaration, node_types::SIMPLE_IDENTIFIER)
            {
                return process_simple_node(
                    node,
                    simple_identifier,
                    KotlinFqnPartType::Lambda,
                    current_scope,
                    definitions,
                );
            }
        }
    }

    // Ignore properties inside functions, lambdas, and constructors.
    if let Some(scope) = current_scope.last() {
        if scope.node_type == KotlinFqnPartType::Function
            || scope.node_type == KotlinFqnPartType::Lambda
            || scope.node_type == KotlinFqnPartType::Constructor
        {
            return None;
        }
    }

    if let Some(variable_declaration) = get_child_by_kind(&node, node_types::VARIABLE_DECLARATION) {
        if let Some(simple_identifier) =
            get_child_by_kind(&variable_declaration, node_types::SIMPLE_IDENTIFIER)
        {
            process_simple_node(
                node,
                simple_identifier,
                KotlinFqnPartType::Property,
                current_scope,
                definitions,
            );
        }
    }

    None
}

fn process_class_parameter_node<'a>(
    node: AstNode<'a>,
    current_scope: &mut ScopeStack,
    definitions: &mut KotlinDefinitions,
) -> Option<KotlinFqnPart> {
    if get_child_by_any_kind(&node, LAMBDA_TYPES).is_some() {
        return process_simple_node(
            node.clone(),
            get_child_by_kind(&node, node_types::SIMPLE_IDENTIFIER).unwrap(),
            KotlinFqnPartType::Lambda,
            current_scope,
            definitions,
        );
    }

    process_simple_node(
        node.clone(),
        get_child_by_kind(&node, node_types::SIMPLE_IDENTIFIER).unwrap(),
        KotlinFqnPartType::Property,
        current_scope,
        definitions,
    );

    None
}

fn process_named_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    node_name: &str,
    node_type: KotlinFqnPartType,
    current_scope: &mut ScopeStack,
    definitions: &mut KotlinDefinitions,
) -> Option<KotlinFqnPart> {
    let mut fqn_parts = current_scope.clone();
    let fqn_part = KotlinFqnPart::new(node_type, node_name.to_string(), node_to_range(&node));

    fqn_parts.push(fqn_part.clone());
    definitions.push(KotlinDefinitionInfo::new(
        KotlinDefinitionType::from_fqn_part_type(&fqn_part.node_type).unwrap(),
        fqn_part.node_name.clone(),
        Arc::new(fqn_parts),
        node_to_range(&node),
    ));

    Some(fqn_part)
}

fn process_class_declaration_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    definitions: &mut KotlinDefinitions,
) -> Option<KotlinFqnPart> {
    let mut fqn_parts = current_scope.clone();
    let mut class_type = KotlinFqnPartType::Class;

    if let Some(modifiers) = get_child_by_kind(&node, node_types::MODIFIERS) {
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

    if get_child_by_kind(&node, node_types::ENUM_CLASS_BODY).is_some() {
        class_type = KotlinFqnPartType::Enum;
    }

    let class_name_node = get_child_by_kind(&node, node_types::TYPE_IDENTIFIER)?;
    let class_keyword_length = class_name_node.range().start - node.range().start;

    let class_keyword = node.text()[0..class_keyword_length].to_string();

    // The interface keyword is not a modifier, so we need to handle it separately.
    if class_keyword.contains("interface") {
        class_type = KotlinFqnPartType::Interface;
    }

    let class_name = class_name_node.text().to_string();

    let fqn_part = KotlinFqnPart::new(class_type, class_name.clone(), node_to_range(&node));

    fqn_parts.push(fqn_part.clone());
    definitions.push(KotlinDefinitionInfo::new(
        KotlinDefinitionType::from_fqn_part_type(&fqn_part.node_type).unwrap(),
        fqn_part.node_name.clone(),
        Arc::new(fqn_parts),
        node_to_range(&node),
    ));

    Some(fqn_part)
}

// Process a node and returns the FQN part if the node creates a scope
// Passes the current scope and the node_fqn_map because some node may create multiple fqn parts (ex: destructuring declarations)
fn process_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    definitions: &mut KotlinDefinitions,
) -> Option<KotlinFqnPart> {
    match node.kind().as_ref() {
        node_types::CLASS => process_class_declaration_node(node, current_scope, definitions),
        node_types::OBJECT => process_simple_node(
            node.clone(),
            get_child_by_kind(&node, node_types::TYPE_IDENTIFIER).unwrap(),
            KotlinFqnPartType::Object,
            current_scope,
            definitions,
        ),
        node_types::FUNCTION => process_simple_node(
            node.clone(),
            get_child_by_kind(&node, node_types::SIMPLE_IDENTIFIER).unwrap(),
            KotlinFqnPartType::Function,
            current_scope,
            definitions,
        ),
        node_types::CLASS_PARAMETER => {
            process_class_parameter_node(node, current_scope, definitions)
        }
        node_types::ENUM_ENTRY => {
            process_simple_node(
                node.clone(),
                get_child_by_kind(&node, node_types::SIMPLE_IDENTIFIER).unwrap(),
                KotlinFqnPartType::EnumEntry,
                current_scope,
                definitions,
            );
            None
        }
        node_types::PROPERTY => process_property_declaration_node(node, current_scope, definitions),
        node_types::COMPANION_OBJECT => process_named_node(
            node.clone(),
            node_names::COMPANION_OBJECT,
            KotlinFqnPartType::CompanionObject,
            current_scope,
            definitions,
        ),
        node_types::PRIMARY_CONSTRUCTOR => {
            process_named_node(
                node,
                node_names::CONSTRUCTOR,
                KotlinFqnPartType::Constructor,
                current_scope,
                definitions,
            );
            None
        }
        node_types::SECONDARY_CONSTRUCTOR => process_named_node(
            node,
            node_names::CONSTRUCTOR,
            KotlinFqnPartType::Constructor,
            current_scope,
            definitions,
        ),
        _ => None,
    }
}

/// Build FQN and node indices by traversing the AST
/// This function handles the core logic of building FQNs for all nodes in the AST
pub fn extract_ast_information(ast: &AstRootNode) -> (KotlinDefinitions, KotlinImports) {
    // a map of ranges to nodes with their fqns
    let mut definitions = Vec::with_capacity(128);
    let mut imports = Vec::with_capacity(32);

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
            let node_kind = node.kind();

            if node_kind == node_types::IMPORT_HEADER {
                if let Some(import) = extract_import_declaration(&node) {
                    imports.push(import);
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

            if let Some(new_scope) = process_node(node, &mut current_scope, &mut definitions) {
                current_scope.push(new_scope);
                stack.push(None);
            }

            push_children_reverse(children, &mut stack);
        } else {
            // None indicates the end of a scope
            current_scope.pop();
        }
    }

    (definitions, imports)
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
        kotlin::types::KotlinImportType,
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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (definitions, _) = extract_ast_information(&parse_result.ast);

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

        let (_, imports) = extract_ast_information(&parse_result.ast);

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
}
