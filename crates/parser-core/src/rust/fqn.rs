use crate::rust::types::{RustDefinitionType, RustFqn, RustFqnPart, RustNodeFqnMap};
use crate::utils::{Position, Range, node_to_range};
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;

type ScopeStack = Vec<RustFqnPart>;

/// Returns the FQN with metadata as a string, joined by '::'
pub fn rust_fqn_to_string(fqn: &RustFqn) -> String {
    fqn.parts
        .iter()
        .map(|part| part.node_name.as_str())
        .collect::<Vec<_>>()
        .join("::")
}

/// Builds a map of node ranges to their corresponding AST nodes and FQN parts
pub fn build_rust_node_fqn_map<'a>(ast: &'a AstGrep<StrDoc<SupportLang>>) -> RustNodeFqnMap<'a> {
    let mut node_fqn_map = FxHashMap::default();
    let mut scope_stack = Vec::new();
    
    // Walk the AST and build FQN for each node
    walk_node(ast.root(), &mut scope_stack, &mut node_fqn_map);
    
    node_fqn_map
}

/// Find the FQN for a node at a specific range
pub fn find_rust_fqn_for_node(
    range: &Range,
    node_fqn_map: &RustNodeFqnMap,
) -> Option<RustFqn> {
    node_fqn_map.get(range).map(|(_, fqn)| fqn.clone())
}

/// Process a node and returns the FQN part if the node creates a scope
fn process_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
) -> Option<RustFqnPart> {
    let node_kind = node.kind();
    if node_kind == "mod_item" {
        // mod module_name { ... }
        if let Some(name_node) = node.field("name") {
            let name = name_node.text();
            Some(RustFqnPart::new(
                RustDefinitionType::Module,
                name.to_string(),
                node_to_range(&name_node),
            ))
        } else {
            None
        }
    } else if node_kind == "struct_item" {
        // struct StructName { ... }
        if let Some(name_node) = node.field("name") {
            let name = name_node.text();
            Some(RustFqnPart::new(
                RustDefinitionType::Struct,
                name.to_string(),
                node_to_range(&name_node),
            ))
        } else {
            None
        }
    } else if node_kind == "enum_item" {
        // enum EnumName { ... }
        if let Some(name_node) = node.field("name") {
            let name = name_node.text();
            Some(RustFqnPart::new(
                RustDefinitionType::Enum,
                name.to_string(),
                node_to_range(&name_node),
            ))
        } else {
            None
        }
    } else if node_kind == "union_item" {
        // union UnionName { ... }
        if let Some(name_node) = node.field("name") {
            let name = name_node.text();
            Some(RustFqnPart::new(
                RustDefinitionType::Union,
                name.to_string(),
                node_to_range(&name_node),
            ))
        } else {
            None
        }
    } else if node_kind == "trait_item" {
        // trait TraitName { ... }
        if let Some(name_node) = node.field("name") {
            let name = name_node.text();
            Some(RustFqnPart::new(
                RustDefinitionType::Trait,
                name.to_string(),
                node_to_range(&name_node),
            ))
        } else {
            None
        }
    } else if node_kind == "impl_item" {
        // impl Type { ... } or impl Trait for Type { ... }
        let impl_type = extract_impl_type(&node);
        impl_type.map(|type_name| RustFqnPart::new(
            RustDefinitionType::Struct, // Using Struct as a default for impl blocks
            format!("impl {}", type_name),
            node_to_range(&node),
        ))
    } else if node_kind == "function_item" {
        // fn function_name(...) { ... }
        if let Some(name_node) = node.field("name") {
            let name = name_node.text();
            let is_async = node.children().any(|child| child.kind() == "async");
            let is_const = node.children().any(|child| child.kind() == "const");
            let is_method = is_in_impl_scope(current_scope);
            
            
            let node_type = match (is_method, is_async, is_const) {
                (true, true, _) => RustDefinitionType::AsyncMethod,
                (true, false, _) => RustDefinitionType::Method,
                (false, true, _) => RustDefinitionType::AsyncFunction,
                (false, false, true) => RustDefinitionType::ConstFunction,
                (false, false, false) => RustDefinitionType::Function,
            };
            
            Some(RustFqnPart::new(
                node_type,
                name.to_string(),
                node_to_range(&name_node),
            ))
        } else {
            None
        }
    } else {
        None
    }
}

/// Extract the type name from an impl block
fn extract_impl_type<'a>(impl_node: &Node<'a, StrDoc<SupportLang>>) -> Option<String> {
    // First try to get the type from "type" field (impl Type)
    if let Some(type_node) = impl_node.field("type") {
        return Some(type_node.text().to_string());
    }
    
    // Then try to get from trait impl (impl Trait for Type)
    if let Some(trait_node) = impl_node.field("trait") {
        if let Some(type_node) = impl_node.field("type") {
            return Some(format!("{} for {}", trait_node.text(), type_node.text()));
        }
    }
    
    None
}

/// Check if the current scope is within an impl block
fn is_in_impl_scope(scope_stack: &ScopeStack) -> bool {
    scope_stack.iter().any(|part| part.node_name.starts_with("impl "))
}

