
use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;

use crate::{
    kotlin::{
        fqn::find_kotlin_fqn_for_node,
        kotlin_ast::KotlinMatchKind,
        symbols_table::{
            scope::Scope,
            table::KotlinSymbolTable,
            types::{KotlinSymbol, KotlinSymbolData, KotlinSymbolType},
        },
        types::{
            KotlinDefinitionInfo, KotlinFqn, KotlinImportType,
            KotlinImportedSymbolInfo, KotlinNodeFqnMap,
        },
    },
    rules::MatchWithNodes,
};

// Symbol resolution specific methods.
impl KotlinSymbolTable {
    fn add_import(&mut self, import: &KotlinImportedSymbolInfo) {
        if import.import_type == KotlinImportType::Import
            || import.import_type == KotlinImportType::AliasedImport
        {
            let symbol = KotlinSymbol::from(import.clone());
            self.add_symbol(&Scope::Root, symbol);
        }
    }

    fn add_definition(&mut self, definition: &KotlinDefinitionInfo) {
        if definition.fqn.is_none() {
            return;
        }

        let symbol = KotlinSymbol::from(definition.clone());
        let scope = Scope::from(definition.fqn.clone());
        self.add_symbol(&scope, symbol);
    }
}

pub fn build_symbol_table(
    matches: &[MatchWithNodes],
    node_fqn_map: &KotlinNodeFqnMap,
    definitions: &[KotlinDefinitionInfo],
    imports: &[KotlinImportedSymbolInfo],
) -> KotlinSymbolTable {
    let mut database = KotlinSymbolTable::default();

    for import in imports {
        database.add_import(import);
    }

    for definition in definitions {
        database.add_definition(definition);
    }

    for match_item in matches {
        if KotlinMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != KotlinMatchKind::Definition
        {
            continue;
        }

        extract_symbols(&mut database, node_fqn_map, match_item);
    }

    database
}

fn extract_symbols(
    database: &mut KotlinSymbolTable,
    node_fqn_map: &KotlinNodeFqnMap,
    match_item: &MatchWithNodes,
) {
    let fqn = find_kotlin_fqn_for_node(match_item.match_info.range, node_fqn_map);

    if fqn.is_none() {
        return;
    }

    let fqn = fqn.as_ref().unwrap();
    match match_item.raw_node.kind().to_string().as_str() {
        "class_declaration" => extract_class_declaration(database, match_item, fqn),
        "function_declaration" => extract_function_declaration(database, match_item, fqn),
        "property_declaration" => extract_property_declaration(database, match_item, fqn),
        "class_parameter" => extract_class_parameter(database, match_item, fqn),
        "variable_declaration" => extract_variable_declaration(database, match_item, fqn),
        "object_declaration" => extract_object_declaration(database, match_item, fqn),
        "companion_object" => extract_companion_object_declaration(database, match_item, fqn),
        _ => (),
    }
}

fn extract_class_declaration(
    database: &mut KotlinSymbolTable,
    match_item: &MatchWithNodes,
    fqn: &KotlinFqn,
) {
    let class_name = match get_node_by_kind(&match_item.raw_node, "type_identifier") {
        Some(node) => node.text(),
        None => return,
    };

    let mut resolved_super_types = Vec::new();

    for super_type in get_nodes_by_kind(&match_item.raw_node, "delegation_specifier") {
        // Extract interface super types
        for user_type in get_nodes_by_kind(&super_type, "user_type") {
            let type_identifier = match get_node_by_kind(&user_type, "type_identifier") {
                Some(node) => node,
                None => continue,
            };

            if let Some(symbol) = database.find_symbol(&type_identifier.text(), &Scope::from(fqn)) {
                resolved_super_types.push(symbol.data.borrow().resolved_type.clone());
            }
        }

        // Extract constructor super types
        for constructor in get_nodes_by_kind(&super_type, "constructor_invocation") {
            let user_type = match get_node_by_kind(&constructor, "user_type") {
                Some(node) => node,
                None => continue,
            };

            let type_identifier = match get_node_by_kind(&user_type, "type_identifier") {
                Some(node) => node,
                None => continue,
            };

            if let Some(symbol) = database.find_symbol(&type_identifier.text(), &Scope::from(fqn)) {
                resolved_super_types.push(symbol.data.borrow().resolved_type.clone());
            }
        }
    }

    if let Some(class_symbol) = database.find_symbol(&class_name, &Scope::from(fqn)) {
        class_symbol.update(|data| {
            data.super_types.extend(resolved_super_types);
        });
    }
}

