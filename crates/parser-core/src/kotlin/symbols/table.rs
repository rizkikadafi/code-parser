use std::collections::HashMap;

use crate::kotlin::symbols::types::{Scope, Symbol, SymbolData, SymbolId, SymbolType};

// Symbol scope
pub(in crate::kotlin) struct SymbolScope {
    parent: Option<Scope>,
    symbols: HashMap<String, Symbol>, // Ignore symbol redeclaration in the same scope for now.
    expression_symbols: Vec<Symbol>,
}

impl SymbolScope {
    pub fn root() -> Self {
        Self {
            parent: None,
            symbols: HashMap::new(),
            expression_symbols: Vec::new(),
        }
    }

    pub fn new(parent: Option<Scope>) -> Self {
        Self {
            parent,
            symbols: HashMap::new(),
            expression_symbols: Vec::new(),
        }
    }
}

// Symbol table
pub(in crate::kotlin) struct KotlinSymbolTable {
    // Scope -> Scope symbols
    scopes: HashMap<Scope, SymbolScope>,
    // Symbol id -> Symbol for quick lookups
    symbols: HashMap<SymbolId, Symbol>,
    // Scope -> symbol_id
    scope_associated_symbol: HashMap<Scope, SymbolId>,
    // symbol_id -> Scope (reverse mapping of association)
    symbol_associated_scope: HashMap<SymbolId, Scope>,
}

impl KotlinSymbolTable {
    pub fn new() -> Self {
        Self {
            scopes: HashMap::from([(Scope::Root, SymbolScope::root())]),
            symbols: HashMap::new(),
            scope_associated_symbol: HashMap::new(),
            symbol_associated_scope: HashMap::new(),
        }
    }

    // Adds a symbol to the symbol table.
    pub fn add_symbol(&mut self, symbol: Symbol) {
        // Ensure the scope exists
        if !self.scopes.contains_key(&symbol.scope) {
            self.scopes
                .insert(symbol.scope.clone(), SymbolScope::new(None));
        }
        self.scopes
            .get_mut(&symbol.scope)
            .unwrap()
            .symbols
            .insert(symbol.name.clone(), symbol.clone());

        // Index by id for quick access
        self.symbols.insert(symbol.id, symbol);
    }

    // Expression symbols are never going to be deep-looked up, so we can just treat them as their own thing.
    pub fn add_expression_symbol(&mut self, symbol: Symbol) {
        if !self.scopes.contains_key(&symbol.scope) {
            self.scopes
                .insert(symbol.scope.clone(), SymbolScope::new(None));
        }

        self.scopes
            .get_mut(&symbol.scope)
            .unwrap()
            .expression_symbols
            .push(symbol.clone());

        // Index by id for quick access
        self.symbols.insert(symbol.id, symbol);
    }

    // Lookup a symbol by name in the given scope.
    pub fn lookup(&self, scope: &Scope, name: &str) -> Option<&Symbol> {
        self.scopes.get(scope)?.symbols.get(name)
    }

    // Lookup a symbol by name in the given scope and all its parents, respecting extensions and super types.
    pub fn deep_lookup(&self, scope: &Scope, name: &str) -> Option<&Symbol> {
        let mut current: Option<Scope> = Some(scope.clone());

        while let Some(ref current_scope) = current {
            if let Some(found) = self.lookup(current_scope, name) {
                return Some(found);
            }

            if let Some(symbol_id) = self.get_scope_associated_symbol(current_scope)
                && let Some(symbol) = self.get_symbol(symbol_id) {
                    match &symbol.data {
                        SymbolData::Function { extension_of, .. }
                        | SymbolData::Property { extension_of, .. } => {
                            if extension_of.is_some() {
                                match extension_of.as_ref().unwrap() {
                                    SymbolType::Symbol(extension_of_symbol_id) => {
                                        if let Some(extension_of_scope) = self
                                            .get_associated_scope_of_symbol(*extension_of_symbol_id)
                                            && let Some(extension_of_symbol) =
                                                self.deep_lookup(&extension_of_scope, name)
                                            {
                                                return Some(extension_of_symbol);
                                            }
                                    }
                                    _ => continue,
                                }
                            }
                        }
                        SymbolData::Class { super_types, .. } => {
                            for super_type in super_types {
                                match super_type {
                                    SymbolType::Symbol(super_type_symbol_id) => {
                                        if let Some(super_type_scope) = self
                                            .get_associated_scope_of_symbol(*super_type_symbol_id)
                                            && let Some(super_type_symbol) =
                                                self.deep_lookup(&super_type_scope, name)
                                            {
                                                return Some(super_type_symbol);
                                            }
                                    }
                                    _ => continue,
                                }
                            }
                        }
                        _ => {}
                    }
                }

            current = self
                .scopes
                .get(current_scope)
                .and_then(|s| s.parent.clone());
        }

        None
    }

