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
}

impl KotlinSymbolScope {
    pub fn new(parent: Option<Scope>) -> Self {
        Self {
            parent,
            symbols: HashMap::new(),
        }
    }

    pub fn root() -> Self {
        Self {
            parent: None,
            symbols: HashMap::new(),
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
        if let Some(parent_scope) = scope.parent() {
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

    fn ensure_scope_exists(&mut self, scope: &Scope) {
        let mut current_scope = scope.clone();

        loop {
            // If the scope is already in the table, break.
            if self.scopes.contains_key(&current_scope) {
                break;
            }

            let parent_scope = current_scope.parent();

            self.scopes.insert(
                current_scope.clone(),
                KotlinSymbolScope::new(parent_scope.clone()),
            );

            // If the parent is the root, break.
            if parent_scope.is_none() {
                break;
            }

            current_scope = parent_scope.unwrap();
        }
    }
}
