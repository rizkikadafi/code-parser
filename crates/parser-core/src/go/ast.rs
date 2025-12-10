use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;

use crate::go::imports::extract_imports;
use crate::go::types::{
    GoDefinitionInfo, GoDefinitionMetadata, GoDefinitionType, GoFqn, GoInterfaceMethod,
    GoParameter, GoReferenceInfo, GoReturnType, GoSignature, GoStructField, GoTypeParameter,
};
use crate::utils::node_to_range;

use super::analyzer::GoAnalyzerResult;

/// Parse a Go AST and extract all definitions, imports, and references
///
/// # Arguments
/// * `ast` - The ast-grep AST for the Go source code
///
/// # Returns
/// * `GoAnalyzerResult` containing all extracted information
pub fn parse_ast(ast: &AstGrep<StrDoc<SupportLang>>) -> GoAnalyzerResult {
    let root = ast.root();

    let mut definitions = Vec::new();
    let mut imports = Vec::new();
    let mut references = Vec::new();

    // Extract package name first
    let package_name = extract_package_name(&root);

    // Extract imports
    extract_imports(&root, &mut imports);

    // Extract all definitions
    extract_definitions(&root, &mut definitions, package_name.as_deref());

    // Optionally extract references (function calls, etc.)
    extract_references(&root, &mut references);

    GoAnalyzerResult {
        definitions,
        imports,
        references,
    }
}

/// Extract the package name from the Go source file
fn extract_package_name(node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    for child in node.children() {
        if child.kind().as_ref() == "package_clause" {
            // Look for package_identifier
            for package_child in child.children() {
                if package_child.kind().as_ref() == "package_identifier" {
                    return Some(package_child.text().to_string());
                }
            }
        }
    }
    None
}

/// Extract all definitions from the AST
fn extract_definitions(
    node: &Node<StrDoc<SupportLang>>,
    definitions: &mut Vec<GoDefinitionInfo>,
    current_package: Option<&str>,
) {
    match node.kind().as_ref() {
        "function_declaration" => {
            if let Some(def) = extract_function(node, current_package) {
                definitions.push(def);
            }
        }
        "method_declaration" => {
            if let Some(def) = extract_method(node, current_package) {
                definitions.push(def);
            }
        }
        "type_declaration" => {
            extract_type_definitions(node, definitions, current_package);
        }
        "const_declaration" => {
            extract_const_declarations(node, definitions, current_package);
        }
        "var_declaration" => {
            extract_var_declarations(node, definitions, current_package);
        }
        _ => {}
    }

    // Recurse through children
    for child in node.children() {
        extract_definitions(&child, definitions, current_package);
    }
}

/// Extract a function declaration
fn extract_function(
    node: &Node<StrDoc<SupportLang>>,
    package: Option<&str>,
) -> Option<GoDefinitionInfo> {
    let name_node = node.field("name")?;
    let name = name_node.text().to_string();

    let range = node_to_range(node);
    let docstring = extract_docstring(node);

    // Extract function signature
    let signature = extract_signature(node);

    // Extract type parameters (generics)
    let type_parameters = extract_type_parameters(node);

    Some(GoDefinitionInfo {
        name: name.clone(),
        definition_type: GoDefinitionType::Function,
        range,
        fqn: GoFqn {
            package: package.map(String::from),
            receiver: None,
            name,
        },
        metadata: Some(GoDefinitionMetadata {
            docstring,
            signature: Some(signature),
            struct_fields: None,
            interface_methods: None,
            type_parameters: if type_parameters.is_empty() {
                None
            } else {
                Some(type_parameters)
            },
        }),
    })
}

/// Extract a method declaration
fn extract_method(
    node: &Node<StrDoc<SupportLang>>,
    package: Option<&str>,
) -> Option<GoDefinitionInfo> {
    let name_node = node.field("name")?;
    let name = name_node.text().to_string();

    // Extract receiver type
    let receiver = node
        .field("receiver")
        .and_then(|r| extract_receiver_type(&r));

    let range = node_to_range(node);
    let docstring = extract_docstring(node);

    // Extract method signature
    let signature = extract_signature(node);

    // Extract type parameters (generics)
    let type_parameters = extract_type_parameters(node);

    Some(GoDefinitionInfo {
        name: name.clone(),
        definition_type: GoDefinitionType::Method,
        range,
        fqn: GoFqn {
            package: package.map(String::from),
            receiver,
            name,
        },
        metadata: Some(GoDefinitionMetadata {
            docstring,
            signature: Some(signature),
            struct_fields: None,
            interface_methods: None,
            type_parameters: if type_parameters.is_empty() {
                None
            } else {
                Some(type_parameters)
            },
        }),
    })
}

/// Extract type declarations (structs, interfaces, type aliases)
fn extract_type_definitions(
    node: &Node<StrDoc<SupportLang>>,
    definitions: &mut Vec<GoDefinitionInfo>,
    package: Option<&str>,
) {
    // Go's type_declaration can contain a type_spec or type_spec_list
    for child in node.children() {
        if child.kind().as_ref() == "type_spec" {
            if let Some(def) = extract_type_spec(&child, package) {
                definitions.push(def);
            }
        } else if child.kind().as_ref() == "type_spec_list" {
            for spec_child in child.children() {
                if spec_child.kind().as_ref() == "type_spec"
                    && let Some(def) = extract_type_spec(&spec_child, package)
                {
                    definitions.push(def);
                }
            }
        }
    }
}

/// Extract a single type specification
fn extract_type_spec(
    node: &Node<StrDoc<SupportLang>>,
    package: Option<&str>,
) -> Option<GoDefinitionInfo> {
    let name_node = node.field("name")?;
    let name = name_node.text().to_string();

    // Determine the type of type definition
    let type_node = node.field("type")?;
    let (definition_type, struct_fields, interface_methods) = match type_node.kind().as_ref() {
        "struct_type" => {
            let fields = extract_struct_fields(&type_node);
            (GoDefinitionType::Struct, Some(fields), None)
        }
        "interface_type" => {
            let methods = extract_interface_methods(&type_node);
            (GoDefinitionType::Interface, None, Some(methods))
        }
        _ => (GoDefinitionType::Type, None, None), // Type alias or named type
    };

    let range = node_to_range(node);
    let docstring = extract_docstring(node);

    // Extract type parameters (generics)
    let type_parameters = node
        .field("type_parameters")
        .map(|tp_node| extract_type_parameter_list(&tp_node))
        .filter(|tp| !tp.is_empty());

    Some(GoDefinitionInfo {
        name: name.clone(),
        definition_type,
        range,
        fqn: GoFqn {
            package: package.map(String::from),
            receiver: None,
            name,
        },
        metadata: Some(GoDefinitionMetadata {
            docstring,
            signature: None,
            struct_fields,
            interface_methods,
            type_parameters,
        }),
    })
}

