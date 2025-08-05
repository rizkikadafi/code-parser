use std::collections::HashMap;

use crate::kotlin::{
    symbols_table::{
        scope::Scope,
        types::{KotlinSymbol, KotlinSymbolId, UNIT_SYMBOL, UNKNOWN_SYMBOL},
    },
    types::KotlinFqn,
};

#[derive(Debug, Default)]
struct KotlinSymbolScope {
    // The parent scope path to traverse the stack of scopes.
    parent: Option<Scope>,
    // The symbols in this scope (name -> symbol ID).
    symbols: HashMap<String, KotlinSymbolId>,
    // The byte range of this scope for range-based lookups.
    byte_range: Option<(usize, usize)>,
}

impl KotlinSymbolScope {
    pub fn new(parent: Option<Scope>, range: Option<(usize, usize)>) -> Self {
        Self {
            parent,
            symbols: HashMap::new(),
            byte_range: range,
        }
    }

    pub fn root() -> Self {
        Self {
            parent: None,
            symbols: HashMap::new(),
            byte_range: Some((0, usize::MAX)),
        }
    }
}

#[derive(Debug)]
pub struct KotlinSymbolTable {
    // Quick lookups: scope -> scope
    scopes: HashMap<Scope, KotlinSymbolScope>,
    // Symbol ID -> symbol
    symbols: HashMap<KotlinSymbolId, KotlinSymbol>,
    // FQN -> symbol ID for quick FQN lookups
    fqn_to_symbol_id: HashMap<KotlinFqn, KotlinSymbolId>,
}

impl Default for KotlinSymbolTable {
    fn default() -> Self {
        Self {
            scopes: HashMap::from([(Scope::Root, KotlinSymbolScope::root())]),
            symbols: HashMap::from([
                (UNKNOWN_SYMBOL.id, UNKNOWN_SYMBOL.clone()),
                (UNIT_SYMBOL.id, UNIT_SYMBOL.clone()),
            ]),
            fqn_to_symbol_id: HashMap::new(),
        }
    }
}

impl KotlinSymbolTable {
    pub fn new_unresolved(&mut self, name: String) -> KotlinSymbolId {
        let symbol = KotlinSymbol::unresolved(name);
        let symbol_id = symbol.id;

        self.symbols.insert(symbol_id, symbol);
        symbol_id
    }

    // Adds a Kotlin symbol to the symbol table. A symbol is visible in its declaring scope and in the parent scope.
    pub fn add_symbol(&mut self, scope: &Scope, symbol: KotlinSymbol) -> KotlinSymbolId {
        self.ensure_scope_exists(scope);

        let symbol_id = symbol.id;
        let symbol_name = symbol.name.clone();
        let symbol_fqn = symbol.fqn.clone();

        // Add to symbols table
        self.symbols.insert(symbol_id, symbol);

        // Add to current scope
        self.scopes
            .get_mut(scope)
            .unwrap()
            .symbols
            .insert(symbol_name.clone(), symbol_id);

        // Add to parent scope if it exists
        if let Some(parent_scope) = self.get_scope_parent(scope).cloned() {
            self.scopes
                .get_mut(&parent_scope)
                .unwrap()
                .symbols
                .insert(symbol_name, symbol_id);
        }

        // Add FQN mapping if available
        if let Some(fqn) = symbol_fqn {
            self.fqn_to_symbol_id.insert(fqn, symbol_id);
        }

        symbol_id
    }

    // Looks up a symbol in the symbol table.
    pub fn lookup(&self, name: &str, start_scope: &Scope) -> Option<&KotlinSymbol> {
        let mut current_scope = Some(start_scope);

        while let Some(scope) = current_scope {
            if let Some(scope_data) = self.scopes.get(scope) {
                if let Some(symbol_id) = scope_data.symbols.get(name) {
                    return self.symbols.get(symbol_id);
                }

                current_scope = scope_data.parent.as_ref();
            } else {
                break;
            }
        }

        None
    }

    pub fn lookup_mut(&mut self, name: &str, start_scope: &Scope) -> Option<&mut KotlinSymbol> {
        let mut current_scope = Some(start_scope);

        while let Some(scope) = current_scope {
            if let Some(scope_data) = self.scopes.get(scope) {
                if let Some(symbol_id) = scope_data.symbols.get(name) {
                    return self.symbols.get_mut(symbol_id);
                }

                current_scope = scope_data.parent.as_ref();
            } else {
                break;
            }
        }

        None
    }

    pub fn lookup_by_fqn(&self, fqn: &KotlinFqn) -> Option<&KotlinSymbol> {
        self.fqn_to_symbol_id
            .get(fqn)
            .and_then(|symbol_id| self.symbols.get(symbol_id))
    }

    pub fn lookup_strictly_in_scope(
        &self,
        name: &str,
        start_scope: &Scope,
    ) -> Option<&KotlinSymbol> {
        self.scopes.get(start_scope).and_then(|scope| {
            scope
                .symbols
                .get(name)
                .and_then(|symbol_id| self.symbols.get(symbol_id))
        })
    }

    pub fn get_symbol(&self, symbol_id: KotlinSymbolId) -> Option<&KotlinSymbol> {
        self.symbols.get(&symbol_id)
    }

    /// Find the innermost scope containing the given byte range
    pub fn find_scope_by_range(&self, start_byte: usize, end_byte: usize) -> Option<Scope> {
        self.scopes
            .iter()
            .filter_map(|(scope, scope_data)| {
                scope_data.byte_range.as_ref().and_then(|scope_range| {
                    if scope_range.0 <= start_byte && scope_range.1 >= end_byte {
                        Some((scope, scope_range))
                    } else {
                        None
                    }
                })
            })
            // Find the smallest (most specific) scope containing the range
            .min_by_key(|(_, scope_range)| scope_range.1 - scope_range.0)
            .map(|(scope, _)| scope.clone())
    }

    /// Get parent scope from symbol table (replaces scope.parent())
    pub fn get_scope_parent(&self, scope: &Scope) -> Option<&Scope> {
        
        self.scopes.get(scope)?.parent.as_ref()
    }

    /// Create a new block scope with proper parent relationship
    pub fn create_block_scope(&mut self, start_byte: usize, end_byte: usize) -> Scope {
        let parent_scope = self.find_scope_by_range(start_byte, end_byte);

        let block_scope = Scope::Block((start_byte, end_byte));

        self.scopes.insert(
            block_scope.clone(),
            KotlinSymbolScope::new(parent_scope, Some((start_byte, end_byte))),
        );

        block_scope
    }

    fn ensure_scope_exists(&mut self, scope: &Scope) {
        if self.scopes.contains_key(scope) {
            return;
        }

        match scope {
            Scope::Fqn(fqn) => {
                // Existing FQN scope logic - compute parent from FQN hierarchy
                let parent_scope = if fqn.len() <= 1 {
                    Some(Scope::Root)
                } else {
                    let parent_fqn = fqn[..fqn.len() - 1].iter().cloned().collect();
                    Some(Scope::Fqn(std::sync::Arc::new(parent_fqn)))
                };

                if let Some(parent) = &parent_scope {
                    self.ensure_scope_exists(parent);
                }

                self.scopes.insert(
                    scope.clone(),
                    KotlinSymbolScope::new(parent_scope, Some(scope.byte_range())),
                );
            }
            Scope::Block { .. } | Scope::Root => {}
        }
    }
}
