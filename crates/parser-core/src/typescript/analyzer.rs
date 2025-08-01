use crate::analyzer::{AnalysisResult, Analyzer};
use crate::parser::ParseResult;
use crate::rules::MatchWithNodes;
use crate::typescript::definitions::find_definitions;
use crate::typescript::fqn::build_fqn_and_node_indices;
use crate::typescript::imports::find_imports;
use crate::typescript::references::find_references;
use crate::typescript::types::{TypeScriptDefinitionType, TypeScriptFqn, TypeScriptImportType};

/// Type aliases for Typescript-specific analyzer and analysis result
pub type TypeScriptAnalyzer =
    Analyzer<TypeScriptFqn, TypeScriptDefinitionType, TypeScriptImportType>;
pub type TypeScriptAnalysisResult =
    AnalysisResult<TypeScriptFqn, TypeScriptDefinitionType, TypeScriptImportType>;

impl TypeScriptAnalyzer {
    /// Analyze Typescript code and extract definitions with FQN computation
    pub fn analyze(
        &self,
        matches: &[MatchWithNodes],
        parser_result: &ParseResult,
    ) -> crate::Result<TypeScriptAnalysisResult> {
        let ts_node_fqn_map = build_fqn_and_node_indices(&parser_result.ast);
        let definitions = find_definitions(&ts_node_fqn_map);
        let imports = find_imports(matches, &ts_node_fqn_map);
        let _references =
            find_references(&parser_result.ast, &ts_node_fqn_map, &definitions, &imports);

        Ok(TypeScriptAnalysisResult {
            definitions,
            imports,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::DefinitionLookup;
    use crate::parser::SupportedLanguage;
    use crate::parser::{GenericParser, LanguageParser};
    use crate::rules::{RuleManager, run_rules};
    use crate::typescript::fqn::typescript_fqn_to_string;
    use crate::typescript::types::{TypeScriptDefinitionInfo, TypeScriptDefinitionType};
    use crate::utils::{Position, Range};
    use std::fs;

    fn get_analysis_result(
        analyzer: &TypeScriptAnalyzer,
        test_path: &str,
    ) -> crate::Result<TypeScriptAnalysisResult> {
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let code = fs::read_to_string(test_path).expect("Error in reading JS file");
        let parse_result = parser.parse(&code, Some(test_path))?;
        let rule_manager = RuleManager::new(SupportedLanguage::TypeScript);
        let matches = run_rules(&parse_result.ast, Some(test_path), &rule_manager);
        analyzer.analyze(&matches, &parse_result)
    }

    fn print_definitions(result: &[&TypeScriptDefinitionInfo]) {
        let mut num_without_fqn = 0;
        let mut defs_cloned = result.to_owned();
        defs_cloned.sort_by_key(|def| def.range.start.line);
        let mut defns_without_fqn = Vec::new();
        for def in defs_cloned {
            if let Some(fqn) = &def.fqn {
                println!("Definition FQN: {:?}", typescript_fqn_to_string(fqn));
            } else {
                num_without_fqn += 1;
                defns_without_fqn.push(def);
            }
        }
        if num_without_fqn > 0 {
            for def in defns_without_fqn {
                println!("Definition without FQN: {}", def.name);
            }
            println!("Number of definitions without FQN: {num_without_fqn}");
            assert!(num_without_fqn == 0, "Should find FQNs for all definitions");
        }
        println!("--------------------------------");
    }

    #[test]
    fn test_analyze_simple_js_code() -> crate::Result<()> {
        let analyzer = TypeScriptAnalyzer::new();
        let test_path = "src/typescript/fixtures/javascript/sample.js";
        let result = get_analysis_result(&analyzer, test_path)?;

        // Check that we found definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");
        println!("Total # of Definitions: {:?}", result.definitions.len());
        let mut definitions = result.definitions.clone();
        definitions.sort_by_key(|def| def.range.start.line);
        for def in definitions {
            println!(
                "Definition: {:?}",
                typescript_fqn_to_string(def.fqn.as_ref().unwrap())
            );
        }
        assert_eq!(result.definitions.len(), 33, "Should find 33 definitions");

        // Check named call expressions
        let named_call_exprs =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedCallExpression);
        println!("Named Call Expressions: {:?}", named_call_exprs.len());
        print_definitions(&named_call_exprs);
        // assert_eq!(named_call_exprs.len(), 1, "Should find 1 named call expression");

        // Check specific constructs
        let classes = result.definitions_of_type(&TypeScriptDefinitionType::Class);
        println!("Classes: {:?}", classes.len());
        assert_eq!(classes.len(), 5, "Should find 5 classes");
        print_definitions(&classes);

        // Class FQN tests + class methods
        let class_defs = result.definitions_by_name("BaseAuthController");
        let class_def = class_defs.first().unwrap();
        let class_def_range = class_def.range;
        let class_def_fqn = typescript_fqn_to_string(class_def.fqn.as_ref().unwrap());
        assert_eq!(
            class_def_fqn, "BaseAuthController",
            "Class definition FQN should be BaseAuthController"
        );
        assert_eq!(
            class_def.name, "BaseAuthController",
            "Class definition name should be BaseAuthController"
        );
        assert_eq!(
            class_def_range,
            Range::new(Position::new(11, 0), Position::new(40, 1), (236, 1183)),
            "Class definition range should be {class_def_range:?}"
        );
        assert_eq!(
            class_def.definition_type,
            TypeScriptDefinitionType::Class,
            "Class definition type should be Class"
        );

        let class_defs_2 = result.definitions_by_name("findForGitClient");
        let class_def_2 = class_defs_2.first().unwrap();
        let class_def_2_fqn = typescript_fqn_to_string(class_def_2.fqn.as_ref().unwrap());
        let class_def_2_range = class_def_2.range;
        assert_eq!(
            class_def_2_fqn, "JwtController::findForGitClient",
            "Class definition FQN should be JwtController::findForGitClient"
        );
        assert_eq!(
            class_def_2.name, "findForGitClient",
            "Class definition name should be findForGitClient"
        );
        assert_eq!(
            class_def_2.definition_type,
            TypeScriptDefinitionType::Method,
            "Class definition type should be Method"
        );
        assert_eq!(
            class_def_2_range,
            Range::new(Position::new(146, 4), Position::new(174, 5), (4645, 5540)),
            "Class definition range should be {class_def_2_range:?}"
        );

        let methods = result.definitions_of_type(&TypeScriptDefinitionType::Method);
        println!("Methods: {:?}", methods.len());
        print_definitions(&methods);
        assert_eq!(methods.len(), 25, "Should find 25 methods");

        let functions = result.definitions_of_type(&TypeScriptDefinitionType::Function);
        println!("Functions: {:?}", functions.len());
        assert_eq!(functions.len(), 1, "Should find 1 function");
        print_definitions(&functions);

        let arrow_functions =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedArrowFunction);
        println!("Arrow Functions: {:?}", arrow_functions.len());
        assert_eq!(arrow_functions.len(), 2, "Should find 2 arrow functions");
        print_definitions(&arrow_functions);

        Ok(())
    }

    #[test]
    fn test_js_analyze_edge_cases_functions() -> crate::Result<()> {
        let analyzer = TypeScriptAnalyzer::new();
        let test_path = "src/typescript/fixtures/javascript/functions.js";
        let result = get_analysis_result(&analyzer, test_path)?;

        // Check that we found definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");
        for def in &result.definitions {
            println!("Definition: {:?}", def.name);
        }
        println!("Total # of Definitions: {:?}", result.definitions.len());
        assert_eq!(result.definitions.len(), 40, "Should find 40 definitions");

        // make sure we find all functions
        let functions = result.definitions_of_type(&TypeScriptDefinitionType::Function);
        println!("Functions: {:?}", functions.len());
        print_definitions(&functions);
        assert_eq!(functions.len(), 5, "Should find 5 functions");

        // make sure nested function has correct FQN
        let nested_defs = result.definitions_by_name("nested");
        let nested_def = nested_defs.first().unwrap();
        let nested_def_fqn = typescript_fqn_to_string(nested_def.fqn.as_ref().unwrap());
        let nested_def_range = nested_def.range;
        assert_eq!(
            nested_def_fqn, "withNestedDeclaration::nested",
            "Nested definition FQN should be withNestedDeclaration::nested"
        );
        assert_eq!(
            nested_def.name, "nested",
            "Nested definition name should be nested"
        );
        assert_eq!(
            nested_def.definition_type,
            TypeScriptDefinitionType::Function,
            "Nested definition type should be Function"
        );
        // Nested definition range: Range { start: Position { line: 124, column: 4 }, end: Position { line: 126, column: 5 }, byte_offset: (3877, 3939) }
        assert_eq!(
            nested_def_range,
            Range::new(Position::new(124, 4), Position::new(126, 5), (3877, 3939)),
            "Nested definition range should be {nested_def_range:?}"
        );

        // mixed nesting FQN (making sure anonymous functions are not included)
        let mixed_nesting_defs = result.definitions_by_name("mixedNesting");
        let mixed_nesting_def = mixed_nesting_defs.first().unwrap();
        let mixed_nesting_def_fqn =
            typescript_fqn_to_string(mixed_nesting_def.fqn.as_ref().unwrap());
        let mixed_nesting_def_range = mixed_nesting_def.range;
        assert_eq!(
            mixed_nesting_def_fqn, "mixedNesting",
            "Mixed nesting definition FQN should be mixedNesting"
        );
        assert_eq!(
            mixed_nesting_def.name, "mixedNesting",
            "Mixed nesting definition name should be mixedNesting"
        );
        assert_eq!(
            mixed_nesting_def.definition_type,
            TypeScriptDefinitionType::NamedFunctionExpression,
            "Mixed nesting definition type should be Function"
        );
        // Mixed nesting definition range: Range { start: Position { line: 114, column: 6 }, end: Position { line: 120, column: 1 }, byte_offset: (3665, 3789) }
        assert_eq!(
            mixed_nesting_def_range,
            Range::new(Position::new(114, 6), Position::new(120, 1), (3665, 3789)),
            "Mixed nesting definition range should be {mixed_nesting_def_range:?}"
        );

        // make sure we find all arrow functions
        let arrow_functions =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedArrowFunction);
        println!("Arrow Functions: {:?}", arrow_functions.len());
        print_definitions(&arrow_functions);
        assert_eq!(arrow_functions.len(), 21, "Should find 21 arrow functions");

        // make sure we find all named function expressions
        let named_functions_exprs =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedFunctionExpression);
        println!(
            "Named Functions Expressions: {:?}",
            named_functions_exprs.len()
        );
        print_definitions(&named_functions_exprs);
        assert_eq!(
            named_functions_exprs.len(),
            8,
            "Should find 8 named function expressions"
        );

