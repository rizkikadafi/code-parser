use crate::typescript::references::types::{
    ExpressionModifiers, ExpressionSymbolInfo, TypeScriptAnnotatedSymbol,
    TypeScriptExpression, TypeScriptReferenceMetadata, TypeScriptSymbolType,
};
use crate::utils::{Range, node_to_range};
use ast_grep_core::Node;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_language::SupportLang;

impl TypeScriptExpression {
    pub fn valid(&self) -> bool {
        self.range.byte_offset.0 != 0 && self.range.byte_offset.1 != 0
    }

    pub fn resolve_modifiers(&self, node: &Node<StrDoc<SupportLang>>) -> ExpressionModifiers {
        let mut modifiers = ExpressionModifiers::default();

        // Check ancestors for await
        let mut current_node = Some(node.clone());
        while let Some(node) = current_node {
            if let Some(parent) = node.parent() {
                if parent.kind() == "await_expression" {
                    modifiers.is_await = true;
                    break;
                }
                current_node = Some(parent);
            } else {
                break;
            }
        }

        // Traverse down to find "this"
        let mut stack = vec![node.clone()];
        while let Some(current) = stack.pop() {
            if current.kind() == "this" {
                modifiers.is_this = true;
                break;
            }

            for child in current.children() {
                stack.push(child);
            }
        }

        // Traverse down to find "super"
        let mut stack = vec![node.clone()];
        while let Some(current) = stack.pop() {
            if current.kind() == "super" {
                modifiers.is_super = true;
                break;
            }

            for child in current.children() {
                stack.push(child);
            }
        }

        modifiers
    }

    pub fn resolve_symbols(&mut self, node: &Node<StrDoc<SupportLang>>) {
        let mut results = vec![];
        // Resolve modifiers once at the top level
        let modifiers = self.resolve_modifiers(node);
        self.collect_symbols_recursive(node, &mut results, modifiers, true);
        self.symbols = results;
    }

