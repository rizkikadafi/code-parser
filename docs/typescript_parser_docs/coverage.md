# TypeScript Definitions Coverage

This document provides an overview of TypeScript definitions that are currently captured by our parser, along with definitions that should be added in future iterations.
Do note that this also includes support for Javascript natively, as typescript is a superset of JS.

> See the [Typescript Parser](parser_overview.md) documentation for how the parser works.

## Currently Supported Definitions

| Definition Type | Status | Description | Example | Capture Variables | FQN Support |
|----------------|--------|-------------|---------|-------------------|-------------|
| **Class** | ✅ Supported | Class declarations | `class User extends BaseUser` | `CLASS_DEF_NAME` | ✅ Full |
| **Named Class Expression** | ✅ Supported | Class expressions assigned to variables/constants | `const UserClass = class {}` | `CLASS_EXPR_NAME`, `CLASS_EXPR_BODY` | ✅ Full |
| **Method** | ✅ Supported | Instance and class methods in classes | `authenticate(user, password)` | `METHOD_DEF_NAME` | ✅ Full |
| **Static Field** | ✅ Supported | Static class fields with expressions | `static InnerStatic = class {}` | `CLASS_EXPR_NAME`, `CLASS_EXPR_BODY` | ✅ Full |
| **Private Method** | ✅ Supported | Private class methods | `#validateConfig(config)` | `METHOD_DEF_NAME` | ✅ Full |
| **Function** | ✅ Supported | Function declarations | `function authenticate(user, password)` | `FUNCTION_DEF_NAME` | ✅ Full |
| **Named Arrow Function** | ✅ Supported | Arrow functions assigned to variables/constants | `const validate = (input) => {}` | `NAMED_ARROW_FUNC_DEF_NAME`, `NAMED_ARROW_FUNC_BODY` | ✅ Full |
| **Named Function Expression** | ✅ Supported | Function expressions assigned to variables/constants | `const validate = function(input) {}` | `NAMED_FUNC_EXP_NAME`, `NAMED_FUNC_EXP_BODY` | ✅ Full |
| **Named Generator Function** | ✅ Supported | Generator functions assigned to variables/constants | `const generator = function* () {}` | `NAMED_GENERATOR_FUNC_DEF_NAME`, `NAMED_GENERATOR_FUNC_BODY` | ✅ Full |

## Missing Definitions (Future Roadmap)

| Definition Type | Description | Example | Complexity | Notes |
|----------------|-------------|---------|------------|-------|
| **Object Methods** | Methods defined in object literals | `const obj = { method() {} }` | Medium | Important for object-oriented patterns |
| **Getters/Setters** | Property accessors in objects and classes | `get name() {}` | Medium | Essential for property access patterns |
| **Decorators** | Method and class decorators | `@decorator class` | High | Requires experimental support |
| **Complex Class Expressions** | Classes defined in object literals or complex expressions | `const classes = { A: class A {} }` | High | Important for class factories and registries |
| **Class Factory Functions** | Functions that return class definitions | `const ClassFactory = (base) => class extends base {}` | High | Essential for higher-order component patterns |
| **Dynamic Method Names** | Methods with computed property names | `[`dynamic${Date.now()}`]() {}` | Medium | Important for meta-programming |
| **Named IIFEs** | Named Immediately Invoked Function Expressions | `(function namedIIFE() {})()` | Low | Useful for debugging and stack traces |
| **Ambient Declarations** | Declarations using the `declare` keyword | `declare class ExternalClass {}` | Medium | Important for type definitions and module augmentation |
| **Enums** | Enumerated type definitions | `enum Direction { Up, Down }` | Low | Common in TypeScript for defining constants |
| **Interface Method Declarations** | Method signatures in interfaces | `interface Name { methodName(): void }` | Low | Essential for interface definitions and type contracts |

## Currently Supported Imports

The parser supports a wide range of ES and CommonJS import syntaxes, which are crucial for understanding module dependencies.

