use crate::ParseResult;
use crate::analyzer::{AnalysisResult, Analyzer};
use crate::python::definitions::find_definitions;
use crate::python::fqn::{build_fqn_index, python_fqn_to_string};
use crate::python::imports::find_imports;
use crate::python::references::find_references;
use crate::python::symbol_table::visitor::build_symbol_table;
use crate::python::types::{
    PythonDefinitionType, PythonFqn, PythonImportType, PythonReferenceInfo,
};
use crate::rules::MatchWithNodes;

/// Type aliases for Python-specific analyzer and analysis result
pub type PythonAnalyzer = Analyzer<PythonFqn, PythonDefinitionType, PythonImportType>;
pub type PythonAnalysisResult =
    AnalysisResult<PythonFqn, PythonDefinitionType, PythonImportType, PythonReferenceInfo>;

impl PythonAnalyzer {
    pub fn analyze(
        &self,
        matches: &[MatchWithNodes],
        parser_result: &ParseResult,
    ) -> crate::Result<PythonAnalysisResult> {
        let node_fqn_map = build_fqn_index(&parser_result.ast);
        let definitions = find_definitions(matches, &node_fqn_map);
        let imports = find_imports(matches, &node_fqn_map);
        let symbol_table =
            build_symbol_table(&parser_result.ast, definitions.clone(), imports.clone());
        let references = find_references(&symbol_table);

        Ok(PythonAnalysisResult::new(definitions, imports, references))
    }
}

impl PythonAnalysisResult {
    /// Get FQN strings for all definitions that have them
    pub fn python_definition_fqn_strings(&self) -> Vec<String> {
        self.definition_fqn_strings(python_fqn_to_string)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::DefinitionLookup;
    use crate::parser::SupportedLanguage;
    use crate::rules::{RuleManager, run_rules};
    use crate::{LanguageParser, parser::GenericParser};

    #[test]
    fn test_analyzer_with_comprehensive_definitions_fixture() -> crate::Result<()> {
        let analyzer = PythonAnalyzer::new();
        let fixture_path = "src/python/fixtures/definitions.py";
        let python_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read definitions.py fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Python);
        let parse_result = parser.parse(&python_code, Some(fixture_path))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Python);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Verify we found definitions
        assert!(
            !result.definitions.is_empty(),
            "Should find definitions in definitions.py"
        );

        // Count by type
        let counts = result.count_definitions_by_type();
        println!("definitions.py analyzer counts: {counts:?}");

        // Verify all supported definition types are present
        assert!(
            counts.get(&PythonDefinitionType::Class).unwrap_or(&0) >= &4,
            "Should find at least 4 classes"
        );
        assert!(
            counts
                .get(&PythonDefinitionType::DecoratedClass)
                .unwrap_or(&0)
                >= &1,
            "Should find at least 1 decorated class"
        );
        assert!(
            counts.get(&PythonDefinitionType::Function).unwrap_or(&0) >= &5,
            "Should find at least 5 functions"
        );
        assert!(
            counts
                .get(&PythonDefinitionType::DecoratedFunction)
                .unwrap_or(&0)
                >= &1,
            "Should find at least 1 decorated function"
        );
        assert!(
            counts
                .get(&PythonDefinitionType::AsyncFunction)
                .unwrap_or(&0)
                >= &2,
            "Should find at least 2 async functions"
        );
        assert!(
            counts
                .get(&PythonDefinitionType::DecoratedAsyncFunction)
                .unwrap_or(&0)
                >= &1,
            "Should find at least 1 decorated async function"
        );
        assert!(
            counts.get(&PythonDefinitionType::Method).unwrap_or(&0) >= &2,
            "Should find at least 2 methods"
        );
        assert!(
            counts.get(&PythonDefinitionType::AsyncMethod).unwrap_or(&0) >= &1,
            "Should find at least 1 async method"
        );
        assert!(
            counts
                .get(&PythonDefinitionType::DecoratedMethod)
                .unwrap_or(&0)
                >= &1,
            "Should find at least 1 decorated method"
        );
        assert!(
            counts
                .get(&PythonDefinitionType::DecoratedAsyncMethod)
                .unwrap_or(&0)
                >= &1,
            "Should find at least 1 decorated async method"
        );
        assert!(
            counts.get(&PythonDefinitionType::Lambda).unwrap_or(&0) >= &4,
            "Should find at least 4 lambdas"
        );