    fn collect_symbols_recursive(
        &self,
        node: &Node<StrDoc<SupportLang>>,
        results: &mut Vec<ExpressionSymbolInfo>,
        modifiers: ExpressionModifiers,
        is_first_call: bool,
    ) {
        // For call_expression the callee is under the "function" field
        // For new_expression the callee is under the "constructor" field
        let func_node = node.field("function").or_else(|| node.field("constructor"));
        if let Some(func_node) = func_node {
            // Check if the function contains a call_expression (chained call)
            let has_chained_call = self.contains_call_expression(&func_node);

            if has_chained_call {
                // Find the call_expression inside the member_expression and recurse
                for child in func_node.children() {
                    if child.kind() == "call_expression" {
                        // Pass is_first_call=true for the deeper call, false for this level
                        self.collect_symbols_recursive(&child, results, modifiers, true);
                        break;
                    }
                }

                // After processing the deeper call, extract the method name and range for this level
                if let Some((method_name, method_range, mut metadata)) =
                    self.extract_chained_method_info(node)
                {
                    if let TypeScriptReferenceMetadata::Call {
                        ref mut is_async,
                        ref mut is_super,
                        ref mut is_this,
                        ..
                    } = metadata
                    {
                        *is_async = false;
                        *is_super = modifiers.is_super;
                        *is_this = modifiers.is_this;
                    }

                    // NOTE: Chained calls are never async
                    results.push(ExpressionSymbolInfo {
                        range: method_range,
                        name: method_name,
                        symbol_type: TypeScriptSymbolType::MethodCall,
                        metadata: Some(metadata),
                    });
                }
            } else {
                // Member expression without chained calls
                if func_node.kind() == "member_expression" {
                    // Extract object and property from member expression
                    let mut object_node = None;
                    let mut property_node = None;

                    for child in func_node.children() {
                        match child.kind().as_ref() {
                            // Allow new_expression as a valid object for cases like: new MyClass().foo()
                            "identifier" | "member_expression" | "this" | "super"
                            | "new_expression" => {
                                object_node = Some(child);
                            }
                            "property_identifier" => {
                                property_node = Some(child);
                            }
                            _ => {}
                        }
                    }

                    // If this node is a call_expression, treat as a regular method call with a source
                    if node.kind() == "call_expression" {
                        // Add the object as MethodCallSource
                        if let Some(object) = object_node {
                            results.push(ExpressionSymbolInfo {
                                range: node_to_range(&object),
                                name: object.text().to_string(),
                                symbol_type: TypeScriptSymbolType::MethodCallSource,
                                metadata: Some(TypeScriptReferenceMetadata::Call {
                                    is_async: modifiers.is_await && is_first_call,
                                    is_super: modifiers.is_super,
                                    is_this: modifiers.is_this,
                                    args: vec![],
                                }),
                            });
                        }

                        // Add the property as MethodCall
                        if let Some(property) = property_node {
                            let args = self.extract_call_arguments(node);
                            results.push(ExpressionSymbolInfo {
                                range: node_to_range(&property),
                                name: property.text().to_string(),
                                symbol_type: TypeScriptSymbolType::MethodCall,
                                metadata: Some(TypeScriptReferenceMetadata::Call {
                                    is_async: modifiers.is_await && is_first_call,
                                    is_super: modifiers.is_super,
                                    is_this: modifiers.is_this,
                                    args,
                                }),
                            });
                        }
                    } else if node.kind() == "new_expression" {
                        // For constructor calls like: new Namespace.MyClass()
                        if let Some(property) = property_node {
                            let args = self.extract_call_arguments(node);
                            results.push(ExpressionSymbolInfo {
                                range: node_to_range(&property),
                                name: property.text().to_string(),
                                symbol_type: TypeScriptSymbolType::ConstructorCall,
                                metadata: Some(TypeScriptReferenceMetadata::Constructor { args }),
                            });
                        } else {
                            // Fallback to entire callee text if property not found
                            let args = self.extract_call_arguments(node);
                            results.push(ExpressionSymbolInfo {
                                range: node_to_range(&func_node),
                                name: func_node.text().to_string(),
                                symbol_type: TypeScriptSymbolType::ConstructorCall,
                                metadata: Some(TypeScriptReferenceMetadata::Constructor { args }),
                            });
                        }
                    }
                } else {
                    // Non-member callee
                    if node.kind() == "call_expression" {
                        // Simple function call (identifier)
                        let args = self.extract_call_arguments(node);
                        results.push(ExpressionSymbolInfo {
                            range: node_to_range(&func_node),
                            name: func_node.text().to_string(),
                            symbol_type: TypeScriptSymbolType::Call,
                            metadata: Some(TypeScriptReferenceMetadata::Call {
                                is_async: modifiers.is_await && is_first_call,
                                is_super: modifiers.is_super,
                                is_this: modifiers.is_this,
                                args,
                            }),
                        });
                    } else if node.kind() == "new_expression" {
                        // Simple constructor call: new Identifier()
                        let args = self.extract_call_arguments(node);
                        results.push(ExpressionSymbolInfo {
                            range: node_to_range(&func_node),
                            name: func_node.text().to_string(),
                            symbol_type: TypeScriptSymbolType::ConstructorCall,
                            metadata: Some(TypeScriptReferenceMetadata::Constructor { args }),
                        });
                    }
                }
            }
        }
    }

    #[inline]
    fn contains_call_expression(&self, node: &Node<StrDoc<SupportLang>>) -> bool {
        for child in node.children() {
            if child.kind() == "call_expression" {
                return true;
            }
        }
        false
    }

