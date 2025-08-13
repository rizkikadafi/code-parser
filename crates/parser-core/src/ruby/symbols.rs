use crate::ruby::definitions::RubyDefinitionInfo;
use crate::ruby::types::RubyFqnPart;
use crate::utils::Range;
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

#[derive(Debug, Clone)]
pub enum SymbolValue {
    Definition(RubyDefinitionInfo),
    LocalVar(LocalVarInfo),
}

#[derive(Debug, Clone)]
pub struct LocalVarInfo {
    pub name: String,
    // Candidate types like "A::B"; empty when unknown
    pub candidate_types: SmallVec<[String; 2]>,
    pub range: Range,
}

/// A single lexical scope frame
#[derive(Debug, Default, Clone)]
pub struct ScopeFrame {
    pub symbols: FxHashMap<String, SymbolValue>,
    pub scope_path: SmallVec<[RubyFqnPart; 8]>,
}

impl ScopeFrame {
    pub fn new(scope_path: SmallVec<[RubyFqnPart; 8]>) -> Self {
        Self {
            symbols: FxHashMap::default(),
            scope_path,
        }
    }

    pub fn insert_definition(&mut self, def: RubyDefinitionInfo) {
        self.symbols.insert(def.name.clone(), SymbolValue::Definition(def));
    }

    pub fn insert_local(&mut self, name: String, info: LocalVarInfo) {
        self.symbols.insert(name, SymbolValue::LocalVar(info));
    }
}

/// A stack of lexical scopes
#[derive(Debug, Default, Clone)]
pub struct SymbolTable {
    frames: SmallVec<[ScopeFrame; 8]>,
}

impl SymbolTable {
    pub fn new() -> Self {
        Self { frames: SmallVec::new() }
    }

    pub fn push(&mut self, frame: ScopeFrame) {
        self.frames.push(frame);
    }

    pub fn pop(&mut self) {
        self.frames.pop();
    }

    pub fn current_scope_path(&self) -> SmallVec<[RubyFqnPart; 8]> {
        self.frames
            .last()
            .map(|f| f.scope_path.clone())
            .unwrap_or_default()
    }

    pub fn insert_definition(&mut self, def: RubyDefinitionInfo) {
        if let Some(frame) = self.frames.last_mut() {
            frame.insert_definition(def);
        }
    }

    pub fn insert_local(&mut self, name: String, info: LocalVarInfo) {
        if let Some(frame) = self.frames.last_mut() {
            frame.insert_local(name, info);
        }
    }

    /// Lookup a symbol name from innermost to outermost scope
    pub fn lookup(&self, name: &str) -> Option<&SymbolValue> {
        for frame in self.frames.iter().rev() {
            if let Some(v) = frame.symbols.get(name) {
                return Some(v);
            }
        }
        None
    }
}


