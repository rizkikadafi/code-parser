use smallvec::SmallVec;

use crate::{fqn::FQNPart, imports::ImportedSymbolInfo};

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CSharpFqnPartType {
    Namespace,
    Class,
    InstanceMethod,
    StaticMethod,
    ExtensionMethod,
    Property,
    Field,
    Constructor,
    Finalizer,
    Delegate,
    Interface,
    Enum,
    Struct,
    Record,
    Lambda,
    Operator,
    Indexer,
    Event,
    AnonymousType,
}

pub type CSharpFqnPart = FQNPart<CSharpFqnPartType>;

pub type CSharpFqn = SmallVec<[CSharpFqnPart; 16]>;

pub type CSharpDefinitions = Vec<CSharpFqn>;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CSharpImportType {
    Default,                   // using System;
    Global,                    // global using System;
    Static,                    // using static System.Console;
    Alias,                     // using Console = System.Console;
    GlobalStatic,              // global using static System.Console;
    GlobalAlias,               // global using Console = System.Console;
}

impl crate::imports::ImportTypeInfo for CSharpImportType {
    fn as_str(&self) -> &str {
        match self {
            CSharpImportType::Default => "Default",
            CSharpImportType::Global => "Global",
            CSharpImportType::Static => "Static",
            CSharpImportType::Alias => "Alias",
            CSharpImportType::GlobalStatic => "GlobalStatic",
            CSharpImportType::GlobalAlias => "GlobalAlias",
        }
    }
}

pub type CSharpImportedSymbols = Vec<ImportedSymbolInfo<CSharpImportType, CSharpFqn>>;
