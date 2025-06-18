use crate::rules::MatchWithNodes;
use crate::typescript::definitions::{find_definitions, DefinitionInfo};
use crate::typescript::fqn::build_fqn_and_node_indices;
use crate::ParseResult;

pub const TS_FQN_SEPARATOR: &str = "::";

/// Main analyzer for JS/TS code that extracts AST data
pub struct TypeScriptAnalyzer {}

/// Result of analyzing JS/TS code
pub struct TypeScriptAnalysisResult {
    /// All definitions found in the code
    pub definitions: Vec<DefinitionInfo>,
}

impl Default for TypeScriptAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl TypeScriptAnalyzer {
    /// Create a new TypeScript analyzer
    pub fn new() -> Self {
        Self {}
    }

    /// Analyze Typescript code and extract definitions with FQN computation
    pub fn analyze(
        &self,
        matches: &[MatchWithNodes],
        parser_result: &ParseResult,
    ) -> crate::Result<TypeScriptAnalysisResult> {
        let ts_node_fqn_map = build_fqn_and_node_indices(&parser_result.ast);
        // Extract definitions using the unified function with FQN computation
        let definitions = find_definitions(matches, &ts_node_fqn_map);

        Ok(TypeScriptAnalysisResult { definitions })
    }
}

impl TypeScriptAnalysisResult {
    /// Get definitions of a specific type
    pub fn definitions_of_type(
        &self,
        def_type: &crate::typescript::definitions::DefinitionType,
    ) -> Vec<&DefinitionInfo> {
        self.definitions
            .iter()
            .filter(|def| &def.definition_type == def_type)
            .collect()
    }

    /// Get definitions by name (case-sensitive)
    pub fn definitions_by_name(&self, name: &str) -> Vec<&DefinitionInfo> {
        self.definitions
            .iter()
            .filter(|def| def.name == name)
            .collect()
    }

    /// Count definitions by type
    pub fn count_by_type(
        &self,
    ) -> std::collections::HashMap<crate::typescript::definitions::DefinitionType, usize> {
        let mut counts = std::collections::HashMap::new();
        for def in &self.definitions {
            *counts.entry(def.definition_type).or_insert(0) += 1;
        }
        counts
    }

    /// Get all definition names
    pub fn definition_names(&self) -> Vec<&str> {
        self.definitions
            .iter()
            .map(|def| def.name.as_str())
            .collect()
    }

    /// Get all definitions with FQNs
    pub fn definitions_with_fqn(&self) -> Vec<&DefinitionInfo> {
        self.definitions
            .iter()
            .filter(|def| def.fqn.is_some())
            .collect()
    }

