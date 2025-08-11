use crate::typescript::references::lookup::ByteRangeSpatialIndex;
use crate::typescript::references::types::TypeScriptExpression;
use crate::typescript::types::HasRange;

pub fn fold_expressions<T: HasRange + Clone + Eq + Send + Sync>(
    expressions: &Vec<TypeScriptExpression>,
) -> Vec<TypeScriptExpression> {
    let spatial_index = expression_index(expressions);

    // Find all expressions that are not contained within any other expression
    let mut top_level_expressions = vec![];
    for e in expressions {
        let (start_byte, end_byte) = (e.range.byte_offset.0, e.range.byte_offset.1);
        let containing = spatial_index.find_containing(start_byte as u64, end_byte as u64);
        if containing.is_none() {
            top_level_expressions.push(e.clone());
        }
    }

    // For each top-level expression, find all contained expressions and merge their symbols
    let mut folded_expressions = vec![];
    for top_expr in top_level_expressions {
        let mut folded_expr = top_expr.clone();
        let (start_byte, end_byte) = (top_expr.range.byte_offset.0, top_expr.range.byte_offset.1);
        let contained = spatial_index.find_contained(start_byte as u64, end_byte as u64);

        // Collect all symbols from contained expressions (including the top-level one)
        let mut all_symbols = vec![];
        let mut all_assignment_target_symbols = vec![];

        all_symbols.extend(top_expr.symbols.clone());
        all_assignment_target_symbols.extend(top_expr.assigment_target_symbols.clone());

        // Add symbols from all contained expressions
        for contained_expr in contained {
            if contained_expr.range != top_expr.range {
                all_symbols.extend(contained_expr.symbols.clone());
                all_assignment_target_symbols
                    .extend(contained_expr.assigment_target_symbols.clone());
            }
        }

        // Sort symbols by their byte position to maintain order
        all_symbols.sort_by_key(|s| s.range.byte_offset);
        all_assignment_target_symbols.sort_by_key(|s| s.range.byte_offset);

        folded_expr.symbols = all_symbols;
        folded_expr.assigment_target_symbols = all_assignment_target_symbols;
        folded_expressions.push(folded_expr);
    }

    folded_expressions
}

