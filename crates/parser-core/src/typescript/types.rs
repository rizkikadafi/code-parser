use std::collections::HashMap;
use std::sync::Arc;

use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::Node;
use ast_grep_language::SupportLang;

use crate::fqn::FQNPart;
use crate::utils::Range;

pub type TypeScriptNodeFqnMap<'a> =
    HashMap<Range, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<FQNPart>>)>;
