use std::fmt::Display;

use crate::kotlin::{fqn::kotlin_fqn_to_string, types::KotlinFqn};

pub const ROOT_SCOPE: &str = "<root>";

#[derive(Debug, Clone, Hash, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    Root,
    Fqn(KotlinFqn),
    Block((usize, usize)),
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
            Scope::Block(range) => write!(f, "<block:{}..{}>", range.0, range.1),
        }
    }
}

impl Scope {
    pub fn is_fqn(&self) -> bool {
        matches!(self, Scope::Fqn(_))
    }

    pub fn byte_range(&self) -> (usize, usize) {
        match self {
            Scope::Root => (0, usize::MAX),
            Scope::Block(range) => *range,
            Scope::Fqn(fqn) => {
                let last_fqn_part = fqn.last();

                if last_fqn_part.is_none() {
                    return (0, usize::MAX);
                }

                let last_fqn_part_range = last_fqn_part.unwrap().range;
                (
                    last_fqn_part_range.byte_offset.0,
                    last_fqn_part_range.byte_offset.1,
                )
            }
        }
    }
}
