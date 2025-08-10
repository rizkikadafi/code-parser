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
        if has_alias {
            println!("✓ Alias information is preserved in folded expressions");
        } else {
            println!("✗ Alias information was not found in folded expressions");
        }
    }

    #[test]
    fn test_complex_expressions_with_folding() {
        let code = include_str!("../fixtures/typescript/references/complex.ts");
        let expressions = get_expressions(code);
        let folded_expressions = fold_expressions::<TypeScriptExpression>(&expressions);
        print_expressions(&folded_expressions);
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
    }
}

