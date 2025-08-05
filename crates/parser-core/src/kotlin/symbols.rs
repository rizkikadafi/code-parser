use ast_grep_core::{Node, tree_sitter::StrDoc};
use ast_grep_language::SupportLang;

use crate::{
    kotlin::{
        fqn::find_kotlin_fqn_for_node,
        kotlin_ast::KotlinMatchKind,
        symbols_table::{
            scope::Scope,
            table::KotlinSymbolTable,
            types::{KotlinSymbol, KotlinSymbolId, UNKNOWN_SYMBOL},
        },
        types::{
            KotlinDefinitionInfo, KotlinFqn, KotlinImportType, KotlinImportedSymbolInfo,
            KotlinNodeFqnMap,
        },
    },
    rules::MatchWithNodes,
};

// Symbol resolution specific methods.
impl KotlinSymbolTable {
    fn add_import(&mut self, import: &KotlinImportedSymbolInfo) -> KotlinSymbolId {
        if import.import_type == KotlinImportType::Import
            || import.import_type == KotlinImportType::AliasedImport
        {
            let symbol = KotlinSymbol::from(import.clone());
            self.add_symbol(&Scope::Root, symbol)
        } else {
            // Return a dummy ID for unsupported import types
            KotlinSymbolId::new()
        }
    }

    fn add_definition(&mut self, definition: &KotlinDefinitionInfo) -> Option<KotlinSymbolId> {
        definition.fqn.as_ref()?;

        let symbol = KotlinSymbol::from(definition.clone());
        let scope = Scope::from(definition.fqn.clone());
        Some(self.add_symbol(&scope, symbol))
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
        "class_declaration" => extract_class_declaration(database, &match_item.raw_node, fqn),
        "function_declaration" => extract_function_declaration(database, &match_item.raw_node, fqn),
        "property_declaration" => extract_property_declaration(database, &match_item.raw_node, fqn),
        "class_parameter" => extract_class_parameter(database, &match_item.raw_node, fqn),
        "object_declaration" => extract_object_declaration(database, &match_item.raw_node, fqn),
        "companion_object" => {
            extract_companion_object_declaration(database, &match_item.raw_node, fqn)
        }
        _ => (),
    }
}

fn extract_class_declaration(
    database: &mut KotlinSymbolTable,
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    let class_name = match get_node_by_kind(node, "type_identifier") {
        Some(node) => node.text(),
        None => return,
    };

    let mut resolved_super_types = Vec::new();

    for super_type in get_nodes_by_kind(node, "delegation_specifier") {
        // Extract interface super types
        for user_type in get_nodes_by_kind(&super_type, "user_type") {
            let type_identifier = match get_node_by_kind(&user_type, "type_identifier") {
                Some(node) => node,
                None => continue,
            };

            // Look up super types in the root scope where they should be defined
            if let Some(symbol) = database.lookup(&type_identifier.text(), &Scope::Root) {
                resolved_super_types.push(symbol.id);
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

            // Look up super types in the root scope where they should be defined
            if let Some(symbol) = database.lookup(&type_identifier.text(), &Scope::Root) {
                resolved_super_types.push(symbol.id);
            }
        }
    }

    if let Some(class_symbol) = database.lookup_mut(&class_name, &Scope::from(fqn)) {
        class_symbol.add_super_types(resolved_super_types);
    }
}

fn extract_function_declaration(
    database: &mut KotlinSymbolTable,
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    let raw_node = &node;

    let function_name = match get_node_by_kind(raw_node, "simple_identifier") {
        Some(node) => node.text().to_string(),
        None => return,
    };

    // Extract function types
    let (extension_type, return_type) = extract_function_extension_and_return_types(raw_node);

    // Resolved extension type
    let extension_type = match extension_type {
        Some(type_name) => database
            .lookup(&type_name, &Scope::from(fqn))
            .map(|symbol| symbol.id),
        None => None,
    };

    // Resolved return type
    let return_type = match return_type {
        Some(type_name) => database
            .lookup(&type_name, &Scope::from(fqn))
            .map(|symbol| symbol.id),
        None => None,
    };

    let function_symbol = database.lookup_mut(&function_name, &Scope::from(fqn));
    if let Some(function_symbol) = function_symbol {
        if let Some(extension_type) = extension_type {
            function_symbol.add_extension_of(extension_type);
        }

        if let Some(return_type) = return_type {
            function_symbol.add_return_type(return_type);
        }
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
                .lookup(&type_name, &Scope::from(fqn))
                .map(|symbol| symbol.id)
                .unwrap_or_else(|| database.new_unresolved(type_name.clone())),
            None => UNKNOWN_SYMBOL.id,
        };

        let parameter_symbol = KotlinSymbol::parameter(parameter_name, resolve_parameter_type);
        let scope = Scope::from(Some(fqn.clone()));
        database.add_symbol(&scope, parameter_symbol);
    }

    // Extract local properties
    if let Some(function_body) = get_node_by_kind(raw_node, "function_body") {
        if let Some(statements) = get_node_by_kind(&function_body, "statements") {
            extract_statements(database, &statements, fqn);
        }
    }
}

