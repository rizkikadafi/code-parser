use crate::kotlin::{
    symbols::types::{Scope, Symbol, SymbolData, SymbolOrigin, SymbolType},
    types::{KotlinDefinitionInfo, KotlinDefinitionType, KotlinImportedSymbolInfo},
};

pub(in crate::kotlin) fn import_to_symbol(import: &KotlinImportedSymbolInfo) -> Symbol {
    let symbol_origin = SymbolOrigin::Import(import.clone());

    let name = import
        .identifier
        .as_ref()
        .map(|identifier| identifier.alias.as_ref().unwrap_or(&identifier.name))
        .unwrap_or_else(|| &import.import_path);

    Symbol::new(
        name.to_string(),
        import.range,
        Scope::Root,
        symbol_origin,
        SymbolData::None,
    )
}

pub(in crate::kotlin) fn definition_to_symbol(
    definition: &KotlinDefinitionInfo,
    scope: &Scope,
) -> Symbol {
    let symbol_origin = SymbolOrigin::Definition(definition.clone());

    Symbol::new(
        definition.name.clone(),
        definition.range,
        scope.clone(),
        symbol_origin,
        definition_type_to_symbol(&definition.definition_type),
    )
}

pub(in crate::kotlin) fn definition_type_to_symbol(
    definition_type: &KotlinDefinitionType,
) -> SymbolData {
    match definition_type {
        KotlinDefinitionType::Class => SymbolData::Class {
            super_types: vec![],
        },
        KotlinDefinitionType::DataClass => SymbolData::Class {
            super_types: vec![],
        },
        KotlinDefinitionType::ValueClass => SymbolData::Class {
            super_types: vec![],
        },
        KotlinDefinitionType::Interface => SymbolData::Class {
            super_types: vec![],
        },
        KotlinDefinitionType::Enum => SymbolData::Class {
            super_types: vec![],
        },
        KotlinDefinitionType::AnnotationClass => SymbolData::Class {
            super_types: vec![],
        },
        KotlinDefinitionType::CompanionObject => SymbolData::Class {
            super_types: vec![],
        },
        KotlinDefinitionType::Object => SymbolData::Class {
            super_types: vec![],
        },
        KotlinDefinitionType::Function => SymbolData::Function {
            extension_of: None,
            return_type: SymbolType::Unknown,
            initializer: None,
        },
        KotlinDefinitionType::Lambda => SymbolData::Function {
            extension_of: None,
            return_type: SymbolType::Unknown,
            initializer: None,
        },
        KotlinDefinitionType::Constructor => SymbolData::Function {
            extension_of: None,
            return_type: SymbolType::Unknown,
            initializer: None,
        },
        KotlinDefinitionType::Property => SymbolData::Property {
            property_type: SymbolType::Unknown,
            extension_of: None,
            initializer: None,
        },
        KotlinDefinitionType::EnumEntry => SymbolData::None,
    }
}