/// Extract constant declarations
fn extract_const_declarations(
    node: &Node<StrDoc<SupportLang>>,
    definitions: &mut Vec<GoDefinitionInfo>,
    package: Option<&str>,
) {
    // const declarations can have const_spec or const_spec_list
    for child in node.children() {
        if child.kind().as_ref() == "const_spec" {
            if let Some(def) = extract_const_spec(&child, package) {
                definitions.push(def);
            }
        } else if child.kind().as_ref() == "const_spec_list" {
            for spec_child in child.children() {
                if spec_child.kind().as_ref() == "const_spec"
                    && let Some(def) = extract_const_spec(&spec_child, package)
                {
                    definitions.push(def);
                }
            }
        }
    }
}

/// Extract a single const specification
fn extract_const_spec(
    node: &Node<StrDoc<SupportLang>>,
    package: Option<&str>,
) -> Option<GoDefinitionInfo> {
    // const_spec has name field
    let name_node = node.field("name")?;
    let name = name_node.text().to_string();

    let range = node_to_range(node);
    let docstring = extract_docstring(node);

    Some(GoDefinitionInfo {
        name: name.clone(),
        definition_type: GoDefinitionType::Constant,
        range,
        fqn: GoFqn {
            package: package.map(String::from),
            receiver: None,
            name,
        },
        metadata: Some(GoDefinitionMetadata {
            docstring,
            signature: None,
            struct_fields: None,
            interface_methods: None,
            type_parameters: None,
        }),
    })
}

/// Extract variable declarations
fn extract_var_declarations(
    node: &Node<StrDoc<SupportLang>>,
    definitions: &mut Vec<GoDefinitionInfo>,
    package: Option<&str>,
) {
    // var declarations can have var_spec or var_spec_list
    for child in node.children() {
        if child.kind().as_ref() == "var_spec" {
            if let Some(def) = extract_var_spec(&child, package) {
                definitions.push(def);
            }
        } else if child.kind().as_ref() == "var_spec_list" {
            for spec_child in child.children() {
                if spec_child.kind().as_ref() == "var_spec"
                    && let Some(def) = extract_var_spec(&spec_child, package)
                {
                    definitions.push(def);
                }
            }
        }
    }
}

/// Extract a single var specification
fn extract_var_spec(
    node: &Node<StrDoc<SupportLang>>,
    package: Option<&str>,
) -> Option<GoDefinitionInfo> {
    let name_node = node.field("name")?;
    let name = name_node.text().to_string();

    let range = node_to_range(node);
    let docstring = extract_docstring(node);

    Some(GoDefinitionInfo {
        name: name.clone(),
        definition_type: GoDefinitionType::Variable,
        range,
        fqn: GoFqn {
            package: package.map(String::from),
            receiver: None,
            name,
        },
        metadata: Some(GoDefinitionMetadata {
            docstring,
            signature: None,
            struct_fields: None,
            interface_methods: None,
            type_parameters: None,
        }),
    })
}

/// Extract references (function calls, method calls, etc.)
fn extract_references(node: &Node<StrDoc<SupportLang>>, references: &mut Vec<GoReferenceInfo>) {
    // Match on different node types to extract various kinds of references
    match node.kind().as_ref() {
        "call_expression" => {
            // Handle function calls and method calls
            extract_call_reference(node, references);
        }
        "composite_literal" => {
            // Handle struct instantiations
            extract_struct_instantiation(node, references);
        }
        "identifier" => {
            // Handle variable and constant references
            // Note: We need context to determine if this is a reference vs definition
            extract_identifier_reference(node, references);
        }
        "type_identifier" | "qualified_type" => {
            // Handle type references in type positions
            extract_type_reference(node, references);
        }
        "type_assertion_expression" => {
            // Handle type assertions like value.(Type)
            extract_type_assertion_reference(node, references);
        }
        _ => {}
    }

    // Recursively traverse all child nodes
    for child in node.children() {
        extract_references(&child, references);
    }
}

/// Helper function to classify and extract call expression references
fn extract_call_reference(node: &Node<StrDoc<SupportLang>>, references: &mut Vec<GoReferenceInfo>) {
    // Get the function being called
    if let Some(function_node) = node.field("function") {
        match function_node.kind().as_ref() {
            "selector_expression" => {
                // Could be either package.Function() or object.Method()
                // Heuristic: distinguish based on operand type and common patterns
                if let Some(field_node) = function_node.field("field") {
                    let is_method_call = if let Some(operand) = function_node.field("operand") {
                        // Check if operand is a complex expression or variable
                        match operand.kind().as_ref() {
                            "identifier" => {
                                // Simple identifier - could be package or variable
                                // Heuristic: common Go package names vs variable names
                                let operand_text = operand.text().to_string();

                                // Common standard library package names
                                let common_packages = [
                                    "fmt", "http", "io", "os", "strings", "time", "json", "sql",
                                    "net", "log", "errors", "context", "sync", "bytes", "bufio",
                                    "strconv", "reflect", "sort", "math", "rand", "crypto",
                                    "encoding", "database",
                                ];

                                // If it's a common package name, treat as function call
                                if common_packages.contains(&operand_text.as_str()) {
                                    false // Not a method call
                                } else {
                                    // Otherwise, assume it's a variable (method call)
                                    // This handles user-defined variables like "user", "person", etc.
                                    true
                                }
                            }
                            "call_expression" | "selector_expression" | "composite_literal" => {
                                // Operand is a complex expression, definitely a method call
                                true
                            }
                            _ => false,
                        }
                    } else {
                        false
                    };

                    let ref_type = if is_method_call {
                        crate::go::types::GoReferenceType::MethodCall
                    } else {
                        crate::go::types::GoReferenceType::FunctionCall
                    };

                    references.push(GoReferenceInfo {
                        name: field_node.text().to_string(),
                        range: node_to_range(&field_node),
                        reference_type: ref_type,
                    });
                }
            }
            "identifier" => {
                // Simple function call: functionName()
                references.push(GoReferenceInfo {
                    name: function_node.text().to_string(),
                    range: node_to_range(&function_node),
                    reference_type: crate::go::types::GoReferenceType::FunctionCall,
                });
            }
            _ => {}
        }
    }
}