    // Get a symbol by its id.
    pub fn get_symbol(&self, symbol_id: SymbolId) -> Option<&Symbol> {
        self.symbols.get(&symbol_id)
    }

    pub fn get_symbol_mut(&mut self, symbol_id: SymbolId) -> Option<&mut Symbol> {
        self.symbols.get_mut(&symbol_id)
    }

    pub fn get_scope_associated_symbol(&self, scope: &Scope) -> Option<SymbolId> {
        self.scope_associated_symbol.get(scope).cloned()
    }

    pub fn get_closest_scope_associated_symbol(&self, scope: &Scope) -> Option<SymbolId> {
        let mut current_scope = self.get_parent_scope(scope);

        while let Some(scope) = current_scope {
            if self.scope_associated_symbol.contains_key(&scope) {
                return self.scope_associated_symbol.get(&scope).cloned();
            }

            current_scope = self.get_parent_scope(&scope);
        }

        None
    }

    // Create a new scope.
    pub fn create_scope(
        &mut self,
        start_byte: usize,
        end_byte: usize,
        parent_scope: Option<Scope>,
    ) -> Scope {
        let scope = Scope::Block((start_byte, end_byte));
        self.scopes
            .insert(scope.clone(), SymbolScope::new(parent_scope));

        scope
    }

    pub fn associate_symbol_to_scope(&mut self, symbol_id: SymbolId, scope: Scope) {
        self.symbol_associated_scope
            .insert(symbol_id, scope.clone());
        self.scope_associated_symbol.insert(scope, symbol_id);
    }

    // Get the deepest scope associated with a byte offset.
    pub fn get_scope(&self, offset: usize) -> Scope {
        self.scopes
            .iter()
            .filter(|(scope, _)| scope.byte_range().0 <= offset && scope.byte_range().1 >= offset)
            .min_by_key(|(scope, _)| scope.byte_range().1 - scope.byte_range().0)
            .map(|(scope, _)| scope.clone())
            .unwrap_or(Scope::Root)
    }

    pub fn get_parent_scope(&self, scope: &Scope) -> Option<Scope> {
        self.scopes.get(scope).and_then(|s| s.parent.clone())
    }

    pub fn get_associated_scope_of_symbol(&self, symbol_id: SymbolId) -> Option<Scope> {
        self.symbol_associated_scope.get(&symbol_id).cloned()
    }

    // Produce a human-readable dump of all scopes and symbols for debugging/tests
    pub fn dump(&self) -> String {
        let mut lines: Vec<String> = Vec::new();

        // Collect and sort scopes deterministically by range size then start
        let mut scopes: Vec<Scope> = self.scopes.keys().cloned().collect();
        scopes.sort_by_key(|s| match s {
            Scope::Root => (usize::MAX, 0usize),
            Scope::Block((start, end)) => (end - start, *start),
        });

        for scope in scopes {
            let header = match scope {
                Scope::Root => "Root".to_string(),
                Scope::Block((s, e)) => format!("Block({s},{e})"),
            };
            let assoc = self
                .scope_associated_symbol
                .get(&scope)
                .map(|id| format!(" assoc_symbol_id={}", id.0))
                .unwrap_or_default();
            lines.push(format!("Scope {header}{assoc}"));

            if let Some(sym_scope) = self.scopes.get(&scope) {
                lines.push("  - Symbols:".to_string());
                let mut names: Vec<_> = sym_scope.symbols.keys().cloned().collect();
                names.sort();
                for name in names {
                    if let Some(sym) = sym_scope.symbols.get(&name) {
                        lines.push(format!(
                            "  - {}: id={} data={:?}",
                            sym.name, sym.id.0, sym.data
                        ));
                    }
                }

                lines.push("  - Expression symbols:".to_string());
                for sym in sym_scope.expression_symbols.iter() {
                    lines.push(format!(
                        "  - {}: id={} data={:?}",
                        sym.name, sym.id.0, sym.data
                    ));
                }
            }
        }

        lines.join("\n")
    }
}
