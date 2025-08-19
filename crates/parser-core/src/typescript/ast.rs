
use std::sync::Arc;
use swc_common::{
    errors::{ColorConfig, Handler},
    sync::Lrc,
    FileName, SourceMap, Span
};
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};

fn parse_typescript_code(code: &str) -> Result<swc_ecma_ast::Module, Box<dyn std::error::Error>> {
    let cm = Lrc::<SourceMap>::default();
    let filename = Lrc::new(FileName::Custom("test.ts".into()));
    let fm = cm.new_source_file(filename.clone(), code.to_string());
    let handler = Handler::with_emitter_writer(Box::new(std::io::stderr()), Some(cm.clone()));

    let lexer = Lexer::new(
        Syntax::default(),
        Default::default(),
        StringInput::from(&*fm),
        None,
    );

    let mut parser = Parser::new_from(lexer);

    for e in parser.take_errors() {
        e.into_diagnostic(&handler).emit();
    }

    let module = parser
        .parse_module()
        .map_err(|e| {
            e.into_diagnostic(&handler).emit();
            "Failed to parse module"
        })?;

    Ok(module)
}