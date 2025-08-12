use crate::typescript::references::types::{
    ExpressionModifiers, ExpressionSymbolInfo, TypeScriptAnnotatedSymbol, TypeScriptExpression,
    TypeScriptReferenceMetadata, TypeScriptSymbolType,
};
use crate::utils::Range;

#[derive(Clone, Eq, PartialEq, Debug)]
pub enum Predicate {
    // Resolve the callee of a call-like expression
    ResolveCall {
        call_type: TypeScriptSymbolType, // MethodCall | Call | ConstructorCall
        name: String,
        call_range: Range,
        // Leading chain before the call: this / obj / properties / indexes
        receiver_chain: Vec<ExpressionSymbolInfo>,
        args: Vec<TypeScriptAnnotatedSymbol>,
        modifiers: ExpressionModifiers, // await/this/super flags on the expression
        // Anchor range used by resolver to locate the containing scope
        anchor: Range,
    },

    // Resolve the binding targets of an assignment or declaration associated with the expression
    ResolveAssignment {
        targets: Vec<ExpressionSymbolInfo>,
        anchor: Range,
    },

    // Ask for inputs of the containing function/method (parameters, this-ness, etc.)
    ScopeParameters {
        anchor: Range,
    },

    // Ask for candidate definitions matching a call's name and arity in the current scope/class
    CandidateDefinitions {
        name: String,
        arity: usize,
        is_method: bool,
        anchor: Range,
    },

    // Ask to trace a binding (identifier) to its origin/type/value flow
    TraceBinding {
        name: String,
        anchor: Range,
    },

    // If assigning the result of `new Class()` to a binding, record that constructor->binding relation
    BindConstructorResult {
        bindings: Vec<String>,
        class_name: String,
        anchor: Range,
    },
}

impl Predicate {
    /// Convert a single expression into a set of predicates (questions) the resolver can answer
    pub fn from_expression(expression: &TypeScriptExpression) -> Vec<Self> {
        let mut predicates: Vec<Self> = Vec::new();

        // 1) Primary question: resolve first call-like callee
        if let Some((call_index, call_pred)) = Self::first_call_predicate(expression) {
            let mut receptor_chain: Vec<ExpressionSymbolInfo> = Vec::new();
            for s in expression.symbols.iter().take(call_index) {
                if matches!(
                    s.symbol_type,
                    TypeScriptSymbolType::MethodCallSource
                        | TypeScriptSymbolType::Property
                        | TypeScriptSymbolType::Index
                ) {
                    receptor_chain.push(s.clone());
                }
            }

            // Attach the chain to the predicate
            let enriched = match call_pred {
                Predicate::ResolveCall {
                    call_type,
                    name,
                    call_range,
                    receiver_chain: _,
                    args,
                    modifiers,
                    anchor,
                } => Predicate::ResolveCall {
                    call_type,
                    name,
                    call_range,
                    receiver_chain: receptor_chain,
                    args,
                    modifiers,
                    anchor,
                },
                _ => call_pred,
            };
            predicates.push(enriched);

            // 1a) Ask for candidate definitions that could satisfy this call
            if let Some(sym) = expression.symbols.get(call_index) {
                let (arity, is_method) = match (&sym.symbol_type, &sym.metadata) {
                    (TypeScriptSymbolType::MethodCall, Some(TypeScriptReferenceMetadata::Call { args, .. })) =>
                        (args.len(), true),
                    (TypeScriptSymbolType::Call, Some(TypeScriptReferenceMetadata::Call { args, .. })) =>
                        (args.len(), false),
                    (TypeScriptSymbolType::ConstructorCall, Some(TypeScriptReferenceMetadata::Constructor { args })) =>
                        (args.len(), true),
                    _ => (0, false),
                };
                predicates.push(Predicate::CandidateDefinitions {
                    name: sym.name.clone(),
                    arity,
                    is_method,
                    anchor: expression.range,
                });

                // 1b) If constructor call assigned to bindings, emit binding relation
                if sym.symbol_type == TypeScriptSymbolType::ConstructorCall
                    && !expression.assigment_target_symbols.is_empty()
                {
                    let bindings = expression
                        .assigment_target_symbols
                        .iter()
                        .map(|t| t.name.clone())
                        .collect::<Vec<_>>();
                    predicates.push(Predicate::BindConstructorResult {
                        bindings,
                        class_name: sym.name.clone(),
                        anchor: expression.range,
                    });
                }
            }

            // 1c) Trace identifier receivers in the chain (e.g., `x` in `x.foo()`)
            for item in expression.symbols.iter().take(call_index) {
                if item.symbol_type == TypeScriptSymbolType::MethodCallSource
                    && item.name != "this"
                    && item.name != "super"
                {
                    predicates.push(Predicate::TraceBinding {
                        name: item.name.clone(),
                        anchor: expression.range,
                    });
                }
            }
        }

        // 2) If this expression binds a value to a name on the LHS, ask to resolve that binding
        if !expression.assigment_target_symbols.is_empty() {
            predicates.push(Predicate::ResolveAssignment {
                targets: expression.assigment_target_symbols.clone(),
                anchor: expression.range,
            });
        }

        // 3) Ask for containing function parameters as context for resolution
        predicates.push(Predicate::ScopeParameters {
            anchor: expression.range,
        });

        predicates
    }

