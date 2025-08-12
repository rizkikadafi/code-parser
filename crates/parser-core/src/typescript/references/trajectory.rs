use crate::typescript::references::lookup::ByteRangeSpatialIndex;
use crate::typescript::references::types::{
    ExpressionSymbolInfo, TypeScriptExpression, TypeScriptSymbol, TypeScriptSymbolType,
};
use crate::typescript::references::utils::expression_index;
use crate::typescript::types::HasRange;
use crate::utils::Range;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::AstGrep;
use ast_grep_language::SupportLang;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrajectoryToken {
    /// Exact match of a symbol type
    Exact(TypeScriptSymbolType),
    /// Zero or more consecutive occurrences of a symbol type (Kleene star)
    Star(TypeScriptSymbolType),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrajectoryPattern {
    pub tokens: Vec<TrajectoryToken>,
}

impl TrajectoryPattern {
    pub fn new(tokens: Vec<TrajectoryToken>) -> Self {
        Self { tokens }
    }

    /// Full-match the pattern against the sequence of symbol types for an expression
    pub fn matches_symbols(&self, symbols: &[ExpressionSymbolInfo]) -> bool {
        let mut i = 0; // index into tokens
        let mut j = 0; // index into symbols

        while i < self.tokens.len() {
            match &self.tokens[i] {
                TrajectoryToken::Exact(t) => {
                    if j >= symbols.len() || &symbols[j].symbol_type != t {
                        return false;
                    }
                    i += 1;
                    j += 1;
                }
                TrajectoryToken::Star(t) => {
                    // Consume zero or more of t
                    while j < symbols.len() && &symbols[j].symbol_type == t {
                        j += 1;
                    }
                    i += 1;
                }
            }
        }

        // Must consume all symbols for a full-match
        j == symbols.len()
    }
}

pub fn filter_expressions_by_pattern(
    expressions: &[TypeScriptExpression],
    pattern: &TrajectoryPattern,
) -> Vec<TypeScriptExpression> {
    expressions
        .iter()
        .cloned()
        .filter(|e| pattern.matches_symbols(&e.symbols))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraceOrigin {
    Assignment {
        expr: TypeScriptExpression,
        aliased_from: Option<String>,
        constructor_of: Option<String>,
    },
    Definition,
    Import,
    Unresolved,
}

/// Trace an identifier's origin within its nearest enclosing definition scope.
/// - Finds the nearest prior assignment in scope (supports destructuring alias)
/// - Otherwise falls back to a single matching definition/import by name
pub fn trace_identifier_origin(
    name: &str,
    anchor: Range,
    expressions: &[TypeScriptExpression],
    symbol_index: &ByteRangeSpatialIndex<TypeScriptSymbol>,
) -> TraceOrigin {
    // Handle dotted or this/super-prefixed names
    let base_name = name
        .trim_start_matches("this.")
        .trim_start_matches("super.")
        .split('.')
        .next()
        .unwrap_or(name);

    // Find nearest enclosing definition scope via symbol index
    let mut cur_start = anchor.byte_offset.0 as u64;
    let mut cur_end = anchor.byte_offset.1 as u64;
    let mut scope_range: Option<Range> = None;
    while let Some(scope) = symbol_index.find_containing(cur_start, cur_end) {
        if let TypeScriptSymbol::Definition(def) = scope {
            scope_range = Some(def.range);
            break;
        }
        let next = scope.range();
        cur_start = next.byte_offset.0 as u64;
        cur_end = next.byte_offset.1 as u64;
    }

    // Index expressions by byte ranges
    let expr_index = expression_index(expressions);

    // Search for nearest prior assignment to base_name within the scope
    if let Some(scope) = scope_range {
        let contained = expr_index.find_contained(scope.byte_offset.0 as u64, scope.byte_offset.1 as u64);
        let mut best: Option<TypeScriptExpression> = None;
        for expr in contained {
            // Only consider assignments that target our name
            if expr
                .assigment_target_symbols
                .iter()
                .any(|t| t.name == base_name)
            {
                // Ensure assignment occurs before the anchor
                if expr.range().byte_offset.1 <= anchor.byte_offset.0 {
                    match &best {
                        None => best = Some(expr.clone()),
                        Some(prev) if expr.range().byte_offset.1 > prev.range().byte_offset.1 => {
                            best = Some(expr.clone())
                        }
                        _ => {}
                    }
                }
            }
        }

        if let Some(expr) = best {
            // Extract alias info if present
            let aliased_from = expr
                .assigment_target_symbols
                .iter()
                .find(|t| t.name == base_name)
                .and_then(|t| {
                    if let Some(crate::typescript::references::types::TypeScriptReferenceMetadata::Assignment { aliased_from, .. }) = &t.metadata {
                        aliased_from.clone()
                    } else {
                        None
                    }
                });

            // If the RHS contains a constructor call, capture class name
            let constructor_of = expr
                .symbols
                .iter()
                .find(|s| s.symbol_type == TypeScriptSymbolType::ConstructorCall)
                .map(|s| s.name.clone());

            return TraceOrigin::Assignment {
                expr,
                aliased_from,
                constructor_of,
            };
        }
    }

    // Fallback: try to resolve by scanning symbols by name in the same scope, preferring single match
    let mut candidates: Vec<TypeScriptSymbol> = vec![];
    if let Some(scope) = scope_range {
        // Collect all symbols contained in the scope and filter by name
        let contained_syms = symbol_index.find_contained(scope.byte_offset.0 as u64, scope.byte_offset.1 as u64);
        for sym in contained_syms {
            if let Some(sym_name) = sym.name() {
                if sym_name == base_name {
                    candidates.push(sym.clone());
                }
            }
        }
    }

    if candidates.len() == 1 {
        return match &candidates[0] {
            TypeScriptSymbol::Definition(_) => TraceOrigin::Definition,
            TypeScriptSymbol::Import(_) => TraceOrigin::Import,
            _ => TraceOrigin::Unresolved,
        };
    }

    TraceOrigin::Unresolved
}

/// Apply a user-provided resolver function to all expressions matching a pattern
pub fn resolve_with_pattern<T, F>(
    ast: &AstGrep<StrDoc<SupportLang>>,
    symbol_index: &ByteRangeSpatialIndex<TypeScriptSymbol>,
    expressions: &[TypeScriptExpression],
    pattern: &TrajectoryPattern,
    resolver: F,
) -> Vec<T>
where
    F: Fn(&AstGrep<StrDoc<SupportLang>>, &ByteRangeSpatialIndex<TypeScriptSymbol>, &TypeScriptExpression) -> T,
{
    filter_expressions_by_pattern(expressions, pattern)
        .into_iter()
        .map(|e| resolver(ast, symbol_index, &e))
        .collect()
}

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
        let _folded_expressions = fold_expressions::<TypeScriptExpression>(&expressions);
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
    fn test_trajectory_pattern_basic() {
        let code = include_str!("../fixtures/typescript/references/complex.ts");
        let expressions = get_expressions(code);
        let folded = fold_expressions::<TypeScriptExpression>(&expressions);

        // Pattern: MethodCallSource, Property*, MethodCall
        let pattern = TrajectoryPattern::new(vec![
            TrajectoryToken::Exact(TypeScriptSymbolType::MethodCallSource),
            TrajectoryToken::Star(TypeScriptSymbolType::Property),
            TrajectoryToken::Exact(TypeScriptSymbolType::MethodCall),
        ]);

        let matches = filter_expressions_by_pattern(&folded, &pattern);
        // Expect at least some matches like this.logger.log(...) and this.smsService.sendSms(...)
        assert!(!matches.is_empty());

        // Ensure all matches end with a MethodCall symbol
        for expr in &matches {
            let last = expr.symbols.last().expect("non-empty symbols");
            assert_eq!(last.symbol_type, TypeScriptSymbolType::MethodCall);
        }
    }

    #[test]
    fn test_resolve_with_pattern_method_info() {
        use crate::typescript::references::types::TypeScriptReferenceMetadata;
        use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
        use crate::typescript::ast::parse_ast;
        use crate::typescript::definitions::find_definitions;

        let code = include_str!("../fixtures/typescript/references/complex.ts");
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let (node_fqn_map, imports, _exprs) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        let mut symbols = vec![];
        for d in &definitions { symbols.push((d.range, TypeScriptSymbol::Definition(d.clone()))); }
        for i in &imports { symbols.push((i.range, TypeScriptSymbol::Import(i.clone()))); }
        let symbol_index = ByteRangeSpatialIndex::new(symbols);
        let expressions = get_expressions(code);
        let folded = fold_expressions::<TypeScriptExpression>(&expressions);

        // Pattern: MethodCallSource, Property*, MethodCall
        let pattern = TrajectoryPattern::new(vec![
            TrajectoryToken::Exact(TypeScriptSymbolType::MethodCallSource),
            TrajectoryToken::Star(TypeScriptSymbolType::Property),
            TrajectoryToken::Exact(TypeScriptSymbolType::MethodCall),
        ]);

        // Resolve each matched expression into (method_name, arity)
        let results: Vec<(String, usize)> = resolve_with_pattern(
            &parse_result.ast,
            &symbol_index,
            &folded,
            &pattern,
            |_ast, _symbols, expr| {
                let last = expr.symbols.last().expect("non-empty symbols");
                let arity = match &last.metadata {
                    Some(TypeScriptReferenceMetadata::Call { args, .. }) => args.len(),
                    _ => 0,
                };
                (last.name.clone(), arity)
            },
        );

        assert!(!results.is_empty());

        // Expect to find common calls like log(...) and sendSms(...)
        let names: Vec<&str> = results.iter().map(|(n, _)| n.as_str()).collect();
        assert!(names.iter().any(|&n| n == "log"));
        assert!(names.iter().any(|&n| n == "sendSms"));
    }

    #[test]
    fn test_simple_assignment_tracing_with_ast() {
        use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
        use crate::typescript::ast::parse_ast;
        use crate::typescript::definitions::find_definitions;

        let code = r#"
        class C { foo() {} }
        function run() {
            let x = new C();
            x.foo();
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let (node_fqn_map, imports, _exprs) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        let mut symbols = vec![];
        for d in &definitions { symbols.push((d.range, TypeScriptSymbol::Definition(d.clone()))); }
        for i in &imports { symbols.push((i.range, TypeScriptSymbol::Import(i.clone()))); }
        let symbol_index = ByteRangeSpatialIndex::new(symbols);
        let expressions = super::super::tests::traverse_ast(&parse_result.ast);
        let folded = fold_expressions::<TypeScriptExpression>(&expressions);

        let pattern = TrajectoryPattern::new(vec![
            TrajectoryToken::Exact(TypeScriptSymbolType::MethodCallSource),
            TrajectoryToken::Exact(TypeScriptSymbolType::MethodCall),
        ]);

        let results: Vec<(String, bool)> = resolve_with_pattern(
            &parse_result.ast,
            &symbol_index,
            &folded,
            &pattern,
            |_ast, _symbols, expr| {
                // Receiver name is the first MethodCallSource
                let recv = expr
                    .symbols
                    .iter()
                    .find(|s| s.symbol_type == TypeScriptSymbolType::MethodCallSource)
                    .map(|s| s.name.clone())
                    .unwrap_or_default();

                // Trace assignment target in folded expressions
                let has_assignment = folded.iter().any(|e| {
                    e.assigment_target_symbols
                        .iter()
                        .any(|t| t.name == recv)
                });

                (recv, has_assignment)
            },
        );

        // Expect to find ("x", true)
        assert!(results.iter().any(|(n, ok)| n == "x" && *ok));
    }

    #[test]
    fn test_trace_identifier_origin_constructor() {
        use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
        use crate::typescript::ast::parse_ast;
        use crate::typescript::definitions::find_definitions;

        let code = r#"
        class C { foo() {} }
        function run() {
            let x = new C();
            x.foo();
        }
        "#;

        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("test.ts")).unwrap();
        let (node_fqn_map, imports, _exprs) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        let mut symbols = vec![];
        for d in &definitions { symbols.push((d.range, TypeScriptSymbol::Definition(d.clone()))); }
        for i in &imports { symbols.push((i.range, TypeScriptSymbol::Import(i.clone()))); }
        let symbol_index = ByteRangeSpatialIndex::new(symbols);
        let expressions = super::super::tests::traverse_ast(&parse_result.ast);
        let folded = fold_expressions::<TypeScriptExpression>(&expressions);

        let pattern = TrajectoryPattern::new(vec![
            TrajectoryToken::Exact(TypeScriptSymbolType::MethodCallSource),
            TrajectoryToken::Exact(TypeScriptSymbolType::MethodCall),
        ]);

        // Resolve matches and trace receiver origin
        let traces: Vec<TraceOrigin> = resolve_with_pattern(
            &parse_result.ast,
            &symbol_index,
            &folded,
            &pattern,
            |_ast, symbols, expr| {
                let recv = expr
                    .symbols
                    .iter()
                    .find(|s| s.symbol_type == TypeScriptSymbolType::MethodCallSource)
                    .map(|s| s.name.clone())
                    .unwrap_or_default();
                trace_identifier_origin(&recv, expr.range, &folded, symbols)
            },
        );

        // We expect at least one trace for x.foo()
        assert!(!traces.is_empty());
        let mut found = false;
        for t in traces {
            if let TraceOrigin::Assignment { constructor_of, .. } = t {
                if constructor_of.as_deref() == Some("C") {
                    found = true;
                    break;
                }
            }
        }
        assert!(found, "expected to find constructor_of=C for receiver x");
    }

    #[test]
    fn test_print_all_traces_complex_no_asserts() {
        use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
        use crate::typescript::ast::parse_ast;
        use crate::typescript::definitions::find_definitions;

        let code = include_str!("../fixtures/typescript/references/complex.ts");
        let parser = GenericParser::default_for_language(SupportedLanguage::TypeScript);
        let parse_result = parser.parse(code, Some("complex.ts")).unwrap();
        let (node_fqn_map, imports, _exprs) = parse_ast(&parse_result.ast);
        let definitions = find_definitions(&node_fqn_map);
        let mut symbols = vec![];
        for d in &definitions { symbols.push((d.range, TypeScriptSymbol::Definition(d.clone()))); }
        for i in &imports { symbols.push((i.range, TypeScriptSymbol::Import(i.clone()))); }
        let symbol_index = ByteRangeSpatialIndex::new(symbols);
        let expressions = super::super::tests::traverse_ast(&parse_result.ast);
        let folded = fold_expressions::<TypeScriptExpression>(&expressions);

        // Helper to format a trace
        fn fmt_trace(t: &TraceOrigin) -> String {
            match t {
                TraceOrigin::Assignment { aliased_from, constructor_of, .. } => {
                    format!(
                        "Assignment(aliased_from={:?}, constructor_of={:?})",
                        aliased_from, constructor_of
                    )
                }
                TraceOrigin::Definition => "Definition".to_string(),
                TraceOrigin::Import => "Import".to_string(),
                TraceOrigin::Unresolved => "Unresolved".to_string(),
            }
        }

        // 1) this.*.method(...) pattern: trace the last property receiver, not the root 'this'
        let pattern_member = TrajectoryPattern::new(vec![
            TrajectoryToken::Exact(TypeScriptSymbolType::MethodCallSource),
            TrajectoryToken::Star(TypeScriptSymbolType::Property),
            TrajectoryToken::Exact(TypeScriptSymbolType::MethodCall),
        ]);
        let _ = resolve_with_pattern(
            &parse_result.ast,
            &symbol_index,
            &folded,
            &pattern_member,
            |_ast, symbols, expr| {
                // Trace the nearest receiver to the call: prefer last Property before MethodCall; else MethodCallSource
                let mut recv = String::new();
                if let Some(pos) = expr.symbols.iter().rposition(|s| s.symbol_type == TypeScriptSymbolType::MethodCall) {
                    // look left for last Property
                    if let Some(prop_pos) = expr.symbols[..pos].iter().rposition(|s| s.symbol_type == TypeScriptSymbolType::Property) {
                        recv = expr.symbols[prop_pos].name.clone();
                    } else if let Some(src_pos) = expr.symbols[..pos].iter().rposition(|s| s.symbol_type == TypeScriptSymbolType::MethodCallSource) {
                        recv = expr.symbols[src_pos].name.clone();
                    }
                }

                let trace = trace_identifier_origin(&recv, expr.range, &folded, symbols);
                println!("[MemberCall] {} => recv={} -> {}", expr.string, recv, fmt_trace(&trace));
            },
        );

        // 2) Free calls: Call
        let pattern_call = TrajectoryPattern::new(vec![TrajectoryToken::Exact(
            TypeScriptSymbolType::Call,
        )]);
        let _ = resolve_with_pattern(
            &parse_result.ast,
            &symbol_index,
            &folded,
            &pattern_call,
            |_ast, symbols, expr| {
                if let Some(last) = expr.symbols.last() {
                    let trace = trace_identifier_origin(&last.name, expr.range, &folded, symbols);
                    println!("[Call] {} => callee={} -> {}", expr.string, last.name, fmt_trace(&trace));
                }
            },
        );
    }
}