/// Walk the AST and build FQN for each node
fn walk_node<'a>(
    node: Node<'a, StrDoc<SupportLang>>,
    current_scope: &mut ScopeStack,
    node_fqn_map: &mut RustNodeFqnMap<'a>,
) {
    // Process the current node
    if let Some(fqn_part) = process_node(node.clone(), current_scope) {
        current_scope.push(fqn_part);
        
        // Store the FQN for this node
        let range = node_to_range(&node);
        let fqn = RustFqn::new(current_scope.clone());
        node_fqn_map.insert(range, (node.clone(), fqn));
    }
    
    // Recursively walk children
    for child in node.children() {
        walk_node(child, current_scope, node_fqn_map);
    }
    
    // Pop scope if we pushed one
    if process_node(node.clone(), current_scope).is_some() {
        current_scope.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};

    #[test]
    fn test_rust_fqn_simple_module() {
        let rust_code = r#"
mod utils {
    pub fn helper() {}
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);

        // Find the FQN for the helper function
        let helper_fqn = node_fqn_map.values()
            .find(|(_, fqn)| fqn.parts.last().map(|p| p.node_name.as_str()) == Some("helper"))
            .map(|(_, fqn)| fqn);

        assert!(helper_fqn.is_some());
        let fqn = helper_fqn.unwrap();
        assert_eq!(rust_fqn_to_string(fqn), "utils::helper");
    }

    #[test]
    fn test_rust_fqn_nested_modules() {
        let rust_code = r#"
mod outer {
    mod inner {
        pub struct Point {
            x: f64,
            y: f64,
        }
        
        impl Point {
            pub fn new(x: f64, y: f64) -> Self {
                Self { x, y }
            }
        }
    }
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);

        // Find the FQN for the Point struct
        let point_fqn = node_fqn_map.values()
            .find(|(_, fqn)| fqn.parts.last().map(|p| p.node_name.as_str()) == Some("Point"))
            .map(|(_, fqn)| fqn);

        assert!(point_fqn.is_some());
        let fqn = point_fqn.unwrap();
        assert_eq!(rust_fqn_to_string(fqn), "outer::inner::Point");

        // Find the FQN for the new method
        let new_fqn = node_fqn_map.values()
            .find(|(_, fqn)| fqn.parts.last().map(|p| p.node_name.as_str()) == Some("new"))
            .map(|(_, fqn)| fqn);

        assert!(new_fqn.is_some());
        let fqn = new_fqn.unwrap();
        assert_eq!(rust_fqn_to_string(fqn), "outer::inner::impl Point::new");
    }

    #[test]
    fn test_rust_fqn_trait_impl() {
        let rust_code = r#"
trait Display {
    fn fmt(&self) -> String;
}

struct Point {
    x: f64,
    y: f64,
}

impl Display for Point {
    fn fmt(&self) -> String {
        format!("({}, {})", self.x, self.y)
    }
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);

        // Find the FQN for the fmt method in the trait
        let trait_fmt_fqn = node_fqn_map.values()
            .find(|(_, fqn)| {
                fqn.parts.len() == 2 &&
                fqn.parts[0].node_name == "Display" &&
                fqn.parts[1].node_name == "fmt"
            })
            .map(|(_, fqn)| fqn);

        assert!(trait_fmt_fqn.is_some());
        let fqn = trait_fmt_fqn.unwrap();
        assert_eq!(rust_fqn_to_string(fqn), "Display::fmt");
    }

    #[test]
    fn test_rust_fqn_to_string() {
        let fqn = RustFqn::new(vec![
            RustFqnPart::new(
                RustDefinitionType::Module,
                "std".to_string(),
                Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
            ),
            RustFqnPart::new(
                RustDefinitionType::Module,
                "collections".to_string(),
                Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
            ),
            RustFqnPart::new(
                RustDefinitionType::Struct,
                "HashMap".to_string(),
                Range::new(Position::new(10, 20), Position::new(10, 20), (10, 20)),
            ),
        ]);

        assert_eq!(rust_fqn_to_string(&fqn), "std::collections::HashMap");
    }

    #[test]
    fn test_rust_fqn_complex_hierarchy() {
        let rust_code = r#"
pub mod app {
    pub mod models {
        pub struct User {
            id: u64,
            name: String,
        }
        
        impl User {
            pub fn new(id: u64, name: String) -> Self {
                Self { id, name }
            }
            
            pub async fn save(&self) -> Result<(), Error> {
                Ok(())
            }
        }
    }
    
    pub mod controllers {
        use super::models::User;
        
        pub struct UserController;
        
        impl UserController {
            pub async fn create_user(&self, name: String) -> User {
                User::new(1, name)
            }
        }
    }
}
"#;

        let parser = GenericParser::default_for_language(SupportedLanguage::Rust);
        let parse_result = parser.parse(rust_code, Some("test.rs")).unwrap();
        let node_fqn_map = build_rust_node_fqn_map(&parse_result.ast);

        // Test various FQNs
        let user_fqn = node_fqn_map.values()
            .find(|(_, fqn)| rust_fqn_to_string(fqn) == "app::models::User")
            .map(|(_, fqn)| fqn);
        assert!(user_fqn.is_some());

        let save_fqn = node_fqn_map.values()
            .find(|(_, fqn)| rust_fqn_to_string(fqn) == "app::models::impl User::save")
            .map(|(_, fqn)| fqn);
        assert!(save_fqn.is_some());

        let controller_fqn = node_fqn_map.values()
            .find(|(_, fqn)| rust_fqn_to_string(fqn) == "app::controllers::UserController")
            .map(|(_, fqn)| fqn);
        assert!(controller_fqn.is_some());
    }
}