/// Helper function to extract struct instantiation references
fn extract_struct_instantiation(
    node: &Node<StrDoc<SupportLang>>,
    references: &mut Vec<GoReferenceInfo>,
) {
    // Get the type being instantiated
    if let Some(type_node) = node.field("type") {
        let type_name = match type_node.kind().as_ref() {
            "type_identifier" => Some(type_node.text().to_string()),
            "qualified_type" => {
                // For qualified types like package.Type
                type_node
                    .field("name")
                    .map(|n| n.text().to_string())
                    .or_else(|| Some(type_node.text().to_string()))
            }
            _ => None,
        };

        if let Some(name) = type_name {
            references.push(GoReferenceInfo {
                name,
                range: node_to_range(&type_node),
                reference_type: crate::go::types::GoReferenceType::StructInstantiation,
            });
        }
    }
}

/// Helper function to extract identifier references (variables, constants)
fn extract_identifier_reference(
    node: &Node<StrDoc<SupportLang>>,
    references: &mut Vec<GoReferenceInfo>,
) {
    // Skip identifiers in definition contexts
    if let Some(parent) = node.parent() {
        match parent.kind().as_ref() {
            // Skip if this identifier is being defined
            "function_declaration"
            | "method_declaration"
            | "type_declaration"
            | "type_spec"
            | "const_spec"
            | "var_spec"
            | "parameter_declaration"
            | "field_declaration" => {
                return;
            }
            // Skip if it's the field name in a selector_expression (e.g., obj.field)
            "selector_expression" => {
                if let Some(field) = parent.field("field")
                    && field.range() == node.range()
                {
                    return;
                }
            }
            _ => {}
        }
    }

    // Only capture identifiers in expression contexts
    if let Some(parent) = node.parent() {
        match parent.kind().as_ref() {
            "binary_expression"
            | "unary_expression"
            | "assignment_statement"
            | "return_statement"
            | "expression_statement"
            | "call_expression"
            | "argument_list"
            | "short_var_declaration" => {
                references.push(GoReferenceInfo {
                    name: node.text().to_string(),
                    range: node_to_range(node),
                    reference_type: crate::go::types::GoReferenceType::VariableReference,
                });
            }
            _ => {}
        }
    }
}

/// Helper function to extract type references
fn extract_type_reference(node: &Node<StrDoc<SupportLang>>, references: &mut Vec<GoReferenceInfo>) {
    // Only extract type references in type annotation contexts
    if let Some(parent) = node.parent() {
        match parent.kind().as_ref() {
            "parameter_declaration"
            | "var_declaration"
            | "var_spec"
            | "const_spec"
            | "type_spec"
            | "field_declaration" => {
                references.push(GoReferenceInfo {
                    name: node.text().to_string(),
                    range: node_to_range(node),
                    reference_type: crate::go::types::GoReferenceType::TypeReference,
                });
            }
            _ => {}
        }
    }
}

/// Helper function to extract type assertion references
fn extract_type_assertion_reference(
    node: &Node<StrDoc<SupportLang>>,
    references: &mut Vec<GoReferenceInfo>,
) {
    // Type assertion: value.(Type)
    if let Some(type_node) = node.field("type") {
        references.push(GoReferenceInfo {
            name: type_node.text().to_string(),
            range: node_to_range(&type_node),
            reference_type: crate::go::types::GoReferenceType::TypeReference,
        });
    }
}

/// Extract receiver type from a method receiver
fn extract_receiver_type(receiver_node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    // Receiver can be (r ReceiverType) or (r *ReceiverType)
    for child in receiver_node.children() {
        if child.kind().as_ref() == "parameter_declaration" {
            // Look for the type
            if let Some(type_node) = child.field("type") {
                return Some(type_node.text().to_string());
            }
        }
    }
    None
}

/// Extract function/method signature (parameters and return types)
fn extract_signature(node: &Node<StrDoc<SupportLang>>) -> GoSignature {
    let parameters = if let Some(params_node) = node.field("parameters") {
        extract_parameters(&params_node)
    } else {
        Vec::new()
    };

    let return_types = if let Some(result_node) = node.field("result") {
        extract_return_types(&result_node)
    } else {
        Vec::new()
    };

    let type_parameters = if let Some(tp_node) = node.field("type_parameters") {
        extract_type_parameter_list(&tp_node)
    } else {
        Vec::new()
    };

    GoSignature {
        parameters,
        return_types,
        type_parameters,
    }
}

/// Extract parameters from a parameter list
fn extract_parameters(params_node: &Node<StrDoc<SupportLang>>) -> Vec<GoParameter> {
    let mut parameters = Vec::new();

    for child in params_node.children() {
        if child.kind().as_ref() == "parameter_declaration" {
            // parameter_declaration can have multiple names with one type
            // e.g., (a, b int) or (name string)
            let mut names = Vec::new();
            let mut param_type = String::new();
            let mut is_variadic = false;

            for param_child in child.children() {
                match param_child.kind().as_ref() {
                    "identifier" => {
                        names.push(param_child.text().to_string());
                    }
                    "variadic_parameter_declaration" => {
                        is_variadic = true;
                        // Get the type from variadic declaration
                        for variadic_child in param_child.children() {
                            if variadic_child.kind().as_ref() != "..." {
                                param_type = variadic_child.text().to_string();
                            }
                        }
                    }
                    _ => {
                        // Check if this is the type field
                        if let Some(type_node) = child.field("type") {
                            param_type = type_node.text().to_string();
                        }
                    }
                }
            }

            // If we found a type but no names, it's an unnamed parameter
            if names.is_empty() {
                if let Some(type_node) = child.field("type") {
                    param_type = type_node.text().to_string();
                    parameters.push(GoParameter {
                        name: String::new(),
                        param_type,
                        is_variadic,
                    });
                }
            } else {
                // Create a parameter for each name with the same type
                for name in names {
                    parameters.push(GoParameter {
                        name,
                        param_type: param_type.clone(),
                        is_variadic,
                    });
                }
            }
        } else if child.kind().as_ref() == "variadic_parameter_declaration" {
            // Handle standalone variadic parameters
            let mut name = String::new();
            let mut param_type = String::new();

            if let Some(name_node) = child.field("name") {
                name = name_node.text().to_string();
            }
            if let Some(type_node) = child.field("type") {
                param_type = type_node.text().to_string();
            }

            parameters.push(GoParameter {
                name,
                param_type,
                is_variadic: true,
            });
        }
    }

    parameters
}

/// Extract return types from a result node
fn extract_return_types(result_node: &Node<StrDoc<SupportLang>>) -> Vec<GoReturnType> {
    let mut return_types = Vec::new();

    // Result can be a single type or a parameter_list with named/unnamed returns
    match result_node.kind().as_ref() {
        "parameter_list" => {
            // Named or multiple return values
            for child in result_node.children() {
                if child.kind().as_ref() == "parameter_declaration" {
                    // Can have a name or be unnamed
                    let name = child.field("name").map(|n| n.text().to_string());
                    if let Some(type_node) = child.field("type") {
                        return_types.push(GoReturnType {
                            type_name: type_node.text().to_string(),
                            name,
                        });
                    }
                }
            }
        }
        _ => {
            // Single unnamed return type
            return_types.push(GoReturnType {
                type_name: result_node.text().to_string(),
                name: None,
            });
        }
    }

    return_types
}