    #[inline]
    fn extract_chained_method_info(
        &self,
        call_node: &Node<StrDoc<SupportLang>>,
    ) -> Option<(String, Range, TypeScriptReferenceMetadata)> {
        // For a chained call, find the property identifier node and extract its name and range
        let func_node = call_node.field("function")?;

        let mut method_name = None;
        let mut method_range = None;

        // The function should be a member_expression, find the property identifier
        for child in func_node.children() {
            if child.kind() == "property_identifier" {
                method_name = Some(child.text().to_string());
                method_range = Some(node_to_range(&child));
                break;
            }
        }

        if let (Some(name), Some(range)) = (method_name, method_range) {
            // Extract arguments from the call
            let args = self.extract_call_arguments(call_node);
            let metadata = TypeScriptReferenceMetadata::Call {
                is_async: false, // Will be set at higher level
                is_super: false, // Will be set at higher level
                is_this: false,  // Will be set at higher level
                args,
            };

            Some((name, range, metadata))
        } else {
            None
        }
    }

    fn extract_call_arguments(
        &self,
        call_node: &Node<StrDoc<SupportLang>>,
    ) -> Vec<TypeScriptAnnotatedSymbol> {
        let mut args = Vec::new();

        if let Some(args_node) = call_node.field("arguments") {
            for child in args_node.children() {
                // Skip punctuation like commas and parentheses
                if !matches!(child.kind().as_ref(), "," | "(" | ")") {
                    args.push(TypeScriptAnnotatedSymbol::new(
                        child.text().to_string(),
                        node_to_range(&child),
                        TypeScriptSymbolType::Identifier,
                        None,
                        None,
                    ));
                }
            }
        }

        args
    }

    pub fn from_node(node: &Node<StrDoc<SupportLang>>) -> Self {
        match node.kind().as_ref() {
            "call_expression" | "new_expression" => {
                if !Self::is_require_or_import_call(node) && !Self::is_nested_in_chain(node) {
                    let mut expression = Self::new();
                    expression.range = node_to_range(node);
                    expression.string = node.text().to_string();
                    expression.symbols = vec![];
                    expression.resolve_symbols(node);
                    expression
                } else {
                    Self::new()
                }
            }
            "assignment_expression" => {
                let mut expression = Self::new();
                expression.range = node_to_range(node);
                expression.string = node.text().to_string();
                expression.symbols = vec![];
                expression.resolve_assignment_symbols(node);
                expression
            }
            _ => Self::new(),
        }
    }

    /// Check if this call expression is nested within a larger call chain
    fn is_nested_in_chain(node: &Node<StrDoc<SupportLang>>) -> bool {
        // Check if this node is part of a chained call by looking at parent structure
        if let Some(parent) = node.parent() {
            // For chained calls, the structure is: call_expression -> member_expression -> call_expression
            if parent.kind() == "member_expression"
                && let Some(grandparent) = parent.parent()
            {
                return grandparent.kind() == "call_expression";
            }
        }
        false
    }

    /// Check if a call expression is a require/import call that should be skipped
    pub fn is_require_or_import_call(node: &Node<StrDoc<SupportLang>>) -> bool {
        // Get the function being called (first child)
        if let Some(function_node) = node.children().next() {
            matches!(function_node.text().as_ref(), "require" | "import")
        } else {
            false
        }
    }

    /// Resolve symbols for assignment expressions
    pub fn resolve_assignment_symbols(&mut self, node: &Node<StrDoc<SupportLang>>) {
        let mut results = vec![];
        
        // Extract the assignment operator
        let operator = self.extract_assignment_operator(node);
        
        // Get left side (assignment target) and right side (assignment source)
        if let Some(left_node) = node.field("left") {
            // Check if this is a destructured assignment
            let is_destructured = matches!(
                left_node.kind().as_ref(), 
                "object_pattern" | "array_pattern"
            );
            
            if is_destructured {
                self.extract_destructured_assignment_targets(&left_node, &mut results, &operator);
            } else {
                // Simple assignment target
                results.push(ExpressionSymbolInfo {
                    range: node_to_range(&left_node),
                    name: left_node.text().to_string(),
                    symbol_type: TypeScriptSymbolType::AssignmentTarget,
                    metadata: Some(TypeScriptReferenceMetadata::Assignment {
                        operator: operator.clone(),
                        is_destructured: false,
                    }),
                });
            }
        }
        
        if let Some(right_node) = node.field("right") {
            // Parse the right side as a source expression
            results.push(ExpressionSymbolInfo {
                range: node_to_range(&right_node),
                name: right_node.text().to_string(),
                symbol_type: TypeScriptSymbolType::AssignmentSource,
                metadata: Some(TypeScriptReferenceMetadata::Assignment {
                    operator: operator.clone(),
                    is_destructured: false,
                }),
            });
            
            // If the right side is a complex expression (call, member access, etc.)
            // we should also collect its symbols for dataflow tracking
            self.collect_assignment_source_symbols(&right_node, &mut results);
        }
        
        self.symbols = results;
    }
    
