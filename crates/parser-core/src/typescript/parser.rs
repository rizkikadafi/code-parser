use crate::parser::{ParseResult, SupportedLanguage};
use crate::{Error, Result};
use std::path::Path;
use swc_common::{
    FileName, SourceFile, SourceMap, Span,
    errors::{ColorConfig, Handler},
    sync::Lrc,
};
use swc_ecma_ast::Module;
use swc_ecma_parser::{Parser, StringInput, Syntax, TsSyntax, lexer::Lexer};

#[derive(Debug, PartialEq, Eq)]
pub enum EcmaDialect {
    JavaScript,
    TypeScript,
    Tsx,
    Jsx,
    Unknown,
}

impl EcmaDialect {
    fn from_path(path_str: Option<&str>) -> Self {
        let extension = path_str.and_then(|path| Path::new(path).extension());
        match extension {
            Some(ext) => {
                let ext_str = ext.to_str().unwrap();
                match ext_str {
                    "js" => Self::JavaScript,
                    "ts" => Self::TypeScript,
                    "tsx" => Self::Tsx,
                    "jsx" => Self::Jsx,
                    _ => Self::Unknown,
                }
            }
            None => Self::Unknown,
        }
    }

    fn to_syntax(&self) -> Option<Syntax> {
        match self {
            Self::JavaScript => Some(Syntax::default()),
            Self::TypeScript => Some(Syntax::Typescript(TsSyntax::default())),
            Self::Tsx => Some(Syntax::Typescript(TsSyntax::default())),
            Self::Jsx => Some(Syntax::Typescript(TsSyntax::default())),
            Self::Unknown => None,
        }
    }
}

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

    pub fn parse<'a>(
        &self,
        code: &'a str,
        file_path: Option<&'a str>,
    ) -> Result<ParseResult<'a, Module>> {
        let dialect = EcmaDialect::from_path(file_path);
        if dialect == EcmaDialect::Unknown {
            return Err(Error::Parse("Unsupported language".to_string()));
        }
        match file_path {
            Some(path) => {
                let module = parse_ast(dialect, path, code)?;
                Ok(ParseResult::new(self.language(), Some(path), module))
            }
            None => {
                return Err(Error::Parse("File path is required".to_string()));
            }
        }
    }
}

pub fn parse_ast(dialect: EcmaDialect, file_path: &str, code: &str) -> Result<Module> {
    let cm: Lrc<SourceMap> = Lrc::<SourceMap>::default();
    let filename = Lrc::new(FileName::Custom(file_path.into()));
    let fm = cm.new_source_file(filename.clone(), code.to_string());
    let handler = Handler::with_emitter_writer(Box::new(std::io::stderr()), Some(cm.clone()));
    let syntax = dialect.to_syntax();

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

    let module = parser.parse_module().map_err(|e| {
        e.into_diagnostic(&handler).emit();
        Error::Parse("Failed to parse module".to_string())
    })?;
    Ok(module)
}
