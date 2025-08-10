# (1) Linking references to Ruby method definitions
_Exported on 8/11/2025 at 20:16:39 EDT from Cursor (1.4.4)_

---

**User**

examine all the attached code. 

then examine all of the related code under @indexer/ such as @ruby.rs 

The goal is to be able to link references to definitions. 

Let's start with something simple like method calls to the appropriate class methods (even after assignment, etc)

Come up with the best strategy for doing so for Ruby. We want to mimic Ruby LSP behavior. 

You can leverage prior art, like CFG, stack graphs, etc.  you can also thinking about leveraging techniques from @https://gitlab.com/gitlab-org/rust/gitlab-code-parser/-/merge_requests/179 

Give me a detailed write up on how to do it with multiple options. 

---

**Cursor**

Of course. Let's break down a strategy for implementing reference resolution for Ruby, focusing on linking method calls to their definitions.

Given Ruby's dynamic nature (duck typing, metaprogramming, open classes), achieving 100% static accuracy is impossible. The goal is to build a robust system that correctly handles the vast majority of common, idiomatic Ruby patterns, similar to the behavior of modern LSPs.

Here is a detailed write-up of a recommended strategy, along with alternatives.

### Recommended Strategy: Expression-Oriented Type Inference

This strategy is heavily inspired by the successful approach used for TypeScript/JavaScript in your codebase ([MR #179](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/-/merge_requests/179)). It defers the complex task of resolution to the analysis phase in the `indexer`, which has a complete, project-wide view of all definitions.

The core idea is a two-phase process:
1.  **Parsing Phase:** The parser identifies definitions and *unresolved expressions*. It encapsulates entire method call chains and assignments into a structured format but does not try to link them.
2.  **Analysis Phase:** The indexer consumes the definitions and expressions from all files. It first builds a global map of all classes, modules, and methods. Then, it iterates through the expressions, sequentially resolving each part of a call chain to infer types and create the final link to a definition.

---

#### Phase 1: Parser-Core Modifications (`gitlab-code-parser`)

The primary goal here is to enrich the parser's output beyond just definitions.

**1. Introduce a `RubyExpression` Struct:**
This will be the new intermediate representation for method calls and assignments. It needs to capture the entire context of an operation.

```rust
// In a new file, e.g., gitlab-code-parser/crates/parser-core/src/ruby/expressions.rs

// Represents a single part of an expression, like a variable, constant, or method name.
pub struct RubyExpressionSymbol {
    pub name: String,
    pub range: Range,
    // What kind of symbol is this? A method call, a constant access, etc.
    pub symbol_type: RubySymbolType, 
    // We can also store arguments for method calls here.
    // pub arguments: Option<Vec<RubyExpression>>, 
}

// The full expression, representing one statement.
pub struct RubyExpression {
    // The variable or constant being assigned to (LHS).
    pub assignment_target: Option<RubyExpressionSymbol>,
    // The sequence of symbols being called (RHS).
    pub symbols: Vec<RubyExpressionSymbol>,
    // The full range of the expression statement.
    pub range: Range,
}
```

**2. Extend the Prism Visitor (`parser_v2.rs`):**
The existing `DefinitionExtractor` will be expanded to become an `ExpressionExtractor` that builds the `RubyExpression` structs.

*   **Identify Expression Roots:** The visitor should recognize nodes that represent a complete statement, such as `LocalVariableWriteNode`, `ConstantWriteNode`, and top-level `CallNode`s that are not part of an assignment. These will be the roots of our `RubyExpression` trees.

*   **Build Symbol Chains:** For a given `CallNode`, the visitor must recursively walk up the `receiver` chain to build the sequence of symbols.
    *   For `User.find(id).name`, the visitor would first see the `.name` call. It would then walk to its receiver, the `User.find(id)` call, and then to its receiver, the `User` constant.
    *   This process would build a `symbols` vector like `[Symbol("User"), Symbol("find"), Symbol("name")]`.

*   **Handle Assignments:** When visiting a `LocalVariableWriteNode` like `user = User.new`, the extractor would:
    1.  Create an `assignment_target` symbol for `user`.
    2.  Process the RHS (`User.new`) to create the `symbols` vector: `[Symbol("User"), Symbol("new")]`.
    3.  Combine these into a single `RubyExpression`.

**3. Update Parser Output:**
The `RubyParserV2::parse` method and the generic `FileProcessingResult` will need to be updated to include `Vec<RubyExpression>` alongside the existing `definitions` and `imported_symbols`.

---

#### Phase 2: Indexer Modifications (`knowledge-graph`)

This is where the resolution logic resides. With all definitions and expressions from the entire project available, we can begin connecting them.

**1. New Data Structures in `AnalysisService`:**
To manage state during analysis, we'll need a couple of key maps.

*   **`DefinitionMap`**: A `HashMap<String, DefinitionNode>` that maps a fully-qualified name to its complete definition info. This provides fast lookups for classes, modules, and methods.
*   **`TypeMap`**: A `HashMap<(ScopeFqnString, VariableName), ClassFqnString>` to track the inferred type of a variable within a specific scope. For example, it would store that the variable `user` inside `MyClass#my_method` has the type `User`.

**2. New Analysis Workflow:**
The `AnalysisService::analyze_results` method would be augmented with a new step.

*   **Step 1: Build Global Definition Map:** Before any expression resolution, iterate through all file results and populate the `DefinitionMap`. This pass should also resolve and store inheritance (`superclass`) and module inclusion relationships to create a complete view of each class's available methods.

*   **Step 2: Resolve Expressions and Create Links:** Iterate through all `RubyExpression` objects collected from all files. For each expression:
    1.  Initialize a `current_type_context` variable, starting as `None`.
    2.  Iterate through the `symbols` vector sequentially.
    3.  **For the first symbol:**
        *   If it's a constant (e.g., `User`), look it up in the `DefinitionMap`. If found, its FQN becomes the `current_type_context`.
        *   If it's a local variable (e.g., `user`), look it up in the `TypeMap` for the current scope. If found, the resulting class FQN becomes the `current_type_context`.
        *   If it's `self`, the `current_type_context` is the class/module of the current scope.
    4.  **For subsequent symbols:**
        *   Use the `current_type_context` to resolve the symbol. For example, if the context is the `User` class FQN and the symbol is `.save`, search the `DefinitionMap` for an instance method named `save` within the `User` class (and its ancestors/included modules).
        *   If a definition is found, create a `DefinitionRelationship` between the call site (from the symbol's `Range`) and the definition's location.
        *   **Update Context:** The `current_type_context` must be updated to the *return type* of the method that was just called. This is the most challenging part for a dynamic language. We can use heuristics:
            *   A call to `.new` on a class returns an instance of that class.
            *   A call to a method like `find` or `first` on a class likely returns an instance of that class.
            *   For other methods, we can assume they return `self` or leave the type as unknown if we cannot determine it.
    5.  **Update `TypeMap`:** If the `RubyExpression` had an `assignment_target`, the final `current_type_context` from the RHS is the inferred type. Store this in the `TypeMap`: `type_map.insert((scope_fqn, "user"), "User")`.

This sequential, context-passing resolution process allows the system to resolve complex chains like `User.active.first.posts.create(...)` step-by-step.

---

### Alternative Strategies

#### Option A: Stack Graphs

This is a more formal and powerful approach for name resolution. The presence of the `stack-graphs` crate in your workspace suggests this is a technology you may already be considering.

*   **Concept:** Instead of a custom type-inference engine, you would define a stack graph grammar for Ruby (`.tsg` file). This grammar dictates how AST nodes translate into graph nodes (definitions, references, scopes) and edges. Name resolution becomes a path-finding query on this graph.
*   **Pros:** Extremely robust and designed specifically for this problem. Correctly handles complex lexical scoping. The core engine is language-agnostic.
*   **Cons:** High initial complexity. Writing a complete and correct stack graph grammar for a language as complex as Ruby is a significant undertaking. It represents a different architectural pattern than the one used for TypeScript.

#### Option B: Simple Scope-Based Name Resolution

This is a minimal-effort approach that forgoes type tracking.

*   **Concept:** The parser extracts method call names. The indexer then searches for definitions with that name. For a call like `user.save`, it would search the entire project for *any* method named `save` and potentially link to all of them, or use simple heuristics to pick one. For receiver-less calls, it would only search the current lexical scope.
*   **Pros:** Very simple to implement.
*   **Cons:** Very low accuracy. It cannot distinguish between `user.save` and `document.save`, and it fails immediately once variables are passed between methods. This is likely not powerful enough for your needs.

### Recommendation

The **Expression-Oriented Type Inference** approach is the recommended path. It strikes the best balance of power and feasibility. It directly addresses the core challenges of variable assignment and method chaining, and it aligns perfectly with the successful, battle-tested architecture you've already implemented for TypeScript. This allows for code and conceptual reuse, reducing risk and development time.

```rust
// In a new file, e.g., gitlab-code-parser/crates/parser-core/src/ruby/expressions.rs

// Represents a single part of an expression, like a variable, constant, or method name.
pub struct RubyExpressionSymbol {
    pub name: String,
    pub range: Range,
    // What kind of symbol is this? A method call, a constant access, etc.
    pub symbol_type: RubySymbolType, 
    // We can also store arguments for method calls here.
    // pub arguments: Option<Vec<RubyExpression>>, 
}

// The full expression, representing one statement.
pub struct RubyExpression {
    // The variable or constant being assigned to (LHS).
    pub assignment_target: Option<RubyExpressionSymbol>,
    // The sequence of symbols being called (RHS).
    pub symbols: Vec<RubyExpressionSymbol>,
    // The full range of the expression statement.
    pub range: Range,
}
```

---

**User**

how does @ruby-lsp/ do it?

---

**Cursor**

Excellent question. Understanding how `ruby-lsp` handles this is key, as it's the standard for Ruby code intelligence. Its approach is a practical and effective implementation of the "Expression-Oriented Type Inference" strategy I outlined previously.

Here’s a breakdown of how `ruby-lsp` accomplishes this, which we can use as a blueprint for our implementation.

### The `ruby-lsp` Approach: Indexing and Targeted Analysis

The language server doesn't just do a text search for method names. It performs a two-stage process to build an understanding of the code:

1.  **Global Indexing (Startup):** First, `ruby-lsp` parses the entire project workspace. It walks the Abstract Syntax Tree (AST) of every Ruby file to identify and index every single definition: classes, modules, methods (both instance and singleton), and constants. This information is stored in memory, creating a comprehensive map of fully-qualified names (e.g., `MyGem::MyClass#my_instance_method`) to their source code locations (`path/to/file.rb:line:col`). This index is the foundation for all navigation features.

2.  **On-Demand Resolution (Handling a Request):** When you trigger "Go to Definition" on a piece of code, `ruby-lsp` performs a fast, localized static analysis that uses the global index.

Let's trace how it would resolve a method call like `user.save!`.

---

#### Step-by-Step Resolution of `user.save!`

The goal is to determine the *type* of the receiver (`user`) to know where to look for the `save!` method definition.

**1. Find the Origin of the Receiver (`user`)**

`ruby-lsp` walks backward from the `user` variable to find where it was defined or assigned within the current scope. It looks for several patterns:

*   **Local Variable Assignment:** It searches the current method (and enclosing scopes) for an assignment like `user = ...`.
*   **Method Parameter:** It checks if `user` is a parameter of the current method definition, e.g., `def process_user(user)`.
*   **Instance Variable:** If the receiver were `@user`, it would search for assignments to `@user` within the class, primarily in the `initialize` method.

**2. Infer the Type from the Assignment**

Once it finds the assignment, it analyzes the right-hand side to infer the type. `ruby-lsp` has built-in heuristics for common Ruby idioms:

*   **Direct Instantiation (`User.new`):** This is the strongest signal. If it finds `user = User.new`, it confidently infers the type of `user` is `User`. It has special knowledge that `.new` returns an instance of the class it was called on.

*   **Method Chain (`User.find(123)`):** This is more complex. The server might have heuristics for common framework methods. For example, it can be configured to know that `find`, `find_by`, `first`, and `last` on an `ActiveRecord` model return an instance of that model. So, `user = User.find(...)` also infers the type `User`.

*   **Method Parameter:** If `user` is a method parameter, static analysis becomes difficult without more information. This is a fundamental limitation in a dynamic language. `ruby-lsp`'s power is greatly enhanced here by integrating with type systems:
    *   **Sorbet/RBI files:** If a `.rbi` file exists with a signature like `sig { params(user: User).void }`, the LSP will read it and know the type with 100% certainty.
    *   **YARD Docs:** It can also parse YARD comments like `@param [User] user`.

**3. Locate the Method Definition on the Inferred Type**

Once `ruby-lsp` has a candidate type (e.g., the class `User`), it uses its global index to find the `save!` method.

*   It first searches for an instance method `save!` directly inside the `User` class definition.
*   If not found, it walks the inheritance and module inclusion chain. It will look for `save!` in any modules included by `User` (`include SomeModule`), and then in its parent class (and its included modules), and so on, all the way up to `Object` and `BasicObject`.
*   The first definition it finds in this search is considered the correct one, and it returns that location.

### Comparison to Our Proposed Strategy

This process is exactly what the **"Expression-Oriented Type Inference"** strategy aims to formalize and implement.

*   **Parser-Core:** The parser's job is to extract not just the definitions for the global index but also the *expressions* (the assignments and call chains). The proposed `RubyExpression` struct is the data structure needed to capture `user = User.find(123)` in a way that the indexer can analyze.

*   **Indexer:** The indexer is responsible for both the **Global Indexing** and the **On-Demand Resolution** logic.
    *   It would first build the `DefinitionMap` (the global index).
    *   It would then process the `RubyExpression` list. The logic for walking back to an assignment, inferring a type, and looking up the method on that type would be implemented here, using the `DefinitionMap` and a `TypeMap` to track local variable types.

By following this model, we are not reinventing the wheel but rather implementing a proven, industry-standard solution for providing code intelligence in Ruby.

---

**User**

What are some good first use cases that are limited in scope that I can prove out? 

---

**Cursor**

Excellent question. Starting with narrowly-scoped, high-impact use cases is the perfect way to build out this capability incrementally. The goal is to prove the core architectural pieces—expression extraction in the parser and type-aware resolution in the indexer—without getting bogged down by Ruby's more esoteric features.

Here are four use cases, ordered from simplest to most complex, that would be ideal for a proof of concept.

### Use Case 1: Direct Method Call on a Class (Static Method)

This is the most straightforward "hello world" for reference linking.

*   **Code Pattern:**
    ```ruby
    # in user.rb
    class User
      def self.find_by_name(name)
        # ...
      end
    end
    
    # in another_file.rb
    User.find_by_name("test") # --> Go to Definition should land on line 3 of user.rb
    ```

*   **What to Implement:**
    *   **Parser-Core:**
        1.  In your `DefinitionExtractor`, identify `CallNode`s.
        2.  Check if the `receiver` of the call is a `ConstantReadNode` (like `User`).
        3.  Create and emit a `RubyExpression` struct containing the sequence of symbols: `[Symbol("User"), Symbol("find_by_name")]`.
    *   **Indexer:**
        1.  In `AnalysisService`, consume the `RubyExpression`.
        2.  Resolve the first symbol (`User`) by looking up its name in your global `DefinitionMap` to get the `User` class definition. This becomes your "type context".
        3.  Using the `User` class as context, search the `DefinitionMap` for a **singleton method** (`def self.find_by_name`) with the name `find_by_name`.
        4.  Create the `DefinitionRelationship` link.

*   **Why It's a Good First Step:** It validates the entire end-to-end flow for the simplest case. It requires no state tracking (like variable types) and proves that the parser can extract expressions and the indexer can perform basic lookups.

---

### Use Case 2: Instance Method Call After Direct Instantiation

This introduces the first and most critical piece of statefulness: tracking the type of a local variable.

*   **Code Pattern:**
    ```ruby
    # in user.rb
    class User
      def initialize
      end
    
      def save
        # ...
      end
    end
    
    # in another_file.rb
    user = User.new
    user.save # --> Go to Definition should land on line 5 of user.rb
    ```

*   **What to Implement:**
    *   **Parser-Core:**
        1.  Identify the `LocalVariableWriteNode` for `user = User.new`. Create a `RubyExpression` that captures both the `assignment_target` (`user`) and the `symbols` on the right-hand side (`[Symbol("User"), Symbol("new")]`).
        2.  Identify the `CallNode` for `user.save`. Create a `RubyExpression` with `symbols: [Symbol("user"), Symbol("save")]`.
    *   **Indexer:**
        1.  Introduce a `TypeMap` `HashMap<(ScopeFqn, VariableName), InferredTypeFqn>`.
        2.  When processing the first expression, resolve the RHS. Have a hardcoded heuristic that calling `.new` on a class `T` returns an instance of `T`. Store this fact: `type_map.insert(("current_scope", "user"), "User")`.
        3.  When processing the second expression, resolve the receiver `user` by looking it up in the `TypeMap`. The result is the type `User`.
        4.  Using `User` as the context, search the `DefinitionMap` for an **instance method** named `save`.
        5.  Create the link.

*   **Why It's a Good First Step:** This is the cornerstone of type inference. Proving you can correctly track a variable's type from its point of creation to its point of use unlocks the majority of common use cases.

---

### Use Case 3: Chained Instance Method Calls

This builds directly on Use Case 2 and proves the sequential, context-passing nature of the resolution algorithm.

*   **Code Pattern:**
    ```ruby
    # in user.rb
    class User
      # @return [Profile]
      def profile
        Profile.new
      end
    end
    
    # in profile.rb
    class Profile
      def update(attributes)
        # ...
      end
    end
    
    # in another_file.rb
    user = User.new
    user.profile.update(name: "new") # --> Go to Definition on `update` should land on profile.rb
    ```

*   **What to Implement:**
    *   **Parser-Core:**
        1.  Extend the `RubyExpression` extractor to handle longer call chains, producing a `symbols` vector like `[Symbol("user"), Symbol("profile"), Symbol("update")]`.
    *   **Indexer:**
        1.  Implement the core resolution loop. Resolve `user` to type `User`.
        2.  Use `User` as context to resolve `profile`. Find `def profile` in the `DefinitionMap`.
        3.  Now, determine the *return type* of the `profile` method. For a proof of concept, you can start with a simple heuristic: if a method name matches a class name (e.g., method `profile` and class `Profile`), assume it returns an instance of that class. (The next step would be parsing YARD docs like `@return [Profile]`).
        4.  The new type context becomes `Profile`. Use this to resolve `.update`, finding the definition in the `Profile` class.

*   **Why It's a Good First Step:** It validates the most important part of the architecture: the ability to resolve a complex expression piece-by-piece, using the result of one step as the input for the next.

---

### Use Case 4: Method Call on a Method Parameter

This demonstrates how the system can be extended to handle cases where type information isn't locally available, requiring hints from documentation.

*   **Code Pattern:**
    ```ruby
    # in user.rb
    class User
      def send_email
        # ...
      end
    end
    
    # in notifier.rb
    class Notifier
      # @param [User] user The user to notify.
      def send_welcome_email(user)
        user.send_email # --> Go to Definition should land on `send_email` in user.rb
      end
    end
    ```

*   **What to Implement:**
    *   **Parser-Core:**
        1.  When parsing a `DefNode`, also parse its preceding comments to find and extract YARD `@param` tags. Store this as metadata on the `RubyDefinitionInfo`.
    *   **Indexer:**
        1.  During the initial "Build Global Definition Map" phase, when you index the `send_welcome_email` method, process its YARD doc metadata.
        2.  For each `@param` tag, populate the `TypeMap` for that method's scope. In this case: `type_map.insert(("Notifier#send_welcome_email", "user"), "User")`.
        3.  The resolution of `user.send_email` can now proceed just like in Use Case 2, as the type of `user` is already known within that scope.

*   **Why It's a Good First Step:** It proves the system is extensible and can incorporate external sources of type information, which is absolutely essential for achieving good accuracy in Ruby. It shows a clear path to integrating with tools like Sorbet or standard documentation practices.

```ruby
    # in user.rb
    class User
      def self.find_by_name(name)
        # ...
      end
    end
    
    # in another_file.rb
    User.find_by_name("test") # --> Go to Definition should land on line 3 of user.rb
```

```ruby
    # in user.rb
    class User
      def initialize
      end
    
      def save
        # ...
      end
    end
    
    # in another_file.rb
    user = User.new
    user.save # --> Go to Definition should land on line 5 of user.rb
```

```ruby
    # in user.rb
    class User
      # @return [Profile]
      def profile
        Profile.new
      end
    end
    
    # in profile.rb
    class Profile
      def update(attributes)
        # ...
      end
    end
    
    # in another_file.rb
    user = User.new
    user.profile.update(name: "new") # --> Go to Definition on `update` should land on profile.rb
```

```ruby
    # in user.rb
    class User
      def send_email
        # ...
      end
    end
    
    # in notifier.rb
    class Notifier
      # @param [User] user The user to notify.
      def send_welcome_email(user)
        user.send_email # --> Go to Definition should land on `send_email` in user.rb
      end
    end
```

---

**User**

> This sequential, context-passing resolution process allows the system to resolve complex chains like User.active.first.posts.create(...) step-by-step.

How can we also handle variable tracking? like:
class Profile
   def settings
       ...
   end
end

class User
   def profile
        some_var = Profile.new
        some_var.settings()
    end
end

^ we want to link the settings call  to the settings method

---

**Cursor**



Of course. Your example gets to the heart of the matter and is perfectly handled by the proposed strategy. That scenario is precisely what the `TypeMap` is designed to solve.

Let's break down exactly how the system would resolve `some_var.settings()` in your example.

The process remains the same: a parsing phase to extract information, followed by an analysis phase to connect it.

---

### Phase 1: Parsing (`gitlab-code-parser`)

When the parser's `ExpressionExtractor` visits the `profile` method in the `User` class, it doesn't try to understand the types. Its only job is to describe what's happening structurally. It will generate two distinct `RubyExpression` objects from the method body:

**Expression 1: The Assignment**
*   **Code:** `some_var = Profile.new`
*   **Generated `RubyExpression`:**
    *   `assignment_target`: `Some(RubyExpressionSymbol { name: "some_var", ... })`
    *   `symbols`: `[RubyExpressionSymbol { name: "Profile", ... }, RubyExpressionSymbol { name: "new", ... }]`

**Expression 2: The Method Call**
*   **Code:** `some_var.settings()`
*   **Generated `RubyExpression`:**
    *   `assignment_target`: `None`
    *   `symbols`: `[RubyExpressionSymbol { name: "some_var", ... }, RubyExpressionSymbol { name: "settings", ... }]`

These two expressions, along with all others from all files, are passed to the indexer.

---

### Phase 2: Analysis (`knowledge-graph`)

The `AnalysisService` now has everything it needs. Assume it has already done its first pass and the `DefinitionMap` contains entries for `User`, `User#profile`, `Profile`, and `Profile#settings`.

Now, it begins the second pass: resolving expressions. When it gets to the expressions from inside the `User#profile` method:

**1. Processing the Assignment (`some_var = Profile.new`)**

The analyzer processes the first expression.

*   It sees there is an `assignment_target`, so its goal is to determine the type of the right-hand side (RHS) and associate it with the variable on the left-hand side (LHS).
*   It resolves the RHS symbol chain: `["Profile", "new"]`.
    *   It looks up `Profile` in the `DefinitionMap` and confirms it's a class. The current type context becomes `Profile`.
    *   It sees the next symbol is `.new`. The analyzer has a built-in heuristic: a call to `.new` on a class returns an instance of that same class. So, the final inferred type of the entire RHS is `Profile`.
*   Now, it looks at the `assignment_target`: `some_var`.
*   **This is the key step for variable tracking:** The analyzer records this type inference in its `TypeMap`. The `TypeMap` is scope-aware, so the key includes both the scope and the variable name.

    ```rust
    // Conceptually, this is what happens:
    let current_scope_fqn = "User#profile";
    let variable_name = "some_var";
    let inferred_type_fqn = "Profile";
    
    type_map.insert((current_scope_fqn, variable_name), inferred_type_fqn);
    ```

The `TypeMap` now knows that *within the scope of the `User#profile` method*, any reference to the variable `some_var` refers to an object of type `Profile`.

**2. Processing the Method Call (`some_var.settings()`)**

Next, the analyzer processes the second expression.

*   It begins resolving the symbol chain: `["some_var", "settings"]`.
*   It starts with the first symbol, `some_var`, which is the receiver.
*   It asks the `TypeMap`: "What is the type of the variable named `some_var` inside the scope `User#profile`?"
*   The `TypeMap` returns the value we just stored: `Profile`. The current type context is now set to `Profile`.
*   The analyzer moves to the next symbol, `settings`.
*   It asks the `DefinitionMap`: "Is there an instance method named `settings` defined on the class `Profile` (or its ancestors/included modules)?"
*   The `DefinitionMap` finds the `Profile#settings` method definition.
*   **Success!** The analyzer now has the link. It creates a `DefinitionRelationship` between the source location of the `.settings` call and the definition location of `Profile#settings`.

This scope-aware `TypeMap` is the central mechanism that acts as the system's "memory", allowing it to track how types flow through local variables, instance variables, and parameters within a given method or class.

```rust
    // Conceptually, this is what happens:
    let current_scope_fqn = "User#profile";
    let variable_name = "some_var";
    let inferred_type_fqn = "Profile";
    
    type_map.insert((current_scope_fqn, variable_name), inferred_type_fqn);
```

---

**User**

fetch @https://gitlab.com/gitlab-org/rust/gitlab-code-parser/-/issues/94 with the resource tool, does anything in here help? 

---

**Cursor**



I am fetching the details for issue #94 in the `gitlab-org/rust/gitlab-code-parser` project to see if it contains any helpful information.

Yes, the information in [issue #94](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/-/issues/94) is highly relevant and provides a fantastic, detailed blueprint for how to approach this problem. It describes a sophisticated symbol table-based approach for Python, and the core concepts are directly applicable to Ruby.

This issue essentially validates and adds significant detail to the "Expression-Oriented Type Inference" strategy we've been discussing. Let's integrate its key ideas into our Ruby plan.

### How Issue #94 Enhances Our Ruby Strategy

The issue describes a two-phase process: first building a "symbol table tree" and then using it to resolve references. This maps perfectly to our plan:

1.  **"Building the symbol table"** is what our **parser-core** phase will do.
2.  **"Resolving FQNs of references"** is what our **indexer** phase will do.

Here are the key concepts from the issue and how they translate to Ruby:

**1. Symbol Table Tree & Scopes:**

*   **The Idea:** The issue proposes building a tree of symbol tables, where each node represents a scope (module, class, method). This is a more formal way of thinking about the `TypeMap` we discussed. Instead of a single flat map, we can structure it as a tree that mirrors the code's lexical scoping.
*   **Ruby Translation:**
    *   **Isolated Scopes:** In Ruby, `class`, `module`, and `def` create new, isolated lexical scopes. A variable `x` inside a method is not visible outside of it. Our `TypeMap` must be keyed by the fully-qualified name of the scope (e.g., `User#profile`).
    *   **Non-isolated Scopes:** Ruby blocks (`do..end`, `{...}`) are the primary example of "non-isolated" scopes. Variables created inside a block are typically available outside of it. The resolver needs to understand this difference. When resolving a variable inside a block, if it's not defined there, the search must continue in the parent scope (the method the block is in).

**2. Bindings & Symbol Chains:**

*   **The Idea:** The issue defines a "symbol chain" to represent a name (like `x.y[0]`) and a "binding" to represent what that name points to (a definition, another symbol chain, etc.).
*   **Ruby Translation:**
    *   This is precisely what our `RubyExpression` and `RubyExpressionSymbol` structs are designed to capture. The `symbols` vector in `RubyExpression` *is* the symbol chain.
    *   The resolution process in the indexer is the act of following these bindings. When we find `user = User.new`, we are creating a binding from the symbol `user` to the type `User`.

**3. The Resolution Process (LEGB Rule):**

*   **The Idea:** The issue describes Python's LEGB (Local, Enclosing, Global, Built-in) scope resolution order.
*   **Ruby Translation:** Ruby has a similar, though not identical, resolution path:
    1.  **Local Scope:** Check for local variables or methods defined in the current `def`.
    2.  **Enclosing Scope (Lexical):** Check the scopes of the containing `class` or `module`. This is where instance methods (`def my_method`) and constants (`MY_CONST`) are found.
    3.  **Inheritance/Inclusion Chain:** If a method isn't found, search included modules and the superclass chain. This is a crucial step for Ruby that's different from Python's LEGB.
    4.  **Global/Top-Level:** Check for methods defined at the top level.
    5.  **Kernel:** Check for built-in methods on `Object` and `Kernel`.

    Our resolution logic in the `AnalysisService` must implement this specific search order.

**4. Handling Ambiguity from Control Flow:**

*   **The Idea:** The issue correctly points out that `if/else` can create ambiguity. `x` could be type `Foo` or type `Bar` depending on which branch is taken. The suggestion is to follow all paths.
*   **Ruby Translation:** This is an advanced feature, but our architecture supports it. When the indexer encounters an `if/else`, it could theoretically fork its `TypeMap` state, tracking multiple possible types for a variable. For a first pass, it's often sufficient to merge the possibilities or prioritize the first assignment found. But knowing we *can* handle this ambiguity is a strength of the design.

### Refined Plan Incorporating Issue #94's Insights

Our strategy remains the same, but we can adopt the more precise terminology and structure from the issue.

1.  **Parser-Core:**
    *   The visitor (`ExpressionExtractor`) will build a **tree of scopes** as it traverses the AST.
    *   Within each scope, it will identify all **bindings** (assignments, parameter definitions).
    *   It will produce a list of `RubyExpression` objects (the **symbol chains** to be resolved).

2.  **Indexer (`AnalysisService`):**
    *   First, it will consume all definitions to build the global `DefinitionMap`. This map must also store the inheritance and module inclusion hierarchy for every class/module.
    *   It will then iterate through the `RubyExpression` objects.
    *   For each expression, it will perform the resolution search following the **Ruby scope resolution order (Local -> Enclosing -> Inheritance -> Global)**, using the tree of scopes and bindings provided by the parser.

This issue provides a solid theoretical foundation for what we're building. It confirms that breaking the problem into a parsing/extraction phase and a separate, whole-program analysis/resolution phase is the correct and most powerful approach.

---

**User**

now finally confirm how @ruby-lsp/ does it too

---

**Cursor**



You've got it. Let's confirm how `ruby-lsp` works and tie all three perspectives—our proposed strategy, the Python issue, and the production Ruby LSP—together. They are all remarkably aligned.

The `ruby-lsp`'s methodology is a highly practical and battle-tested implementation of the "Expression-Oriented Type Inference" strategy. It avoids trying to build a full, complex type system and instead focuses on what's achievable with static analysis, augmented by common conventions.

Here is a definitive breakdown of the `ruby-lsp` process:

### The `ruby-lsp` Two-Stage Process

The server's intelligence comes from combining a comprehensive initial indexing phase with a fast, on-demand analysis phase for each user request.

**Stage 1: Global Indexing (on server start)**

1.  **Parse Everything:** The LSP first parses the entire workspace.
2.  **Build the Index:** It traverses the AST of every file and builds an in-memory index of all definitions. This index is a map where keys are fully-qualified names and values are their source locations. It indexes:
    *   Classes (`MyNamespace::User`)
    *   Modules (`MyNamespace::Concerns::Loggable`)
    *   Instance Methods (`MyNamespace::User#save`)
    *   Singleton/Class Methods (`MyNamespace::User.find_by_email`)
    *   Constants (`MyNamespace::User::DEFAULT_ROLE`)
3.  **Index Relationships:** Crucially, the index also stores the class/module hierarchy:
    *   **Inheritance:** It records that `class User < ApplicationRecord` means `User`'s parent is `ApplicationRecord`.
    *   **Module Inclusions:** It records that `include Authenticatable` means the methods from `Authenticatable` are mixed into the current class.

This index is the **single source of truth for all definitions in the project**. It's the equivalent of the `DefinitionMap` in our strategy and the final output of the "Building the symbol table" phase from [issue #94](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/-/issues/94).

**Stage 2: On-Demand Resolution (when "Go to Definition" is triggered)**

When a user triggers a request on a method call like `user.settings`, `ruby-lsp` performs a series of targeted static analysis steps to answer the question: **"What is the class of `user`?"**

1.  **Find the Receiver's Origin:** The LSP performs a localized AST traversal *backwards* from the `user` variable to find where it was defined within the current scope. It looks for the most recent assignment.
    *   It could be a local variable assignment: `user = Profile.new`.
    *   It could be an instance variable assignment: `@user = Profile.new`.
    *   It could be a method parameter: `def update_settings(user)`.

2.  **Infer the Receiver's Type from its Origin:** Once it finds the origin, it analyzes it to determine the type.
    *   **Direct Instantiation (Best Case):** If it finds `user = Profile.new`, the LSP uses a hardcoded heuristic: `.new` on a constant `T` returns an object of type `T`. It confidently infers the type of `user` is `Profile`.
    *   **Method Call:** If `user = User.first.profile`, the LSP would need to resolve this chain. It would first infer `User.first` returns a `User` instance (framework heuristic), then look up the `profile` method on the `User` class to determine its return type.
    *   **Type Annotations (The Escape Hatch):** For method parameters (`def update_settings(user)`), static analysis alone is often impossible. This is where `ruby-lsp` leans on external information to get a definitive answer:
        *   **Sorbet/RBI:** It will look for an RBI signature file that defines the method, e.g., `sig { params(user: Profile).void }`. This is the highest-priority source of truth.
        *   **YARD Docs:** It will parse YARD comments, looking for `@param [Profile] user`. This is a very common convention and a reliable source of type information.

3.  **Query the Index:** Once the LSP has a confident type for the receiver (e.g., `Profile`), it queries the global index from Stage 1.
    *   It searches for an *instance method* named `settings` within the `Profile` class.
    *   If it doesn't find it directly, it uses the indexed inheritance and inclusion data to walk the ancestor chain, searching superclasses and included modules in the precise order that the Ruby VM would.
    *   The first definition it finds is the match. It retrieves the file path and line/column number from the index and sends that back to the editor.

### Final Confirmation

The `ruby-lsp` approach confirms our proposed strategy is the correct one. The concepts from the Python issue—scopes, bindings, and a multi-stage resolution process—are the right way to think about it. `ruby-lsp`'s implementation shows how to apply those concepts pragmatically to Ruby by combining a global definition index with on-demand, scope-aware type inference, and crucially, by leveraging conventions like YARD docs to handle Ruby's dynamic nature.