fn extract_function_declaration(
    database: &mut KotlinSymbolTable,
    match_item: &MatchWithNodes,
    fqn: &KotlinFqn,
) {
    let raw_node = &match_item.raw_node;

    let function_name = match get_node_by_kind(raw_node, "simple_identifier") {
        Some(node) => node.text().to_string(),
        None => return,
    };

    // Extract function types
    let (extension_type, return_type) = extract_function_extension_and_return_types(match_item);

    // Resolved extension type
    let extension_type = match extension_type {
        Some(type_name) => database
            .find_symbol(&type_name, &Scope::from(fqn))
            .map(|symbol| symbol.data.borrow().resolved_type.clone())
            .or(Some(KotlinSymbolType::Unresolved(type_name.clone()))),
        None => None,
    };

    // Resolved return type
    let return_type = match return_type {
        Some(type_name) => database
            .find_symbol(&type_name, &Scope::from(fqn))
            .map(|symbol| symbol.data.borrow().resolved_type.clone())
            .unwrap_or_else(|| KotlinSymbolType::Unresolved(type_name.clone())),
        None => KotlinSymbolType::Unit,
    };

    let function_symbol = database.find_symbol(&function_name, &Scope::from(fqn));
    if let Some(function_symbol) = function_symbol {
        function_symbol.update(|data| {
            data.extension_type = extension_type;
            data.resolved_type = return_type;
        });
    }

    // Extract parameters
    let parameters_declaration = match get_node_by_kind(raw_node, "function_value_parameters") {
        Some(node) => node,
        None => return, // Should not happen with consistent data, but that means there is just no symbol for this function.
    };

    for parameter in get_nodes_by_kind(&parameters_declaration, "parameter") {
        let parameter_name = match get_node_by_kind(&parameter, "simple_identifier") {
            Some(node) => node.text().to_string(),
            None => continue,
        };

        let parameter_type = extract_type_from_child(&parameter);
        let resolve_parameter_type = match parameter_type {
            Some(type_name) => database
                .find_symbol(&type_name, &Scope::from(fqn))
                .map(|symbol| symbol.data.borrow().resolved_type.clone())
                .unwrap_or_else(|| KotlinSymbolType::Unresolved(type_name.clone())),
            None => KotlinSymbolType::Unknown,
        };

        let parameter_symbol = KotlinSymbol::new(KotlinSymbolData::base(
            parameter_name,
            resolve_parameter_type,
        ));
        let scope = Scope::from(Some(fqn.clone()));
        database.add_symbol(&scope, parameter_symbol);
    }
}

fn extract_function_extension_and_return_types(
    match_item: &MatchWithNodes,
) -> (Option<String>, Option<String>) {
    let raw_node = &match_item.raw_node;

    let mut extension_type: Option<String> = None;
    let mut return_type: Option<String> = None;
    let mut passed_parameters = false;

    for child in raw_node.children() {
        if child.kind().as_ref() == "function_value_parameters" {
            passed_parameters = true;
            continue;
        }

        let extracted_type = extract_type_from_node(&child);

        if let Some(type_str) = extracted_type {
            if !passed_parameters {
                extension_type = Some(type_str);
            } else {
                return_type = Some(type_str);
            }
        }
    }

    (extension_type, return_type)
}

fn extract_property_declaration(
    database: &mut KotlinSymbolTable,
    match_item: &MatchWithNodes,
    fqn: &KotlinFqn,
) {
    let variable_declaration = match get_node_by_kind(&match_item.raw_node, "variable_declaration")
    {
        Some(node) => node,
        None => return,
    };

    let property_name = match get_node_by_kind(&variable_declaration, "simple_identifier") {
        Some(node) => node.text().to_string(),
        None => return,
    };

    let extension_type = extract_type_from_child(&match_item.raw_node);
    let property_type = extract_type_from_child(&variable_declaration);

    let extension_type = match extension_type {
        Some(type_name) => database
            .find_symbol(&type_name, &Scope::from(fqn))
            .map(|symbol| symbol.data.borrow().resolved_type.clone())
            .or(Some(KotlinSymbolType::Unresolved(type_name.clone()))),
        None => None,
    };

    let property_type = match property_type {
        Some(type_name) => database
            .find_symbol(&type_name, &Scope::from(fqn))
            .map(|symbol| symbol.data.borrow().resolved_type.clone())
            .unwrap_or_else(|| KotlinSymbolType::Unresolved(type_name.clone())),
        None => KotlinSymbolType::Unknown,
    };

    let property_symbol = database.find_symbol(&property_name, &Scope::from(fqn));
    if let Some(property_symbol) = property_symbol {
        property_symbol.update(|data| {
            data.extension_type = extension_type;
            data.resolved_type = property_type;
        });
    }
}

