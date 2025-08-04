use crate::utils::{Range, node_to_range};
use ast_grep_core::Node;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_language::SupportLang;
use crate::typescript::types::{TypeScriptSymbolType, TypeScriptReferenceMetadata};


pub struct ExpressionSymbolInfo {
    pub range: Range,
    pub name: String,
    pub symbol_type: TypeScriptSymbolType,
    pub metadata: Option<TypeScriptReferenceMetadata>,
}

pub struct ExpressionModifiers {
    pub is_await: bool,
    pub is_super: bool,
    pub is_this: bool,
}

impl ExpressionModifiers {
    pub fn default() -> Self {
        Self {
            is_await: false,
            is_super: false,
            is_this: false,
        }
    }
}

pub struct ExpressionArgs {
    pub symbols: Vec<ExpressionSymbolInfo>,
}

impl ExpressionArgs {
    pub fn default() -> Self {
        Self { symbols: vec![] }
    }
}

impl ExpressionSymbolInfo {
    pub fn default() -> Self {
        Self {
            range: Range::empty(),
            name: String::new(),
            symbol_type: TypeScriptSymbolType::Unknown,
            metadata: None,
        }
    }

    pub fn from_node(node: &Node<StrDoc<SupportLang>>) -> Self {
        let mut info = Self::default();
        info.range = node_to_range(node);
        info.name = node.text().to_string();
        info
    }
}

pub struct Expression {
    pub range: Range,
    pub string: String,
    pub symbols: Vec<ExpressionSymbolInfo>,
}

impl Expression {
    pub fn default() -> Self {
        Self {
            range: Range::empty(),
            string: String::new(),
            symbols: vec![],
        }
    }

    pub fn valid(&self) -> bool {
        self.range.byte_offset.0 != 0 && self.range.byte_offset.1 != 0
    }

    // pub fn resolve_modifiers(&mut self, node: &Node<StrDoc<SupportLang>>) {
    //     // Check parent for await
    //     if let Some(parent) = node.parent() {
    //         if parent.kind() == "await_expression" {
    //             self.modifiers.is_await = true;
    //         }
    //     }

    //     // Traverse down to find "this"
    //     let mut stack = vec![node.clone()];
    //     while let Some(current) = stack.pop() {
    //         if current.kind() == "this" {
    //             self.modifiers.is_this = true;
    //             break;
    //         }

    //         for child in current.children() {
    //             stack.push(child);
    //         }
    //     }

    //     // Traverse down to find "super"
    //     let mut stack = vec![node.clone()];
    //     while let Some(current) = stack.pop() {
    //         if current.kind() == "super" {
    //             self.modifiers.is_super = true;
    //             break;
    //         }

    //         for child in current.children() {
    //             stack.push(child);
    //         }
    //     }
    // }

    pub fn resolve_symbols(&mut self, node: &Node<StrDoc<SupportLang>>) {
        let mut results = vec![];
        let func_node = node.field("function");
        if let Some(func_node) = func_node {
            let mut children: Vec<_> = func_node.children().collect();
            if children.len() == 0 {
                children.push(func_node);
            }
            let children_len = children.len();
            let last_child_idx = if children_len > 0 { children_len - 1 } else { 0 };
            for (index, child) in children.into_iter().enumerate() {
                if index == last_child_idx {
                    let symbol_type = if results.len() == 0 {
                        TypeScriptSymbolType::Call
                    } else {
                        TypeScriptSymbolType::MethodCall
                    };
                    results.push(
                        ExpressionSymbolInfo {
                            range: node_to_range(&child),
                            name: child.text().to_string(),
                            symbol_type: symbol_type,
                            metadata: None,
                        }
                    );
                } else {
                    if child.kind() != "member_expression" {
                        continue;
                    }
                    results.push(
                        ExpressionSymbolInfo {
                            range: node_to_range(&child),
                            name: child.text().to_string(),
                            symbol_type: TypeScriptSymbolType::MethodCallSource,
                            metadata: None,
                        }
                    );
                }
            }
        }
        self.symbols = results;
    }

