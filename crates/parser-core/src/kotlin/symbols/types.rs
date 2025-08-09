use std::sync::atomic::{AtomicU64, Ordering};

use crate::{
    Range,
    kotlin::types::{KotlinDefinitionInfo, KotlinImportedSymbolInfo},
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(in crate::kotlin) enum Scope {
    Root,
    Block((usize, usize)),
}

impl Scope {
    pub fn byte_range(&self) -> (usize, usize) {
        match self {
            Scope::Block(range) => *range,
            Scope::Root => (0, usize::MAX),
        }
    }
}

static KOTLIN_SYMBOL_ID_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq, PartialOrd, Ord)]
pub(in crate::kotlin) struct SymbolId(pub u64);

impl Default for SymbolId {
    fn default() -> Self {
        Self::new()
    }
}

impl SymbolId {
    pub fn new() -> Self {
        Self(KOTLIN_SYMBOL_ID_COUNTER.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Clone, Debug)]
pub(in crate::kotlin) struct Symbol {
    pub id: SymbolId,
    pub name: String,
    pub range: Range,
    pub scope: Scope,
    pub origin: SymbolOrigin,
    pub data: SymbolData,
}

impl Symbol {
    pub fn new(
        name: String,
        range: Range,
        scope: Scope,
        origin: SymbolOrigin,
        data: SymbolData,
    ) -> Self {
        Self {
            id: SymbolId::new(),
            name,
            range,
            scope,
            origin,
            data,
        }
    }

    pub fn parameter(name: String, range: Range, scope: Scope, parameter_type: SymbolType) -> Self {
        Self::new(
            name,
            range,
            scope,
            SymbolOrigin::Other,
            SymbolData::Parameter { parameter_type },
        )
    }

    // TODO: Appears to be unused.
    pub fn unit() -> Self {
        Self::new(
            "Unit".to_string(),
            Range::empty(),
            Scope::Root,
            SymbolOrigin::Other,
            SymbolData::None,
        )
    }

    pub fn set_super_types(&mut self, new_super_types: Vec<SymbolType>) {
        if let SymbolData::Class {
            ref mut super_types,
        } = self.data
        {
            *super_types = new_super_types;
        }
    }

    pub fn set_extension_type(&mut self, new_extension_type: Option<SymbolType>) {
        if let SymbolData::Function {
            ref mut extension_of,
            ..
        } = self.data
        {
            *extension_of = new_extension_type;
        } else if let SymbolData::Property {
            ref mut extension_of,
            ..
        } = self.data
        {
            *extension_of = new_extension_type;
        }
    }

    pub fn set_initializer(&mut self, new_initializer: Option<SymbolType>) {
        if let SymbolData::Property {
            ref mut initializer,
            ..
        } = self.data
        {
            *initializer = new_initializer;
        } else if let SymbolData::Function {
            ref mut initializer,
            ..
        } = self.data
        {
            *initializer = new_initializer;
        }
    }

    pub fn set_property_type(&mut self, new_property_type: SymbolType) {
        if let SymbolData::Property {
            ref mut property_type,
            ..
        } = self.data
        {
            *property_type = new_property_type;
        }
    }

    pub fn set_return_type(&mut self, new_return_type: SymbolType) {
        if let SymbolData::Function {
            ref mut return_type,
            ..
        } = self.data
        {
            *return_type = new_return_type;
        }
    }

    pub fn set_resolved_type(&mut self, new_resolved_type: SymbolId) {
        if let SymbolData::Identifier {
            ref mut resolved_type,
            ..
        } = self.data
        {
            *resolved_type = Some(new_resolved_type);
        } else if let SymbolData::Index {
            ref mut resolved_type,
            ..
        } = self.data
        {
            *resolved_type = Some(new_resolved_type);
        } else if let SymbolData::Call {
            ref mut resolved_type,
            ..
        } = self.data
        {
            *resolved_type = Some(new_resolved_type);
        } else if let SymbolData::MemberAccess {
            ref mut resolved_type,
            ..
        } = self.data
        {
            *resolved_type = Some(new_resolved_type);
        } else if let SymbolData::MemberCall {
            ref mut resolved_type,
            ..
        } = self.data
        {
            *resolved_type = Some(new_resolved_type);
        }
    }

    pub fn is_expression(&self) -> bool {
        matches!(
            self.data,
            SymbolData::Call { .. }
                | SymbolData::MemberCall { .. }
                | SymbolData::Index { .. }
                | SymbolData::Identifier { .. }
                | SymbolData::MemberAccess { .. }
        )
    }
}

#[derive(Debug, Clone)]
pub(in crate::kotlin) enum SymbolOrigin {
    Import(KotlinImportedSymbolInfo),
    Definition(KotlinDefinitionInfo),
    Other,
}

impl SymbolOrigin {
    pub fn is_unknown(&self) -> bool {
        matches!(self, SymbolOrigin::Other)
    }
}

#[derive(Debug, Clone)]
pub(in crate::kotlin) enum SymbolData {
    Class {
        super_types: Vec<SymbolType>,
    },
    Function {
        extension_of: Option<SymbolType>,
        return_type: SymbolType,
        initializer: Option<SymbolType>, // ex: fun foo() = User(). The initializer will determine the return type.
    },
    Property {
        property_type: SymbolType,
        extension_of: Option<SymbolType>,
        initializer: Option<SymbolType>, // ex: val user = User(). The initializer will determine the property type.
    },
    Parameter {
        parameter_type: SymbolType,
    },
    Identifier {
        receiver: SymbolType,
        resolved_type: Option<SymbolId>,
    },
    Index {
        receiver: SymbolType,
        resolved_type: Option<SymbolId>,
    },
    Call {
        receiver: SymbolType,
        resolved_type: Option<SymbolId>,
    },
    MemberAccess {
        receiver: SymbolType,
        member: SymbolType,
        resolved_type: Option<SymbolId>,
    },
    MemberCall {
        receiver: SymbolType,
        member: SymbolType,
        resolved_type: Option<SymbolId>,
    },
    None,
}

#[derive(Clone, Debug)]
pub(in crate::kotlin) enum SymbolType {
    Symbol(SymbolId),
    Unresolved(String),
    Unknown,
    Unit,
}