fn extract_variable_declaration(
    database: &mut KotlinSymbolTable,
    match_item: &MatchWithNodes,
    fqn: &KotlinFqn,
) {
    let raw_node = &match_item.raw_node;

    let property_name = match get_node_by_kind(raw_node, "simple_identifier") {
        Some(node) => node.text().to_string(),
        None => return,
    };

    let return_type = extract_type_from_child(raw_node);
    let return_type = match return_type {
        Some(type_name) => database
            .find_symbol(&type_name, &Scope::from(fqn))
            .map(|symbol| symbol.data.borrow().resolved_type.clone())
            .unwrap_or_else(|| KotlinSymbolType::Unresolved(type_name.clone())),
        None => KotlinSymbolType::Unknown,
    };

    let property_symbol = database.find_symbol(&property_name, &Scope::from(fqn));
    if let Some(property_symbol) = property_symbol {
        property_symbol.update(|data| {
            data.resolved_type = return_type;
        });
    }
}

fn extract_class_parameter(
    database: &mut KotlinSymbolTable,
    match_item: &MatchWithNodes,
    fqn: &KotlinFqn,
) {
    let parameter_name = match get_node_by_kind(&match_item.raw_node, "simple_identifier") {
        Some(node) => node.text().to_string(),
        None => return,
    };

    let parameter_type = extract_type_from_child(&match_item.raw_node);

    let parameter_type = match parameter_type {
        Some(type_name) => database
            .find_symbol(&type_name, &Scope::from(fqn))
            .map(|symbol| symbol.data.borrow().resolved_type.clone())
            .unwrap_or_else(|| KotlinSymbolType::Unresolved(type_name.clone())),
        None => KotlinSymbolType::Unknown,
    };

    let parameter_symbol = database.find_symbol(&parameter_name, &Scope::from(fqn));
    if let Some(parameter_symbol) = parameter_symbol {
        parameter_symbol.update(|data| {
            data.resolved_type = parameter_type;
        });
    }
}

fn extract_object_declaration(
    database: &mut KotlinSymbolTable,
    match_item: &MatchWithNodes,
    fqn: &KotlinFqn,
) {
    let class_name = match get_node_by_kind(&match_item.raw_node, "type_identifier") {
        Some(node) => node.text(),
        None => return,
    };

    let mut resolved_super_types = Vec::new();

    for super_type in get_nodes_by_kind(&match_item.raw_node, "delegation_specifier") {
        // Extract interface super types
        for user_type in get_nodes_by_kind(&super_type, "user_type") {
            let type_identifier = match get_node_by_kind(&user_type, "type_identifier") {
                Some(node) => node,
                None => continue,
            };

            if let Some(symbol) = database.find_symbol(&type_identifier.text(), &Scope::from(fqn)) {
                resolved_super_types.push(symbol.data.borrow().resolved_type.clone());
            }
        }

        // Extract constructor super types
        for constructor in get_nodes_by_kind(&super_type, "constructor_invocation") {
            let user_type = match get_node_by_kind(&constructor, "user_type") {
                Some(node) => node,
                None => continue,
            };

            let type_identifier = match get_node_by_kind(&user_type, "type_identifier") {
                Some(node) => node,
                None => continue,
            };

            if let Some(symbol) = database.find_symbol(&type_identifier.text(), &Scope::from(fqn)) {
                resolved_super_types.push(symbol.data.borrow().resolved_type.clone());
            }
        }
    }

    if let Some(class_symbol) = database.find_symbol(&class_name, &Scope::from(fqn)) {
        class_symbol.update(|data| {
            data.super_types.extend(resolved_super_types);
        });
    }
}

