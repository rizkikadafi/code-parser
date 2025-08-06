use crate::{
    csharp::types::{CSharpDefinitions, CSharpFqn, CSharpFqnPartType},
    definitions::DefinitionInfo,
};

pub type CSharpDefinitionInfo = DefinitionInfo<CSharpDefinitionType, CSharpFqn>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CSharpDefinitionType {
    Class,
    InstanceMethod,
    StaticMethod,
    ExtensionMethod,
    Property,
    Constructor,
    Finalizer,
    Interface,
    Enum,
    Struct,
    Record,
    Delegate,
    Lambda,
    Operator,
    Field,
    AnonymousType,
    Indexer,
    Event,
}

impl CSharpDefinitionType {
    pub fn from_fqn_part_type(part_type: &CSharpFqnPartType) -> Option<Self> {
        match part_type {
            CSharpFqnPartType::Class => Some(Self::Class),
            CSharpFqnPartType::InstanceMethod => Some(Self::InstanceMethod),
            CSharpFqnPartType::StaticMethod => Some(Self::StaticMethod),
            CSharpFqnPartType::ExtensionMethod => Some(Self::ExtensionMethod),
            CSharpFqnPartType::Property => Some(Self::Property),
            CSharpFqnPartType::Constructor => Some(Self::Constructor),
            CSharpFqnPartType::Finalizer => Some(Self::Finalizer),
            CSharpFqnPartType::Interface => Some(Self::Interface),
            CSharpFqnPartType::Enum => Some(Self::Enum),
            CSharpFqnPartType::Struct => Some(Self::Struct),
            CSharpFqnPartType::Record => Some(Self::Record),
            CSharpFqnPartType::Delegate => Some(Self::Delegate),
            CSharpFqnPartType::Lambda => Some(Self::Lambda),
            CSharpFqnPartType::Operator => Some(Self::Operator),
            CSharpFqnPartType::Field => Some(Self::Field),
            CSharpFqnPartType::AnonymousType => Some(Self::AnonymousType),
            CSharpFqnPartType::Indexer => Some(Self::Indexer),
            CSharpFqnPartType::Event => Some(Self::Event),
            CSharpFqnPartType::Namespace => None,
        }
    }
}

pub fn find_definitions(fqn_definitions: &CSharpDefinitions) -> Vec<CSharpDefinitionInfo> {
    let mut definitions = Vec::new();

    for fqn in fqn_definitions.iter() {
        if let Some(last_fqn_part) = fqn.last() {
            if let Some(definition_type) =
                CSharpDefinitionType::from_fqn_part_type(&last_fqn_part.node_type)
            {
                definitions.push(CSharpDefinitionInfo::new(
                    definition_type,
                    last_fqn_part.node_name.clone(),
                    fqn.clone(),
                    last_fqn_part.range,
                ));
            }
        }
    }
    definitions
}
