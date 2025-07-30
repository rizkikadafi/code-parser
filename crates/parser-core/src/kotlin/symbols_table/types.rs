use std::{cell::RefCell, rc::Rc};

use crate::kotlin::types::{KotlinDefinitionInfo, KotlinImportedSymbolInfo};

#[derive(Clone, Debug)]
pub struct KotlinSymbolData {
    pub name: String,
    pub extension_type: Option<KotlinSymbolType>,
    pub resolved_type: KotlinSymbolType,
    pub super_types: Vec<KotlinSymbolType>,
}

impl KotlinSymbolData {
    pub fn base(name: String, resolved_type: KotlinSymbolType) -> Self {
        Self {
            name,
            extension_type: None,
            resolved_type,
            super_types: vec![],
        }
    }

    pub fn class(
        name: String,
        resolved_type: KotlinSymbolType,
        super_types: Vec<KotlinSymbolType>,
    ) -> Self {
        Self {
            name,
            extension_type: None,
            resolved_type,
            super_types,
        }
    }

    pub fn function(
        name: String,
        extension_type: Option<KotlinSymbolType>,
        resolved_type: KotlinSymbolType,
    ) -> Self {
        Self {
            name,
            extension_type,
            resolved_type,
            super_types: vec![],
        }
    }
}

#[derive(Clone, Debug)]
pub enum KotlinSymbolType {
    Definition(KotlinDefinitionInfo),
    Import(KotlinImportedSymbolInfo),
    Unresolved(String),
    Unit,
    Unknown,
}

#[derive(Clone, Debug)]
pub struct KotlinSymbol {
    pub data: Rc<RefCell<KotlinSymbolData>>,
}

impl KotlinSymbol {
    pub fn new(data: KotlinSymbolData) -> Self {
        Self {
            data: Rc::new(RefCell::new(data)),
        }
    }

    pub fn get_name(&self) -> String {
        self.data.borrow().name.clone()
    }

    pub fn update<F>(&self, modifier: F)
    where
        F: FnOnce(&mut KotlinSymbolData),
    {
        modifier(&mut self.data.borrow_mut());
    }

    pub fn read<F, T>(&self, reader: F) -> T
    where
        F: FnOnce(&KotlinSymbolData) -> T,
    {
        reader(&self.data.borrow())
    }
}

impl From<KotlinDefinitionInfo> for KotlinSymbol {
    fn from(definition: KotlinDefinitionInfo) -> Self {
        Self::new(KotlinSymbolData::base(
            definition.name.clone(),
            KotlinSymbolType::Definition(definition),
        ))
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

        Self::new(KotlinSymbolData::base(
            name,
            KotlinSymbolType::Import(import),
        ))
    }
}