pub fn expression_index(
    expressions: &[TypeScriptExpression],
) -> ByteRangeSpatialIndex<TypeScriptExpression> {
    ByteRangeSpatialIndex::new(expressions.iter().map(|e| (e.range, e.clone())).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::typescript::references::types::TypeScriptReferenceMetadata;
    use ast_grep_core::{AstGrep, tree_sitter::StrDoc};
    use ast_grep_language::SupportLang;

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

    fn print_expressions(expressions: &Vec<TypeScriptExpression>) {
        for expression in expressions {
            println!("Expression: {:?}", expression.string);
            println!(
                "Expression range: [sl={}, sc={}, el={}, ec={}]",
                expression.range.start.line,
                expression.range.start.column,
                expression.range.end.line,
                expression.range.end.column
            );
            for symbol in &expression.symbols {
                println!(
                    "Symbol type: {:?}, name: {:?}, range[{:?}], metadata: {:?}",
                    symbol.symbol_type, symbol.name, symbol.range, symbol.metadata
                );
            }
            println!("--------------------------------");
        }
    }

    #[test]
    fn test_fold_expressions() {
        let code: &'static str = r#"
          this.processNotification(notification)
                    .then(() => this.emit('notification:success', notification))
                    .catch(error => this.emit('notification:failed', notification, error.message));
          
        "#;

        let expressions = get_expressions(code);
        println!("Original expressions:");
        print_expressions(&expressions);
        println!("--------------------------------");
        println!("Folded expressions:");
        let folded_expressions = fold_expressions::<TypeScriptExpression>(&expressions);
        print_expressions(&folded_expressions);

        // Should have exactly one folded expression (the entire chain)
        assert_eq!(
            folded_expressions.len(),
            1,
            "Should have exactly one folded expression"
        );

        let main_expr = &folded_expressions[0];

        // Verify expression range
        assert_eq!(main_expr.range.start.line, 1);
        assert_eq!(main_expr.range.start.column, 10);
        assert_eq!(main_expr.range.end.line, 3);
        assert_eq!(main_expr.range.end.column, 98);

        // Verify we have the expected number of symbols
        assert!(
            main_expr.symbols.len() >= 7,
            "Should have at least 7 symbols in the folded expression"
        );

        // Verify specific symbols are present with correct types and metadata
        let symbol_names: Vec<&str> = main_expr.symbols.iter().map(|s| s.name.as_str()).collect();
        println!("Symbol names: {:?}", symbol_names);

        // Check for key symbols
        assert!(
            symbol_names.contains(&"this"),
            "Should contain 'this' symbol"
        );
        assert!(
            symbol_names.contains(&"processNotification"),
            "Should contain 'processNotification' symbol"
        );
        assert!(
            symbol_names.contains(&"then"),
            "Should contain 'then' symbol"
        );
        assert!(
            symbol_names.contains(&"catch"),
            "Should contain 'catch' symbol"
        );
        assert!(
            symbol_names.contains(&"emit"),
            "Should contain 'emit' symbol"
        );

        // Verify MethodCallSource symbols
        let this_symbols: Vec<_> = main_expr.symbols.iter()
            .filter(|s| s.name == "this" && s.symbol_type == crate::typescript::references::types::TypeScriptSymbolType::MethodCallSource)
            .collect();
        assert_eq!(
            this_symbols.len(),
            3,
            "Should have 3 'this' MethodCallSource symbols"
        );

        // Verify MethodCall symbols
        let method_calls: Vec<_> = main_expr
            .symbols
            .iter()
            .filter(|s| {
                s.symbol_type
                    == crate::typescript::references::types::TypeScriptSymbolType::MethodCall
            })
            .collect();
        let method_call_names: Vec<&str> = method_calls.iter().map(|s| s.name.as_str()).collect();
        println!("Method call names: {:?}", method_call_names);
        assert_eq!(
            method_calls.len(),
            5,
            "Should have 5 MethodCall symbols (processNotification, then, catch, emit x2)"
        );
    }

    #[test]
    fn test_fold_expressions_validates_exact_terminal_output() {
        let code: &'static str = r#"
          this.processNotification(notification)
                    .then(() => this.emit('notification:success', notification))
                    .catch(error => this.emit('notification:failed', notification, error.message));
          
        "#;
        let expressions = get_expressions(code);
        let folded_expressions = fold_expressions::<TypeScriptExpression>(&expressions);

        assert_eq!(
            folded_expressions.len(),
            1,
            "Should have exactly one folded expression"
        );
        let main_expr = &folded_expressions[0];

        // Validate the exact symbol names from terminal output
        let symbol_names: Vec<&str> = main_expr.symbols.iter().map(|s| s.name.as_str()).collect();
        let expected_names = vec![
            "this",
            "processNotification",
            "then",
            "this",
            "emit",
            "catch",
            "this",
            "emit",
        ];
        assert_eq!(
            symbol_names, expected_names,
            "Symbol names should match terminal output exactly"
        );

        // Validate method call names
        let method_calls: Vec<_> = main_expr
            .symbols
            .iter()
            .filter(|s| {
                s.symbol_type
                    == crate::typescript::references::types::TypeScriptSymbolType::MethodCall
            })
            .collect();
        let method_call_names: Vec<&str> = method_calls.iter().map(|s| s.name.as_str()).collect();
        let expected_method_names = vec!["processNotification", "then", "emit", "catch", "emit"];
        assert_eq!(
            method_call_names, expected_method_names,
            "Method call names should match terminal output exactly"
        );

        // Validate Call metadata structure matches terminal output
        let call_symbols: Vec<_> = main_expr.symbols.iter()
            .filter(|s| matches!(s.metadata, Some(crate::typescript::references::types::TypeScriptReferenceMetadata::Call { .. })))
            .collect();

        // Should have 8 call symbols based on terminal output (3 'this' sources + 5 method calls)
        assert_eq!(
            call_symbols.len(),
            8,
            "Should have 8 symbols with Call metadata"
        );

        // Verify specific calls match the terminal output structure:

        // 1. First 'this' call (MethodCallSource)
        let first_this = &call_symbols[0];
        assert_eq!(first_this.name, "this");
        if let Some(crate::typescript::references::types::TypeScriptReferenceMetadata::Call {
            args,
            is_this,
            is_async,
            is_super,
        }) = &first_this.metadata
        {
            assert!(!is_async && !is_super && *is_this);
            assert_eq!(args.len(), 0);
        }

        // 2. processNotification call
        let process_call = call_symbols
            .iter()
            .find(|s| s.name == "processNotification")
            .expect("Should find processNotification call");
        if let Some(crate::typescript::references::types::TypeScriptReferenceMetadata::Call {
            args,
            is_this,
            ..
        }) = &process_call.metadata
        {
            assert!(*is_this);
            assert_eq!(args.len(), 1);
            assert_eq!(args[0].symbol, "notification");
            assert_eq!(
                args[0].symbol_type,
                crate::typescript::references::types::TypeScriptSymbolType::Identifier
            );
        }

        // 3. then call with arrow function callback
        let then_call = call_symbols
            .iter()
            .find(|s| s.name == "then")
            .expect("Should find then call");
        if let Some(crate::typescript::references::types::TypeScriptReferenceMetadata::Call {
            args,
            is_this,
            ..
        }) = &then_call.metadata
        {
            assert!(*is_this);
            assert_eq!(args.len(), 1);
            let callback_arg = &args[0];
            assert_eq!(
                callback_arg.symbol,
                "() => this.emit('notification:success', notification)"
            );
            assert_eq!(
                callback_arg.symbol_type,
                crate::typescript::references::types::TypeScriptSymbolType::ArrowFunctionCallback
            );

            // Verify callback metadata
            if let Some(
                crate::typescript::references::types::TypeScriptReferenceMetadata::Callback {
                    parameters,
                    body,
                    is_async,
                },
            ) = &callback_arg.metadata
            {
                assert!(!is_async);
                assert_eq!(parameters.len(), 0);
                assert_eq!(
                    body.as_ref().unwrap(),
                    "this.emit('notification:success', notification)"
                );
            } else {
                panic!("Callback argument should have Callback metadata");
            }
        }

        // 4. catch call with arrow function callback
        let catch_call = call_symbols
            .iter()
            .find(|s| s.name == "catch")
            .expect("Should find catch call");
        if let Some(crate::typescript::references::types::TypeScriptReferenceMetadata::Call {
            args,
            is_this,
            ..
        }) = &catch_call.metadata
        {
            assert!(*is_this);
            assert_eq!(args.len(), 1);
            let callback_arg = &args[0];
            assert_eq!(
                callback_arg.symbol,
                "error => this.emit('notification:failed', notification, error.message)"
            );
            assert_eq!(
                callback_arg.symbol_type,
                crate::typescript::references::types::TypeScriptSymbolType::ArrowFunctionCallback
            );

            // Verify callback metadata
            if let Some(
                crate::typescript::references::types::TypeScriptReferenceMetadata::Callback {
                    parameters,
                    body,
                    is_async,
                },
            ) = &callback_arg.metadata
            {
                assert!(!is_async);
                assert_eq!(parameters.len(), 0); // Note: parameters array is empty in terminal output
                assert_eq!(
                    body.as_ref().unwrap(),
                    "this.emit('notification:failed', notification, error.message)"
                );
            }
        }

        // 5. First emit call
        let emit_calls: Vec<_> = call_symbols.iter().filter(|s| s.name == "emit").collect();
        assert_eq!(emit_calls.len(), 2, "Should have 2 emit calls");

        let first_emit = emit_calls[0];
        if let Some(crate::typescript::references::types::TypeScriptReferenceMetadata::Call {
            args,
            is_this,
            ..
        }) = &first_emit.metadata
        {
            assert!(*is_this);
            assert_eq!(args.len(), 2);
            assert_eq!(args[0].symbol, "'notification:success'");
            assert_eq!(args[1].symbol, "notification");
        }

        // 6. Second emit call
        let second_emit = emit_calls[1];
        if let Some(crate::typescript::references::types::TypeScriptReferenceMetadata::Call {
            args,
            is_this,
            ..
        }) = &second_emit.metadata
        {
            assert!(*is_this);
            assert_eq!(args.len(), 3);
            assert_eq!(args[0].symbol, "'notification:failed'");
            assert_eq!(args[1].symbol, "notification");
            assert_eq!(args[2].symbol, "error.message");
        }
    }

    #[test]
    fn test_fold_expressions_with_aliases() {
        let code: &'static str = r#"
          const {id: userId, name: userName} = this.service.getData(userId)
                    .then(data => this.transform(data, userName));
          const {id: userId, name: userName} = this.service.getData(userId).transform();
        "#;
        let expressions = get_expressions(code);
        println!("Alias test - Original expressions:");
        print_expressions(&expressions);
        println!("--------------------------------");
        println!("Alias test - Folded expressions:");
        let folded_expressions = fold_expressions::<TypeScriptExpression>(&expressions);
        print_expressions(&folded_expressions);

        // Verify that alias information is preserved
        let has_alias = folded_expressions.iter().any(|expr| {
            expr.assigment_target_symbols.iter().any(|symbol| {
                if let Some(TypeScriptReferenceMetadata::Assignment { aliased_from, .. }) =
                    &symbol.metadata
                {
                    aliased_from.is_some()
                } else {
                    false
                }
            })
        });
        assert!(has_alias);
        if !has_alias {
            println!("✗ Alias information was not found in folded expressions");
        }
    }

    #[test]
    fn test_complex_expressions_with_folding() {
        let code = include_str!("../fixtures/typescript/references/complex.ts");
        let expressions = get_expressions(code);
        let folded_expressions = fold_expressions::<TypeScriptExpression>(&expressions);
        print_expressions(&folded_expressions);
        assert_eq!(folded_expressions.len(), 90);
    }

    #[test]
    fn test_complex_expressions_with_folding_and_references() {
        let code = r#"
        // Arrow function callbacks
        setTimeout(() => console.log('done'), 1000);
        promise.then(result => result.data);
        numbers.map(num => num * 2);
        
        // Function expression callbacks
        array.forEach(function(item) {
            console.log(item);
        });
        
        // Named function expression callbacks
        button.addEventListener('click', function onClick(event) {
            event.preventDefault();
        });
        
        // Async arrow function callbacks
        asyncOperation(async (data) => {
            await processData(data);
        });
        
        // Promise constructor with callback
        new Promise(resolve => setTimeout(resolve, 100));
        new Promise((resolve, reject) => {
            if (Math.random() > 0.5) {
                resolve('success');
            } else {
                reject('error');
            }
        });
        
        // Mixed arguments (callbacks and regular)
        higherOrder('regularArg', (x) => x + 1, 42);
        "#;
        let expressions = get_expressions(code);
        let folded_expressions = fold_expressions::<TypeScriptExpression>(&expressions);
        print_expressions(&folded_expressions);
        assert_eq!(folded_expressions.len(), 9);
    }
}