        // Test specific definitions we expect
        let names = result.definition_names();
        let expected_definitions = [
            "simple_function",
            "generator_function",
            "decorated_function",
            "async_function",
            "async_generator_function",
            "decorated_async_function",
            "module_lambda",
            "outer_function",
            "inner_function",
            "inner_lambda",
            "SimpleClass",
            "DecoratedClass",
            "ClassWithMethods",
            "method",
            "self.attr_lambda",
            "async_method",
            "nested_method",
            "inner_method",
            "class_method",
            "async_class_method",
            "lambda_method",
            "OuterClass",
            "InnerClass",
        ];

        for expected_def in &expected_definitions {
            assert!(
                names.contains(expected_def),
                "Should find definition: {expected_def}"
            );
        }

        // Test FQN functionality
        let definitions = result.all_definitions();
        assert!(!definitions.is_empty(), "Should have definitions");

        let fqn_strings = result.python_definition_fqn_strings();
        assert!(!fqn_strings.is_empty(), "Should have FQN strings");

        // Verify we have good representation of each definition type
        let class_defs = result.definitions_of_type(&PythonDefinitionType::Class);
        let decorated_class_defs =
            result.definitions_of_type(&PythonDefinitionType::DecoratedClass);
        let function_defs = result.definitions_of_type(&PythonDefinitionType::Function);
        let decorated_function_defs =
            result.definitions_of_type(&PythonDefinitionType::DecoratedFunction);
        let async_function_defs = result.definitions_of_type(&PythonDefinitionType::AsyncFunction);
        let decorated_async_function_defs =
            result.definitions_of_type(&PythonDefinitionType::DecoratedAsyncFunction);
        let method_defs = result.definitions_of_type(&PythonDefinitionType::Method);
        let async_method_defs = result.definitions_of_type(&PythonDefinitionType::AsyncMethod);
        let decorated_method_defs =
            result.definitions_of_type(&PythonDefinitionType::DecoratedMethod);
        let decorated_async_method_defs =
            result.definitions_of_type(&PythonDefinitionType::DecoratedAsyncMethod);
        let lambda_defs = result.definitions_of_type(&PythonDefinitionType::Lambda);

        assert!(!class_defs.is_empty(), "Should find class definitions");
        assert!(
            !decorated_class_defs.is_empty(),
            "Should find decorated class definitions"
        );
        assert!(
            !function_defs.is_empty(),
            "Should find function definitions"
        );
        assert!(
            !decorated_function_defs.is_empty(),
            "Should find decorated function definitions"
        );
        assert!(
            !async_function_defs.is_empty(),
            "Should find async function definitions"
        );
        assert!(
            !decorated_async_function_defs.is_empty(),
            "Should find decorated async function definitions"
        );
        assert!(!method_defs.is_empty(), "Should find method definitions");
        assert!(
            !async_method_defs.is_empty(),
            "Should find async method definitions"
        );
        assert!(
            !decorated_method_defs.is_empty(),
            "Should find decorated method definitions"
        );
        assert!(
            !decorated_async_method_defs.is_empty(),
            "Should find decorated async method definitions"
        );
        assert!(!lambda_defs.is_empty(), "Should find lambda definitions");

