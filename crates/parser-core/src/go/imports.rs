use ast_grep_core::Node;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_language::SupportLang;

use crate::go::types::{GoImportType, GoImportedSymbolInfo};
use crate::imports::ImportIdentifier;
use crate::utils::node_to_range;

/// Extract all import statements from a Go file
///
/// # Arguments
/// * `node` - The root AST node to search for imports
/// * `imports` - Vector to store extracted import information
pub fn extract_imports(node: &Node<StrDoc<SupportLang>>, imports: &mut Vec<GoImportedSymbolInfo>) {
    if node.kind().as_ref() == "import_declaration" {
        extract_import_declaration(node, imports);
    }

    // Recurse through children
    for child in node.children() {
        extract_imports(&child, imports);
    }
}

/// Extract import information from an import_declaration node
fn extract_import_declaration(
    node: &Node<StrDoc<SupportLang>>,
    imports: &mut Vec<GoImportedSymbolInfo>,
) {
    // Go imports can be:
    // 1. Single import: import "fmt"
    // 2. Grouped imports: import ( "fmt" "os" )
    // 3. Aliased imports: import f "fmt"
    // 4. Blank imports: import _ "database/sql"
    // 5. Dot imports: import . "math"

    for child in node.children() {
        let kind = child.kind();
        if kind.as_ref() == "import_spec" || kind.as_ref() == "import_spec_list" {
            extract_import_spec(&child, imports);
        }
    }
}

/// Extract individual import spec
fn extract_import_spec(node: &Node<StrDoc<SupportLang>>, imports: &mut Vec<GoImportedSymbolInfo>) {
    // Handle import_spec_list which contains multiple import_spec nodes
    if node.kind().as_ref() == "import_spec_list" {
        for child in node.children() {
            if child.kind().as_ref() == "import_spec" {
                extract_single_import_spec(&child, imports);
            }
        }
    } else {
        extract_single_import_spec(node, imports);
    }
}

/// Extract a single import specification
fn extract_single_import_spec(
    node: &Node<StrDoc<SupportLang>>,
    imports: &mut Vec<GoImportedSymbolInfo>,
) {
    // Try to find the import path (interpreted_string_literal)
    let path_node = node
        .children()
        .find(|n| n.kind().as_ref() == "interpreted_string_literal");

    if let Some(path_node) = path_node {
        let import_path = path_node.text().to_string();
        // Remove quotes from the import path
        let import_path = import_path.trim_matches('"').to_string();

        // Check for package alias
        let package_name = node
            .children()
            .find(|n| {
                let kind = n.kind();
                kind.as_ref() == "package_identifier" || kind.as_ref() == "identifier"
            })
            .map(|n| n.text().to_string())
            .or_else(|| extract_package_name_from_path(&import_path));

        let import_type = determine_import_type(&import_path);

        let range = node_to_range(node);

        let identifier = package_name.map(|name| ImportIdentifier { name, alias: None });

        let import_info = GoImportedSymbolInfo {
            import_type,
            import_path: import_path.clone(),
            identifier,
            range,
            scope: None,
        };

        imports.push(import_info);
    }
}

/// Determine the type of import based on the import path
fn determine_import_type(import_path: &str) -> GoImportType {
    if import_path.starts_with('.') || import_path.starts_with('/') {
        // Relative or absolute local imports
        GoImportType::Local
    } else if import_path.contains('/')
        && (import_path.contains('.')
            || import_path.starts_with("github.com")
            || import_path.starts_with("golang.org")
            || import_path.starts_with("gopkg.in"))
    {
        // External imports typically have domain names
        GoImportType::External
    } else {
        // Standard library imports (e.g., "fmt", "os", "net/http")
        GoImportType::Standard
    }
}

/// Extract package name from import path
/// e.g., "fmt" -> "fmt", "net/http" -> "http", "github.com/user/repo/pkg" -> "pkg"
fn extract_package_name_from_path(import_path: &str) -> Option<String> {
    import_path.split('/').next_back().map(|s| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_determine_import_type() {
        assert_eq!(determine_import_type("fmt"), GoImportType::Standard);
        assert_eq!(determine_import_type("net/http"), GoImportType::Standard);
        assert_eq!(
            determine_import_type("github.com/user/repo"),
            GoImportType::External
        );
        assert_eq!(determine_import_type("./local"), GoImportType::Local);
        assert_eq!(determine_import_type("../parent"), GoImportType::Local);
    }

    #[test]
    fn test_extract_package_name_from_path() {
        assert_eq!(
            extract_package_name_from_path("fmt"),
            Some("fmt".to_string())
        );
        assert_eq!(
            extract_package_name_from_path("net/http"),
            Some("http".to_string())
        );
        assert_eq!(
            extract_package_name_from_path("github.com/user/repo/pkg"),
            Some("pkg".to_string())
        );
    }
}
