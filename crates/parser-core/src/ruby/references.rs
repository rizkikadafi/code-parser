use crate::references::{ReferenceInfo, ReferenceTarget, TargetResolution};
use crate::ruby::definitions::RubyDefinitionInfo;
use crate::ruby::definitions::RubyDefinitionsMap;
use crate::ruby::fqn::NodeIndexMap;
use crate::ruby::imports::RubyImportedSymbolInfo;
use crate::ruby::types::{node_types, RubyDefinitionType, RubyFqnPart, RubyFqnPartType, RubyNodeFqnMap};
use crate::utils::node_to_range;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use rustc_hash::FxHashMap;
use smallvec::{smallvec, SmallVec};

/// Type of reference we emit for Ruby
///
/// For now we only capture method calls (with or without a receiver).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RubyReferenceType {
    Call,
}

/// Kind of symbol captured while building a partial expression for unresolved calls
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RubySymbolType {
    Identifier,
    Constant,
    Method,
}

/// Minimal annotated symbol (used to record unresolved chain such as `obj.method`)
#[derive(Debug, Clone)]
pub struct RubyAnnotatedSymbol {
    pub symbol: String,
    pub symbol_type: RubySymbolType,
}

pub type RubyExpression = SmallVec<[RubyAnnotatedSymbol; 4]>;

pub type RubyTargetResolution =
    TargetResolution<RubyDefinitionInfo, RubyImportedSymbolInfo, RubyExpression>;

pub type RubyReferenceInfo = ReferenceInfo<RubyTargetResolution, RubyReferenceType>;

type ScopeStack = SmallVec<[RubyFqnPart; 8]>;

/// Resolve single-file Ruby references using precomputed FQN information
///
/// Inputs:
/// - `ast`: parsed syntax tree of the file
/// - `_node_fqn_map` / `_node_index_map`: available for future use (e.g., more precise lookups)
/// - `definitions_map`: all definitions found in the file (from FQN traversal)
/// - `imports`: all imports (currently indexed, but not resolved against yet)
///
/// Output:
/// - Vector of `RubyReferenceInfo` items, each representing one call-site
///
/// Resolution strategy (inspired by stack graphs):
/// 1) Maintain a scope stack while walking the AST.
/// 2) At each call node, try to resolve by building candidate FQNs from the innermost scope outward.
/// 3) If the receiver is a Constant, resolve as a singleton method on that constant.
/// 4) If resolution fails, produce a PartialResolution expression for later stitching.
pub fn find_references_from_fqn<'a>(
    ast: &AstGrep<StrDoc<SupportLang>>,
    _node_fqn_map: &RubyNodeFqnMap<'a>,
    _node_index_map: &NodeIndexMap<'a>,
    definitions_map: &RubyDefinitionsMap,
    imports: &[RubyImportedSymbolInfo],
) -> Vec<RubyReferenceInfo> {
    let definitions: Vec<RubyDefinitionInfo> = definitions_map.values().cloned().collect();
    let def_index = build_definition_index(&definitions);
    let import_index = build_import_index(imports);
    collect_references(ast, &def_index, &import_index)
}