fn explore_control_structure_body(
    database: &mut KotlinSymbolTable,
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    if let Some(statements) = get_node_by_kind(node, "statements") {
        extract_statements(database, &statements, fqn);
    }
}

fn extract_statements(
    database: &mut KotlinSymbolTable,
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    for statement in node.children() {
        match statement.kind().as_ref() {
            "property_declaration" => extract_property_declaration(database, &statement, fqn),
            "variable_declaration" => extract_variable_declaration(database, &statement, fqn),
            "when_expression" => extract_when_expression(database, &statement, fqn),
            "for_statement" => extract_for_statement(database, &statement, fqn),
            "while_statement" => extract_while_statement(database, &statement, fqn),
            "do_while_statement" => extract_do_while_statement(database, &statement, fqn),
            "try_expression" => extract_try_expression(database, &statement, fqn),
            "if_expression" => extract_if_expression(database, &statement, fqn),
            _ => (),
        }
    }
}

fn extract_if_expression(
    database: &mut KotlinSymbolTable,
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    for if_body in get_nodes_by_kind(node, "control_structure_body") {
        explore_control_structure_body(database, &if_body, fqn);
    }
}

fn extract_when_expression(
    database: &mut KotlinSymbolTable,
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    let when_subject = match get_node_by_kind(node, "when_subject") {
        Some(when_subject) => when_subject,
        None => return,
    };

    // Check variable declaration
    if let Some(var_decl) = get_node_by_kind(&when_subject, "variable_declaration") {
        extract_variable_declaration(database, &var_decl, fqn);
    }

    for when_branch in get_nodes_by_kind(node, "when_entry") {
        if let Some(when_branch_body) = get_node_by_kind(&when_branch, "control_structure_body") {
            explore_control_structure_body(database, &when_branch_body, fqn);
        }
    }
}

fn extract_for_statement(
    database: &mut KotlinSymbolTable,
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    match get_node_by_kind(node, "variable_declaration") {
        Some(variable_node) => extract_variable_declaration(database, &variable_node, fqn),
        None => return,
    };

    if let Some(for_body) = get_node_by_kind(node, "control_structure_body") {
        explore_control_structure_body(database, &for_body, fqn);
    }
}

fn extract_while_statement(
    database: &mut KotlinSymbolTable,
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    if let Some(while_body) = get_node_by_kind(node, "control_structure_body") {
        explore_control_structure_body(database, &while_body, fqn);
    }
}

fn extract_do_while_statement(
    database: &mut KotlinSymbolTable,
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    if let Some(do_body) = get_node_by_kind(node, "control_structure_body") {
        explore_control_structure_body(database, &do_body, fqn);
    }
}

fn extract_try_expression(
    database: &mut KotlinSymbolTable,
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    if let Some(try_body) = get_node_by_kind(node, "statements") {
        extract_statements(database, &try_body, fqn);
    }

    for catch_block in get_nodes_by_kind(node, "catch_block") {
        if let Some(catch_body) = get_node_by_kind(&catch_block, "statements") {
            extract_statements(database, &catch_body, fqn);
        }
    }

    if let Some(finally_block) = get_node_by_kind(node, "finally_block") {
        if let Some(finally_body) = get_node_by_kind(&finally_block, "statements") {
            extract_statements(database, &finally_body, fqn);
        }
    }
}

