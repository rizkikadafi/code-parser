
use std::sync::Arc;
use swc_common::{
    errors::{ColorConfig, Handler},
    sync::Lrc,
    FileName, SourceMap, Span, SourceFile
};
use swc_ecma_ast::Module;
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};
use crate::parser::{ParseResult, SupportedLanguage};
use crate::{Error, Result};


pub struct TypeScriptParser;

impl Default for TypeScriptParser {
    fn default() -> Self {
        Self::new()
    }
}

impl TypeScriptParser {
    pub fn new() -> Self {
        Self
    }

    pub fn language(&self) -> SupportedLanguage {
        SupportedLanguage::TypeScript
    }

    pub fn parse<'a>(&self, code: &'a str, file_path: Option<&'a str>) -> Result<ParseResult<'a, Module>> {
        let module = parse_ast(self.language(), code)?;
        Ok(ParseResult::new(self.language(), file_path, module))
    }
}

pub fn parse_ast(language: SupportedLanguage, code: &str) -> Result<Module> {
    let cm: Lrc<SourceMap> = Lrc::<SourceMap>::default();
    let filename = Lrc::new(FileName::Custom("test.ts".into()));
    let fm = cm.new_source_file(filename.clone(), code.to_string());
    let handler = Handler::with_emitter_writer(Box::new(std::io::stderr()), Some(cm.clone()));

    let syntax = match language {
        SupportedLanguage::TypeScript => Some(Syntax::default()),
        _ => None,
    };

    if syntax.is_none() {
        return Err(Error::Parse("Unsupported language".to_string()));
    }

    let lexer = Lexer::new(
        syntax.unwrap(),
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
            Error::Parse("Failed to parse module".to_string())
        })?;
    Ok(module)
}