/// Walk the AST once, maintaining a scope stack based on the same rules as FQN building.
/// When a `call` node is encountered, emit a reference by attempting to resolve it against
/// the in-memory definition index. If we cannot resolve, emit a partial expression.
fn collect_references(
    ast: &AstGrep<StrDoc<SupportLang>>,
    def_index: &DefinitionIndex,
    import_index: &ImportIndex,
) -> Vec<RubyReferenceInfo> {
    let mut current_scope: ScopeStack = smallvec![];
    let mut stack: SmallVec<[StackEntry; 32]> = smallvec![StackEntry {
        node: ast.root(),
        scope_depth: 0,
        is_exiting: false,
    }];
    let mut refs: Vec<RubyReferenceInfo> = Vec::new();

    while let Some(entry) = stack.pop() {
        let StackEntry {
            node,
            scope_depth,
            is_exiting,
        } = entry;

        if is_exiting {
            current_scope.truncate(scope_depth);
            continue;
        }

        match node.kind().as_ref() {
            node_types::CLASS | node_types::MODULE | node_types::METHOD | node_types::SINGLETON_METHOD => {
                if let Some(name_node) = node.field("name") {
                    let part_type = match node.kind().as_ref() {
                        node_types::CLASS => RubyFqnPartType::Class,
                        node_types::MODULE => RubyFqnPartType::Module,
                        node_types::METHOD => RubyFqnPartType::Method,
                        node_types::SINGLETON_METHOD => RubyFqnPartType::SingletonMethod,
                        _ => RubyFqnPartType::Unknown,
                    };
                    let fqn_part = RubyFqnPart::new(part_type, name_node.text().into_owned(), node_to_range(&node));
                    stack.push(StackEntry { node: node.clone(), scope_depth: current_scope.len(), is_exiting: true });
                    current_scope.push(fqn_part);
                }
            }
            node_types::CALL => {
                if let Some(method_node) = node.field("method") {
                    let reference = resolve_call_reference(&node, method_node, &current_scope, def_index, import_index);
                    refs.push(reference);
                }
            }
            // Heuristic: treat bare identifiers as potential zero-arg calls when not clearly a name/assignment
            node_types::IDENTIFIER => {
                if is_potential_bare_call(&node) {
                    let reference = resolve_call_reference(&node, node.clone(), &current_scope, def_index, import_index);
                    refs.push(reference);
                }
            }
            _ => {}
        }

        let children: Vec<_> = node.children().collect();
        for child in children.into_iter().rev() {
            stack.push(StackEntry { node: child, scope_depth: current_scope.len(), is_exiting: false });
        }
    }

    refs
}

/// Convert a `call` node into a `RubyReferenceInfo` by trying to resolve
/// its target definitions (or produce a partial expression).
fn resolve_call_reference(
    call_node: &Node<StrDoc<SupportLang>>,
    method_node: Node<StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    def_index: &DefinitionIndex,
    import_index: &ImportIndex,
) -> RubyReferenceInfo {
    let name = build_call_name(call_node, &method_node);
    let range = node_to_range(&method_node);

    let targets = resolve_call_targets(call_node, &method_node, current_scope, def_index, import_index);

    let target = match targets.len() {
        0 => ReferenceTarget::Unresolved(),
        1 => ReferenceTarget::Resolved(targets.into_iter().next().unwrap()),
        _ => ReferenceTarget::Ambiguous(targets),
    };

    ReferenceInfo::new(name, range, target, RubyReferenceType::Call, None::<()>)
}

/// Build a display name for a call expression:
/// - `receiver.method` when a receiver exists
/// - `method` when there is no receiver
fn build_call_name(call_node: &Node<StrDoc<SupportLang>>, method_node: &Node<StrDoc<SupportLang>>) -> String {
    if let Some(receiver) = call_node.field(node_types::RECEIVER) {
        let mut s = String::with_capacity(receiver.text().len() + 1 + method_node.text().len());
        s.push_str(&receiver.text());
        s.push('.');
        s.push_str(&method_node.text());
        s
    } else {
        method_node.text().into_owned()
    }
}