| Import Type | Status | Description | Example |
|----------------|--------|-------------|---------|
| **Default Import** | ✅ Supported | Default exports from a module | `import React from 'react'` |
| **Named Import** | ✅ Supported | Named exports from a module | `import { useState } from 'react'` |
| **Aliased Import** | ✅ Supported | Renaming named exports during import | `import { Component as ReactComponent } from 'react'` |
| **Mixed Imports** | ✅ Supported | Combining multiple import types in one statement | `import D, { A, B as C } from 'mod'` |
| **Namespace Import** | ✅ Supported | Importing all exports as a single object | `import * as React from 'react'` |
| **Side-Effect Import** | ✅ Supported | Importing a module for its side effects only | `import 'reflect-metadata'` |
| **CommonJS Require** | ✅ Supported | Basic `require()` for single variable assignment | `const fs = require('fs')` |
| **Destructured Require** | ✅ Supported | Destructuring `require()` for named members | `const { readFile } = require('fs')` |
| **Aliased Destructured Require** | ✅ Supported | Destructuring `require()` with renaming | `const { readFile: fsRead } = require('fs')` |
| **Mixed Destructured Require** | ✅ Supported | Combining aliased and non-aliased destructuring | `const { A, B: C } = require('mod')` |
| **Dynamic `import()`** | ✅ Supported | Dynamic `import()` with static string source | `const fs = await import('fs')` |
| **Side-Effect `require()`** | ✅ Supported | `require()` a module for its side effects | `require('dotenv/config')` |
| **TypeScript `import = require`** | ✅ Supported | TypeScript-specific import-require syntax | `import express = require('express')` |
| **Type-Only Imports** | ✅ Partially Supported | TypeScript `import type` syntax (parsed as value imports) | `import type { FC } from 'react'` |

## Missing Imports (Future Roadmap)

| Import Type | Description | Example | Complexity | Notes |
|----------------|-------------|---------|------------|-------|
| **Re-exports** | Re-exporting symbols from another module | `export { Component } from 'react'` | Medium | Essential for creating module entry points. |
| **Dynamic Import with Expressions** | `import()` with a variable or expression as the source | `const module = await import(moduleName)` | High | Important for plugins and conditional loading. |
| **Import Assertions** | `assert` clause for imports (e.g., for JSON modules) | `import config from './config.json' assert { type: 'json' }` | Medium | A modern feature for importing non-JS assets. |
| **Full Type-Only Import Metadata** | Distinguishing type-only imports from value imports. | `import type { FC, T as U } from 'react'` | Low | The parser recognizes type-only import syntax but treats them as standard value imports (`DefaultImport`, `NamedImport`, `AliasedImport`). It does not yet capture their specific type-only nature. |

## Currently Supported References

The parser tracks and attempts to resolve various types of symbol references within TypeScript/JavaScript code. References represent the actual usage of definitions (functions, classes, methods, etc.) throughout the codebase.

> **Design Philosophy**: The current reference resolution represents a pragmatic "80% solution" approach focused on getting useful data into the knowledge graph quickly. Rather than building a complete, scope-aware resolver from the start, we prioritize capturing the most common and valuable reference patterns that provide immediate utility for code analysis and exploration.

### Reference Resolution Status

| Reference Type | Status | Description | Example | Resolution Level |
|----------------|--------|-------------|---------|------------------|
| **Simple Function Calls** | ⚠️ Very Limited | Only resolves if exactly one definition with matching name exists | `authenticate()` | Basic name matching only |
| **Method Calls** | ⚠️ Very Limited | Only resolves if exactly one method definition with matching name exists | `obj.authenticate()` | Basic name matching only |
| **Constructor Calls** | ⚠️ Very Limited | Only resolves if exactly one class definition with matching name exists | `new User()` | Basic name matching only |
| **Property Access** | ❌ Not Resolved | Property access is tracked but never resolved to definitions | `obj.property` | Expression tracking only |
| **Array/Object Indexing** | ❌ Not Resolved | Indexing is tracked but never resolved | `obj[key]` | Expression tracking only |
| **Member Expression Chains** | ❌ Not Resolved | Chains are parsed but individual parts never resolved | `obj.prop.method().result` | Expression tracking only |
| **Assignment Tracking** | ❌ Not Resolved | Assignments are parsed but NOT used for resolution | `x = foo(); x.bar()` | No linking between assignment and usage |
| **Destructuring** | ❌ Not Resolved | Destructured assignments tracked but never resolved | `const {name, age} = person` | Parsing only |
| **Async/Await Calls** | ❌ Not Resolved | Async modifier tracked but calls not resolved differently | `await api.fetchData()` | Expression metadata only |
| **Super Calls** | ❌ Not Resolved | Super modifier tracked but not resolved to parent methods | `super.method()` | Expression metadata only |
| **This Calls** | ❌ Not Resolved | This modifier tracked but not resolved to class methods | `this.method()` | Expression metadata only |

### Reference Tracking vs Resolution

| Capability | Tracking Status | Resolution Status | What Actually Happens |
|------------|----------------|-------------------|----------------------|
| **Expression Parsing** | ✅ Comprehensive | ❌ No Resolution | Extracts symbols but doesn't link them to definitions |
| **Assignment Chain Detection** | ✅ Tracked | ❌ No Resolution | Finds assignments and uses but doesn't use this for resolution |
| **Call Argument Analysis** | ✅ Tracked | ❌ No Resolution | Extracts callback info but doesn't resolve callbacks |
| **Modifier Detection** | ✅ Tracked | ❌ No Resolution | Detects `await`, `this`, `super` but doesn't use for resolution |
| **Property Chain Extraction** | ✅ Tracked | ❌ No Resolution | Parses `obj.prop.method` but doesn't resolve any part |