    /// Get FQN strings for all definitions that have them
    pub fn fqn_strings(&self) -> Vec<String> {
        self.definitions
            .iter()
            .filter_map(|def| def.fqn.as_ref().map(|fqn| fqn.to_string(TS_FQN_SEPARATOR)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::SupportedLanguage;
    use crate::rules::{run_rules, RuleManager};
    use crate::{parser::GenericParser, typescript::definitions::DefinitionType, LanguageParser};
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

    fn print_definitions(result: &Vec<&DefinitionInfo>) {
        let mut num_without_fqn = 0;
        for def in result {
            if let Some(fqn) = &def.fqn {
                println!("Definition FQN: {:?}", fqn.to_string(TS_FQN_SEPARATOR));
            } else {
                // println!("Definition without FQN: {}", def.name);
                num_without_fqn += 1;
            }
        }
        if num_without_fqn > 0 {
            println!("Number of definitions without FQN: {}", num_without_fqn);
        }
        println!("--------------------------------");
    }

    #[test]
    fn test_analyze_simple_js_code() -> crate::Result<()> {
        let analyzer = TypeScriptAnalyzer::new();
        let fqn_separator = TS_FQN_SEPARATOR;
        let test_path = "src/typescript/fixtures/javascript/sample.js";
        let result = get_analysis_result(&analyzer, test_path)?;

        // Check that we found definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");
        println!("Total # of Definitions: {:?}", result.definitions.len());

        // Check specific constructs
        let classes: Vec<&DefinitionInfo> = result.definitions_of_type(&DefinitionType::Class);
        println!("Classes: {:?}", classes.len());
        print_definitions(&classes);

        // Class FQN tests + class methods
        let class_defs = result.definitions_by_name("BaseAuthController");
        let class_def = class_defs.first().unwrap();
        let class_def_fqn = class_def.fqn.as_ref().unwrap().to_string(fqn_separator);
        assert_eq!(
            class_def_fqn, "BaseAuthController",
            "Class definition FQN should be BaseAuthController"
        );
        assert_eq!(
            class_def.name, "BaseAuthController",
            "Class definition name should be BaseAuthController"
        );
        assert_eq!(
            class_def.definition_type,
            DefinitionType::Class,
            "Class definition type should be Class"
        );

        let class_defs_2 = result.definitions_by_name("findForGitClient");
        let class_def_2 = class_defs_2.first().unwrap();
        let class_def_2_fqn = class_def_2.fqn.as_ref().unwrap().to_string(fqn_separator);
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
            DefinitionType::Method,
            "Class definition type should be Method"
        );

        let methods = result.definitions_of_type(&DefinitionType::Method);
        println!("Methods: {:?}", methods.len());
        print_definitions(&methods);

        let functions: Vec<&DefinitionInfo> = result.definitions_of_type(&DefinitionType::Function);
        println!("Functions: {:?}", functions.len());
        print_definitions(&functions);

        let arrow_functions = result.definitions_of_type(&DefinitionType::NamedArrowFunction);
        println!("Arrow Functions: {:?}", arrow_functions.len());
        print_definitions(&arrow_functions);

        Ok(())
    }

    #[test]
    fn test_js_analyze_edge_cases_functions() -> crate::Result<()> {
        let analyzer = TypeScriptAnalyzer::new();
        let fqn_separator = TS_FQN_SEPARATOR;
        let test_path = "src/typescript/fixtures/javascript/functions.js";
        let result = get_analysis_result(&analyzer, test_path)?;

        // Check that we found definitions
        assert!(!result.definitions.is_empty(), "Should find definitions");
        println!("Total # of Definitions: {:?}", result.definitions.len());

        // make sure we find all functions
        let functions: Vec<&DefinitionInfo> = result.definitions_of_type(&DefinitionType::Function);
        println!("Functions: {:?}", functions.len());
        assert_eq!(functions.len(), 7, "Should find 7 functions");
        print_definitions(&functions);

        // make sure nested function has correct FQN
        let nested_defs = result.definitions_by_name("nested");
        let nested_def = nested_defs.first().unwrap();
        let nested_def_fqn = nested_def.fqn.as_ref().unwrap().to_string(fqn_separator);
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
            DefinitionType::Function,
            "Nested definition type should be Function"
        );

        // mixed nesting FQN (making sure anonymous functions are not included)
        let mixed_nesting_defs: Vec<&DefinitionInfo> = result.definitions_by_name("mixedNesting");
        let mixed_nesting_def = mixed_nesting_defs.first().unwrap();
        let mixed_nesting_def_fqn = mixed_nesting_def
            .fqn
            .as_ref()
            .unwrap()
            .to_string(fqn_separator);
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
            DefinitionType::NamedFunctionExpression,
            "Mixed nesting definition type should be Function"
        );

        // make sure we find all arrow functions
        let arrow_functions = result.definitions_of_type(&DefinitionType::NamedArrowFunction);
        println!("Arrow Functions: {:?}", arrow_functions.len());
        assert_eq!(arrow_functions.len(), 21, "Should find 21 arrow functions");
        print_definitions(&arrow_functions);

        // make sure we find all named function expressions
        let named_functions_exprs =
            result.definitions_of_type(&DefinitionType::NamedFunctionExpression);
        println!(
            "Named Functions Expressions: {:?}",
            named_functions_exprs.len()
        );
        assert_eq!(
            named_functions_exprs.len(),
            8,
            "Should find 8 named function expressions"
        );
        print_definitions(&named_functions_exprs);

        // make sure we find all named generator functions
        let named_generator_functions =
            result.definitions_of_type(&DefinitionType::NamedGeneratorFunctionExpression);
        println!(
            "Named Generator Functions: {:?}",
            named_generator_functions.len()
        );
        assert_eq!(
            named_generator_functions.len(),
            1,
            "Should find 1 named generator function"
        );
        print_definitions(&named_generator_functions);

        // EXTRA: Test getters and setters
        let methods = result.definitions_of_type(&DefinitionType::Method);
        println!("Methods: {:?}", methods.len());
        assert_eq!(methods.len(), 5, "Should find 5 class methods");
        print_definitions(&methods);

        let unique_types = result
            .definitions
            .iter()
            .map(|def| def.definition_type)
            .collect::<std::collections::HashSet<_>>();
        println!("Unique Types: {:?}", unique_types.len());
        println!("Unique Types: {:?}", unique_types);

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

        // Check specific constructs
        let classes: Vec<&DefinitionInfo> = result.definitions_of_type(&DefinitionType::Class);
        println!("Classes: {:?}", classes.len());
        print_definitions(&classes);
        assert_eq!(classes.len(), 12, "Should find 12 classes");

        let class_exprs = result.definitions_of_type(&DefinitionType::NamedClassExpression);
        println!("Class Expressions: {:?}", class_exprs.len());
        print_definitions(&class_exprs);
        assert_eq!(class_exprs.len(), 3, "Should find 3 class expressions");

        let methods = result.definitions_of_type(&DefinitionType::Method);
        println!("Methods: {:?}", methods.len());
        print_definitions(&methods);
        assert_eq!(methods.len(), 35, "Should find 35 class methods");

        // assigned class fields (arrow funcs, func exprs, generator funcs)
        let class_arrow_funcs = result.definitions_of_type(&DefinitionType::NamedArrowFunction);
        println!("Class Arrow Functions: {:?}", class_arrow_funcs.len());
        print_definitions(&class_arrow_funcs);
        assert_eq!(
            class_arrow_funcs.len(),
            3,
            "Should find 3 class arrow functions"
        );

        let class_func_exprs = result.definitions_of_type(&DefinitionType::NamedFunctionExpression);
        println!("Class Function Expressions: {:?}", class_func_exprs.len());
        print_definitions(&class_func_exprs);
        assert_eq!(
            class_func_exprs.len(),
            1,
            "Should find 1 class function expression"
        );

        let class_generator_funcs =
            result.definitions_of_type(&DefinitionType::NamedGeneratorFunctionExpression);
        println!(
            "Class Generator Functions: {:?}",
            class_generator_funcs.len()
        );
        print_definitions(&class_generator_funcs);
        assert_eq!(
            class_generator_funcs.len(),
            1,
            "Should find 1 class generator function"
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
        println!("Total # of Definitions: {:?}", result.definitions.len());

        // Check specific constructs
        let types = result.definitions_of_type(&DefinitionType::Type);
        println!("Types: {:?}", types.len());
        print_definitions(&types);

        let interfaces = result.definitions_of_type(&DefinitionType::Interface);
        println!("Interfaces: {:?}", interfaces.len());
        print_definitions(&interfaces);

        let namespaces = result.definitions_of_type(&DefinitionType::Namespace);
        println!("Namespaces: {:?}", namespaces.len());
        print_definitions(&namespaces);
        Ok(())
    }
}