    /// Extract assignment operator from assignment expression
    fn extract_assignment_operator(&self, node: &Node<StrDoc<SupportLang>>) -> String {
        // Look for the operator in the assignment expression children
        for child in node.children() {
            let text = child.text();
            if matches!(
                text.as_ref(),
                "=" | "+=" | "-=" | "*=" | "/=" | "%=" | 
                "**=" | "<<=" | ">>=" | ">>>=" | "&=" | "^=" | "|=" |
                "&&=" | "||=" | "??="
            ) {
                return text.to_string();
            }
        }
        "=".to_string() // Default to simple assignment
    }
    
    /// Extract targets from destructured assignments like {a, b} = obj or [x, y] = arr
    fn extract_destructured_assignment_targets(
        &self,
        pattern_node: &Node<StrDoc<SupportLang>>,
        results: &mut Vec<ExpressionSymbolInfo>,
        operator: &str,
    ) {
        for child in pattern_node.children() {
            match child.kind().as_ref() {
                "identifier" => {
                    results.push(ExpressionSymbolInfo {
                        range: node_to_range(&child),
                        name: child.text().to_string(),
                        symbol_type: TypeScriptSymbolType::AssignmentTarget,
                        metadata: Some(TypeScriptReferenceMetadata::Assignment {
                            operator: operator.to_string(),
                            is_destructured: true,
                        }),
                    });
                }
                "shorthand_property_identifier_pattern" => {
                    results.push(ExpressionSymbolInfo {
                        range: node_to_range(&child),
                        name: child.text().to_string(),
                        symbol_type: TypeScriptSymbolType::AssignmentTarget,
                        metadata: Some(TypeScriptReferenceMetadata::Assignment {
                            operator: operator.to_string(),
                            is_destructured: true,
                        }),
                    });
                }
                "pair_pattern" => {
                    // For patterns like {key: value}
                    if let Some(value_node) = child.field("value") {
                        if value_node.kind() == "identifier" {
                            results.push(ExpressionSymbolInfo {
                                range: node_to_range(&value_node),
                                name: value_node.text().to_string(),
                                symbol_type: TypeScriptSymbolType::AssignmentTarget,
                                metadata: Some(TypeScriptReferenceMetadata::Assignment {
                                    operator: operator.to_string(),
                                    is_destructured: true,
                                }),
                            });
                        }
                    }
                }
                // Recursively handle nested patterns
                "object_pattern" | "array_pattern" => {
                    self.extract_destructured_assignment_targets(&child, results, operator);
                }
                _ => {}
            }
        }
    }
    