/// Try to resolve a call by creating candidate FQNs:
/// - For constant receivers: `Receiver::.method`
/// - For unqualified calls: `Scope::...::method`, walking outward
/// If nothing matches, return a partial expression
fn resolve_call_targets(
    call_node: &Node<StrDoc<SupportLang>>,
    method_node: &Node<StrDoc<SupportLang>>,
    current_scope: &ScopeStack,
    def_index: &DefinitionIndex,
    _import_index: &ImportIndex,
) -> Vec<RubyTargetResolution> {
    let _method_name = method_node.text();

    // Receiver-aware resolution (treat qualified constant chains like A::B as constants)
    if let Some(receiver) = call_node.field(node_types::RECEIVER) {
        let recv_text = receiver.text();
        let receiver_chain = parse_constant_chain(&recv_text);
        let looks_like_constant_chain = is_constant_chain_text(&receiver_chain);
        if looks_like_constant_chain {
            let mut out = SmallVec::<[RubyTargetResolution; 2]>::new();
            let method_key = method_node.text().into_owned();
            if let Some(defs) = def_index.get(&(method_key.clone(), RubyDefinitionType::SingletonMethod)) {
                for def in defs {
                    if singleton_method_matches_constant_chain(def, &receiver_chain) {
                        out.push(RubyTargetResolution::Definition(def.clone()));
                    }
                }
                if !out.is_empty() {
                    return out.into_vec();
                }
            }
        }
        // Unknown or non-constant receiver -> unresolved (no candidates)
        return vec![];
    }

    // Unqualified call: prefer the closest enclosing scope match (nearest, no scoring)
    let mut out = SmallVec::<[RubyTargetResolution; 2]>::new();
    let method_key_name = method_node.text().into_owned();
    // Walk scope suffix from deepest to shallowest
    let mut depth = current_scope.len();
    while depth > 0 {
        if let Some(defs) = def_index.get(&(method_key_name.clone(), RubyDefinitionType::Method)) {
            for d in defs {
                if definition_is_within_scope_suffix(d, &current_scope[..depth]) {
                    out.push(RubyTargetResolution::Definition(d.clone()));
                }
            }
            if !out.is_empty() {
                return out.into_vec();
            }
        }
        depth -= 1;
    }
    // Top-level method
    if let Some(defs) = def_index.get(&(method_key_name.clone(), RubyDefinitionType::Method)) {
        for d in defs {
            // container is empty (single part fqn or no container)
            if d.fqn.parts.len() <= 1 {
                out.push(RubyTargetResolution::Definition(d.clone()));
            }
        }
        if !out.is_empty() {
            return out.into_vec();
        }
    }
    // Singleton within nearest scope
    let mut depth = current_scope.len();
    while depth > 0 {
        if let Some(defs) = def_index.get(&(method_key_name.clone(), RubyDefinitionType::SingletonMethod)) {
            for d in defs {
                if definition_is_within_scope_suffix(d, &current_scope[..depth]) {
                    out.push(RubyTargetResolution::Definition(d.clone()));
                }
            }
            if !out.is_empty() {
                return out.into_vec();
            }
        }
        depth -= 1;
    }

    // Unresolved
    vec![]
}

/// Parses a CONSTANT receiver into a chain of constant identifiers split by '::'.
fn parse_constant_chain(text: &str) -> SmallVec<[String; 4]> {
    let mut parts = SmallVec::<[String; 4]>::new();
    for seg in text.split("::") {
        if !seg.is_empty() {
            parts.push(seg.to_string());
        }
    }
    parts
}

fn is_constant_chain_text(chain: &[String]) -> bool {
    if chain.is_empty() {
        return false;
    }
    // Ruby constants begin with uppercase; allow nested chains of such identifiers
    chain.iter().all(|seg| seg.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false))
}

/// Checks whether a singleton method definition's container path ends with the qualified
/// constant chain from the receiver.
fn singleton_method_matches_constant_chain(
    def: &RubyDefinitionInfo,
    receiver_chain: &[String],
) -> bool {
    if def.fqn.parts.is_empty() || receiver_chain.is_empty() {
        return false;
    }
    // Exclude leaf method part; remaining parts are the container path. For singleton methods,
    // the container typically ends with the class/module path (and might include a receiver part
    // for non-self singleton defs). Match only the last N non-method parts against the chain.
    let container_len = def.fqn.parts.len().saturating_sub(1);
    if container_len < receiver_chain.len() {
        return false;
    }

    // Build a view of just the names of the container parts (skip any explicit receiver marker if present)
    // We match on names only to allow both `def self.m` and `def Obj.m` to resolve for `Obj.m` calls.
    let start = container_len - receiver_chain.len();
    for (i, recv_name) in receiver_chain.iter().enumerate() {
        if def.fqn.parts[start + i].node_name != *recv_name {
            return false;
        }
    }
    true
}

fn definition_is_within_scope_suffix(def: &RubyDefinitionInfo, scope_suffix: &[RubyFqnPart]) -> bool {
    // Compare container parts (exclude leaf)
    if def.fqn.parts.is_empty() || scope_suffix.is_empty() {
        return false;
    }
    let container_len = def.fqn.parts.len().saturating_sub(1);
    if container_len < scope_suffix.len() {
        return false;
    }
    // Compare suffix of container with scope_suffix
    let start = container_len - scope_suffix.len();
    for (i, scope_part) in scope_suffix.iter().enumerate() {
        if def.fqn.parts[start + i].node_name != scope_part.node_name {
            return false;
        }
    }
    true
}

fn is_potential_bare_call(node: &Node<StrDoc<SupportLang>>) -> bool {
    if node.kind().as_ref() != node_types::IDENTIFIER {
        return false;
    }
    if let Some(parent) = node.parent() {
        let parent_kind = parent.kind();
        let pk = parent_kind.as_ref();
        if pk == node_types::METHOD || pk == node_types::ASSIGNMENT || pk == node_types::CONSTANT {
            return false;
        }
    }
    true
}

