use crate::imports::{ImportIdentifier, ImportedSymbolInfo};
use crate::ruby::types::{
    RubyFqn, RubyFqnPart, RubyImportType, constant_names, method_names, node_types,
};
use crate::utils::node_to_range;
use ast_grep_core::Node;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_language::SupportLang;
use smallvec::SmallVec;

pub type RubyImportedSymbolInfo = ImportedSymbolInfo<RubyImportType, RubyFqn>;

type ScopeStack = SmallVec<[RubyFqnPart; 8]>;

pub fn detect_import_call(
    node: &Node<StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
) -> Option<RubyImportedSymbolInfo> {
    let method_node = node.field(node_types::METHOD)?;
    let method_name = method_node.text();

    // Handle calls with explicit receiver (e.g., Kernel.require)
    if let Some(receiver) = node.field(node_types::RECEIVER) {
        if receiver.kind().as_ref() == node_types::CONSTANT
            && receiver.text() == constant_names::KERNEL
        {
            return match method_name.as_ref() {
                method_names::REQUIRE => {
                    extract_path_import(node, current_scope, RubyImportType::Require)
                }
                method_names::LOAD => {
                    extract_path_import(node, current_scope, RubyImportType::Load)
                }
                _ => None,
            };
        }
        return None;
    }

    // Handle direct method calls
    match method_name.as_ref() {
        method_names::REQUIRE => extract_path_import(node, current_scope, RubyImportType::Require),
        method_names::REQUIRE_RELATIVE => {
            extract_path_import(node, current_scope, RubyImportType::RequireRelative)
        }
        method_names::LOAD => extract_path_import(node, current_scope, RubyImportType::Load),
        method_names::AUTOLOAD => extract_autoload_import(node, current_scope),
        _ => None,
    }
}

fn extract_path_import(
    node: &Node<StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    import_type: RubyImportType,
) -> Option<RubyImportedSymbolInfo> {
    let arguments = node
        .field(node_types::ARGUMENTS)
        .or_else(|| node.field(node_types::ARGUMENT_LIST))?;

    let first_arg = arguments.children().find(|child| {
        matches!(
            child.kind().as_ref(),
            node_types::STRING | node_types::IDENTIFIER
        )
    })?;

    let import_path = first_arg.text().into_owned();
    let range = node_to_range(&first_arg);

    let scope = if current_scope.is_empty() {
        None
    } else {
        Some(RubyFqn::new(current_scope.clone()))
    };

    Some(RubyImportedSymbolInfo {
        import_type,
        import_path: import_path.clone(),
        identifier: Some(ImportIdentifier {
            name: import_path,
            alias: None,
        }),
        range,
        scope,
    })
}

fn extract_autoload_import(
    node: &Node<StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
) -> Option<RubyImportedSymbolInfo> {
    let arguments = node
        .field(node_types::ARGUMENTS)
        .or_else(|| node.field(node_types::ARGUMENT_LIST))?;

    // Find the symbol and string arguments, skipping punctuation
    let symbol_arg = arguments
        .children()
        .find(|child| child.kind().as_ref() == node_types::SIMPLE_SYMBOL)?;
    let string_arg = arguments
        .children()
        .find(|child| child.kind().as_ref() == node_types::STRING)?;

    // Extract constant name and import path
    let constant_name = symbol_arg.text().into_owned();
    let import_path = string_arg.text().into_owned();
    let path_node = string_arg.clone();

    let range = node_to_range(&path_node);

    let scope = if current_scope.is_empty() {
        None
    } else {
        Some(RubyFqn::new(current_scope.clone()))
    };

    Some(RubyImportedSymbolInfo {
        import_type: RubyImportType::Autoload,
        import_path,
        identifier: Some(ImportIdentifier {
            name: constant_name,
            alias: None,
        }),
        range,
        scope,
    })
}

#[cfg(test)]
mod import_tests {
    use super::*;
    use crate::imports::ImportIdentifier;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::ruby::fqn::build_fqn_and_node_indices;
    use crate::ruby::types::RubyImportType;

    fn test_import_extraction(
        code: &str,
        expected_imported_symbols: Vec<(RubyImportType, &str, ImportIdentifier)>, // (import_type, import_path, identifier)
    ) {
        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(code, Some("test.rb")).unwrap();

        let (_, _, _, imported_symbols) = build_fqn_and_node_indices(&parse_result.ast);

        assert_eq!(
            imported_symbols.len(),
            expected_imported_symbols.len(),
            "Expected {} imported symbols, found {}",
            expected_imported_symbols.len(),
            imported_symbols.len()
        );
        for (expected_type, expected_path, expected_identifier) in expected_imported_symbols {
            let _matching_symbol = imported_symbols
                .iter()
                .find(|i| {
                    i.import_type == expected_type
                        && i.import_path == expected_path
                        && i.identifier == Some(expected_identifier.clone())
                })
                .unwrap_or_else(|| {
                    panic!(
                        "Could not find: type={:?}, path={}, name={:?}, alias={:?}",
                        expected_type,
                        expected_path,
                        expected_identifier.name,
                        expected_identifier.alias
                    )
                });
        }
    }

