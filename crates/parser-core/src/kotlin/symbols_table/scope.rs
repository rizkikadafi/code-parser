use std::{fmt::Display, sync::Arc};

use crate::kotlin::{fqn::kotlin_fqn_to_string, types::KotlinFqn};

pub const ROOT_SCOPE: &str = "<root>";

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
#[derive(Default)]
pub enum Scope {
    #[default]
    Root,
    Fqn(KotlinFqn),
}


impl From<&KotlinFqn> for Scope {
    fn from(fqn: &KotlinFqn) -> Self {
        Scope::Fqn(fqn.clone())
    }
}

impl From<KotlinFqn> for Scope {
    fn from(fqn: KotlinFqn) -> Self {
        Scope::Fqn(fqn)
    }
}

impl From<Option<KotlinFqn>> for Scope {
    fn from(fqn: Option<KotlinFqn>) -> Self {
        match fqn {
            Some(fqn) => Scope::Fqn(fqn),
            None => Scope::Root,
        }
    }
}

impl Display for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Scope::Root => write!(f, "{ROOT_SCOPE}"),
            Scope::Fqn(fqn) => write!(f, "{}", kotlin_fqn_to_string(fqn)),
        }
    }
}

impl Scope {
    pub fn parent(&self) -> Option<Scope> {
        match self {
            Scope::Root => None,
            Scope::Fqn(fqn) => match get_parent_fqn(fqn) {
                Some(fqn) => Some(Scope::from(fqn)),
                None => Some(Scope::Root),
            },
        }
    }
}

fn get_parent_fqn(fqn: &KotlinFqn) -> Option<KotlinFqn> {
    if fqn.len() <= 1 {
        return None;
    }

    let parent_parts = fqn[..fqn.len() - 1].iter().cloned().collect();
    Some(Arc::new(parent_parts))
}