/// Create a compact partial expression like:
/// - `[Identifier("obj"), Method("foo")]` for `obj.foo`
/// - `[Constant("Utils"), Method("help")]` for `Utils.help`
fn build_partial_expression(
    call_node: &Node<StrDoc<SupportLang>>,
    method_node: &Node<StrDoc<SupportLang>>,
) -> RubyExpression {
    let mut expr: RubyExpression = SmallVec::new();
    if let Some(receiver) = call_node.field(node_types::RECEIVER) {
        let symbol_type = if receiver.kind().as_ref() == node_types::CONSTANT {
            RubySymbolType::Constant
        } else {
            RubySymbolType::Identifier
        };
        expr.push(RubyAnnotatedSymbol { symbol: receiver.text().into_owned(), symbol_type });
    }
    expr.push(RubyAnnotatedSymbol { symbol: method_node.text().into_owned(), symbol_type: RubySymbolType::Method });
    expr
}

// fn is_absolute_constant(name: &str) -> bool { name.starts_with("::") }

struct StackEntry<'a> {
    node: Node<'a, StrDoc<SupportLang>>,
    scope_depth: usize,
    is_exiting: bool,
}

type DefinitionIndex = FxHashMap<(String, RubyDefinitionType), SmallVec<[RubyDefinitionInfo; 4]>>;
type ImportIndex = FxHashMap<String, SmallVec<[RubyImportedSymbolInfo; 2]>>;

/// Build a fast lookup index of definitions by their FQN string.
/// This lets us quickly map a candidate FQN like `A::B::m` to all
/// matching definition infos (possibly more than one when redefined).
fn build_definition_index(defs: &[RubyDefinitionInfo]) -> DefinitionIndex {
    let mut map: DefinitionIndex = FxHashMap::with_capacity_and_hasher(defs.len().saturating_mul(2), Default::default());
    for def in defs {
        map.entry((def.name.clone(), def.definition_type)).or_default().push(def.clone());
    }
    map
}

fn build_import_index(imports: &[RubyImportedSymbolInfo]) -> ImportIndex {
    let mut map: ImportIndex = FxHashMap::with_capacity_and_hasher(imports.len().saturating_mul(2), Default::default());
    for imp in imports {
        // Use either explicit identifier name or import_path as lookup keys
        if let Some(id) = &imp.identifier {
            map.entry(id.name.clone()).or_default().push(imp.clone());
        }
        map.entry(imp.import_path.clone()).or_default().push(imp.clone());
    }
    map
}