/// Extract type parameters from a function/method/type
fn extract_type_parameters(node: &Node<StrDoc<SupportLang>>) -> Vec<GoTypeParameter> {
    if let Some(tp_node) = node.field("type_parameters") {
        extract_type_parameter_list(&tp_node)
    } else {
        Vec::new()
    }
}

/// Extract type parameter list
fn extract_type_parameter_list(tp_node: &Node<StrDoc<SupportLang>>) -> Vec<GoTypeParameter> {
    let mut type_parameters = Vec::new();

    for child in tp_node.children() {
        if child.kind().as_ref() == "type_parameter_declaration" {
            // A type_parameter_declaration can have multiple names with a shared constraint
            // e.g., "T, U any" is a single declaration with multiple type parameter names

            // The type_parameter_declaration node has the structure: "T, U any"
            // where "T, U" are the parameter names and "any" is the constraint
            // We need to manually parse the text to extract multiple names

            let decl_text = child.text().to_string();

            // Try to get constraint from the "type" field first
            let mut constraint = if let Some(type_node) = child.field("type") {
                type_node.text().to_string()
            } else {
                "any".to_string()
            };

            // Parse names from the text
            // The structure is typically "Name1, Name2, ... Constraint"
            // We need to split by comma and extract names before the constraint
            let mut names = Vec::new();

            if let Some(name_node) = child.field("name") {
                // The name field might give us the first name
                let first_name = name_node.text().to_string();
                names.push(first_name);

                // Check if there are more names in the text
                // Split the declaration text and look for comma-separated identifiers
                let parts: Vec<&str> = decl_text.split(',').collect();
                if parts.len() > 1 {
                    // We have multiple names
                    for part in &parts[1..] {
                        let trimmed = part.trim();
                        // Extract the identifier before any space/constraint
                        if let Some(ident) = trimmed.split_whitespace().next()
                            && ident != constraint
                            && !ident.is_empty()
                        {
                            names.push(ident.to_string());
                        }
                    }
                }
            }

            // If no names were found via children, try using the field API
            if names.is_empty()
                && let Some(name_node) = child.field("name")
            {
                names.push(name_node.text().to_string());
            }

            // Get constraint from field if we didn't find it in children
            if constraint == "any"
                && let Some(type_node) = child.field("type")
            {
                constraint = type_node.text().to_string();
            }

            // Create a type parameter for each name with the shared constraint
            for name in names {
                type_parameters.push(GoTypeParameter {
                    name,
                    constraint: constraint.clone(),
                });
            }
        }
    }

    type_parameters
}

/// Extract struct fields from a struct type
fn extract_struct_fields(struct_node: &Node<StrDoc<SupportLang>>) -> Vec<GoStructField> {
    let mut fields = Vec::new();

    // Look for field_declaration_list
    for child in struct_node.children() {
        if child.kind().as_ref() == "field_declaration_list" {
            for field_child in child.children() {
                if field_child.kind().as_ref() == "field_declaration" {
                    // Field can have multiple names with one type
                    // e.g., Name, Email string
                    // or be an embedded type (no name)
                    let mut names = Vec::new();
                    let mut field_type = String::new();
                    let mut tag: Option<String> = None;
                    let mut is_embedded = false;

                    for field_part in field_child.children() {
                        match field_part.kind().as_ref() {
                            "field_identifier" | "identifier" => {
                                names.push(field_part.text().to_string());
                            }
                            "raw_string_literal" | "interpreted_string_literal" => {
                                // This is the struct tag - keep the content inside backticks
                                let tag_text = field_part.text().to_string();
                                // Remove surrounding quotes/backticks
                                let cleaned = if (tag_text.starts_with('`')
                                    && tag_text.ends_with('`'))
                                    || (tag_text.starts_with('"') && tag_text.ends_with('"'))
                                {
                                    tag_text[1..tag_text.len() - 1].to_string()
                                } else {
                                    tag_text
                                };
                                tag = Some(cleaned);
                            }
                            _ => {
                                // Check for type field
                                if let Some(type_node) = field_child.field("type") {
                                    field_type = type_node.text().to_string();
                                }
                            }
                        }
                    }

                    // If no names but we have a type, it's an embedded field
                    if names.is_empty() {
                        if let Some(type_node) = field_child.field("type") {
                            field_type = type_node.text().to_string();
                            is_embedded = true;
                            fields.push(GoStructField {
                                name: String::new(),
                                field_type: field_type.clone(),
                                tag: tag.clone(),
                                is_embedded,
                            });
                        }
                    } else {
                        // Create a field for each name
                        for name in names {
                            fields.push(GoStructField {
                                name,
                                field_type: field_type.clone(),
                                tag: tag.clone(),
                                is_embedded,
                            });
                        }
                    }
                }
            }
        }
    }

    fields
}

/// Extract interface methods from an interface type
fn extract_interface_methods(interface_node: &Node<StrDoc<SupportLang>>) -> Vec<GoInterfaceMethod> {
    let mut methods = Vec::new();

    // Look for method_elem (tree-sitter-go uses method_elem, not method_spec)
    for child in interface_node.children() {
        if child.kind().as_ref() == "method_elem" {
            // method_elem can be either a method signature or an embedded interface
            // Check if it has a "name" field - if so, it's a method
            if let Some(method) = extract_interface_method(&child) {
                methods.push(method);
            } else {
                // It might be an embedded interface (type_identifier)
                for elem_child in child.children() {
                    if elem_child.kind().as_ref() == "type_identifier"
                        || elem_child.kind().as_ref() == "qualified_type"
                    {
                        methods.push(GoInterfaceMethod {
                            name: format!("(embedded: {})", elem_child.text()),
                            parameters: Vec::new(),
                            return_types: Vec::new(),
                            type_parameters: Vec::new(),
                        });
                    }
                }
            }
        }
    }

    methods
}

/// Extract a single interface method specification
fn extract_interface_method(method_node: &Node<StrDoc<SupportLang>>) -> Option<GoInterfaceMethod> {
    let name = method_node.field("name")?.text().to_string();

    let parameters = if let Some(params_node) = method_node.field("parameters") {
        extract_parameters(&params_node)
    } else {
        Vec::new()
    };

    let return_types = if let Some(result_node) = method_node.field("result") {
        extract_return_types(&result_node)
    } else {
        Vec::new()
    };

    let type_parameters = if let Some(tp_node) = method_node.field("type_parameters") {
        extract_type_parameter_list(&tp_node)
    } else {
        Vec::new()
    };

    Some(GoInterfaceMethod {
        name,
        parameters,
        return_types,
        type_parameters,
    })
}