fn extract_function_extension_and_return_types(
    node: &Node<StrDoc<SupportLang>>,
) -> (Option<String>, Option<String>) {
    let mut extension_type: Option<String> = None;
    let mut return_type: Option<String> = None;
    let mut passed_parameters = false;

    for child in node.children() {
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
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    let variable_declaration = match get_node_by_kind(node, "variable_declaration") {
        Some(node) => node,
        None => return,
    };

    let property_name = match get_node_by_kind(&variable_declaration, "simple_identifier") {
        Some(node) => node.text().to_string(),
        None => return,
    };

    let extension_type = extract_type_from_child(node);
    let property_type = extract_type_from_child(&variable_declaration);

    let extension_type = match extension_type {
        Some(type_name) => database
            .lookup(&type_name, &Scope::from(fqn))
            .map(|symbol| symbol.id)
            .or(Some(database.new_unresolved(type_name.clone()))),
        None => None,
    };

    let property_type = match property_type {
        Some(type_name) => database
            .lookup(&type_name, &Scope::from(fqn))
            .map(|symbol| symbol.id)
            .unwrap_or(database.new_unresolved(type_name.clone())),
        None => UNKNOWN_SYMBOL.id,
    };

    let property_symbol = database.lookup_mut(&property_name, &Scope::from(fqn));
    if let Some(property_symbol) = property_symbol {
        if let Some(extension_type) = extension_type {
            property_symbol.add_extension_of(extension_type);
        }

        property_symbol.add_type_ref(property_type);
    } else {
        let property_symbol =
            KotlinSymbol::local_property(property_name, property_type, extension_type);
        database.add_symbol(&Scope::from(fqn), property_symbol);
    }
}

fn extract_variable_declaration(
    database: &mut KotlinSymbolTable,
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    let raw_node = &node;

    let property_name = match get_node_by_kind(raw_node, "simple_identifier") {
        Some(node) => node.text().to_string(),
        None => return,
    };

    let return_type = extract_type_from_child(raw_node);
    let return_type = match return_type {
        Some(type_name) => database
            .lookup(&type_name, &Scope::from(fqn))
            .map(|symbol| symbol.id)
            .unwrap_or(database.new_unresolved(type_name.clone())),
        None => UNKNOWN_SYMBOL.id,
    };

    let property_symbol = database.lookup_mut(&property_name, &Scope::from(fqn));
    if let Some(property_symbol) = property_symbol {
        property_symbol.add_return_type(return_type);
    } else {
        let property_symbol = KotlinSymbol::local_property(property_name, return_type, None);
        database.add_symbol(&Scope::from(fqn), property_symbol);
    }
}

fn extract_class_parameter(
    database: &mut KotlinSymbolTable,
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    let parameter_name = match get_node_by_kind(node, "simple_identifier") {
        Some(node) => node.text().to_string(),
        None => return,
    };

    let parameter_type = extract_type_from_child(node);

    let parameter_type = match parameter_type {
        Some(type_name) => database
            .lookup(&type_name, &Scope::from(fqn))
            .map(|symbol| symbol.id)
            .unwrap_or(database.new_unresolved(type_name.clone())),
        None => UNKNOWN_SYMBOL.id,
    };

    let parameter_symbol = database.lookup_mut(&parameter_name, &Scope::from(fqn));
    if let Some(parameter_symbol) = parameter_symbol {
        parameter_symbol.add_type_ref(parameter_type);
    }
}

fn extract_object_declaration(
    database: &mut KotlinSymbolTable,
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    let class_name = match get_node_by_kind(node, "type_identifier") {
        Some(node) => node.text(),
        None => return,
    };

    let mut resolved_super_types = Vec::new();

    for super_type in get_nodes_by_kind(node, "delegation_specifier") {
        // Extract interface super types
        for user_type in get_nodes_by_kind(&super_type, "user_type") {
            let type_identifier = match get_node_by_kind(&user_type, "type_identifier") {
                Some(node) => node,
                None => continue,
            };

            // Look up super types in the root scope where they should be defined
            if let Some(symbol) = database.lookup(&type_identifier.text(), &Scope::Root) {
                resolved_super_types.push(symbol.id);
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

            // Look up super types in the root scope where they should be defined
            if let Some(symbol) = database.lookup(&type_identifier.text(), &Scope::Root) {
                resolved_super_types.push(symbol.id);
            }
        }
    }

    if let Some(class_symbol) = database.lookup_mut(&class_name, &Scope::from(fqn)) {
        class_symbol.add_super_types(resolved_super_types);
    }
}

fn extract_companion_object_declaration(
    database: &mut KotlinSymbolTable,
    node: &Node<StrDoc<SupportLang>>,
    fqn: &KotlinFqn,
) {
    // Companion objects have a fixed name "Companion"
    let companion_name = "Companion";

    let mut resolved_super_types = Vec::new();

    for super_type in get_nodes_by_kind(node, "delegation_specifier") {
        // Extract interface super types
        for user_type in get_nodes_by_kind(&super_type, "user_type") {
            let type_identifier = match get_node_by_kind(&user_type, "type_identifier") {
                Some(node) => node,
                None => continue,
            };

            // Look up super types in the root scope where they should be defined
            if let Some(symbol) = database.lookup(&type_identifier.text(), &Scope::Root) {
                resolved_super_types.push(symbol.id);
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

            // Look up super types in the root scope where they should be defined
            if let Some(symbol) = database.lookup(&type_identifier.text(), &Scope::Root) {
                resolved_super_types.push(symbol.id);
            }
        }
    }

    if let Some(companion_symbol) = database.lookup_mut(companion_name, &Scope::from(fqn)) {
        companion_symbol.add_super_types(resolved_super_types);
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
    use crate::kotlin::symbols_table::types::{
        KotlinSymbolData, KotlinSymbolOrigin, UNKNOWN_SYMBOL,
    };
    use crate::{
        LanguageParser, SupportedLanguage,
        kotlin::{
            definitions::find_definitions, fqn::build_fqn_and_node_indices, imports::find_imports,
            symbols_table::table::KotlinSymbolTable, types::KotlinDefinitionInfo,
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

        let base_view_fqn = definitions
            .iter()
            .find(|d| d.name == "BaseView")
            .unwrap()
            .fqn
            .as_ref()
            .unwrap();

        let button_symbol = db.lookup("Button", &Scope::from(button_fqn)).unwrap();
        let base_view_symbol = db.lookup("BaseView", &Scope::from(base_view_fqn)).unwrap();
        let clickable_symbol = db.lookup("Clickable", &Scope::Root).unwrap();

        // Check Button inherits from BaseView
        let super_types = match &button_symbol.data {
            KotlinSymbolData::Class { super_types } => super_types,
            _ => panic!(
                "Expected Class type for button symbol, got: {:?}",
                button_symbol.data
            ),
        };

        assert_eq!(super_types.len(), 1);
        assert_eq!(super_types[0], base_view_symbol.id);

        // Check BaseView inherits from Clickable
        let super_types = match &base_view_symbol.data {
            KotlinSymbolData::Class { super_types } => super_types,
            _ => panic!("Expected Class type for base view symbol"),
        };

        assert_eq!(super_types.len(), 1);
        assert_eq!(super_types[0], clickable_symbol.id);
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
            .lookup("display", &Scope::from(display_def.fqn.as_ref().unwrap()))
            .unwrap();

        let project_symbol = db.lookup("Project", &Scope::Root).unwrap();

        let extension_of = match &display_symbol.data {
            KotlinSymbolData::Function { extension_of, .. } => extension_of,
            _ => panic!(
                "Expected Function type for display symbol, got: {:?}",
                display_symbol.data
            ),
        };

        assert_eq!(extension_of, &Some(project_symbol.id));

        // Check extension property
        let is_valid_def = definitions.iter().find(|d| d.name == "isValid").unwrap();

        let is_valid_symbol = db
            .lookup("isValid", &Scope::from(is_valid_def.fqn.as_ref().unwrap()))
            .unwrap();

        let extension_of = match &is_valid_symbol.data {
            KotlinSymbolData::Property { extension_of, .. } => extension_of,
            _ => panic!(
                "Expected Property type for is_valid symbol, got: {:?}",
                is_valid_symbol.data
            ),
        };

        // Get the String symbol via the extension_of (it was created as unresolved)
        let string_symbol = db
            .get_symbol(extension_of.expect("Extension property should have extension_of"))
            .unwrap();
        assert_eq!(string_symbol.name, "String");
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

        let companion_symbol = db.lookup("Companion", &Scope::from(project_fqn)).unwrap();
        let logging_extension_symbol = db.lookup("LoggingExtension", &Scope::Root).unwrap();

        let super_types = match &companion_symbol.data {
            KotlinSymbolData::Class { super_types } => super_types,
            _ => panic!(
                "Expected Class type for companion symbol, got: {:?}",
                companion_symbol.data
            ),
        };

        assert_eq!(super_types.len(), 1);
        assert_eq!(super_types[0], logging_extension_symbol.id);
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
            .lookup(
                "findUser",
                &Scope::from(find_user_def.fqn.as_ref().unwrap()),
            )
            .unwrap();

        let user_symbol = db.lookup("User", &Scope::Root).unwrap();

        let return_type = match &find_user_symbol.data {
            KotlinSymbolData::Function { return_type, .. } => return_type,
            _ => panic!("Expected Function type for findUser symbol"),
        };

        assert_eq!(return_type, &user_symbol.id);

        // Check function parameter is available in scope
        let id_symbol = db
            .lookup("id", &Scope::from(find_user_def.fqn.as_ref().unwrap()))
            .unwrap();

        let id_type_ref = match &id_symbol.data {
            KotlinSymbolData::Parameter { type_ref, .. } => type_ref,
            _ => panic!("Expected Parameter type for id symbol"),
        };

        let string_symbol = db
            .get_symbol(*id_type_ref)
            .unwrap_or_else(|| panic!("Symbol with ID {id_type_ref:?} not found"));
        assert_eq!(string_symbol.name, "String");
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

        let list_symbol = db.lookup("List", &Scope::from(service_fqn)).unwrap();
        let import_info = match &list_symbol.origin {
            KotlinSymbolOrigin::Import { import_info } => import_info,
            _ => panic!("Expected Import type for List symbol"),
        };
        assert_eq!(import_info.import_path, "java.util.List");

        // Check aliased import TimeClock is available
        let clock_symbol = db.lookup("TimeClock", &Scope::from(service_fqn)).unwrap();
        let import_info = match &clock_symbol.origin {
            KotlinSymbolOrigin::Import { import_info } => import_info,
            _ => panic!("Expected Import type for TimeClock symbol"),
        };
        assert_eq!(import_info.import_path, "java.time.Clock");
        assert_eq!(
            import_info
                .identifier
                .as_ref()
                .unwrap()
                .alias
                .as_ref()
                .unwrap(),
            "TimeClock"
        );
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

        let name_symbol = db.lookup("name", &Scope::from(person_fqn)).unwrap();

        let name_type_ref = match &name_symbol.data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!(
                "Expected Property type for name symbol, got: {:?}",
                name_symbol.data
            ),
        };
        // Get String symbol via the type_ref (it was created as unresolved)
        let string_symbol = db.get_symbol(*name_type_ref).unwrap();
        assert_eq!(string_symbol.name, "String");

        let age_symbol = db.lookup("age", &Scope::from(person_fqn)).unwrap();
        let age_type_ref = match &age_symbol.data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!("Expected Property type for age symbol"),
        };
        // Get Int symbol via the type_ref (it was created as unresolved)
        let int_symbol = db.get_symbol(*age_type_ref).unwrap();
        assert_eq!(int_symbol.name, "Int");

        // Check Service class parameter with custom type
        let service_fqn = definitions
            .iter()
            .find(|d| d.name == "Service")
            .unwrap()
            .fqn
            .as_ref()
            .unwrap();

        let repository_symbol = db.lookup("repository", &Scope::from(service_fqn)).unwrap();
        let repository_type_ref = match &repository_symbol.data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!("Expected Property type for repository symbol"),
        };
        // Get the Repository class symbol to compare
        let repository_class_symbol = db.lookup("Repository", &Scope::Root).unwrap();
        assert_eq!(repository_type_ref, &repository_class_symbol.id);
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
            .lookup("user", &Scope::from(process_user_def.fqn.as_ref().unwrap()))
            .unwrap();
        let user_type_ref = match &user_symbol.data {
            KotlinSymbolData::Parameter { type_ref, .. } => type_ref,
            _ => panic!("Expected Parameter type for user symbol"),
        };
        // Get the User class symbol via the type_ref (it's in package scope)
        let user_class_symbol = db.get_symbol(*user_type_ref).unwrap();
        assert_eq!(user_class_symbol.name, "User");

        // Check db parameter
        let db_symbol = db
            .lookup("db", &Scope::from(process_user_def.fqn.as_ref().unwrap()))
            .unwrap();
        let db_type_ref = match &db_symbol.data {
            KotlinSymbolData::Parameter { type_ref, .. } => type_ref,
            _ => panic!("Expected Parameter type for db symbol"),
        };
        // Get the Database class symbol via the type_ref (it's in package scope)
        let database_class_symbol = db.get_symbol(*db_type_ref).unwrap();
        assert_eq!(database_class_symbol.name, "Database");

        // Check timeout parameter with primitive type
        let timeout_symbol = db
            .lookup(
                "timeout",
                &Scope::from(process_user_def.fqn.as_ref().unwrap()),
            )
            .unwrap();

        let timeout_type_ref = match &timeout_symbol.data {
            KotlinSymbolData::Parameter { type_ref, .. } => type_ref,
            _ => panic!("Expected Parameter type for timeout symbol"),
        };
        // Get the Int symbol via the type_ref (it was created as unresolved)
        let int_symbol = db.get_symbol(*timeout_type_ref).unwrap();
        assert_eq!(int_symbol.name, "Int");

        // Check extension function parameters
        let validate_def = definitions.iter().find(|d| d.name == "validate").unwrap();

        let max_length_symbol = db
            .lookup(
                "maxLength",
                &Scope::from(validate_def.fqn.as_ref().unwrap()),
            )
            .unwrap();
        let max_length_type_ref = match &max_length_symbol.data {
            KotlinSymbolData::Parameter { type_ref, .. } => type_ref,
            _ => panic!("Expected Parameter type for maxLength symbol"),
        };
        // Get the Int symbol via the type_ref (it was created as unresolved)
        let max_length_int_symbol = db.get_symbol(*max_length_type_ref).unwrap();
        assert_eq!(max_length_int_symbol.name, "Int");

        // Check that function-scoped variable is also available as symbol
        let result_symbol = db.lookup(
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

        let status_symbol = db.lookup("Status", &Scope::from(status_def.fqn.as_ref().unwrap()));
        assert!(status_symbol.is_some());

        // Check function return type resolves to enum
        let get_status_def = definitions.iter().find(|d| d.name == "getStatus").unwrap();

        let get_status_symbol = db
            .lookup(
                "getStatus",
                &Scope::from(get_status_def.fqn.as_ref().unwrap()),
            )
            .unwrap();

        let status_symbol = db.lookup("Status", &Scope::Root).unwrap();

        let return_type = match &get_status_symbol.data {
            KotlinSymbolData::Function { return_type, .. } => return_type,
            _ => panic!("Expected Function type for getStatus symbol"),
        };

        assert_eq!(return_type, &status_symbol.id);
    }

    #[test]
    fn test_local_properties_are_added_to_symbols_table() {
        let kotlin_code = r#"
        data class User(val id: String)

        fun exampleWithLocalProperties() {
            val explicitUser: User = User(id = "123")
            val nonExplicitUser = User(id = "456")
        }
        "#;

        let (db, definitions) = setup_symbol_table(kotlin_code);

        let example_with_local_properties_def = definitions
            .iter()
            .find(|d| d.name == "exampleWithLocalProperties")
            .unwrap();

        let explicit_user_symbol = db.lookup(
            "explicitUser",
            &Scope::from(example_with_local_properties_def.fqn.as_ref().unwrap()),
        );
        assert!(explicit_user_symbol.is_some());

        let explicit_user_type_ref = match &explicit_user_symbol.unwrap().data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!("Expected Property type for explicitUser symbol"),
        };
        let explicit_user_class_symbol = db.get_symbol(*explicit_user_type_ref).unwrap();
        assert_eq!(explicit_user_class_symbol.name, "User");

        let non_explicit_user_symbol = db.lookup(
            "nonExplicitUser",
            &Scope::from(example_with_local_properties_def.fqn.as_ref().unwrap()),
        );
        assert!(non_explicit_user_symbol.is_some());

        let non_explicit_user_type_ref = match &non_explicit_user_symbol.unwrap().data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!("Expected Property type for nonExplicitUser symbol"),
        };
        let non_explicit_user_class_symbol = db.get_symbol(*non_explicit_user_type_ref).unwrap();
        assert_eq!(non_explicit_user_class_symbol.id, UNKNOWN_SYMBOL.id);
    }

    #[test]
    fn test_properties_declared_in_loops_are_added_to_symbols_table() {
        let kotlin_code = r#"
        data class User(val id: String)

        val allUsers = listOf()

        fun loopExample() {
            for (forUser: User in allUsers) {
                println(forUser.id)
            }

            var i: Int = 0
            while(i < allUsers.size) {
                val whileUser: User = allUsers[i]
                println(whileUser.id)
                i++
            }

            i = 0
            do {
                val doWhileUser: User = allUsers[i]
                println(doWhileUser.id)
                i++
            } while(i < allUsers.size)
        }
        "#;

        let (db, definitions) = setup_symbol_table(kotlin_code);

        let loop_example_def = definitions
            .iter()
            .find(|d| d.name == "loopExample")
            .unwrap();

        let for_user_symbol = db.lookup(
            "forUser",
            &Scope::from(loop_example_def.fqn.as_ref().unwrap()),
        );
        assert!(for_user_symbol.is_some());

        let for_user_type_ref = match &for_user_symbol.unwrap().data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!("Expected Property type for forUser symbol"),
        };
        let for_user_class_symbol = db.get_symbol(*for_user_type_ref).unwrap();
        assert_eq!(for_user_class_symbol.name, "User");

        let while_user_symbol = db.lookup(
            "whileUser",
            &Scope::from(loop_example_def.fqn.as_ref().unwrap()),
        );
        assert!(while_user_symbol.is_some());

        let while_user_type_ref = match &while_user_symbol.unwrap().data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!("Expected Property type for whileUser symbol"),
        };
        let while_user_class_symbol = db.get_symbol(*while_user_type_ref).unwrap();
        assert_eq!(while_user_class_symbol.name, "User");

        let do_while_user_symbol = db.lookup(
            "doWhileUser",
            &Scope::from(loop_example_def.fqn.as_ref().unwrap()),
        );
        assert!(do_while_user_symbol.is_some());

        let do_while_user_type_ref = match &do_while_user_symbol.unwrap().data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!("Expected Property type for doWhileUser symbol"),
        };

        let do_while_user_class_symbol = db.get_symbol(*do_while_user_type_ref).unwrap();
        assert_eq!(do_while_user_class_symbol.name, "User");
    }

    #[test]
    fn test_properties_declared_in_when_expression_are_added_to_symbols_table() {
        let kotlin_code = r#"
        data class User(val id: String)

        fun whenExample() {
            when (val whenUser: User = User(id = "123")) {
                User("123") -> println("found")
                else -> {
                    val message: String = "Found user $whenUser"
                    println(message)
                }
            }
        }
        "#;

        let (db, definitions) = setup_symbol_table(kotlin_code);

        let when_example_def = definitions
            .iter()
            .find(|d| d.name == "whenExample")
            .unwrap();

        let when_user_symbol = db.lookup(
            "whenUser",
            &Scope::from(when_example_def.fqn.as_ref().unwrap()),
        );
        assert!(when_user_symbol.is_some());

        let when_user_type_ref = match &when_user_symbol.unwrap().data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!("Expected Property type for whenUser symbol"),
        };
        let when_user_class_symbol = db.get_symbol(*when_user_type_ref).unwrap();
        assert_eq!(when_user_class_symbol.name, "User");

        let message_symbol = db.lookup(
            "message",
            &Scope::from(when_example_def.fqn.as_ref().unwrap()),
        );
        assert!(message_symbol.is_some());

        let message_type_ref = match &message_symbol.unwrap().data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!("Expected Property type for message symbol"),
        };

        let message_class_symbol = db.get_symbol(*message_type_ref).unwrap();
        assert_eq!(message_class_symbol.name, "String");
    }

    #[test]
    fn test_properties_declared_in_try_expression_are_added_to_symbols_table() {
        let kotlin_code = r#"
        data class User(val id: String)

        fun tryExample() {
            try {
                val tryUser: User = User(id = "123")
                println(tryUser.id)
            } catch (e: Exception) {
                val catchMessage: String = "Found user $e"
                println(catchMessage)
            } finally {
                val finallyMessage: String = "finally"
                println(finallyMessage)
            }
        }
        "#;

        let (db, definitions) = setup_symbol_table(kotlin_code);

        let try_example_def = definitions.iter().find(|d| d.name == "tryExample").unwrap();

        let try_user_symbol = db.lookup(
            "tryUser",
            &Scope::from(try_example_def.fqn.as_ref().unwrap()),
        );
        assert!(try_user_symbol.is_some());

        let try_user_type_ref = match &try_user_symbol.unwrap().data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!("Expected Property type for tryUser symbol"),
        };
        let try_user_class_symbol = db.get_symbol(*try_user_type_ref).unwrap();
        assert_eq!(try_user_class_symbol.name, "User");

        let catch_message_symbol = db.lookup(
            "catchMessage",
            &Scope::from(try_example_def.fqn.as_ref().unwrap()),
        );
        assert!(catch_message_symbol.is_some());

        let catch_message_type_ref = match &catch_message_symbol.unwrap().data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!("Expected Property type for catchMessage symbol"),
        };
        let catch_message_class_symbol = db.get_symbol(*catch_message_type_ref).unwrap();
        assert_eq!(catch_message_class_symbol.name, "String");

        let finally_message_symbol = db.lookup(
            "finallyMessage",
            &Scope::from(try_example_def.fqn.as_ref().unwrap()),
        );
        assert!(finally_message_symbol.is_some());

        let finally_message_type_ref = match &finally_message_symbol.unwrap().data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!("Expected Property type for finallyMessage symbol"),
        };
        let finally_message_class_symbol = db.get_symbol(*finally_message_type_ref).unwrap();
        assert_eq!(finally_message_class_symbol.name, "String");
    }

    #[test]
    fn test_properties_declared_in_if_expression_are_added_to_symbols_table() {
        let kotlin_code = r#"
        data class User(val id: String)

        fun ifExample() {
            if (true) {
                val ifUser: User = User(id = "123")
                println(ifUser.id)
            } else {
                val elseUser: User = User(id = "456")
                println(elseUser.id)
            }
        }
        "#;

        let (db, definitions) = setup_symbol_table(kotlin_code);

        let if_example_def = definitions.iter().find(|d| d.name == "ifExample").unwrap();

        let if_user_symbol =
            db.lookup("ifUser", &Scope::from(if_example_def.fqn.as_ref().unwrap()));
        assert!(if_user_symbol.is_some());

        let if_user_type_ref = match &if_user_symbol.unwrap().data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!("Expected Property type for ifUser symbol"),
        };
        let if_user_class_symbol = db.get_symbol(*if_user_type_ref).unwrap();
        assert_eq!(if_user_class_symbol.name, "User");

        let else_user_symbol = db.lookup(
            "elseUser",
            &Scope::from(if_example_def.fqn.as_ref().unwrap()),
        );
        assert!(else_user_symbol.is_some());

        let else_user_type_ref = match &else_user_symbol.unwrap().data {
            KotlinSymbolData::Property { type_ref, .. } => type_ref,
            _ => panic!("Expected Property type for elseUser symbol"),
        };

        let else_user_class_symbol = db.get_symbol(*else_user_type_ref).unwrap();
        assert_eq!(else_user_class_symbol.name, "User");
    }
}