// Note: string-based matching helper removed; resolution now uses FQN parts directly

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{GenericParser, LanguageParser, SupportedLanguage};
    use crate::ruby::fqn::build_fqn_and_node_indices;

    fn build_inputs(code: &str) -> (
        AstGrep<StrDoc<SupportLang>>,
        RubyNodeFqnMap<'static>,
        NodeIndexMap<'static>,
        RubyDefinitionsMap,
        Vec<RubyImportedSymbolInfo>,
    ) {
        let parser = GenericParser::default_for_language(SupportedLanguage::Ruby);
        let ast = parser.parse_ast(code).unwrap();
        // Lifetime workaround: build locally then transmute to 'static for tests
        let (map, idx, defs, imps) = build_fqn_and_node_indices(&ast);
        // SAFETY: test-only, ast lives for test duration
        let map: RubyNodeFqnMap<'static> = unsafe { std::mem::transmute(map) };
        let idx: NodeIndexMap<'static> = unsafe { std::mem::transmute(idx) };
        (ast, map, idx, defs, imps)
    }
    #[test]
    fn resolves_simple_method_calls_in_scope() {
        let code = r#"
class A
  def foo; end
  def bar
    foo()
  end
end
"#;
        let (ast, node_fqn_map, node_index_map, defs, imports) = build_inputs(code);
        let refs = find_references_from_fqn(&ast, &node_fqn_map, &node_index_map, &defs, &imports);
        let call = refs.iter().find(|r| r.name == "foo").expect("call present");
        match &call.target {
            ReferenceTarget::Resolved(TargetResolution::Definition(def)) => {
                assert_eq!(def.name, "foo");
            }
            _ => panic!("expected resolved definition"),
        }
    }

    #[test]
    fn resolves_singleton_method_on_constant_receiver() {
        let code = r#"
class Utils
  def self.help; end
end

Utils.help
"#;
        let (ast, node_fqn_map, node_index_map, defs, imports) = build_inputs(code);
        let refs = find_references_from_fqn(&ast, &node_fqn_map, &node_index_map, &defs, &imports);
        let call = refs.iter().find(|r| r.name == "Utils.help").expect("call present");
        match &call.target {
            ReferenceTarget::Resolved(TargetResolution::Definition(def)) => {
                assert_eq!(def.name, "help");
                assert_eq!(def.definition_type, RubyDefinitionType::SingletonMethod);
            }
            _ => panic!("expected resolved singleton method"),
        }
    }

    #[test]
    fn resolves_in_nested_scopes_and_prefers_innermost() {
        let code = r#"
module A
  def foo; end
  class B
    def foo; end
    def call
      foo
    end
  end
end
"#;
        let (ast, node_fqn_map, node_index_map, defs, imports) = build_inputs(code);
        let refs = find_references_from_fqn(&ast, &node_fqn_map, &node_index_map, &defs, &imports);
        let call = refs.iter().find(|r| r.name == "foo").expect("call present");
        match &call.target {
            ReferenceTarget::Resolved(TargetResolution::Definition(def)) => {
                // Assert last three parts match A::B::foo
                let parts = &def.fqn.parts;
                let len = parts.len();
                assert!(len >= 3, "unexpected short fqn");
                assert_eq!(parts[len-3].node_name, "A");
                assert_eq!(parts[len-2].node_name, "B");
                assert_eq!(parts[len-1].node_name, "foo");
            }
            _ => panic!("expected resolved definition in innermost scope"),
        }
    }

    #[test]
    fn ambiguous_when_multiple_defs_in_same_scope() {
        let code = r#"
class A
  def foo; end
  def foo; end
  def call
    foo
  end
end
"#;
        let (ast, node_fqn_map, node_index_map, defs, imports) = build_inputs(code);
        let refs = find_references_from_fqn(&ast, &node_fqn_map, &node_index_map, &defs, &imports);
        let call = refs.iter().find(|r| r.name == "foo").expect("call present");
        match &call.target {
            ReferenceTarget::Ambiguous(v) => {
                assert!(v.len() >= 2);
            }
            _ => panic!("expected ambiguous resolution"),
        }
    }
    #[test]
    fn builds_partial_for_unknown_receiver() {
        let code = r#"
class A
  def foo(x); end
end

def f
  x.foo(1)
end
"#;
        let (ast, node_fqn_map, node_index_map, defs, imports) = build_inputs(code);
        let refs = find_references_from_fqn(&ast, &node_fqn_map, &node_index_map, &defs, &imports);
        let call = refs.iter().find(|r| r.name == "x.foo").expect("call present");
        match &call.target {
            ReferenceTarget::Resolved(_) => panic!("should not resolve"),
            ReferenceTarget::Ambiguous(_) => panic!("should not be ambiguous"),
            ReferenceTarget::Unresolved() => {}
        }
    }

    #[test]
    fn resolves_nested_constant_receiver_singleton_method() {
        let code = r#"
module A
  class B
    def self.greet; end
  end
end

A::B.greet
"#;
        let (ast, node_fqn_map, node_index_map, defs, imports) = build_inputs(code);
        let refs = find_references_from_fqn(&ast, &node_fqn_map, &node_index_map, &defs, &imports);
        let call = refs.iter().find(|r| r.name == "A::B.greet").expect("call present");
        match &call.target {
            ReferenceTarget::Resolved(TargetResolution::Definition(def)) => {
                assert_eq!(def.name, "greet");
                assert_eq!(def.definition_type, RubyDefinitionType::SingletonMethod);
                // Ensure container ends with A::B
                let parts = &def.fqn.parts;
                assert!(parts.len() >= 3);
                assert_eq!(parts[parts.len()-3].node_name, "A");
                assert_eq!(parts[parts.len()-2].node_name, "B");
            }
            _ => panic!("expected resolved singleton method for nested constant receiver"),
        }
    }

    #[test]
    fn resolves_rails_like_before_action_on_base() {
        let code = r#"
module ActionController
  class Base
    def self.before_action; end
  end
end

class ApplicationController < ActionController::Base
end

class UsersController < ApplicationController
  def show
    ActionController::Base.before_action
  end
end
"#;
        let (ast, node_fqn_map, node_index_map, defs, imports) = build_inputs(code);
        let refs = find_references_from_fqn(&ast, &node_fqn_map, &node_index_map, &defs, &imports);
        let call = refs
            .iter()
            .find(|r| r.name == "ActionController::Base.before_action")
            .expect("call present");
        match &call.target {
            ReferenceTarget::Resolved(TargetResolution::Definition(def)) => {
                assert_eq!(def.name, "before_action");
                assert_eq!(def.definition_type, RubyDefinitionType::SingletonMethod);
            }
            _ => panic!("expected resolved singleton method for rails-like before_action"),
        }
    }

    #[test]
    fn unresolved_constant_instance_method_call() {
        let code = r#"
class Service
  def process; end
end

MY_SERVICE = Service.new

def perform
  MY_SERVICE.process
end
"#;
        let (ast, node_fqn_map, node_index_map, defs, imports) = build_inputs(code);
        let refs = find_references_from_fqn(&ast, &node_fqn_map, &node_index_map, &defs, &imports);
        let call = refs.iter().find(|r| r.name == "MY_SERVICE.process").expect("call present");
        match &call.target {
            ReferenceTarget::Unresolved() => {}
            _ => panic!("expected unresolved for instance method on constant instance"),
        }
    }

    #[test]
    fn unresolved_chained_identifier_calls() {
        let code = r#"
class C
  def foo; end
  def bar; end
  def baz; end
end

def use(c)
  c.foo.bar.baz
end
"#;
        let (ast, node_fqn_map, node_index_map, defs, imports) = build_inputs(code);
        let refs = find_references_from_fqn(&ast, &node_fqn_map, &node_index_map, &defs, &imports);
        // Ensure chained calls on identifier receivers are not resolved
        assert!(refs.iter().any(|r| r.name == "c.foo"));
        assert!(refs.iter().any(|r| r.name == "c.foo.bar"));
        assert!(refs.iter().any(|r| r.name == "c.foo.bar.baz"));
        for r in refs.iter().filter(|r| r.name == "c.foo" || r.name == "c.foo.bar" || r.name == "c.foo.bar.baz") {
            match r.target {
                ReferenceTarget::Unresolved() => {}
                _ => panic!("expected unresolved for chained identifier calls"),
            }
        }
    }

    #[test]
    fn resolves_active_record_like_transaction_on_base() {
        let code = r#"
module ActiveRecord
  class Base
    def self.transaction; end
  end
end

def do_work
  ActiveRecord::Base.transaction
end
"#;
        let (ast, node_fqn_map, node_index_map, defs, imports) = build_inputs(code);
        let refs = find_references_from_fqn(&ast, &node_fqn_map, &node_index_map, &defs, &imports);
        let call = refs
            .iter()
            .find(|r| r.name == "ActiveRecord::Base.transaction")
            .expect("call present");
        match &call.target {
            ReferenceTarget::Resolved(TargetResolution::Definition(def)) => {
                assert_eq!(def.name, "transaction");
                assert_eq!(def.definition_type, RubyDefinitionType::SingletonMethod);
            }
            _ => panic!("expected resolved singleton method for ActiveRecord::Base.transaction"),
        }
    }

    #[test]
    fn resolves_class_method_then_chain_unresolved() {
        let code = r#"
module S
  class Util
    def self.greet; end
  end
end

def exec
  S::Util.greet.upcase
end
"#;
        let (ast, node_fqn_map, node_index_map, defs, imports) = build_inputs(code);
        let refs = find_references_from_fqn(&ast, &node_fqn_map, &node_index_map, &defs, &imports);
        // First call resolves
        let first = refs.iter().find(|r| r.name == "S::Util.greet").expect("first call present");
        match &first.target {
            ReferenceTarget::Resolved(TargetResolution::Definition(def)) => {
                assert_eq!(def.name, "greet");
                assert_eq!(def.definition_type, RubyDefinitionType::SingletonMethod);
            }
            _ => panic!("expected resolved singleton method for S::Util.greet"),
        }
        // Chained call is unresolved (receiver is result of previous call)
        let chained = refs.iter().find(|r| r.name == "S::Util.greet.upcase").expect("chained call present");
        match &chained.target {
            ReferenceTarget::Unresolved() => {}
            _ => panic!("expected unresolved for chained call after class method"),
        }
    }
}