fn extract_companion_object_declaration(
    database: &mut KotlinSymbolTable,
    match_item: &MatchWithNodes,
    fqn: &KotlinFqn,
) {
    // Companion objects have a fixed name "Companion"
    let companion_name = "Companion";

    let mut resolved_super_types = Vec::new();

    for super_type in get_nodes_by_kind(&match_item.raw_node, "delegation_specifier") {
        // Extract interface super types
        for user_type in get_nodes_by_kind(&super_type, "user_type") {
            let type_identifier = match get_node_by_kind(&user_type, "type_identifier") {
                Some(node) => node,
                None => continue,
            };

            if let Some(symbol) = database.find_symbol(&type_identifier.text(), &Scope::from(fqn)) {
                resolved_super_types.push(symbol.data.borrow().resolved_type.clone());
            }
        }

        // Extract constructor super types
        for constructor in get_nodes_by_kind(&super_type, "constructor_invocation") {
            let user_type = match get_node_by_kind(&constructor, "user_type") {
                Some(node) => node,
                None => continue,
            };

            let type_identifier = match get_node_by_kind(&user_type, "type_identifier") {
                Some(node) => node,
                None => continue,
            };

            if let Some(symbol) = database.find_symbol(&type_identifier.text(), &Scope::from(fqn)) {
                resolved_super_types.push(symbol.data.borrow().resolved_type.clone());
            }
        }
    }

    if let Some(companion_symbol) = database.find_symbol(companion_name, &Scope::from(fqn)) {
        companion_symbol.update(|data| {
            data.super_types.extend(resolved_super_types);
        });
    }
}

fn extract_type_from_child(node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    let type_node = match get_node_by_kind(node, "nullable_type") {
        Some(nullable_type) => nullable_type,
        None => node.clone(),
    };

    match get_node_by_kind(&type_node, "user_type") {
        Some(user_type) => get_node_by_kind(&user_type, "type_identifier")
            .map(|type_identifier| type_identifier.text().to_string()),
        None => None,
    }
}

fn extract_type_from_node(node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    match node.kind().as_ref() {
        "user_type" => match get_node_by_kind(node, "type_identifier") {
            Some(type_identifier) => return Some(type_identifier.text().to_string()),
            None => None,
        },
        "nullable_type" => {
            if let Some(user_type) = get_node_by_kind(node, "user_type") {
                get_node_by_kind(&user_type, "type_identifier")
                    .map(|type_identifier| type_identifier.text().to_string())
            } else {
                None
            }
        }
        _ => None,
    };

    None
}

fn get_nodes_by_kind<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    kind: &'a str,
) -> Vec<Node<'a, StrDoc<SupportLang>>> {
    node.children()
        .filter(|child| child.kind().as_ref() == kind)
        .collect()
}

fn get_node_by_kind<'a>(
    node: &Node<'a, StrDoc<SupportLang>>,
    kind: &'a str,
) -> Option<Node<'a, StrDoc<SupportLang>>> {
    node.children().find(|child| child.kind().as_ref() == kind)
}

#[cfg(test)]
mod tests {
    use crate::kotlin::symbols::build_symbol_table;
    use crate::kotlin::symbols_table::scope::Scope;
    use crate::{
        LanguageParser, SupportedLanguage,
        kotlin::{
            definitions::find_definitions,
            fqn::build_fqn_and_node_indices,
            imports::find_imports,
            symbols_table::{table::KotlinSymbolTable, types::KotlinSymbolType},
            types::KotlinDefinitionInfo,
        },
        parser::GenericParser,
        rules::{RuleManager, run_rules},
    };

    fn setup_symbol_table(kotlin_code: &str) -> (KotlinSymbolTable, Vec<KotlinDefinitionInfo>) {
        let parser = GenericParser::default_for_language(SupportedLanguage::Kotlin);
        let parse_result = parser.parse(kotlin_code, Some("test.kt")).unwrap();
        let rule_manager = RuleManager::new(SupportedLanguage::Kotlin);
        let matches = run_rules(&parse_result.ast, Some("test.kt"), &rule_manager);
        let node_fqn_map = build_fqn_and_node_indices(&parse_result.ast);
        let definitions = find_definitions(&matches, &node_fqn_map);
        let imports = find_imports(&matches);
        let db = build_symbol_table(&matches, &node_fqn_map, &definitions, &imports);
        (db, definitions)
    }

