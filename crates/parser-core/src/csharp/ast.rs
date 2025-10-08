use crate::csharp::types::CSharpFqn;

pub fn csharp_fqn_to_string(fqn: &CSharpFqn) -> String {
    fqn.iter()
        .map(|part| part.node_name.as_str())
        .collect::<Vec<_>>()
        .join(".")
}
