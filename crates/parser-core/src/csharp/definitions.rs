use crate::{
    csharp::{
        csharp_ast::CSharpMatchKind,
        fqn::{CSharpFqn, CSharpNodeFqnMap},
    },
    definitions::DefinitionInfo,
    rules::{MatchWithNodes, MetaVarNode},
    Position, Range,
};
use once_cell::sync::Lazy;
use rustc_hash::FxHashMap;

/// Type-safe constants for capture variable names used in CSharp rule definitions
pub mod meta_vars {
    pub const NAMESPACE_IDENTIFIER: &str = "NAMESPACE_IDENTIFIER";
    pub const INTERFACE_IDENTIFIER: &str = "INTERFACE_IDENTIFIER";
    pub const CLASS_IDENTIFIER: &str = "CLASS_IDENTIFIER";
    pub const RECORD_IDENTIFIER: &str = "RECORD_IDENTIFIER";
    pub const STRUCT_IDENTIFIER: &str = "STRUCT_IDENTIFIER";
    pub const ENUM_IDENTIFIER: &str = "ENUM_IDENTIFIER";
    pub const DELEGATE_IDENTIFIER: &str = "DELEGATE_IDENTIFIER";
    pub const PROPERTY_IDENTIFIER: &str = "PROPERTY_IDENTIFIER";
    pub const INSTANCE_METHOD_IDENTIFIER: &str = "INSTANCE_METHOD_IDENTIFIER";
    pub const STATIC_METHOD_IDENTIFIER: &str = "STATIC_METHOD_IDENTIFIER";
    pub const CONSTRUCTOR: &str = "CONSTRUCTOR";
    pub const FINALIZER: &str = "FINALIZER";
    pub const LAMBDA_LOCAL_NAME: &str = "LAMBDA_LOCAL_NAME";
}

/// Configuration for extracting different types of definitions
#[derive(Debug)]
struct DefinitionExtractor {
    definition_type: CSharpDefinitionType,
    extractor: fn(&FxHashMap<String, MetaVarNode>) -> Option<&MetaVarNode>,
    meta_vars: Vec<&'static str>, // Not used for now, will be used to capture additional properties like access modifiers, etc.
}

pub type CSharpDefinitionInfo = DefinitionInfo<CSharpDefinitionType, CSharpFqn>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CSharpDefinitionType {
    Namespace,
    Class,
    InstanceMethod,
    StaticMethod,
    Property,
    Constructor,
    Finalizer,
    Interface,
    Enum,
    Struct,
    Record,
    Delegate,
    Lambda,
}

pub fn find_definitions(
    matches: &[MatchWithNodes],
    fqn_map: &CSharpNodeFqnMap,
) -> Vec<CSharpDefinitionInfo> {
    let mut definitions = Vec::new();

    for match_item in matches {
        if CSharpMatchKind::from_rule_id(&match_item.match_info.rule_id)
            != CSharpMatchKind::Definition
        {
            continue;
        }

        if let Some(def_info) = extract_definition_info(match_item, fqn_map) {
            definitions.push(def_info);
        }
    }

    definitions
}

fn find_fqn_for_definition<'a>(
    meta_var_node: &MetaVarNode,
    kotlin_node_fqn_map: &'a CSharpNodeFqnMap,
) -> Option<&'a CSharpFqn> {
    let range = Range::new(
        Position::new(meta_var_node.range.0, meta_var_node.range.1),
        Position::new(meta_var_node.range.2, meta_var_node.range.3),
        meta_var_node.byte_offset,
    );

    kotlin_node_fqn_map.get(&range).map(|(_, fqn)| fqn)
}

fn extract_definition_info(
    match_item: &MatchWithNodes,
    fqn_map: &CSharpNodeFqnMap,
) -> Option<CSharpDefinitionInfo> {
    let meta_var_map = &match_item.match_info.meta_var_map;

    // Try each extractor until we find one that matches
    for extractor in &*DEFINITION_EXTRACTORS {
        if let Some(meta_var_node) = (extractor.extractor)(meta_var_map) {
            // Capture all variables for this definition type
            let mut captured_meta_var = FxHashMap::default();

            // Capture the primary meta_vars for this extractor
            for meta_var in &extractor.meta_vars {
                if let Some(meta_var_node) = meta_var_map.get(*meta_var) {
                    captured_meta_var.insert(meta_var.to_string(), meta_var_node.text.clone());
                }
            }

            // Capture any additional meta_vars that might be present
            for (key, meta_var_node) in meta_var_map {
                if !captured_meta_var.contains_key(key) {
                    captured_meta_var.insert(key.clone(), meta_var_node.text.clone());
                }
            }

            // Try to find FQN for this definition
            let fqn = find_fqn_for_definition(meta_var_node, fqn_map);

            return Some(CSharpDefinitionInfo::new(
                extractor.definition_type,
                meta_var_node.text.clone(),
                fqn.cloned(), // all of these can probably avoid cloning if we change all our types to be references
                match_item.match_info.clone(),
            ));
        }
    }

    None
}

static DEFINITION_EXTRACTORS: Lazy<Vec<DefinitionExtractor>> = Lazy::new(|| {
    vec![
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Namespace,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::NAMESPACE_IDENTIFIER),
            meta_vars: vec![meta_vars::NAMESPACE_IDENTIFIER],
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Class,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::CLASS_IDENTIFIER),
            meta_vars: vec![meta_vars::CLASS_IDENTIFIER],
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Interface,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::INTERFACE_IDENTIFIER),
            meta_vars: vec![meta_vars::INTERFACE_IDENTIFIER],
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Record,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::RECORD_IDENTIFIER),
            meta_vars: vec![meta_vars::RECORD_IDENTIFIER],
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Struct,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::STRUCT_IDENTIFIER),
            meta_vars: vec![meta_vars::STRUCT_IDENTIFIER],
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Enum,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::ENUM_IDENTIFIER),
            meta_vars: vec![meta_vars::ENUM_IDENTIFIER],
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Property,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::PROPERTY_IDENTIFIER),
            meta_vars: vec![meta_vars::PROPERTY_IDENTIFIER],
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::InstanceMethod,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::INSTANCE_METHOD_IDENTIFIER),
            meta_vars: vec![meta_vars::INSTANCE_METHOD_IDENTIFIER],
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::StaticMethod,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::STATIC_METHOD_IDENTIFIER),
            meta_vars: vec![meta_vars::STATIC_METHOD_IDENTIFIER],
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Constructor,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::CONSTRUCTOR),
            meta_vars: vec![meta_vars::CONSTRUCTOR],
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Finalizer,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::FINALIZER),
            meta_vars: vec![meta_vars::FINALIZER],
        },
        DefinitionExtractor {
            definition_type: CSharpDefinitionType::Lambda,
            extractor: |meta_var_map| meta_var_map.get(meta_vars::LAMBDA_LOCAL_NAME),
            meta_vars: vec![meta_vars::LAMBDA_LOCAL_NAME],
        },
    ]
});