    #[test]
    fn test_inheritance_resolution() {
        let kotlin_code = r#"
        interface Clickable {
            fun onClick()
        }
        
        open class BaseView : Clickable {
            override fun onClick() {}
        }
        
        class Button : BaseView() {
            fun press() {}
        }
        "#;

        let (db, definitions) = setup_symbol_table(kotlin_code);

        // Check Button inherits from BaseView
        let button_fqn = definitions
            .iter()
            .find(|d| d.name == "Button")
            .unwrap()
            .fqn
            .as_ref()
            .unwrap();

        let button_symbol = db.find_symbol("Button", &Scope::from(button_fqn)).unwrap();
        let button_borrowed = button_symbol.data.borrow();

        assert_eq!(button_borrowed.super_types.len(), 1);
        match &button_borrowed.super_types[0] {
            KotlinSymbolType::Definition(def) => assert_eq!(def.name, "BaseView"),
            _ => panic!("Expected Definition type for super type"),
        }

        // Check BaseView inherits from Clickable
        let base_view_fqn = definitions
            .iter()
            .find(|d| d.name == "BaseView")
            .unwrap()
            .fqn
            .as_ref()
            .unwrap();

        let base_view_symbol = db
            .find_symbol("BaseView", &Scope::from(base_view_fqn))
            .unwrap();
        let base_view_borrowed = base_view_symbol.data.borrow();

        assert_eq!(base_view_borrowed.super_types.len(), 1);
        match &base_view_borrowed.super_types[0] {
            KotlinSymbolType::Definition(def) => assert_eq!(def.name, "Clickable"),
            _ => panic!("Expected Definition type for super type"),
        }
    }

    #[test]
    fn test_extension_function_resolution() {
        let kotlin_code = r#"
        data class Project(val name: String)
        
        fun Project.display(): String {
            return "Project: $name"
        }
        
        val String.isValid: Boolean
            get() = this.isNotEmpty()
        "#;

        let (db, definitions) = setup_symbol_table(kotlin_code);

        // Check extension function has correct extension type
        let display_def = definitions.iter().find(|d| d.name == "display").unwrap();

        let display_symbol = db
            .find_symbol("display", &Scope::from(display_def.fqn.as_ref().unwrap()))
            .unwrap();

        let display_borrowed = display_symbol.data.borrow();
        match &display_borrowed.extension_type {
            Some(KotlinSymbolType::Definition(def)) => assert_eq!(def.name, "Project"),
            _ => panic!("Expected Project as extension type"),
        }

        // Check extension property
        let is_valid_def = definitions.iter().find(|d| d.name == "isValid").unwrap();

        let is_valid_symbol = db
            .find_symbol("isValid", &Scope::from(is_valid_def.fqn.as_ref().unwrap()))
            .unwrap();

        let is_valid_borrowed = is_valid_symbol.data.borrow();
        match &is_valid_borrowed.extension_type {
            Some(KotlinSymbolType::Unresolved(type_name)) => assert_eq!(type_name, "String"),
            _ => panic!("Expected String as extension type"),
        }
    }

    #[test]
    fn test_companion_object_extension_resolution() {
        let kotlin_code = r#"
        import java.util.logging.LoggingExtension

        class Project {
            companion object: LoggingExtension { // This is a companion object with a super type
                fun create(): Project = Project()
            }
        }
        "#;

        let (db, definitions) = setup_symbol_table(kotlin_code);

        // Check named companion object "Factory"
        let project_fqn = definitions
            .iter()
            .find(|d| d.name == "Project")
            .unwrap()
            .fqn
            .as_ref()
            .unwrap();

        let companion_symbol = db
            .find_symbol("Companion", &Scope::from(project_fqn))
            .unwrap();

        let companion_borrowed = companion_symbol.data.borrow();
        match &companion_borrowed.super_types[0] {
            KotlinSymbolType::Import(import) => {
                assert_eq!(import.import_path, "java.util.logging.LoggingExtension")
            }
            _ => panic!("Expected LoggingExtension as super type"),
        }
    }