/// Extract documentation comment (docstring) from the node
fn extract_docstring(node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    // Look for comment nodes immediately before this node
    let mut prev = node.prev();
    let mut comments = Vec::new();

    while let Some(prev_node) = prev {
        let kind = prev_node.kind();
        if kind.as_ref() == "comment" {
            let comment_text = prev_node.text().to_string();
            // Go doc comments start with //
            if comment_text.starts_with("//") {
                comments.push(comment_text.trim_start_matches("//").trim().to_string());
            }
            prev = prev_node.prev();
        } else if kind.as_ref() == "line_comment" {
            let comment_text = prev_node.text().to_string();
            comments.push(comment_text.trim_start_matches("//").trim().to_string());
            prev = prev_node.prev();
        } else {
            break;
        }
    }

    if comments.is_empty() {
        None
    } else {
        // Reverse since we collected from bottom to top
        comments.reverse();
        Some(comments.join("\n"))
    }
}

/// Convert Go FQN to string representation
///
/// # Format
/// - Functions: `package.FunctionName`
/// - Methods: `package.Type.MethodName` or `Type.MethodName`
/// - Structs/Interfaces: `package.TypeName`
/// - Constants/Variables: `package.Name`
pub fn go_fqn_to_string(fqn: &GoFqn) -> String {
    match (&fqn.package, &fqn.receiver) {
        (Some(pkg), Some(recv)) => {
            // Clean receiver type (remove * prefix for pointer types)
            let clean_recv = recv.trim_start_matches('*').trim();
            format!("{}.{}.{}", pkg, clean_recv, fqn.name)
        }
        (Some(pkg), None) => format!("{}.{}", pkg, fqn.name),
        (None, Some(recv)) => {
            let clean_recv = recv.trim_start_matches('*').trim();
            format!("{}.{}", clean_recv, fqn.name)
        }
        (None, None) => fqn.name.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_go_fqn_to_string() {
        // Function FQN
        let fqn = GoFqn {
            package: Some("main".to_string()),
            receiver: None,
            name: "HelloWorld".to_string(),
        };
        assert_eq!(go_fqn_to_string(&fqn), "main.HelloWorld");

        // Method FQN
        let fqn = GoFqn {
            package: Some("models".to_string()),
            receiver: Some("User".to_string()),
            name: "GetEmail".to_string(),
        };
        assert_eq!(go_fqn_to_string(&fqn), "models.User.GetEmail");

        // Method FQN with pointer receiver
        let fqn = GoFqn {
            package: Some("models".to_string()),
            receiver: Some("*User".to_string()),
            name: "SetEmail".to_string(),
        };
        assert_eq!(go_fqn_to_string(&fqn), "models.User.SetEmail");

        // Type FQN
        let fqn = GoFqn {
            package: Some("models".to_string()),
            receiver: None,
            name: "Person".to_string(),
        };
        assert_eq!(go_fqn_to_string(&fqn), "models.Person");

        // No package
        let fqn = GoFqn {
            package: None,
            receiver: None,
            name: "localFunc".to_string(),
        };
        assert_eq!(go_fqn_to_string(&fqn), "localFunc");
    }

    #[test]
    fn test_node_to_range() {
        // This test requires actual AST nodes, so we'll create a simple Go AST
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = "package main\n\nfunc Hello() string {\n    return \"hello\"\n}";
        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let root = ast.root();

        let range = node_to_range(&root);
        assert_eq!(range.start.line, 0);
        assert_eq!(range.start.column, 0);
    }

    #[test]
    fn test_extract_struct_fields() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"package main

type User struct {
    ID   int    `json:"id"`
    Name string `json:"name" db:"name"`
    Email string
}
"#;
        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Find the User struct
        let user_struct = result
            .definitions
            .iter()
            .find(|d| d.name == "User")
            .expect("User struct not found");

        assert_eq!(user_struct.definition_type, GoDefinitionType::Struct);

        let fields = user_struct
            .metadata
            .as_ref()
            .and_then(|m| m.struct_fields.as_ref())
            .expect("Struct fields not found");

        assert_eq!(fields.len(), 3);

        // Check ID field
        assert_eq!(fields[0].name, "ID");
        assert_eq!(fields[0].field_type, "int");
        assert_eq!(fields[0].tag, Some("json:\"id\"".to_string()));
        assert!(!fields[0].is_embedded);

        // Check Name field
        assert_eq!(fields[1].name, "Name");
        assert_eq!(fields[1].field_type, "string");
        assert_eq!(fields[1].tag, Some("json:\"name\" db:\"name\"".to_string()));

        // Check Email field (no tag)
        assert_eq!(fields[2].name, "Email");
        assert_eq!(fields[2].field_type, "string");
        assert!(fields[2].tag.is_none());
    }

    #[test]
    fn test_extract_embedded_struct_fields() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"package main

type Base struct {
    ID int
}

type Extended struct {
    Base
    Name string
}
"#;
        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        let extended = result
            .definitions
            .iter()
            .find(|d| d.name == "Extended")
            .expect("Extended struct not found");

        let fields = extended
            .metadata
            .as_ref()
            .and_then(|m| m.struct_fields.as_ref())
            .expect("Struct fields not found");

        assert_eq!(fields.len(), 2);

        // Check embedded Base field
        assert_eq!(fields[0].name, "");
        assert_eq!(fields[0].field_type, "Base");
        assert!(fields[0].is_embedded);

        // Check Name field
        assert_eq!(fields[1].name, "Name");
        assert_eq!(fields[1].field_type, "string");
        assert!(!fields[1].is_embedded);
    }

    #[test]
    fn test_extract_interface_methods() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"package main

type Reader interface {
    Read(p []byte) (n int, err error)
    Close() error
}
"#;
        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        let reader = result
            .definitions
            .iter()
            .find(|d| d.name == "Reader")
            .expect("Reader interface not found");

        assert_eq!(reader.definition_type, GoDefinitionType::Interface);

        let methods = reader
            .metadata
            .as_ref()
            .and_then(|m| m.interface_methods.as_ref())
            .expect("Interface methods not found");

        assert_eq!(methods.len(), 2);

        // Check Read method
        assert_eq!(methods[0].name, "Read");
        assert_eq!(methods[0].parameters.len(), 1);
        assert_eq!(methods[0].parameters[0].name, "p");
        assert_eq!(methods[0].parameters[0].param_type, "[]byte");
        assert_eq!(methods[0].return_types.len(), 2);

        // Check Close method
        assert_eq!(methods[1].name, "Close");
        assert_eq!(methods[1].parameters.len(), 0);
        assert_eq!(methods[1].return_types.len(), 1);
        assert_eq!(methods[1].return_types[0].type_name, "error");
    }

    #[test]
    fn test_extract_function_signature() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"package main