## Missing Reference Resolution (Critical Limitations)

The current reference resolver is extremely limited - it only performs basic name matching for function calls, method calls, and constructor calls. Most reference types are not resolved at all.

### Fundamental Resolution Limitations

| Limitation | Impact | Example | Why It Matters |
|------------|--------|---------|----------------|
| **No Property Resolution** | ❌ Critical | `obj.property` never resolved to any definition | Cannot understand object property access |
| **No Assignment Chain Resolution** | ❌ Critical | `x = new Service(); x.method()` - `x.method()` not linked to Service | Cannot track variable usage patterns |
| **No Import Resolution** | ❌ Critical | `import {api} from './api'; api.call()` - `api.call()` not linked to import | Cannot link usage to imported symbols |
| **No Variable Shadowing** | ❌ Critical | `function test() { const foo = local; } foo()` calls global `foo` incorrectly | Leads to incorrect reference resolution |
| **No Lexical Scoping** | ❌ Critical | Function and variable scope boundaries not respected | Cannot distinguish between variables with same name in different scopes |
| **No Context-Aware Resolution** | ❌ Critical | `this.method()` not resolved based on containing class | Cannot understand object-oriented patterns |

### Unresolved Reference Types

| Reference Type | Status | Example | Complexity | Impact |
|----------------|--------|---------|------------|--------|
| **Import-based References** | ❌ Missing | `import {api} from './api'; api.call()` | High | Cannot link imported symbols to their usage |
| **Module Namespace References** | ❌ Missing | `import * as Utils from './utils'; Utils.helper()` | High | Module namespace access not resolved |
| **Dynamic Property Access** | ❌ Missing | `obj[variableName]()` where `variableName` is computed | High | Dynamic property resolution |
| **Callback Context Resolution** | ❌ Missing | `array.map(item => item.process())` where `process` method resolution | Medium | Context-aware callback analysis |
| **Type-based Method Resolution** | ❌ Missing | Resolving methods based on object types | High | Requires type inference |
| **Prototype Chain Resolution** | ❌ Missing | `MyClass.prototype.method.call()` | Medium | Prototype-based inheritance |
| **Hoisted Function References** | ❌ Missing | Calling functions before their declaration | Medium | JavaScript hoisting behavior |
| **Conditional Scoping** | ❌ Missing | Variables declared in `if` blocks, `try/catch` | Medium | Block-level scope tracking |

### Advanced Resolution Features Missing

| Feature | Description | Example | Complexity |
|---------|-------------|---------|------------|
| **Cross-file Resolution** | Resolving references across module boundaries | Import/export chains | High |
| **Type-aware Resolution** | Using TypeScript type information for resolution | Interface method calls | High |
| **Generic Type Resolution** | Resolving generic function/class usage | `Array<T>.map()` resolution | High |
| **Control Flow Analysis** | Understanding variable assignments in control flow | Conditional assignments affecting resolution | High |
| **Dead Code Detection** | Identifying unreachable or unused references | Unreferenced function detection | Medium |

### Resolution Output Limitations

| Current Output | Missing Information | Impact |
|---------------|--------------------|---------| 
| **Name-only matching** | Scope context, exact definition location | Cannot distinguish between same-named symbols |
| **Unresolved/Resolved binary** | Confidence levels, partial matches | All-or-nothing resolution |
| **Local scope only** | Cross-module relationships | Cannot build complete dependency graphs |
| **Static analysis only** | Runtime behavior insights | Missing dynamic usage patterns |

### Critical Note on Resolution Capabilities

> **The resolver is extremely limited** and only performs basic name-based matching:
> - **Only 3 resolution types**: Simple function calls, method calls, and constructor calls
> - **Only works if exactly 1 definition exists** with the matching name (no ambiguity handling)
> - **No scope awareness**: Variables with the same name in different scopes are treated as identical
> - **No context awareness**: `this.method()` calls are not resolved based on containing class
> - **No assignment tracking**: `x = new Service(); x.method()` does not link `x.method()` to the Service class
> - **No import resolution**: Imported symbols are never connected to their usage
> - **No property resolution**: Object property access is never resolved to definitions

**What this currently means**: This approach represents a deliberate trade-off between implementation complexity and practical utility: We get broad coverage of function/method/constructor usage patterns, and immediate value for basic code exploration and dependency analysis. As well as a foundation for more sophisticated resolution later. We do sacrifice exact resolution accuracy in complex scoping scenarios, including context-aware method resolution, assignment chain tracking, and import-based symbol resolution.

