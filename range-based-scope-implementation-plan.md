# Range-Based Scope Lookup Implementation Plan

## Overview
Implement range-based scope lookup with lexical scopes (if statements, try-catch blocks, loops, etc.) while maintaining the existing FQN-based scope hierarchy.

## Current State Analysis
- Scopes are currently FQN-based (classes, functions)
- Only named definitions create scopes
- Lexical scopes (if, try, for, while, etc.) are not tracked
- Symbol lookup uses hierarchical scope traversal via `scope.parent()`

## Design Goals
- **Scope-first lookup**: Find scope by byte range, then backtrack through hierarchy
- **Support lexical scopes**: if/else, try/catch, loops, lambda bodies
- **Maintain existing functionality**: Don't break current FQN-based scopes
- **Proper nesting**: Any scope can be parent of any other scope

## Implementation Steps

### Step 1: Extend Scope Enum
**File:** `crates/parser-core/src/kotlin/symbols_table/scope.rs`

Add Block variant to Scope enum:
```rust
#[derive(Debug, Clone, Hash, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    Root,
    Fqn(KotlinFqn),
    Block { 
        range: Range,
    },
}
```

**Remove** the existing `parent()` method entirely since Block scopes can't compute their parent.

### Step 2: Update Symbol Scope Structure
**File:** `crates/parser-core/src/kotlin/symbols_table/table.rs`

Modify `KotlinSymbolScope` to track ranges:
```rust
#[derive(Debug, Default)]
struct KotlinSymbolScope {
    parent: Option<Scope>,           // Existing
    symbols: HashMap<String, KotlinSymbolId>, // Existing
    byte_range: Option<Range>,       // NEW: for range-based lookup
}
```

Add constructor for range-aware scopes:
```rust
impl KotlinSymbolScope {
    pub fn new_with_range(parent: Option<Scope>, range: Option<Range>) -> Self {
        Self {
            parent,
            symbols: HashMap::new(),
            byte_range: range,
        }
    }
}
```

### Step 3: Add Range-Based Methods to Symbol Table
**File:** `crates/parser-core/src/kotlin/symbols_table/table.rs`

Add these methods to `KotlinSymbolTable`:

1. **`find_scope_by_range`**: Find innermost scope containing a range
2. **`get_scope_parent`**: Replace `scope.parent()` calls
3. **`create_block_scope`**: Create lexical scopes with proper parent relationships
4. **`lookup_symbols_by_range`**: Main API for range-based symbol lookup

### Step 4: Update Existing Parent Calls
**Files:** 
- `crates/parser-core/src/kotlin/symbols_table/table.rs` (lines ~85, ~170)
- `crates/parser-core/src/kotlin/references.rs` (line ~386)

Replace all `scope.parent()` calls with `self.get_scope_parent(scope)`.

### Step 5: Update ensure_scope_exists Method
**File:** `crates/parser-core/src/kotlin/symbols_table/table.rs`

Modify to handle Block scopes and use new constructor for range awareness.

### Step 6: Add Lexical Scope Processing
**File:** `crates/parser-core/src/kotlin/symbols.rs` (or new module)

Add function to traverse AST and create block scopes for:
- `if_expression`, `when_expression`, `try_expression`
- `for_statement`, `while_statement`, `do_while_statement`
- `lambda_literal`, `anonymous_function`

### Step 7: Update Symbol Processing
**File:** `crates/parser-core/src/kotlin/symbols.rs`

Modify symbol addition to populate scope ranges where available.

### Step 8: Integration Points
**File:** `crates/parser-core/src/kotlin/analyzer.rs`

Integrate lexical scope processing into the main analysis flow:
1. Process definitions (existing)
2. Process lexical scopes (new)

### Step 9: Update Tests
**Files:** Test files in `crates/parser-core/src/kotlin/`

Add tests for:
- Block scope creation
- Nested block hierarchies
- Range-based lookups
- Symbol resolution across lexical boundaries

## Key Design Decisions

### 1. Centralized Parent Logic
Move parent relationship logic from `Scope` enum to `KotlinSymbolTable` because:
- Block scopes can't compute their parent (stored in symbol table)
- Maintains single source of truth
- More maintainable long-term

### 2. Range Storage Strategy
Store ranges in both places:
- `Scope::Block { range }`: For scope identification/hashing
- `KotlinSymbolScope.byte_range`: For lookup optimization

### 3. Scope Creation Strategy
- **FQN scopes**: Created during definition processing (existing)
- **Block scopes**: Created during dedicated lexical scope pass (new)
- **Hierarchy**: Established during creation using current context

## Example Scope Hierarchy

```kotlin
fun myFunction() {           // Scope::Fqn(["myFunction"])
    if (condition) {         // Scope::Block { range: [10..50] }
        try {                // Scope::Block { range: [20..45] }  
            val x = 1        // symbol "x" in try block scope
        } catch (e: Ex) {    // Scope::Block { range: [35..44] }
            val y = 2        // symbol "y" in catch block scope  
        }
    }
}
```

**Lookup Flow:**
1. `find_scope_by_range([22..23])` → finds try-block scope
2. `lookup("x", try_scope)` → searches try → if → myFunction → root
3. Returns symbol "x" from try scope

## Benefits

✅ **Non-destructive**: Existing FQN scopes unchanged  
✅ **Hierarchical**: Proper parent-child relationships  
✅ **Range-aware**: Fast byte position to scope mapping  
✅ **Flexible**: Supports arbitrary nesting depth  
✅ **Maintainable**: Clear separation of concerns

## Implementation Order

1. **Core changes**: Scope enum, symbol table methods
2. **Update existing code**: Replace parent() calls
3. **Add lexical processing**: AST traversal for block scopes
4. **Integration**: Wire into main analysis flow
5. **Testing**: Comprehensive test coverage

## Risks & Mitigations

**Risk**: Breaking existing functionality  
**Mitigation**: Incremental implementation, preserve existing APIs where possible

**Risk**: Performance impact of range lookups  
**Mitigation**: Efficient range storage, consider indexing if needed

**Risk**: Complex nested scope hierarchies  
**Mitigation**: Clear parent tracking, comprehensive testing of edge cases