    #[test]
    fn test_require_imports() {
        let code = r#"
require 'json'
require 'net/http'
require 'activerecord'
        "#;
        let expected_imported_symbols = vec![
            (
                RubyImportType::Require,
                "'json'",
                ImportIdentifier {
                    name: "'json'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::Require,
                "'net/http'",
                ImportIdentifier {
                    name: "'net/http'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::Require,
                "'activerecord'",
                ImportIdentifier {
                    name: "'activerecord'".to_string(),
                    alias: None,
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols);
    }

    #[test]
    fn test_require_relative_imports() {
        let code = r#"
require_relative '../models/user'
require_relative './config/database'
require_relative 'helpers'
        "#;
        let expected_imported_symbols = vec![
            (
                RubyImportType::RequireRelative,
                "'../models/user'",
                ImportIdentifier {
                    name: "'../models/user'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::RequireRelative,
                "'./config/database'",
                ImportIdentifier {
                    name: "'./config/database'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::RequireRelative,
                "'helpers'",
                ImportIdentifier {
                    name: "'helpers'".to_string(),
                    alias: None,
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols);
    }

    #[test]
    fn test_load_imports() {
        let code = r#"
load 'script.rb'
load './config/settings.rb'
        "#;
        let expected_imported_symbols = vec![
            (
                RubyImportType::Load,
                "'script.rb'",
                ImportIdentifier {
                    name: "'script.rb'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::Load,
                "'./config/settings.rb'",
                ImportIdentifier {
                    name: "'./config/settings.rb'".to_string(),
                    alias: None,
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols);
    }

    #[test]
    fn test_autoload_imports() {
        let code = r#"
autoload :MyClass, 'my_class'
autoload :SomeModule, 'lib/some_module'
        "#;
        let expected_imported_symbols = vec![
            (
                RubyImportType::Autoload,
                "'my_class'",
                ImportIdentifier {
                    name: ":MyClass".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::Autoload,
                "'lib/some_module'",
                ImportIdentifier {
                    name: ":SomeModule".to_string(),
                    alias: None,
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols);
    }

    #[test]
    fn test_mixed_imports() {
        let code = r#"
require 'json'
require_relative '../models/user'
load 'script.rb'
autoload :MyClass, 'my_class'
        "#;
        let expected_imported_symbols = vec![
            (
                RubyImportType::Require,
                "'json'",
                ImportIdentifier {
                    name: "'json'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::RequireRelative,
                "'../models/user'",
                ImportIdentifier {
                    name: "'../models/user'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::Load,
                "'script.rb'",
                ImportIdentifier {
                    name: "'script.rb'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::Autoload,
                "'my_class'",
                ImportIdentifier {
                    name: ":MyClass".to_string(),
                    alias: None,
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols);
    }

    #[test]
    fn test_comprehensive_imports() {
        let code = r#"
# Basic patterns
require 'json'
require_relative '../models/user'
load 'script.rb'
autoload :MyClass, 'my_class'

# With parentheses
require('net/http')
require_relative('./config/database')
load('settings.rb')
autoload(:SomeModule, 'lib/some_module')

# Kernel explicit calls
Kernel.require 'openssl'
Kernel.load 'kernel_script.rb'

# Load with force reload
load 'config.rb', true

# Nested paths
require 'active_record/base'
require_relative '../../../shared/utils'
        "#;
        let expected_imported_symbols = vec![
            // Basic patterns
            (
                RubyImportType::Require,
                "'json'",
                ImportIdentifier {
                    name: "'json'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::RequireRelative,
                "'../models/user'",
                ImportIdentifier {
                    name: "'../models/user'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::Load,
                "'script.rb'",
                ImportIdentifier {
                    name: "'script.rb'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::Autoload,
                "'my_class'",
                ImportIdentifier {
                    name: ":MyClass".to_string(),
                    alias: None,
                },
            ),
            // With parentheses (clean paths without parentheses)
            (
                RubyImportType::Require,
                "'net/http'",
                ImportIdentifier {
                    name: "'net/http'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::RequireRelative,
                "'./config/database'",
                ImportIdentifier {
                    name: "'./config/database'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::Load,
                "'settings.rb'",
                ImportIdentifier {
                    name: "'settings.rb'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::Autoload,
                "'lib/some_module'",
                ImportIdentifier {
                    name: ":SomeModule".to_string(),
                    alias: None,
                },
            ),
            // Kernel explicit calls
            (
                RubyImportType::Require,
                "'openssl'",
                ImportIdentifier {
                    name: "'openssl'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::Load,
                "'kernel_script.rb'",
                ImportIdentifier {
                    name: "'kernel_script.rb'".to_string(),
                    alias: None,
                },
            ),
            // Load with force reload (only the path, not the extra argument)
            (
                RubyImportType::Load,
                "'config.rb'",
                ImportIdentifier {
                    name: "'config.rb'".to_string(),
                    alias: None,
                },
            ),
            // Nested paths
            (
                RubyImportType::Require,
                "'active_record/base'",
                ImportIdentifier {
                    name: "'active_record/base'".to_string(),
                    alias: None,
                },
            ),
            (
                RubyImportType::RequireRelative,
                "'../../../shared/utils'",
                ImportIdentifier {
                    name: "'../../../shared/utils'".to_string(),
                    alias: None,
                },
            ),
        ];
        test_import_extraction(code, expected_imported_symbols);
    }

    #[test]
    fn test_import_scopes_with_fqn_integration() {
        let ruby_code = r#"
# Top-level imports (no scope)
require 'json'
require_relative '../config/database'

class MyClass
  # Imports inside class
  require 'activerecord'
  load 'class_helper.rb'
  
  def initialize
    # Import inside method within class
    require 'debug'
  end
  
  class << self
    # Import inside singleton class
    autoload :Validator, 'validators/my_validator'
  end
end

module MyModule
  # Import inside module
  require_relative './module_helper'
  
  def self.setup
    # Import inside module method
    load 'setup.rb'
  end
  
  class NestedClass
    # Import inside nested class within module
    require 'nested_dependency'
  end
end

def top_level_method
  # Import inside top-level method
  require 'method_dependency'
end
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser.parse(ruby_code, Some("test_scopes.rb")).unwrap();

        let (_, _, _, imported_symbols) = build_fqn_and_node_indices(&parse_result.ast);

        let find_import_by_path = |path: &str| -> &RubyImportedSymbolInfo {
            imported_symbols
                .iter()
                .find(|symbol| symbol.import_path == path)
                .unwrap_or_else(|| panic!("Should find import: {path}"))
        };

        let get_scope_parts = |import: &RubyImportedSymbolInfo| -> Vec<String> {
            match &import.scope {
                Some(scope) => scope
                    .parts
                    .iter()
                    .map(|part| part.node_name.clone())
                    .collect(),
                None => vec![],
            }
        };

        let top_level_imports = ["'json'", "'../config/database'"];
        for expected_path in &top_level_imports {
            let import = find_import_by_path(expected_path);
            assert!(
                import.scope.is_none(),
                "Top-level import {} should have no scope, got {:?}",
                expected_path,
                get_scope_parts(import)
            );
        }

        let assert_import_has_scope = |path: &str, expected_scope: &[&str]| {
            let import = find_import_by_path(path);
            let actual_scope = get_scope_parts(import);
            let expected_scope_strings: Vec<String> =
                expected_scope.iter().map(|s| s.to_string()).collect();

            assert_eq!(
                actual_scope, expected_scope_strings,
                "Import {path} should have scope {expected_scope_strings:?}, got {actual_scope:?}"
            );
        };

        assert_import_has_scope("'activerecord'", &["MyClass"]);

        assert_import_has_scope("'debug'", &["MyClass", "initialize"]);
        assert_import_has_scope("'method_dependency'", &["top_level_method"]);
        assert_import_has_scope("'./module_helper'", &["MyModule"]);
        assert_import_has_scope("'setup.rb'", &["MyModule", "setup"]);
        assert_import_has_scope("'nested_dependency'", &["MyModule", "NestedClass"]);
    }

    #[test]
    fn test_fqn_based_import_detection() {
        let ruby_code = r#"
require 'json'
require_relative '../models/user'
load 'script.rb'
autoload :MyClass, 'my_class'

class MyClass
  require 'activerecord'
  autoload :Validator, 'validators/my_validator'
end
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let parse_result = parser
            .parse(ruby_code, Some("test_fqn_imports.rb"))
            .unwrap();

        let (_, _, _, fqn_imports) =
            crate::ruby::fqn::build_fqn_and_node_indices(&parse_result.ast);

        // Helper to find exact import match
        let find_exact_import = |expected_type: RubyImportType, expected_path: &str| {
            fqn_imports
                .iter()
                .find(|import| {
                    import.import_type == expected_type && import.import_path == expected_path
                })
                .unwrap_or_else(|| {
                    panic!("Should find exact match for {expected_type:?} '{expected_path}'")
                })
        };

        // Verify scoping works correctly by checking specific expected imports
        // Top-level imports (should have no scope)
        let expected_top_level = [
            (RubyImportType::Require, "'json'"),
            (RubyImportType::RequireRelative, "'../models/user'"),
            (RubyImportType::Load, "'script.rb'"),
            (RubyImportType::Autoload, "'my_class'"),
        ];

        for (import_type, path) in expected_top_level {
            let import = find_exact_import(import_type, path);
            assert!(
                import.scope.is_none(),
                "Import {path} should be top-level (no scope)"
            );
        }

        // Scoped imports (should have MyClass scope)
        let expected_scoped = [
            (RubyImportType::Require, "'activerecord'"),
            (RubyImportType::Autoload, "'validators/my_validator'"),
        ];

        for (import_type, path) in expected_scoped {
            let import = find_exact_import(import_type, path);
            assert!(import.scope.is_some(), "Import {path} should be scoped");
        }
    }
}