func Add(a, b int) int {
    return a + b
}

func Divide(x, y float64) (result float64, err error) {
    if y == 0 {
        return 0, fmt.Errorf("division by zero")
    }
    return x / y, nil
}
"#;
        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Check Add function
        let add_func = result
            .definitions
            .iter()
            .find(|d| d.name == "Add")
            .expect("Add function not found");

        let add_sig = add_func
            .metadata
            .as_ref()
            .and_then(|m| m.signature.as_ref())
            .expect("Add signature not found");

        assert_eq!(add_sig.parameters.len(), 2);
        assert_eq!(add_sig.parameters[0].name, "a");
        assert_eq!(add_sig.parameters[0].param_type, "int");
        assert_eq!(add_sig.parameters[1].name, "b");
        assert_eq!(add_sig.parameters[1].param_type, "int");
        assert_eq!(add_sig.return_types.len(), 1);
        assert_eq!(add_sig.return_types[0].type_name, "int");

        // Check Divide function with named returns
        let divide_func = result
            .definitions
            .iter()
            .find(|d| d.name == "Divide")
            .expect("Divide function not found");

        let divide_sig = divide_func
            .metadata
            .as_ref()
            .and_then(|m| m.signature.as_ref())
            .expect("Divide signature not found");

        assert_eq!(divide_sig.parameters.len(), 2);
        assert_eq!(divide_sig.return_types.len(), 2);
        assert_eq!(divide_sig.return_types[0].name, Some("result".to_string()));
        assert_eq!(divide_sig.return_types[0].type_name, "float64");
        assert_eq!(divide_sig.return_types[1].name, Some("err".to_string()));
        assert_eq!(divide_sig.return_types[1].type_name, "error");
    }

    #[test]
    fn test_extract_variadic_parameters() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"package main

func Sum(numbers ...int) int {
    total := 0
    for _, n := range numbers {
        total += n
    }
    return total
}

func Printf(format string, args ...interface{}) {
    // implementation
}
"#;
        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Check Sum function
        let sum_func = result
            .definitions
            .iter()
            .find(|d| d.name == "Sum")
            .expect("Sum function not found");

        let sum_sig = sum_func
            .metadata
            .as_ref()
            .and_then(|m| m.signature.as_ref())
            .expect("Sum signature not found");

        assert_eq!(sum_sig.parameters.len(), 1);
        assert_eq!(sum_sig.parameters[0].name, "numbers");
        assert_eq!(sum_sig.parameters[0].param_type, "int");
        assert!(sum_sig.parameters[0].is_variadic);

        // Check Printf function
        let printf_func = result
            .definitions
            .iter()
            .find(|d| d.name == "Printf")
            .expect("Printf function not found");

        let printf_sig = printf_func
            .metadata
            .as_ref()
            .and_then(|m| m.signature.as_ref())
            .expect("Printf signature not found");

        assert_eq!(printf_sig.parameters.len(), 2);
        assert_eq!(printf_sig.parameters[0].name, "format");
        assert_eq!(printf_sig.parameters[0].param_type, "string");
        assert!(!printf_sig.parameters[0].is_variadic);

        assert_eq!(printf_sig.parameters[1].name, "args");
        assert_eq!(printf_sig.parameters[1].param_type, "interface{}");
        assert!(printf_sig.parameters[1].is_variadic);
    }

    #[test]
    fn test_extract_generic_types() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"package main

type Stack[T any] struct {
    items []T
}

type Pair[K comparable, V any] struct {
    key K
    value V
}
"#;
        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Check Stack type
        let stack = result
            .definitions
            .iter()
            .find(|d| d.name == "Stack")
            .expect("Stack type not found");

        let stack_params = stack
            .metadata
            .as_ref()
            .and_then(|m| m.type_parameters.as_ref())
            .expect("Stack type parameters not found");

        assert_eq!(stack_params.len(), 1);
        assert_eq!(stack_params[0].name, "T");
        assert_eq!(stack_params[0].constraint, "any");

        // Check Pair type
        let pair = result
            .definitions
            .iter()
            .find(|d| d.name == "Pair")
            .expect("Pair type not found");

        let pair_params = pair
            .metadata
            .as_ref()
            .and_then(|m| m.type_parameters.as_ref())
            .expect("Pair type parameters not found");

        assert_eq!(pair_params.len(), 2);
        assert_eq!(pair_params[0].name, "K");
        assert_eq!(pair_params[0].constraint, "comparable");
        assert_eq!(pair_params[1].name, "V");
        assert_eq!(pair_params[1].constraint, "any");
    }

    #[test]
    fn test_extract_generic_functions() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"package main

