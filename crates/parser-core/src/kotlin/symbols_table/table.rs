use std::collections::HashMap;

use crate::kotlin::symbols_table::{scope::Scope, types::KotlinSymbol};

#[derive(Debug, Default)]
struct KotlinSymbolScope {
    // The parent scope path to tracerse the stack of scopes.
    parent: Option<Scope>,
    // The symbols in this scope.
    symbols: HashMap<String, KotlinSymbol>,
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
}

impl Default for KotlinSymbolTable {
    fn default() -> Self {
        Self {
            scopes: HashMap::from([(Scope::Root, KotlinSymbolScope::root())]),
        }
    }
}

impl KotlinSymbolTable {
    // Adds a Kotlin symbol to the symbol table. A symbol is visible in its declaring scope and in the parent scope.
    pub fn add_symbol(&mut self, scope: &Scope, symbol: KotlinSymbol) {
        self.ensure_scope_exists(scope);

        let symbol_name = symbol.get_name();

        // Add to current scope
        self.scopes
            .get_mut(scope)
            .unwrap()
            .symbols
            .insert(symbol_name.clone(), symbol.clone());

        // Add to parent scope if it exists
        if let Some(scope) = scope.parent() {
            self.scopes
                .get_mut(&scope)
                .unwrap()
                .symbols
                .insert(symbol_name, symbol);
        }
    }

    // Looks up a symbol in the symbol table.
    pub fn lookup(&self, name: &str, start_scope: &Scope) -> Option<&KotlinSymbol> {
        let mut current_scope = Some(start_scope.clone());

        while let Some(scope) = current_scope {
            if let Some(scope_data) = self.scopes.get(&scope) {
                if let Some(symbol) = scope_data.symbols.get(name) {
                    return Some(symbol);
                }

                current_scope = scope_data.parent.clone();
            } else {
                break;
            }
        }

        None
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
