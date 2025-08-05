use std::sync::{
    LazyLock,
    atomic::{AtomicU64, Ordering},
};

use crate::kotlin::types::{KotlinDefinitionInfo, KotlinFqn, KotlinImportedSymbolInfo};

static KOTLIN_SYMBOL_ID_COUNTER: AtomicU64 = AtomicU64::new(1);

pub static UNIT_SYMBOL: LazyLock<KotlinSymbol> = LazyLock::new(KotlinSymbol::unit);
pub static UNKNOWN_SYMBOL: LazyLock<KotlinSymbol> = LazyLock::new(KotlinSymbol::unknown);

#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq, PartialOrd, Ord)]
pub struct KotlinSymbolId(pub u64);

impl Default for KotlinSymbolId {
    fn default() -> Self {
        Self::new()
    }
}

impl KotlinSymbolId {
    pub fn new() -> Self {
        Self(KOTLIN_SYMBOL_ID_COUNTER.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Clone, Debug)]
pub struct KotlinSymbol {
    pub id: KotlinSymbolId,
    pub name: String,
    pub fqn: Option<KotlinFqn>,
    pub origin: KotlinSymbolOrigin,
    pub data: KotlinSymbolData,
}

#[derive(Debug, Clone)]
pub enum KotlinSymbolOrigin {
    Import {
        import_info: KotlinImportedSymbolInfo,
    },
    Definition {
        definition_info: KotlinDefinitionInfo,
    },
    Unknown,
}

impl KotlinSymbolOrigin {
    pub fn is_unknown(&self) -> bool {
        matches!(self, KotlinSymbolOrigin::Unknown)
    }

    pub fn is_import(&self) -> bool {
        matches!(self, KotlinSymbolOrigin::Import { .. })
    }
}

#[derive(Debug, Clone)]
pub enum KotlinSymbolData {
    Class {
        super_types: Vec<KotlinSymbolId>,
    },
    Function {
        extension_of: Option<KotlinSymbolId>,
        return_type: KotlinSymbolId,
    },
    Property {
        type_ref: KotlinSymbolId,
        extension_of: Option<KotlinSymbolId>,
    },
    Parameter {
        type_ref: KotlinSymbolId,
    },
    EnumEntry,
    Import,
    Unit,
    Unknown,
}

impl KotlinSymbolData {
    pub fn is_parameter(&self) -> bool {
        matches!(self, KotlinSymbolData::Parameter { .. })
    }

    pub fn is_property(&self) -> bool {
        matches!(self, KotlinSymbolData::Property { .. })
    }
}

impl KotlinSymbol {
    pub fn new(
        name: String,
        fqn: Option<KotlinFqn>,
        origin: KotlinSymbolOrigin,
        data: KotlinSymbolData,
    ) -> Self {
        Self {
            id: KotlinSymbolId::new(),
            name,
            fqn,
            origin,
            data,
        }
    }

    pub fn unit() -> Self {
        Self::new(
            "Unit".to_string(),
            None,
            KotlinSymbolOrigin::Unknown,
            KotlinSymbolData::Unit,
        )
    }

    pub fn unknown() -> Self {
        Self::new(
            "".to_string(),
            None,
            KotlinSymbolOrigin::Unknown,
            KotlinSymbolData::Unknown,
        )
    }

    pub fn unresolved(name: String) -> Self {
        Self::new(
            name,
            None,
            KotlinSymbolOrigin::Unknown,
            KotlinSymbolData::Unknown,
        )
    }

    pub fn parameter(name: String, type_ref: KotlinSymbolId) -> Self {
        Self::new(
            name,
            None,
            KotlinSymbolOrigin::Unknown,
            KotlinSymbolData::Parameter { type_ref },
        )
    }

    pub fn local_property(
        name: String,
        type_ref: KotlinSymbolId,
        extension_of: Option<KotlinSymbolId>,
    ) -> Self {
        Self::new(
            name,
            None,
            KotlinSymbolOrigin::Unknown,
            KotlinSymbolData::Property {
                type_ref,
                extension_of,
            },
        )
    }

    pub fn add_super_types(&mut self, new_super_types: Vec<KotlinSymbolId>) {
        if let KotlinSymbolData::Class { super_types } = &mut self.data {
            super_types.extend(new_super_types);
        }
    }

    pub fn add_return_type(&mut self, new_return_type: KotlinSymbolId) {
        if let KotlinSymbolData::Function { return_type, .. } = &mut self.data {
            *return_type = new_return_type;
        }
    }

    pub fn add_extension_of(&mut self, new_extension_of: KotlinSymbolId) {
        match &mut self.data {
            KotlinSymbolData::Function { extension_of, .. } => {
                *extension_of = Some(new_extension_of);
            }
            KotlinSymbolData::Property { extension_of, .. } => {
                *extension_of = Some(new_extension_of);
            }
            _ => {} // Do nothing for other types
        }
    }

    pub fn add_type_ref(&mut self, new_type_ref: KotlinSymbolId) {
        if let KotlinSymbolData::Property { type_ref, .. } = &mut self.data {
            *type_ref = new_type_ref;
        } else if let KotlinSymbolData::Parameter { type_ref } = &mut self.data {
            *type_ref = new_type_ref;
        }
    }
}

impl From<KotlinDefinitionInfo> for KotlinSymbol {
    fn from(definition: KotlinDefinitionInfo) -> Self {
        use crate::kotlin::types::KotlinDefinitionType;

        let symbol_data = match definition.definition_type {
            KotlinDefinitionType::Class
            | KotlinDefinitionType::DataClass
            | KotlinDefinitionType::ValueClass
            | KotlinDefinitionType::Interface
            | KotlinDefinitionType::Enum
            | KotlinDefinitionType::AnnotationClass
            | KotlinDefinitionType::CompanionObject
            | KotlinDefinitionType::Object => KotlinSymbolData::Class {
                super_types: Vec::new(),
            },
            KotlinDefinitionType::Function
            | KotlinDefinitionType::Constructor
            | KotlinDefinitionType::Lambda => KotlinSymbolData::Function {
                extension_of: None,
                return_type: UNKNOWN_SYMBOL.id,
            },
            KotlinDefinitionType::Property => KotlinSymbolData::Property {
                type_ref: UNKNOWN_SYMBOL.id,
                extension_of: None,
            },
            KotlinDefinitionType::EnumEntry => KotlinSymbolData::EnumEntry,
        };

        Self::new(
            definition.name.clone(),
            Some(definition.fqn.clone()),
            KotlinSymbolOrigin::Definition {
                definition_info: definition,
            },
            symbol_data,
        )
    }
}

impl From<KotlinImportedSymbolInfo> for KotlinSymbol {
    fn from(import: KotlinImportedSymbolInfo) -> Self {
        let mut name = import.import_path.clone();

        if let Some(import_identifier) = import.identifier.clone() {
            if let Some(alias) = import_identifier.alias {
                name = alias;
            } else {
                name = import_identifier
                    .name
                    .split(".")
                    .last()
                    .unwrap()
                    .to_string();
            }
        }

        Self::new(
            name,
            None,
            KotlinSymbolOrigin::Import {
                import_info: import,
            },
            KotlinSymbolData::Import,
        )
    }
}