func Map[T, U any](slice []T, f func(T) U) []U {
    result := make([]U, len(slice))
    for i, v := range slice {
        result[i] = f(v)
    }
    return result
}
"#;
        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        let map_func = result
            .definitions
            .iter()
            .find(|d| d.name == "Map")
            .expect("Map function not found");

        let map_metadata = map_func.metadata.as_ref().expect("Map metadata not found");

        // Check type parameters
        let type_params = map_metadata
            .type_parameters
            .as_ref()
            .expect("Map type parameters not found");

        assert_eq!(type_params.len(), 2);
        assert_eq!(type_params[0].name, "T");
        assert_eq!(type_params[0].constraint, "any");
        assert_eq!(type_params[1].name, "U");
        assert_eq!(type_params[1].constraint, "any");

        // Check signature
        let signature = map_metadata
            .signature
            .as_ref()
            .expect("Map signature not found");

        assert_eq!(signature.parameters.len(), 2);
        assert_eq!(signature.parameters[0].name, "slice");
        assert_eq!(signature.parameters[0].param_type, "[]T");
        assert_eq!(signature.parameters[1].name, "f");
        assert_eq!(signature.parameters[1].param_type, "func(T) U");
    }

    #[test]
    fn test_comprehensive_fixture() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;
        use std::fs;

        // Read the comprehensive fixture file
        let fixture_path = "src/go/fixtures/sample.go";
        let code = fs::read_to_string(fixture_path).expect("Failed to read fixture file");

        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(&code);
        let result = parse_ast(&ast);

        // Verify we extracted definitions
        assert!(
            !result.definitions.is_empty(),
            "Should extract definitions from fixture"
        );

        // Verify struct with fields
        let user = result.definitions.iter().find(|d| d.name == "User");
        assert!(user.is_some(), "User struct should be found");
        if let Some(user) = user {
            assert!(
                user.metadata
                    .as_ref()
                    .and_then(|m| m.struct_fields.as_ref())
                    .is_some(),
                "User should have struct fields"
            );
        }

        // Verify interface with methods
        let user_service = result.definitions.iter().find(|d| d.name == "UserService");
        assert!(
            user_service.is_some(),
            "UserService interface should be found"
        );
        if let Some(service) = user_service {
            assert!(
                service
                    .metadata
                    .as_ref()
                    .and_then(|m| m.interface_methods.as_ref())
                    .is_some(),
                "UserService should have interface methods"
            );
        }

        // Verify generic types
        let stack = result.definitions.iter().find(|d| d.name == "Stack");
        assert!(stack.is_some(), "Stack generic type should be found");

        // Verify functions with signatures
        let functions_with_params: Vec<_> = result
            .definitions
            .iter()
            .filter(|d| {
                d.definition_type == GoDefinitionType::Function
                    && d.metadata
                        .as_ref()
                        .and_then(|m| m.signature.as_ref())
                        .map(|s| !s.parameters.is_empty())
                        .unwrap_or(false)
            })
            .collect();

        assert!(
            !functions_with_params.is_empty(),
            "Should have functions with parameters"
        );

        println!(
            "Successfully parsed {} definitions from comprehensive fixture",
            result.definitions.len()
        );
    }

    // Test helper functions for reference validation

    use crate::go::types::GoReferenceType;

    /// Helper to assert a reference exists with the given name and type
    fn assert_reference_exists(
        references: &[GoReferenceInfo],
        name: &str,
        ref_type: GoReferenceType,
    ) {
        let found = references
            .iter()
            .any(|r| r.name == name && r.reference_type == ref_type);
        assert!(
            found,
            "Expected reference '{}' of type {:?} not found. Found references: {:?}",
            name,
            ref_type,
            references
                .iter()
                .map(|r| format!("{}:{:?}", r.name, r.reference_type))
                .collect::<Vec<_>>()
        );
    }

    /// Helper to count references by type
    fn count_references_by_type(
        references: &[GoReferenceInfo],
        ref_type: GoReferenceType,
    ) -> usize {
        references
            .iter()
            .filter(|r| r.reference_type == ref_type)
            .count()
    }

    /// Helper to find all references with a specific name
    fn find_references_by_name<'a>(
        references: &'a [GoReferenceInfo],
        name: &'a str,
    ) -> Vec<&'a GoReferenceInfo> {
        references.iter().filter(|r| r.name == name).collect()
    }

    /// Helper to assert reference count matches expected value
    fn assert_reference_count(
        references: &[GoReferenceInfo],
        ref_type: GoReferenceType,
        expected: usize,
        context: &str,
    ) {
        let count = count_references_by_type(references, ref_type);
        assert_eq!(
            count, expected,
            "{}: Expected {} references of type {:?}, found {}",
            context, expected, ref_type, count
        );
    }

    // ==================== User Story 1: Function Call Tests ====================

    #[test]
    fn test_simple_function_call() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"
package main

import "fmt"

func main() {
    fmt.Println("hello")
}
"#;

        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Should capture Println as a FunctionCall
        assert_reference_exists(
            &result.references,
            "Println",
            crate::go::types::GoReferenceType::FunctionCall,
        );

        // Should have at least 1 function call
        let function_calls = count_references_by_type(
            &result.references,
            crate::go::types::GoReferenceType::FunctionCall,
        );
        assert!(
            function_calls >= 1,
            "Expected at least 1 function call, found {}",
            function_calls
        );
    }

    #[test]
    fn test_package_qualified_function_call() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"
package main

import "net/http"

func main() {
    http.ListenAndServe(":8080", nil)
}
"#;

        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Should capture ListenAndServe as a FunctionCall
        assert_reference_exists(
            &result.references,
            "ListenAndServe",
            crate::go::types::GoReferenceType::FunctionCall,
        );
    }

    #[test]
    fn test_nested_function_calls() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"
package main

import "fmt"

func getData() string {
    return "data"
}

func processData(s string) string {
    return s
}

func main() {
    fmt.Println(processData(getData()))
}
"#;

        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Should capture all three function calls: Println, processData, getData
        assert_reference_exists(
            &result.references,
            "Println",
            crate::go::types::GoReferenceType::FunctionCall,
        );
        assert_reference_exists(
            &result.references,
            "processData",
            crate::go::types::GoReferenceType::FunctionCall,
        );
        assert_reference_exists(
            &result.references,
            "getData",
            crate::go::types::GoReferenceType::FunctionCall,
        );

        // Should have at least 3 function calls
        let function_calls = count_references_by_type(
            &result.references,
            crate::go::types::GoReferenceType::FunctionCall,
        );
        assert!(
            function_calls >= 3,
            "Expected at least 3 function calls, found {}",
            function_calls
        );
    }

    #[test]
    fn test_multiple_sequential_function_calls() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"
package main

import "fmt"

func main() {
    fmt.Println("Line 1")
    fmt.Println("Line 2")
    fmt.Printf("Line %d\n", 3)
    fmt.Print("Line 4")
}
"#;

        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Should capture all function calls
        let println_refs = find_references_by_name(&result.references, "Println");
        assert_eq!(
            println_refs.len(),
            2,
            "Expected 2 calls to Println, found {}",
            println_refs.len()
        );

        assert_reference_exists(
            &result.references,
            "Printf",
            crate::go::types::GoReferenceType::FunctionCall,
        );
        assert_reference_exists(
            &result.references,
            "Print",
            crate::go::types::GoReferenceType::FunctionCall,
        );

        // Should have at least 4 function calls
        let function_calls = count_references_by_type(
            &result.references,
            crate::go::types::GoReferenceType::FunctionCall,
        );
        assert!(
            function_calls >= 4,
            "Expected at least 4 function calls, found {}",
            function_calls
        );
    }

    // ==================== User Story 2: Method Call Tests ====================

    #[test]
    fn test_simple_method_call() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"
package main

type User struct {
    Name string
}

func (u User) GetEmail() string {
    return u.Name + "@example.com"
}

func main() {
    user := User{Name: "test"}
    email := user.GetEmail()
    println(email)
}
"#;

        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Should capture GetEmail as a MethodCall
        assert_reference_exists(
            &result.references,
            "GetEmail",
            crate::go::types::GoReferenceType::MethodCall,
        );
    }

    #[test]
    fn test_chained_method_calls() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"
package main

type Profile struct {
    Name string
}

func (p Profile) GetName() string {
    return p.Name
}

type User struct {
    Profile Profile
}

func (u User) GetProfile() Profile {
    return u.Profile
}