        Ok(())
    }

    #[test]
    fn test_analyzer_with_comprehensive_imports_fixture() -> crate::Result<()> {
        let analyzer = PythonAnalyzer::new();
        let fixture_path = "src/python/fixtures/imports.py";
        let python_code = std::fs::read_to_string(fixture_path)
            .expect("Should be able to read imports.py fixture");

        let parser = GenericParser::default_for_language(SupportedLanguage::Python);
        let parse_result = parser.parse(&python_code, Some(fixture_path))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Python);
        let matches = run_rules(&parse_result.ast, Some(fixture_path), &rule_manager);
        let result = analyzer.analyze(&matches, &parse_result)?;

        // Verify we found imports
        assert!(
            !result.imports.is_empty(),
            "Should find imports in imports.py"
        );

        // Count by type
        let counts = result.count_imports_by_type();
        println!("imports.py analyzer counts: {counts:?}");

        // Verify all supported definition types are present
        assert!(
            counts.get(&PythonImportType::Import).unwrap_or(&0) >= &3,
            "Should find at least 3 regular imports"
        );
        assert!(
            counts.get(&PythonImportType::AliasedImport).unwrap_or(&0) >= &3,
            "Should find at least 3 aliased imports"
        );
        assert!(
            counts.get(&PythonImportType::FromImport).unwrap_or(&0) >= &4,
            "Should find at least 4 from imports"
        );
        assert!(
            counts
                .get(&PythonImportType::AliasedFromImport)
                .unwrap_or(&0)
                >= &4,
            "Should find at least 4 aliased from imports"
        );
        assert!(
            counts.get(&PythonImportType::WildcardImport).unwrap_or(&0) >= &1,
            "Should find at least 1 wildcard import"
        );
        assert!(
            counts.get(&PythonImportType::RelativeImport).unwrap_or(&0) >= &3,
            "Should find at least 3 relative imports"
        );
        assert!(
            counts
                .get(&PythonImportType::AliasedRelativeImport)
                .unwrap_or(&0)
                >= &3,
            "Should find at least 3 aliased relative imports"
        );
        assert!(
            counts
                .get(&PythonImportType::RelativeWildcardImport)
                .unwrap_or(&0)
                >= &1,
            "Should find at least 1 relative wildcard import"
        );
        assert!(
            counts.get(&PythonImportType::FutureImport).unwrap_or(&0) >= &3,
            "Should find at least 3 future imports"
        );
        assert!(
            counts
                .get(&PythonImportType::AliasedFutureImport)
                .unwrap_or(&0)
                >= &3,
            "Should find at least 3 aliased future imports"
        );

        Ok(())
    }
}

#[cfg(test)]
mod reference_resolution_tests {
    use super::*;
    use crate::parser::SupportedLanguage;
    use crate::references::ReferenceTarget;
    use crate::rules::{RuleManager, run_rules};
    use crate::{LanguageParser, parser::GenericParser};

    fn analyze_python_code(code: &str) -> crate::Result<PythonAnalysisResult> {
        let analyzer = PythonAnalyzer::new();
        let parser = GenericParser::default_for_language(SupportedLanguage::Python);
        let parse_result = parser.parse(code, Some("test.py"))?;
        let rule_manager = RuleManager::new(SupportedLanguage::Python);
        let matches = run_rules(&parse_result.ast, Some("test.py"), &rule_manager);
        analyzer.analyze(&matches, &parse_result)
    }

    fn get_reference_by_name<'a>(result: &'a PythonAnalysisResult, name: &'a str) -> Option<&'a PythonReferenceInfo> {
        result.references.iter().find(|r| r.name == name)
    }

    #[test]
    fn test_simple_function_reference() -> crate::Result<()> {
        let code = r#"
def foo():
    pass

foo()
"#;
        let result = analyze_python_code(code)?;
        
        // Should find the function call
        let reference = get_reference_by_name(&result, "foo()").expect("Should find foo() reference");
        
        // Should resolve to the function definition
        match &reference.target {
            ReferenceTarget::Resolved(target) => {
                match target {
                    crate::python::types::PythonTargetResolution::Definition(def_info) => {
                        assert_eq!(def_info.name, "foo".to_string());
                    }
                    _ => panic!("Expected Definition target"),
                }
            }
            _ => panic!("Expected resolved reference"),
        }
        
        Ok(())
    }

    #[test]
    fn test_method_call_on_instance() -> crate::Result<()> {
        let code = r#"
class MyClass:
    def method(self):
        pass

obj = MyClass()
obj.method()
"#;
        let result = analyze_python_code(code)?;
        
        // Should find the method call
        let reference = get_reference_by_name(&result, "obj.method()").expect("Should find obj.method() reference");
        
        // Should resolve to the method definition
        match &reference.target {
            ReferenceTarget::Resolved(target) => {
                match target {
                    crate::python::types::PythonTargetResolution::Definition(def_info) => {
                        assert_eq!(def_info.name, "method".to_string());
                    }
                    _ => panic!("Expected Definition target"),
                }
            }
            _ => panic!("Expected resolved reference"),
        }
        
        Ok(())
    }

    #[test]
    fn test_unresolved_reference() -> crate::Result<()> {
        let code = r#"
undefined_function()
"#;
        let result = analyze_python_code(code)?;
        
        let reference = get_reference_by_name(&result, "undefined_function()").expect("Should find undefined_function() reference");
        
        // Should be unresolved
        match &reference.target {
            ReferenceTarget::Unresolved() => {},
            _ => panic!("Expected unresolved reference"),
        }
        
        Ok(())
    }