    #[test]
    fn test_function_parameters_and_return_types() {
        let kotlin_code = r#"
        data class User(val id: String)
        
        fun findUser(id: String): User {
            return User(id)
        }
        "#;

        let (db, definitions) = setup_symbol_table(kotlin_code);

        // Check findUser function return type
        let find_user_def = definitions.iter().find(|d| d.name == "findUser").unwrap();

        let find_user_symbol = db
            .find_symbol(
                "findUser",
                &Scope::from(find_user_def.fqn.as_ref().unwrap()),
            )
            .unwrap();

        let find_user_borrowed = find_user_symbol.data.borrow();
        match &find_user_borrowed.resolved_type {
            KotlinSymbolType::Definition(def) => assert_eq!(def.name, "User"),
            _ => panic!("Expected User as return type"),
        }

        // Check function parameter is available in scope
        let id_symbol = db
            .find_symbol("id", &Scope::from(find_user_def.fqn.as_ref().unwrap()))
            .unwrap();

        let id_borrowed = id_symbol.data.borrow();
        match &id_borrowed.resolved_type {
            KotlinSymbolType::Unresolved(name) => assert_eq!(name, "String"),
            _ => panic!("Expected String as parameter type"),
        }
    }

    #[test]
    fn test_import_resolution() {
        let kotlin_code = r#"
        import java.util.List
        import java.time.Clock as TimeClock
        
        class Service {
            fun getItems(): List<String> {
                return emptyList()
            }
            
            fun getClock(): TimeClock {
                return TimeClock.systemUTC()
            }
        }
        "#;

        let (db, definitions) = setup_symbol_table(kotlin_code);

        // Check imported List is available
        let service_fqn = definitions
            .iter()
            .find(|d| d.name == "Service")
            .unwrap()
            .fqn
            .as_ref()
            .unwrap();

        let list_symbol = db.find_symbol("List", &Scope::from(service_fqn)).unwrap();
        let list_borrowed = list_symbol.data.borrow();
        match &list_borrowed.resolved_type {
            KotlinSymbolType::Import(import) => {
                assert_eq!(import.import_path, "java.util.List");
            }
            _ => panic!("Expected Import type for List"),
        }

        // Check aliased import TimeClock is available
        let clock_symbol = db
            .find_symbol("TimeClock", &Scope::from(service_fqn))
            .unwrap();
        let clock_borrowed = clock_symbol.data.borrow();
        match &clock_borrowed.resolved_type {
            KotlinSymbolType::Import(import) => {
                assert_eq!(import.import_path, "java.time.Clock");
                assert_eq!(
                    import.identifier.as_ref().unwrap().alias.as_ref().unwrap(),
                    "TimeClock"
                );
            }
            _ => panic!("Expected Import type for TimeClock"),
        }
    }

    #[test]
    fn test_class_parameter_types_resolution() {
        let kotlin_code = r#"
        data class Person(val name: String, val age: Int)
        
        class Service(private val repository: Repository)
        
        data class Repository(val url: String)
        data class Config(val dbUrl: String)
        "#;

        let (db, definitions) = setup_symbol_table(kotlin_code);

        // Check Person class parameters
        let person_fqn = definitions
            .iter()
            .find(|d| d.name == "Person")
            .unwrap()
            .fqn
            .as_ref()
            .unwrap();

        let name_symbol = db.find_symbol("name", &Scope::from(person_fqn)).unwrap();
        let name_borrowed = name_symbol.data.borrow();
        match &name_borrowed.resolved_type {
            KotlinSymbolType::Unresolved(type_name) => assert_eq!(type_name, "String"),
            _ => panic!("Expected String type for name parameter"),
        }

        let age_symbol = db.find_symbol("age", &Scope::from(person_fqn)).unwrap();
        let age_borrowed = age_symbol.data.borrow();
        match &age_borrowed.resolved_type {
            KotlinSymbolType::Unresolved(type_name) => assert_eq!(type_name, "Int"),
            _ => panic!("Expected Int type for age parameter"),
        }

        // Check Service class parameter with custom type
        let service_fqn = definitions
            .iter()
            .find(|d| d.name == "Service")
            .unwrap()
            .fqn
            .as_ref()
            .unwrap();

        let repository_symbol = db
            .find_symbol("repository", &Scope::from(service_fqn))
            .unwrap();
        let repository_borrowed = repository_symbol.data.borrow();
        match &repository_borrowed.resolved_type {
            KotlinSymbolType::Definition(def) => assert_eq!(def.name, "Repository"),
            _ => panic!("Expected Repository type for repository parameter"),
        }
    }