func main() {
    user := User{}
    name := user.GetProfile().GetName()
    println(name)
}
"#;

        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Should capture both method calls
        assert_reference_exists(
            &result.references,
            "GetProfile",
            crate::go::types::GoReferenceType::MethodCall,
        );
        assert_reference_exists(
            &result.references,
            "GetName",
            crate::go::types::GoReferenceType::MethodCall,
        );

        // Should have at least 2 method calls
        let method_calls = count_references_by_type(
            &result.references,
            crate::go::types::GoReferenceType::MethodCall,
        );
        assert!(
            method_calls >= 2,
            "Expected at least 2 method calls, found {}",
            method_calls
        );
    }

    #[test]
    fn test_pointer_receiver_method_call() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"
package main

type Person struct {
    Name string
}

func (p *Person) Save() error {
    return nil
}

func main() {
    person := &Person{Name: "Alice"}
    person.Save()
}
"#;

        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Should capture Save as a MethodCall
        assert_reference_exists(
            &result.references,
            "Save",
            crate::go::types::GoReferenceType::MethodCall,
        );
    }

    // ==================== User Story 3: Struct Instantiation Tests ====================

    #[test]
    fn test_basic_struct_instantiation() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"
package main

type Person struct {
    Name string
    Age  int
}

func main() {
    person := Person{Name: "Alice", Age: 30}
    println(person)
}
"#;

        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Should capture Person as a StructInstantiation
        assert_reference_exists(
            &result.references,
            "Person",
            crate::go::types::GoReferenceType::StructInstantiation,
        );
    }

    #[test]
    fn test_empty_struct_initialization() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"
package main

type Config struct {
    Host string
    Port int
}

func main() {
    config := Config{}
    println(config)
}
"#;

        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Should capture Config as a StructInstantiation
        assert_reference_exists(
            &result.references,
            "Config",
            crate::go::types::GoReferenceType::StructInstantiation,
        );
    }

    #[test]
    fn test_nested_struct_instantiation() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"
package main

type Profile struct {
    Name string
    Bio  string
}

type User struct {
    ID      int
    Profile Profile
}

func main() {
    user := User{
        ID: 1,
        Profile: Profile{Name: "Bob", Bio: "Developer"},
    }
    println(user)
}
"#;

        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Should capture both User and Profile struct instantiations
        assert_reference_exists(
            &result.references,
            "User",
            crate::go::types::GoReferenceType::StructInstantiation,
        );
        assert_reference_exists(
            &result.references,
            "Profile",
            crate::go::types::GoReferenceType::StructInstantiation,
        );

        // Should have at least 2 struct instantiations
        let struct_insts = count_references_by_type(
            &result.references,
            crate::go::types::GoReferenceType::StructInstantiation,
        );
        assert!(
            struct_insts >= 2,
            "Expected at least 2 struct instantiations, found {}",
            struct_insts
        );
    }

    #[test]
    fn test_pointer_struct_instantiation() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;

        let code = r#"
package main

type Person struct {
    Name string
    Age  int
}

func main() {
    person := &Person{Name: "Carol", Age: 25}
    println(person)
}
"#;

        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(code);
        let result = parse_ast(&ast);

        // Should capture Person as a StructInstantiation (even with &)
        assert_reference_exists(
            &result.references,
            "Person",
            crate::go::types::GoReferenceType::StructInstantiation,
        );
    }

    // ==================== Integration Tests ====================

    #[test]
    fn test_comprehensive_references_from_sample() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;
        use std::fs;

        // Read the comprehensive fixture file (which now has reference examples)
        let fixture_path = "src/go/fixtures/sample.go";
        let code = fs::read_to_string(fixture_path).expect("Failed to read fixture file");

        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(&code);
        let result = parse_ast(&ast);

        // Verify we extracted references
        assert!(
            !result.references.is_empty(),
            "Should extract references from fixture"
        );

        // Count by type
        let function_calls = count_references_by_type(
            &result.references,
            crate::go::types::GoReferenceType::FunctionCall,
        );
        let method_calls = count_references_by_type(
            &result.references,
            crate::go::types::GoReferenceType::MethodCall,
        );
        let struct_insts = count_references_by_type(
            &result.references,
            crate::go::types::GoReferenceType::StructInstantiation,
        );

        println!("Reference extraction from sample.go:");
        println!("  Total references: {}", result.references.len());
        println!("  Function calls: {}", function_calls);
        println!("  Method calls: {}", method_calls);
        println!("  Struct instantiations: {}", struct_insts);

        // Should have some of each major type
        assert!(
            function_calls > 0,
            "Should have extracted function calls from fixture"
        );
        assert!(
            struct_insts > 0,
            "Should have extracted struct instantiations from fixture"
        );
    }

    #[test]
    fn test_references_fixture() {
        use crate::parser::SupportedLanguage;
        use ast_grep_language::LanguageExt;
        use std::fs;

        // Read the dedicated references fixture file
        let fixture_path = "src/go/fixtures/references.go";
        let code =
            fs::read_to_string(fixture_path).expect("Failed to read references fixture file");

        let ast = SupportedLanguage::Go.to_support_lang().ast_grep(&code);
        let result = parse_ast(&ast);

        // Verify comprehensive reference extraction
        assert!(
            !result.references.is_empty(),
            "Should extract references from references.go"
        );

        // Check for specific expected references
        assert_reference_exists(
            &result.references,
            "Println",
            crate::go::types::GoReferenceType::FunctionCall,
        );
        assert_reference_exists(
            &result.references,
            "GetName",
            crate::go::types::GoReferenceType::MethodCall,
        );
        assert_reference_exists(
            &result.references,
            "Person",
            crate::go::types::GoReferenceType::StructInstantiation,
        );

        // Count by type
        let function_calls = count_references_by_type(
            &result.references,
            crate::go::types::GoReferenceType::FunctionCall,
        );
        let method_calls = count_references_by_type(
            &result.references,
            crate::go::types::GoReferenceType::MethodCall,
        );
        let struct_insts = count_references_by_type(
            &result.references,
            crate::go::types::GoReferenceType::StructInstantiation,
        );

        println!("Reference extraction from references.go:");
        println!("  Total references: {}", result.references.len());
        println!("  Function calls: {}", function_calls);
        println!("  Method calls: {}", method_calls);
        println!("  Struct instantiations: {}", struct_insts);

        // Should have a good distribution of reference types
        assert!(
            function_calls >= 5,
            "Should have at least 5 function calls, found {}",
            function_calls
        );
        assert!(
            method_calls >= 3,
            "Should have at least 3 method calls, found {}",
            method_calls
        );
        assert!(
            struct_insts >= 3,
            "Should have at least 3 struct instantiations, found {}",
            struct_insts
        );
    }
}