    #[test]
    fn test_imported_function_reference() -> crate::Result<()> {
        let code = r#"
from math import sqrt
sqrt()
"#;
        let result = analyze_python_code(code)?;
        
        let reference = get_reference_by_name(&result, "sqrt()").expect("Should find sqrt() reference");
        
        // Should resolve to imported symbol
        match &reference.target {
            ReferenceTarget::Resolved(target) => {
                match target {
                    crate::python::types::PythonTargetResolution::ImportedSymbol(import_info) => {
                        assert!(import_info.identifier.as_ref().unwrap().name == "sqrt");
                    }
                    _ => panic!("Expected ImportedSymbol target"),
                }
            }
            _ => panic!("Expected resolved reference"),
        }
        
        Ok(())
    }

    #[test]
    fn test_aliased_import_reference() -> crate::Result<()> {
        let code = r#"
import numpy as np
np.array()
"#;
        let result = analyze_python_code(code)?;
        
        // This should result in a partial resolution since we can't resolve beyond the module
        let reference = get_reference_by_name(&result, "np.array()").expect("Should find np.array() reference");
        
        match &reference.target {
            ReferenceTarget::Resolved(target) => {
                match target {
                    crate::python::types::PythonTargetResolution::PartialResolution(partial) => {
                        assert_eq!(partial.symbol_chain.as_str(), "np.array()");
                        // The partial resolution should point to the import
                        match *partial.target {
                            crate::python::types::PythonTargetResolution::ImportedSymbol(_) => {},
                            _ => panic!("Expected ImportedSymbol in partial resolution"),
                        }
                    }
                    _ => panic!("Expected PartialResolution"),
                }
            }
            _ => panic!("Expected resolved reference"),
        }
        
        Ok(())
    }

    #[test]
    fn test_nested_function_scope() -> crate::Result<()> {
        let code = r#"
def outer():
    def inner():
        pass
    inner()

outer()
"#;
        let result = analyze_python_code(code)?;
        
        // Both function calls should be resolved
        let outer_ref = get_reference_by_name(&result, "outer()").expect("Should find outer() reference");
        let inner_ref = get_reference_by_name(&result, "inner()").expect("Should find inner() reference");
        
        match &outer_ref.target {
            ReferenceTarget::Resolved(_) => {},
            _ => panic!("outer() should be resolved"),
        }
        
        match &inner_ref.target {
            ReferenceTarget::Resolved(_) => {},
            _ => panic!("inner() should be resolved"),
        }
        
        Ok(())
    }

    #[test]
    fn test_class_method_types() -> crate::Result<()> {
        let code = r#"
class MyClass:
    def instance_method(self):
        pass
    
    @classmethod
    def class_method(cls):
        pass
    
    @staticmethod
    def static_method():
        pass

obj = MyClass()
obj.instance_method()
MyClass.class_method()
MyClass.static_method()
"#;
        let result = analyze_python_code(code)?;
        
        // All method calls should be resolved
        let instance_ref = get_reference_by_name(&result, "obj.instance_method()").expect("Should find instance method reference");
        let class_ref = get_reference_by_name(&result, "MyClass.class_method()").expect("Should find class method reference");
        let static_ref = get_reference_by_name(&result, "MyClass.static_method()").expect("Should find static method reference");
        
        for reference in [instance_ref, class_ref, static_ref] {
            match &reference.target {
                ReferenceTarget::Resolved(_) => {},
                _ => panic!("Method reference should be resolved"),
            }
        }
        
        Ok(())
    }

    #[test]
    fn test_lambda_reference() -> crate::Result<()> {
        let code = r#"
my_lambda = lambda x: x * 2
my_lambda()
"#;
        let result = analyze_python_code(code)?;
        
        let reference = get_reference_by_name(&result, "my_lambda()").expect("Should find my_lambda() reference");
        
        match &reference.target {
            ReferenceTarget::Resolved(target) => {
                match target {
                    crate::python::types::PythonTargetResolution::Definition(def_info) => {
                        // Lambda functions get special names
                        assert_eq!(def_info.name, "my_lambda".to_string());
                    }
                    _ => panic!("Expected Definition target"),
                }
            }
            _ => panic!("Expected resolved reference"),
        }
        
        Ok(())
    }

