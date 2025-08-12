use crate::typescript::references::types::{
    ExpressionModifiers, ExpressionSymbolInfo, TypeScriptAnnotatedSymbol, TypeScriptExpression,
    TypeScriptReferenceMetadata, TypeScriptSymbolType,
};
use crate::utils::Range;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typescript::references::tests::{get_expressions, print_expressions};
    use crate::typescript::references::utils::fold_expressions;

    // fn print_predicates(expressions: &Vec<TypeScriptExpression>, predicates: &Vec<Vec<Predicate>>) {
    //     for (expression, predicate) in expressions.iter().zip(predicates.iter()) {
    //         println!("Expression: {:?}", expression.string);
    //         for p in predicate {
    //             println!("{:?}", p);
    //         }
    //         println!("--------------------------------");
    //     }
    // }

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
        print_expressions(&expressions);
        // let predicates: Vec<Vec<Predicate>> = expressions.iter().map(|e| Predicate::from_expression(e)).collect::<Vec<_>>();
        // print_predicates(&expressions, &predicates);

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