        // make sure we find all named generator functions
        let named_generator_functions =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedGeneratorFunctionExpression);
        println!(
            "Named Generator Functions: {:?}",
            named_generator_functions.len()
        );
        print_definitions(&named_generator_functions);
        assert_eq!(
            named_generator_functions.len(),
            1,
            "Should find 1 named generator function"
        );

        let named_generator_func_decls = result
            .definitions_of_type(&TypeScriptDefinitionType::NamedGeneratorFunctionDeclaration);
        println!(
            "Named Generator Function Declarations: {:?}",
            named_generator_func_decls.len()
        );
        assert_eq!(
            named_generator_func_decls.len(),
            2,
            "Should find 2 named generator function declarations"
        );
        print_definitions(&named_generator_func_decls);

        // EXTRA: Test getters and setters
        let methods = result.definitions_of_type(&TypeScriptDefinitionType::Method);
        println!("Methods: {:?}", methods.len());
        print_definitions(&methods);
        assert_eq!(methods.len(), 2, "Should find 2 class methods");

        let unique_types = result
            .definitions
            .iter()
            .map(|def| def.definition_type)
            .collect::<std::collections::HashSet<_>>();
        println!("Unique Types: {:?}", unique_types.len());
        assert_eq!(unique_types.len(), 7, "Should find 7 unique types");
        println!("Unique Types: {unique_types:?}");

        Ok(())
    }

    #[test]
    fn test_analyze_classes_js_code() -> crate::Result<()> {
        let analyzer = TypeScriptAnalyzer::new();
        let test_path = "src/typescript/fixtures/javascript/classes.js";
        let result = get_analysis_result(&analyzer, test_path)?;

        // Check that we found definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");
        println!("Total # of Definitions: {:?}", result.definitions.len());
        let mut definitions = result.definitions.clone();
        definitions.sort_by_key(|def| def.range.start.line);
        for def in definitions {
            println!(
                "Definition: {:?}",
                typescript_fqn_to_string(def.fqn.as_ref().unwrap())
            );
        }
        // assert_eq!(result.definitions.len(), 60, "Should find 60 definitions");

        // Check specific constructs
        let classes = result.definitions_of_type(&TypeScriptDefinitionType::Class);
        println!("Classes: {:?}", classes.len());
        print_definitions(&classes);
        assert_eq!(classes.len(), 12, "Should find 12 classes");

        let class_exprs =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedClassExpression);
        println!("Class Expressions: {:?}", class_exprs.len());
        print_definitions(&class_exprs);
        assert_eq!(class_exprs.len(), 3, "Should find 3 class expressions");

        let methods = result.definitions_of_type(&TypeScriptDefinitionType::Method);
        println!("Class Methods: {:?}", methods.len());
        print_definitions(&methods);
        assert_eq!(methods.len(), 31, "Should find 31 class methods");

        // assigned class fields (arrow funcs, func exprs, generator funcs)
        let class_arrow_funcs =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedArrowFunction);
        println!("Class Arrow Functions: {:?}", class_arrow_funcs.len());
        print_definitions(&class_arrow_funcs);
        assert_eq!(
            class_arrow_funcs.len(),
            4,
            "Should find 4 class arrow functions"
        );

        let class_func_exprs =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedFunctionExpression);
        println!("Class Function Expressions: {:?}", class_func_exprs.len());
        print_definitions(&class_func_exprs);
        assert_eq!(
            class_func_exprs.len(),
            1,
            "Should find 1 class function expression"
        );

        let class_generator_funcs =
            result.definitions_of_type(&TypeScriptDefinitionType::NamedGeneratorFunctionExpression);
        println!(
            "Class Generator Functions: {:?}",
            class_generator_funcs.len()
        );
        print_definitions(&class_generator_funcs);
        assert_eq!(
            class_generator_funcs.len(),
            2,
            "Should find 2 class generator functions"
        );

        Ok(())
    }

    #[test]
    fn test_analyze_typescript_code() -> crate::Result<()> {
        let analyzer = TypeScriptAnalyzer::new();
        let test_path = "src/typescript/fixtures/typescript/sample.ts";
        let result = get_analysis_result(&analyzer, test_path)?;

        // Check that we found definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");
        for def in &result.definitions {
            println!("Definition: {:?}", def.name);
        }
        println!("Total # of Definitions: {:?}", result.definitions.len());
        // assert_eq!(result.definitions.len(), 86, "Should find 86 definitions");

        // Check specific constructs
        let types = result.definitions_of_type(&TypeScriptDefinitionType::Type);
        println!("Types: {:?}", types.len());
        assert_eq!(types.len(), 45, "Should find 45 types");
        print_definitions(&types);

        // Definition FQN: "MyNamespace::Nested::NestedType"
        let type_defs = result.definitions_by_name("NestedType");
        let type_def = type_defs.first().unwrap();
        let type_def_fqn = typescript_fqn_to_string(type_def.fqn.as_ref().unwrap());
        let type_def_range = type_def.range;
        assert_eq!(
            type_def_fqn, "MyNamespace::Nested::NestedType",
            "Type definition FQN should be MyNamespace::Nested::NestedType"
        );
        assert_eq!(
            type_def.name, "NestedType",
            "Type definition name should be NestedType"
        );
        assert_eq!(
            type_def_range,
            Range::new(Position::new(388, 11), Position::new(388, 36), (9278, 9303)),
            "Type definition range should be {type_def_range:?}"
        );

        let interfaces = result.definitions_of_type(&TypeScriptDefinitionType::Interface);
        println!("Interfaces: {:?}", interfaces.len());
        print_definitions(&interfaces);
        assert_eq!(interfaces.len(), 9, "Should find 9 interfaces");

        // Config definition FQN: "MyNamespace::Config"
        let config_defs = result.definitions_by_name("Config");
        let config_def = config_defs.first().unwrap();
        let config_def_fqn = typescript_fqn_to_string(config_def.fqn.as_ref().unwrap());
        let config_def_range = config_def.range;
        assert_eq!(
            config_def_fqn, "MyNamespace::Config",
            "Config definition FQN should be MyNamespace::Config"
        );
        assert_eq!(
            config_def.name, "Config",
            "Config definition name should be Config"
        );
        assert_eq!(
            config_def_range,
            Range::new(Position::new(379, 9), Position::new(381, 3), (9117, 9160)),
            "Config definition range should be {config_def_range:?}"
        );

        // FQN part range validation
        for part in config_def.fqn.as_ref().unwrap().iter() {
            if part.node_type == TypeScriptDefinitionType::Namespace {
                assert_eq!(
                    part.range,
                    Range::new(Position::new(378, 0), Position::new(390, 1), (9084, 9309)),
                    "Config definition range should be {:?}",
                    part.range
                );
            }
            if part.node_type == TypeScriptDefinitionType::Interface {
                assert_eq!(
                    part.range,
                    Range::new(Position::new(379, 9), Position::new(381, 3), (9117, 9160)),
                    "Config definition range should be {:?}",
                    part.range
                );
            }
        }

        let namespaces = result.definitions_of_type(&TypeScriptDefinitionType::Namespace);
        println!("Namespaces: {:?}", namespaces.len());
        print_definitions(&namespaces);
        assert_eq!(namespaces.len(), 2, "Should find 2 namespaces");
        // Namespace definition FQN: "MyNamespace"
        let namespace_defs = result.definitions_by_name("MyNamespace");
        let namespace_def = namespace_defs.first().unwrap();
        let namespace_def_fqn = typescript_fqn_to_string(namespace_def.fqn.as_ref().unwrap());
        let namespace_def_range = namespace_def.range;
        assert_eq!(
            namespace_def_fqn, "MyNamespace",
            "Namespace definition FQN should be MyNamespace"
        );
        assert_eq!(
            namespace_def_range,
            Range::new(Position::new(378, 0), Position::new(390, 1), (9084, 9309)),
            "Namespace definition range should be {namespace_def_range:?}"
        );

        // Check if namespace contains Config
        assert!(
            namespace_def_range.contains(&config_def_range.start),
            "Namespace definition range should contain Config definition range"
        );

        Ok(())
    }

    #[test]
    fn test_analyze_enums_typescript_code() -> crate::Result<()> {
        let analyzer = TypeScriptAnalyzer::new();
        let test_path = "src/typescript/fixtures/typescript/enums.ts";
        let result = get_analysis_result(&analyzer, test_path)?;

        // Check that we found definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");
        assert_eq!(result.definitions.len(), 23, "Should find 23 definitions");
        println!("Total # of Definitions: {:?}", result.definitions.len());

        // Check specific constructs
        let enums = result.definitions_of_type(&TypeScriptDefinitionType::Enum);
        println!("Enums: {:?}", enums.len());
        print_definitions(&enums);
        assert_eq!(enums.len(), 16, "Should find 16 enums");

        // Computed
        let enum_defs = result.definitions_by_name("Computed");
        let enum_def = enum_defs.first().unwrap();
        let enum_def_fqn = typescript_fqn_to_string(enum_def.fqn.as_ref().unwrap());
        let enum_def_range = enum_def.range;
        assert_eq!(
            enum_def_fqn, "Computed",
            "Enum definition FQN should be Computed"
        );
        assert_eq!(
            enum_def_range,
            Range::new(Position::new(14, 0), Position::new(14, 66), (387, 453)),
            "Enum definition range should be {enum_def_range:?}"
        );

        Ok(())
    }
}