    #[test]
    fn test_conditional_binding() -> crate::Result<()> {
        let code = r#"
def foo():
    pass

def bar():
    pass

if True:
    x = foo
else:
    x = bar

x()
"#;
        let result = analyze_python_code(code)?;
        
        let reference = get_reference_by_name(&result, "x()").expect("Should find x() reference");
        
        // Should be ambiguous since x could be either foo or bar
        match &reference.target {
            ReferenceTarget::Ambiguous(targets) => {
                assert_eq!(targets.len(), 2, "Should have 2 possible targets");
            }
            _ => panic!("Expected ambiguous reference"),
        }
        
        Ok(())
    }

    #[test]
    fn test_chained_attribute_access() -> crate::Result<()> {
        let code = r#"
class A:
    def method_a(self):
        return self

class B:
    def get_a(self):
        return A()

b = B()
a = b.get_a()
a.method_a()
"#;
        let result = analyze_python_code(code)?;
        
        // Both method calls should be found
        let get_a_ref = get_reference_by_name(&result, "b.get_a()").expect("Should find b.get_a() reference");
        let method_a_ref = get_reference_by_name(&result, "a.method_a()").expect("Should find a.method_a() reference");
        
        match &get_a_ref.target {
            ReferenceTarget::Resolved(_) => {},
            _ => panic!("b.get_a() should be resolved"),
        }
        
        // a.method_a() might not resolve fully since we don't track return types
        // but it should at least be found as a reference
        assert!(method_a_ref.name == "a.method_a()");
        
        Ok(())
    }

    #[test]
    fn test_self_method_call() -> crate::Result<()> {
        let code = r#"
class MyClass:
    def method1(self):
        self.method2()
    
    def method2(self):
        pass
"#;
        let result = analyze_python_code(code)?;
        
        let reference = get_reference_by_name(&result, "self.method2()").expect("Should find self.method2() reference");
        println!("reference {reference:?}");
        match &reference.target {
            ReferenceTarget::Resolved(target) => {
                match target {
                    crate::python::types::PythonTargetResolution::Definition(def_info) => {
                        assert_eq!(def_info.name, "method2".to_string());
                    }
                    _ => panic!("Expected Definition target"),
                }
            }
            _ => panic!("Expected resolved reference"),
        }
        
        Ok(())
    }

    #[test]
    fn test_for_loop_variable() -> crate::Result<()> {
        let code = r#"
def process():
    pass

items = [1, 2, 3]
for item in items:
    process()
"#;
        let result = analyze_python_code(code)?;
        
        // The function call inside the loop should still resolve
        let reference = get_reference_by_name(&result, "process()").expect("Should find process() reference");
        
        match &reference.target {
            ReferenceTarget::Resolved(_) => {},
            _ => panic!("process() should be resolved"),
        }
        
        Ok(())
    }

    #[test]
    fn test_reassignment() -> crate::Result<()> {
        let code = r#"
def foo():
    pass

def bar():
    pass

x = foo
x = bar
x()
"#;
        let result = analyze_python_code(code)?;
        
        let reference = get_reference_by_name(&result, "x()").expect("Should find x() reference");
        
        // Should resolve to bar (the latest assignment)
        match &reference.target {
            ReferenceTarget::Resolved(target) => {
                match target {
                    crate::python::types::PythonTargetResolution::Definition(def_info) => {
                        assert_eq!(def_info.name, "bar".to_string());
                    }
                    _ => panic!("Expected Definition target"),
                }
            }
            _ => panic!("Expected resolved reference"),
        }
        
        Ok(())
    }

    #[test]
    fn test_global_vs_local_scope() -> crate::Result<()> {
        let code = r#"
def global_func():
    pass

def outer():
    def global_func():  # Shadows the global
        pass
    global_func()

global_func()
"#;
        let result = analyze_python_code(code)?;
        
        // Both calls should be resolved (to different targets)
        let references: Vec<_> = result.references.iter()
            .filter(|r| r.name == "global_func()")
            .collect();
        
        assert_eq!(references.len(), 2, "Should find 2 global_func() calls");
        
        for reference in references {
            match &reference.target {
                ReferenceTarget::Resolved(_) => {},
                _ => panic!("global_func() should be resolved"),
            }
        }
        
        Ok(())
    }

    #[test]
    fn test_try_except_bindings() -> crate::Result<()> {
        let code = r#"
def foo():
    pass

def bar():
    pass

try:
    x = foo
except:
    x = bar

x()
"#;
        let result = analyze_python_code(code)?;
        
        let reference = get_reference_by_name(&result, "x()").expect("Should find x() reference");
        
        // Should be ambiguous since x could be either foo or bar
        match &reference.target {
            ReferenceTarget::Ambiguous(targets) => {
                assert_eq!(targets.len(), 2, "Should have 2 possible targets");
            }
            _ => panic!("Expected ambiguous reference"),
        }
        
        Ok(())
    }