    /// Collect symbols from the assignment source (right side) for dataflow tracking
    fn collect_assignment_source_symbols(
        &self,
        source_node: &Node<StrDoc<SupportLang>>,
        results: &mut Vec<ExpressionSymbolInfo>,
    ) {
        match source_node.kind().as_ref() {
            "call_expression" | "new_expression" => {
                // If the source is a function call or constructor, parse it as an expression
                let expression = TypeScriptExpression::from_node(source_node);
                if expression.valid() {
                    results.extend(expression.symbols);
                }
            }
            "member_expression" => {
                // Handle property access like obj.prop
                if let Some(object) = source_node.field("object") {
                    results.push(ExpressionSymbolInfo {
                        range: node_to_range(&object),
                        name: object.text().to_string(),
                        symbol_type: TypeScriptSymbolType::Identifier,
                        metadata: None,
                    });
                }
                if let Some(property) = source_node.field("property") {
                    results.push(ExpressionSymbolInfo {
                        range: node_to_range(&property),
                        name: property.text().to_string(),
                        symbol_type: TypeScriptSymbolType::Property,
                        metadata: Some(TypeScriptReferenceMetadata::Property {
                            is_optional: false,
                            is_computed: false,
                        }),
                    });
                }
            }
            "identifier" => {
                results.push(ExpressionSymbolInfo {
                    range: node_to_range(source_node),
                    name: source_node.text().to_string(),
                    symbol_type: TypeScriptSymbolType::Identifier,
                    metadata: None,
                });
            }
            _ => {
                // For other complex expressions, recursively collect identifiers
                for child in source_node.children() {
                    if child.kind() == "identifier" {
                        results.push(ExpressionSymbolInfo {
                            range: node_to_range(&child),
                            name: child.text().to_string(),
                            symbol_type: TypeScriptSymbolType::Identifier,
                            metadata: None,
                        });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use ast_grep_core::AstGrep;

    pub fn traverse_ast(ast: &AstGrep<StrDoc<SupportLang>>) -> Vec<TypeScriptExpression> {
        let mut expressions = vec![];
        let mut stack = vec![ast.root()];

        while let Some(node) = stack.pop() {
            let expression = TypeScriptExpression::from_node(&node);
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

    fn get_expressions(code: &str) -> Vec<TypeScriptExpression> {
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        traverse_ast(&parse_result.ast)
    }

    #[test]
    fn test_expression_modifiers() {
        let code: &'static str = r#"
        await this.emailService.sendEmail(to, sanitizedSubject, sanitizedBody).foo(bars).apples(baz);
        let hi = await this.processor.loc.sendEmail(to, sanitizedSubject, sanitizedBody);
        await super.superclass.postProcess(notification);
        foo();
        foo().bar();
        mycallsource.baz();
        mycallsource.source2.bee();
        let newClass = new MyClass();
        let newClass2 = new MyClass().cafe(bar);
          this.processNotification(notification)
                    .then(() => this.emit('notification:success', notification))
                    .catch(error => this.emit('notification:failed', notification, error.message));
        "#;
        let expressions = get_expressions(code);
        for expression in expressions {
            println!("Expression: {:?}", expression.string);
            println!(
                "Expression range: [sl={}, sc={}, el={}, ec={}]",
                expression.range.start.line,
                expression.range.start.column,
                expression.range.end.line,
                expression.range.end.column
            );
            for symbol in expression.symbols {
                println!(
                    "Symbol type: {:?}, name: {:?}, range[{:?}], metadata: {:?}",
                    symbol.symbol_type, symbol.name, symbol.range, symbol.metadata
                );
            }
            println!("--------------------------------");
        }
    }

    #[test]
    fn test_assignment_expressions() {
        let code: &'static str = r#"
        // Simple assignments
        x = 5;
        y = foo();
        z = obj.method();
        
        // Complex assignments
        result = this.service.processData(input);
        config += additionalConfig;
        
        // Destructured assignments  
        const {a, b} = obj;
        const [first, second] = array;
        const {key: value} = data;
        
        // Nested assignments
        user.profile = await api.fetchProfile(userId);
        "#;
        let expressions = get_expressions(code);
        for expression in expressions {
            println!("Assignment Expression: {:?}", expression.string);
            println!(
                "Expression range: [sl={}, sc={}, el={}, ec={}]",
                expression.range.start.line,
                expression.range.start.column,
                expression.range.end.line,
                expression.range.end.column
            );
            for symbol in expression.symbols {
                println!(
                    "Symbol type: {:?}, name: {:?}, range[{:?}], metadata: {:?}",
                    symbol.symbol_type, symbol.name, symbol.range, symbol.metadata
                );
            }
            println!("--------------------------------");
        }
    }
}