    pub fn from_node(node: &Node<StrDoc<SupportLang>>) -> Self {
        match node.kind().as_ref() {
            "call_expression" => {
                if !is_require_or_import_call(&node) {
                    let mut expression = Self::default();
                    expression.range = node_to_range(node);
                    expression.string = node.text().to_string();
                    // expression.modifiers = ExpressionModifiers::default();
                    expression.symbols = vec![];
                    // expression.args = ExpressionArgs::default();
                    // expression.resolve_modifiers(node);
                    expression.resolve_symbols(node);
                    expression
                } else {
                    Self::default()
                }
            }
            _ => Self::default(),
        }
    }
}

/// Check if a call expression is a require/import call that should be skipped
pub fn is_require_or_import_call(node: &Node<StrDoc<SupportLang>>) -> bool {
    // Get the function being called (first child)
    if let Some(function_node) = node.children().next() {
        println!(
            "is_require_or_import_call::Function node: {:?}",
            function_node.text()
        );
        matches!(function_node.text().as_ref(), "require" | "import")
    } else {
        false
    }
}

/// Extract function name from call expression
pub fn extract_function_name(node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    // Get the function being called (first child)
    if let Some(function_node) = node.children().next() {
        match function_node.kind().as_ref() {
            "identifier" => Some(function_node.text().to_string()),
            "member_expression" => extract_member_expression_name(&function_node),
            _ => Some(function_node.text().to_string()),
        }
    } else {
        None
    }
}

/// Extract constructor name from new expression
pub fn extract_constructor_name(node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    // Skip the 'new' keyword and get the constructor
    for child in node.children() {
        if child.kind() != "new" {
            match child.kind().as_ref() {
                "identifier" => return Some(child.text().to_string()),
                "member_expression" => return extract_member_expression_name(&child),
                _ => return Some(child.text().to_string()),
            }
        }
    }
    None
}

/// Extract the full name from member expression (e.g., "obj.method" or "namespace.Class")
pub fn extract_member_expression_name(node: &Node<StrDoc<SupportLang>>) -> Option<String> {
    let mut parts = vec![];
    let mut current = Some(node.clone());

    while let Some(node) = current {
        match node.kind().as_ref() {
            "member_expression" => {
                let mut children: Vec<_> = node.children().collect();
                if children.len() >= 2 {
                    // Get property (last part)
                    if let Some(property) = children.pop() {
                        if property.kind() == "property_identifier"
                            || property.kind() == "identifier"
                        {
                            parts.insert(0, property.text().to_string());
                        }
                    }
                    // Continue with object (first part)
                    current = children.into_iter().next();
                } else {
                    break;
                }
            }
            "identifier" => {
                parts.insert(0, node.text().to_string());
                break;
            }
            _ => break,
        }
    }

    if parts.is_empty() {
        None
    } else {
        Some(parts.join("."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use ast_grep_core::AstGrep;

    pub fn traverse_ast(ast: &AstGrep<StrDoc<SupportLang>>) -> Vec<Expression> {
        let mut expressions = vec![];
        let mut stack = vec![ast.root()];

        while let Some(node) = stack.pop() {
            let expression = Expression::from_node(&node);
            if expression.valid() {
                expressions.push(expression);
            }
            // Add children to stack in reverse order for left-to-right traversal
            let children: Vec<_> = node.children().collect();
            for child in children.into_iter().rev() {
                stack.push(child);
            }
        }
        expressions
    }

    fn print_ast(ast: &AstGrep<StrDoc<SupportLang>>) {
        let mut stack = vec![ast.root()];
        while let Some(node) = stack.pop() {
            println!("Node: {:?} {:?}",node.kind(), node.text());
            stack.extend(node.children());
        }
    }

    fn get_expressions(code: &str) -> Vec<Expression> {
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        traverse_ast(&parse_result.ast)
    }

    #[test]
    fn test_expression_modifiers() {
        let code = r#"
        //await this.emailService.sendEmail(to, sanitizedSubject, sanitizedBody);
        // let hi = await this.processor.loc.sendEmail(to, sanitizedSubject, sanitizedBody);
        await super.superclass.postProcess(notification);
        // foo();
        "#;
        let expressions = get_expressions(code);
        for expression in expressions {
            for symbol in expression.symbols {
                println!("Symbol type: {:?}, name: {:?}", symbol.symbol_type, symbol.name);
            }
        }
    }
}