    #[test]
    fn test_function_parameters_are_added_to_symbols_table() {
        let kotlin_code = r#"
        package com.gitlab.example

        data class User(val id: String)
        data class Database(val url: String)
        
        fun processUser(user: User, db: Database, timeout: Int): Boolean {
            val result = user.id.isNotEmpty()
            return result
        }
        
        fun User.validate(maxLength: Int): Boolean {
            return this.id.length <= maxLength
        }
        "#;

        let (db, definitions) = setup_symbol_table(kotlin_code);

        // Check processUser function parameters
        let process_user_def = definitions
            .iter()
            .find(|d| d.name == "processUser")
            .unwrap();

        // Check user parameter
        let user_symbol = db
            .find_symbol("user", &Scope::from(process_user_def.fqn.as_ref().unwrap()))
            .unwrap();
        let user_borrowed = user_symbol.data.borrow();
        match &user_borrowed.resolved_type {
            KotlinSymbolType::Definition(def) => assert_eq!(def.name, "User"),
            _ => panic!("Expected User type for user parameter"),
        }

        // Check db parameter
        let db_symbol = db
            .find_symbol("db", &Scope::from(process_user_def.fqn.as_ref().unwrap()))
            .unwrap();
        let db_borrowed = db_symbol.data.borrow();
        match &db_borrowed.resolved_type {
            KotlinSymbolType::Definition(def) => assert_eq!(def.name, "Database"),
            _ => panic!("Expected Database type for db parameter"),
        }

        // Check timeout parameter with primitive type
        let timeout_symbol = db
            .find_symbol(
                "timeout",
                &Scope::from(process_user_def.fqn.as_ref().unwrap()),
            )
            .unwrap();
        let timeout_borrowed = timeout_symbol.data.borrow();
        match &timeout_borrowed.resolved_type {
            KotlinSymbolType::Unresolved(type_name) => assert_eq!(type_name, "Int"),
            _ => panic!("Expected Int type for timeout parameter"),
        }

        // Check extension function parameters
        let validate_def = definitions.iter().find(|d| d.name == "validate").unwrap();

        let max_length_symbol = db
            .find_symbol(
                "maxLength",
                &Scope::from(validate_def.fqn.as_ref().unwrap()),
            )
            .unwrap();
        let max_length_borrowed = max_length_symbol.data.borrow();
        match &max_length_borrowed.resolved_type {
            KotlinSymbolType::Unresolved(type_name) => assert_eq!(type_name, "Int"),
            _ => panic!("Expected Int type for maxLength parameter"),
        }

        // Check that function-scoped variable is also available as symbol
        let result_symbol = db.find_symbol(
            "result",
            &Scope::from(process_user_def.fqn.as_ref().unwrap()),
        );
        assert!(
            result_symbol.is_some(),
            "Function-scoped variable 'result' should be available as symbol"
        );
    }

    #[test]
    fn test_enum_resolution() {
        let kotlin_code = r#"
        enum class Status(val code: Int) {
            PENDING(0),
            ACTIVE(1),
            INACTIVE(2)
        }
        
        fun getStatus(): Status = Status.PENDING
        "#;

        let (db, definitions) = setup_symbol_table(kotlin_code);

        // Check enum class is available
        let status_def = definitions.iter().find(|d| d.name == "Status").unwrap();

        let status_symbol =
            db.find_symbol("Status", &Scope::from(status_def.fqn.as_ref().unwrap()));
        assert!(status_symbol.is_some());

        // Check function return type resolves to enum
        let get_status_def = definitions.iter().find(|d| d.name == "getStatus").unwrap();

        let get_status_symbol = db
            .find_symbol(
                "getStatus",
                &Scope::from(get_status_def.fqn.as_ref().unwrap()),
            )
            .unwrap();

        let get_status_borrowed = get_status_symbol.data.borrow();
        match &get_status_borrowed.resolved_type {
            KotlinSymbolType::Definition(def) => assert_eq!(def.name, "Status"),
            _ => panic!("Expected Status as return type"),
        }
    }
}