    /// Batch conversion helper
    pub fn from_expressions(expressions: &[TypeScriptExpression]) -> Vec<Self> {
        expressions
            .iter()
            .flat_map(|e| Self::from_expression(e))
            .collect()
    }

    fn first_call_predicate(
        expression: &TypeScriptExpression,
    ) -> Option<(usize, Predicate)> {
        let idx = expression.symbols.iter().position(|s| {
            matches!(
                s.symbol_type,
                TypeScriptSymbolType::MethodCall
                    | TypeScriptSymbolType::Call
                    | TypeScriptSymbolType::ConstructorCall
            )
        })?;

        let sym = &expression.symbols[idx];
        match sym.symbol_type {
            TypeScriptSymbolType::MethodCall | TypeScriptSymbolType::Call => {
                let (modifiers, args) = match &sym.metadata {
                    Some(TypeScriptReferenceMetadata::Call {
                        is_async,
                        is_super,
                        is_this,
                        args,
                    }) => (
                        ExpressionModifiers {
                            is_await: *is_async,
                            is_super: *is_super,
                            is_this: *is_this,
                        },
                        args.clone(),
                    ),
                    _ => (ExpressionModifiers::default(), vec![]),
                };

                Some((
                    idx,
                    Predicate::ResolveCall {
                        call_type: sym.symbol_type.clone(),
                        name: sym.name.clone(),
                        call_range: sym.range,
                        receiver_chain: vec![],
                        args,
                        modifiers,
                        anchor: expression.range,
                    },
                ))
            }
            TypeScriptSymbolType::ConstructorCall => {
                let args = match &sym.metadata {
                    Some(TypeScriptReferenceMetadata::Constructor { args }) => args.clone(),
                    _ => vec![],
                };
                Some((
                    idx,
                    Predicate::ResolveCall {
                        call_type: sym.symbol_type.clone(),
                        name: sym.name.clone(),
                        call_range: sym.range,
                        receiver_chain: vec![],
                        args,
                        modifiers: ExpressionModifiers::default(),
                        anchor: expression.range,
                    },
                ))
            }
            _ => None,
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::typescript::references::tests::{get_expressions, print_expressions};
    use crate::typescript::references::utils::fold_expressions;

    fn print_predicates(expressions: &Vec<TypeScriptExpression>, predicates: &Vec<Vec<Predicate>>) {
        for (expression, predicate) in expressions.iter().zip(predicates.iter()) {
            println!("Expression: {:?}", expression.string);
            for p in predicate {
                println!("{:?}", p);
            }
            println!("--------------------------------");
        }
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

        let result = myObj[key](arg);
        let result = myObj[key].foo(arg);
        "#;
        let expressions = get_expressions(code);
        let folded_expressions = fold_expressions::<TypeScriptExpression>(&expressions);
        assert_eq!(expressions.len(), 14);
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
    fn test_predicates_shape() {
        let code = include_str!("../fixtures/typescript/references/complex.ts");
        let expressions = get_expressions(code);
        let predicates = expressions.iter().map(|e| Predicate::from_expression(e)).collect::<Vec<_>>();
        print_predicates(&expressions, &predicates);

        // // We expect at least one ResolveCall per expression, plus ScopeParameters per expression
        // let call_count = predicates
        //     .iter()
        //     .filter(|p| matches!(p, Predicate::ResolveCall { .. }))
        //     .count();
        // let scope_count = predicates
        //     .iter()
        //     .filter(|p| matches!(p, Predicate::ScopeParameters { .. }))
        //     .count();

        // assert_eq!(call_count, expressions.len());
        // assert_eq!(scope_count, expressions.len());
    }
}