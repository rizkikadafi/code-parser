use std::{collections::HashMap, sync::Arc};

use crate::kotlin::{
    fqn::kotlin_fqn_to_string,
    symbols_table::{
        scope::{ROOT_SCOPE, Scope},
        types::KotlinSymbol,
    },
    types::KotlinFqn,
};

#[derive(Debug, Default)]
struct KotlinSymbolScope {
    // The parent scope path to tracerse the stack of scopes.
    parent: Option<String>,
    // The path to the scope.
    path: String,
    // The symbols in this scope.
    symbols: HashMap<String, KotlinSymbol>,
}

impl KotlinSymbolScope {
    pub fn new(path: String, parent: Option<String>) -> Self {
        Self {
            parent,
            path,
            symbols: HashMap::new(),
        }
    }

    pub fn root() -> Self {
        Self {
            parent: None,
            path: ROOT_SCOPE.to_string(),
            symbols: HashMap::new(),
        }
    }
}

#[derive(Debug)]
pub struct KotlinSymbolTable {
    // Quick lookups: scope_path -> scope
    scopes: HashMap<String, KotlinSymbolScope>,
    // Quick lookups: fqn -> scope path
    fqn_to_scope_path: HashMap<KotlinFqn, String>,
}

impl Default for KotlinSymbolTable {
    fn default() -> Self {
        Self {
            scopes: HashMap::from([(ROOT_SCOPE.to_string(), KotlinSymbolScope::root())]),
            fqn_to_scope_path: HashMap::new(),
        }
    }
}

impl KotlinSymbolTable {
    // Symbols are accessible in their own scope and in the parent scope.
    pub fn add_symbol(&mut self, scope: &Scope, symbol: KotlinSymbol) {
        let (current_scope_path, parent_scope_path) = {
            let scope_ref = self.get_or_create_scope(scope);
            (scope_ref.path.clone(), scope_ref.parent.clone())
        };

        // Add to current scope
        self.scopes
            .get_mut(&current_scope_path)
            .unwrap()
            .symbols
            .insert(symbol.get_name(), symbol.clone());

        // Add to parent scope if it exists
        if let Some(parent_scope_path) = parent_scope_path {
            self.scopes
                .get_mut(&parent_scope_path)
                .unwrap()
                .symbols
                .insert(symbol.get_name(), symbol);
        }
    }

    pub fn find_symbol(&self, name: &str, scope: &Scope) -> Option<&KotlinSymbol> {
        // Get the starting scope path
        let mut current_scope_path = match scope {
            Scope::Root => ROOT_SCOPE.to_string(),
            Scope::Fqn(fqn) => self.fqn_to_scope_path.get(fqn)?.clone(),
        };

        // Traverse up the scope hierarchy
        loop {
            if let Some(symbols_scope) = self.scopes.get(&current_scope_path) {
                if symbols_scope.symbols.contains_key(name) {
                    return symbols_scope.symbols.get(name);
                }

                // Move to parent scope
                match &symbols_scope.parent {
                    Some(parent_path) => current_scope_path = parent_path.clone(),
                    None => return self.scopes.get(ROOT_SCOPE).unwrap().symbols.get(name), // Reached root scope
                }
            } else {
                return None;
            }
        }
    }

    fn get_or_create_scope(&mut self, scope: &Scope) -> &mut KotlinSymbolScope {
        let mut current_fqn = match scope {
            Scope::Root => return self.scopes.get_mut(ROOT_SCOPE).unwrap(),
            Scope::Fqn(fqn) => fqn.clone(),
        };

        // If the scope is already in the table, return it.
        if let Some(scope_path) = self.fqn_to_scope_path.get(&current_fqn) {
            return self.scopes.get_mut(scope_path).unwrap();
        }

        // If the scope is not in the table, create it and all its parents.
        loop {
            // If the scope is already in the table, break.
            if self.fqn_to_scope_path.contains_key(&current_fqn) {
                break;
            }

            let parent_fqn = get_parent_fqn(&current_fqn);
            let scope_path = kotlin_fqn_to_string(&current_fqn);

            let parent = match &parent_fqn {
                Some(fqn) => kotlin_fqn_to_string(fqn),
                None => ROOT_SCOPE.to_string(),
            };

            self.scopes.insert(
                scope_path.clone(),
                KotlinSymbolScope::new(scope_path.clone(), Some(parent)),
            );
            self.fqn_to_scope_path
                .insert(current_fqn.clone(), scope_path);

            // If the parent is the root, break.
            if parent_fqn.is_none() {
                break;
            }

            current_fqn = parent_fqn.unwrap();
        }

        // Return the scope.
        self.scopes
            .get_mut(&kotlin_fqn_to_string(&current_fqn))
            .unwrap()
    }
}

fn get_parent_fqn(fqn: &KotlinFqn) -> Option<KotlinFqn> {
    if fqn.len() <= 1 {
        return None;
    }

    let parent_parts = fqn[..fqn.len() - 1].iter().cloned().collect();
    Some(Arc::new(parent_parts))
}
