use crate::kotlin::types::KotlinFqn;

pub const ROOT_SCOPE: &str = "<root>";

#[derive(Debug, Clone)]
pub enum Scope {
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