    #[test]
    fn test_comprehension_scope() -> crate::Result<()> {
        let code = r#"
def process(x):
    pass

result = [process(i) for i in range(10)]
"#;
        let result = analyze_python_code(code)?;
        
        let reference = get_reference_by_name(&result, "process()").expect("Should find process(i) reference");
        println!("reference {reference:?}");
        match &reference.target {
            ReferenceTarget::Resolved(_) => {},
            _ => panic!("process(i) should be resolved"),
        }
        
        Ok(())
    }

    #[test]
    fn test_nested_class_reference() -> crate::Result<()> {
        let code = r#"
class Outer:
    class Inner:
        def inner_method(self):
            pass

obj = Outer.Inner()
obj.inner_method()
"#;
        let result = analyze_python_code(code)?;
        
        // The Outer.Inner() call should be found
        let constructor_ref = get_reference_by_name(&result, "Outer.Inner()");
        assert!(constructor_ref.is_some(), "Should find Outer.Inner() reference");
        
        // The method call should be found
        let method_ref = get_reference_by_name(&result, "obj.inner_method()");
        assert!(method_ref.is_some(), "Should find obj.inner_method() reference");
        
        Ok(())
    }

    #[test]
    fn test_decorator_reference() -> crate::Result<()> {
        let code = r#"
def my_decorator(func):
    return func

@my_decorator
def decorated():
    pass

decorated()
"#;
        let result = analyze_python_code(code)?;
        
        let reference = get_reference_by_name(&result, "decorated()").expect("Should find decorated() reference");
        
        match &reference.target {
            ReferenceTarget::Resolved(target) => {
                match target {
                    crate::python::types::PythonTargetResolution::Definition(def_info) => {
                        assert_eq!(def_info.name, "decorated".to_string());
                    }
                    _ => panic!("Expected Definition target"),
                }
            }
            _ => panic!("Expected resolved reference"),
        }
        
        Ok(())
    }

    #[test]
    fn test_multiple_imports_same_name() -> crate::Result<()> {
        let code = r#"
from module1 import func
from module2 import func  # Shadows the first import

func()
"#;
        let result = analyze_python_code(code)?;
        
        let reference = get_reference_by_name(&result, "func()").expect("Should find func() reference");
        
        // Should resolve to the second import (latest binding)
        match &reference.target {
            ReferenceTarget::Resolved(target) => {
                match target {
                    crate::python::types::PythonTargetResolution::ImportedSymbol(import_info) => {
                        // Should resolve to module2.func
                        assert!(import_info.import_path.contains("module2"));
                    }
                    _ => panic!("Expected ImportedSymbol target"),
                }
            }
            _ => panic!("Expected resolved reference"),
        }
        
        Ok(())
    }

    #[test]
    fn test_walrus_operator_reference() -> crate::Result<()> {
        let code = r#"
def get_value():
    return 42

if (x := get_value()):
    pass

get_value()
"#;
        let result = analyze_python_code(code)?;
        
        // Both calls to get_value() should be found and resolved
        let references: Vec<_> = result.references.iter()
            .filter(|r| r.name == "get_value()")
            .collect();
        
        assert_eq!(references.len(), 2, "Should find 2 get_value() calls");
        
        for reference in references {
            match &reference.target {
                ReferenceTarget::Resolved(_) => {},
                _ => panic!("get_value() should be resolved"),
            }
        }
        
        Ok(())
    }

    #[test]
    fn test_reference_count() -> crate::Result<()> {
        let code = r#"
def func1():
    pass

def func2():
    func1()
    func1()

func1()
func2()
"#;
        let result = analyze_python_code(code)?;
        
        // Should find 3 calls to func1() and 1 call to func2()
        let func1_refs: Vec<_> = result.references.iter()
            .filter(|r| r.name == "func1()")
            .collect();
        let func2_refs: Vec<_> = result.references.iter()
            .filter(|r| r.name == "func2()")
            .collect();
        
        assert_eq!(func1_refs.len(), 3, "Should find 3 func1() calls");
        assert_eq!(func2_refs.len(), 1, "Should find 1 func2() call");
        
        Ok(())
    }
}