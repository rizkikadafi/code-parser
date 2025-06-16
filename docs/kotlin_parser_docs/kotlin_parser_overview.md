# Kotlin Parser Documentation

This document provides a high-level overview of the Kotlin parser implementation, including the parsing flow, data structures, and how definitions are extracted with Fully Qualified Names (FQNs).

## Table of Contents

- [High-Level Overview](#high-level-overview)
- [Coverage](#coverage)
- [Architecture Components](#architecture-components)
- [Data Flow](#data-flow)
- [FQN Map and Node Index Building](#fqn-map-and-node-index-building)
- [Definition Extraction](#definition-extraction)
- [Variable Captures](#variable-captures)

## High-Level Overview

The Kotlin parser extracts structured information about Kotlin code definitions (classes, functions, properties, etc.) and computes their Fully Qualified Names (FQNs) with rich metadata. It combines AST parsing, rule-based pattern matching, and semantic analysis.

## Coverage

The Kotlin parser supports the following definition types:

- Packages
- Classes
- Functions (including extension functions)
- Properties
- Companion Objects
- Constructors (primary and secondary)

## Files and Organization

```
src/kotlin/
├── README.md                          # Documentation
├── mod.rs                             # Module exports
├── kotlin_ast.rs                      # YAML rules loading and configuration
├── fqn.rs                            # FQN computation and metadata
├── definitions.rs                     # Definition extraction and classification  
├── analyzer.rs                       # Main API and result aggregation
├── rules/
│   └── definitions.yaml              # YAML rule definitions
└── fixtures/                         # Test fixtures
    ├── ComprehensiveKotlinDefinitions.kt   # Complete definition type coverage
    ├── JetbrainsExtensionSample.kt   # JetBrains IDE extension example
    └── EclipseExtensionSample.kt     # Eclipse IDE extension example
```

## Architecture Components

```mermaid
graph TB
    A[Kotlin Source Code] --> B[Tree-sitter Parser]
    B --> C[AST]
    C --> D[YAML Rules Engine]
    C --> E[FQN Map Builder]
    D --> F[Rule Matches]
    E --> G[Node Index Map]
    E --> H[Kotlin FQN Map]
    F --> I[Definition Extractor]
    G --> I
    H --> I
    I --> J[Kotlin Analysis Result]
    
    subgraph "Core Components"
        K[kotlin_ast.rs - Rules & Config]
        L[fqn.rs - FQN Computation]
        M[definitions.rs - Definition Extraction]
        N[analyzer.rs - Main API]
    end
    
    K -.-> D
    L -.-> E
    M -.-> I
    N -.-> J
```

### How It Works (High Level)

The Kotlin parser operates in **two tracks** that eventually merge:

#### **Track 1: Structural Analysis (FQN Building)**
1. **AST Traversal** - Walk through every node in the parsed Kotlin code
2. **Scope Tracking** - Maintain a stack of current scope (packages, classes, functions)
3. **FQN Generation** - For each definition node, build its fully qualified name from the scope stack
4. **Metadata Collection** - Capture AST node types, byte ranges, and extension function receiver types
5. **Index Building** - Create maps linking byte positions to FQN data

#### **Track 2: Pattern Matching (Rule Processing)**  
1. **YAML Rule Application** - Run predefined patterns against the AST
2. **Capture Variable Capture** - Extract matched node text and positions  
3. **Match Classification** - Identify which definition type each match represents

#### **Convergence: Definition Extraction**
1. **Match Processing** - For each rule match, determine the definition type
2. **FQN Lookup** - Use the match's byte position to find the corresponding FQN from Track 1
3. **Definition Assembly** - Combine rule match data with FQN metadata
4. **Result Aggregation** - Organize all definitions into a structured analysis result

### Component Responsibilities

| Component | Responsibility | Key Types |
|-----------|---------------|-----------|
| **`kotlin_ast.rs`** | YAML rule loading, rule-to-kind mapping | `KotlinMatchKind`, `RULES_CONFIG` |
| **`fqn.rs`** | FQN computation, AST traversal, node indexing | `KotlinFqn`, `KotlinFqnMetadata`, `KotlinNodeFqnMap` |
| **`definitions.rs`** | Definition extraction, type classification | `DefinitionInfo`, `KotlinDefinitionType`, `DefinitionExtractor` |
| **`analyzer.rs`** | Main API, result aggregation | `KotlinAnalyzer`, `KotlinAnalysisResult` |

## Data Flow

The Kotlin parser follows a multi-stage pipeline:

```mermaid
sequenceDiagram
    participant Client
    participant Analyzer
    participant Parser
    participant Rules
    participant FQN
    participant Definitions
    
    Client->>Analyzer: analyze(matches, parse_result)
    Analyzer->>FQN: build_fqn_and_node_indices(ast)
    
    Note over FQN: AST Traversal Phase
    FQN->>FQN: compute_fqns_and_index_recursive()
    FQN-->>Analyzer: (kotlin_node_fqn_map, node_index_map)
    
    Analyzer->>Definitions: find_definitions(matches, kotlin_node_fqn_map)
    
    Note over Definitions: Definition Extraction Phase
    Definitions->>Definitions: extract_definition_info()
    Definitions->>FQN: find_kotlin_fqn_for_node()
    FQN-->>Definitions: KotlinFqn with metadata
    Definitions-->>Analyzer: Vec<DefinitionInfo>
    
    Analyzer-->>Client: KotlinAnalysisResult
```

## FQN Map and Node Index Building

### Data Structures

#### KotlinFqnMetadata
Contains metadata about each FQN part:

```rust
pub struct KotlinFqnMetadata {
    pub receiver_type_reference: Option<String>,  // For extension functions
}
```

#### KotlinFqnPart
A single component of an FQN with metadata:

```rust
pub type KotlinFqnPart = FQNPart<String, KotlinFqnMetadata>;

// Example: Class part for "User" class
KotlinFqnPart {
    node_type: "class".to_string(),
    node_name: "User".to_string(),
    metadata: Some(KotlinFqnMetadata {
        receiver_type_reference: None,
    })
}
```

#### KotlinFqn
Complete FQN with all parts:

```rust
pub type KotlinFqn = Fqn<KotlinFqnPart>;

// Example: "com.example.User.initialize"
KotlinFqn {
    parts: Arc<Vec<KotlinFqnPart>>[
        KotlinFqnPart { node_type: "package", node_name: "com.example", metadata: ... },
        KotlinFqnPart { node_type: "class", node_name: "User", metadata: ... },
        KotlinFqnPart { node_type: "function", node_name: "initialize", metadata: ... },
    ]
}
```

### FQN Building Algorithm

The `build_fqn_and_node_indices()` function traverses the AST and builds two data structures:

```mermaid
graph TD
    A[Start: Root AST Node] --> B[Initialize Empty Scope Stack]
    B --> C[Traverse Node Recursively]
    
    C --> D{Is Definition Node?}
    D -->|Yes| E[Extract Name & Create Metadata]
    D -->|No| F[Index Node by Byte Range]
    
    E --> G{Creates New Scope?}
    G -->|Yes| H[Push to Scope Stack]
    G -->|No| I[Build FQN from Current Scope]
    
    H --> I
    I --> J[Store in KotlinNodeFqnMap]
    J --> K[Process Children]
    
    F --> K
    K --> L{More Children?}
    L -->|Yes| C
    L -->|No| M{Was New Scope?}
    
    M -->|Yes| N[Pop from Scope Stack]
    M -->|No| O[Done with Node]
    N --> O
    
    O --> P{More Nodes?}
    P -->|Yes| C
    P -->|No| Q[Return Maps]
```

### Example: FQN Building Process

Given this Kotlin code:

```kotlin
package com.example

class User {
    val name: String
    
    constructor(name: String) {
        this.name = name
    }
    
    fun findById(id: String): User {
        // implementation
    }
}
```

The FQN building process works as follows:

#### Step-by-Step Traversal

```mermaid
graph LR
    subgraph "Scope Stack Evolution"
        A["[]<br/>Empty"] --> B["[com.example]<br/>Enter Package"]
        B --> C["[com.example, User]<br/>Enter Class"] 
        C --> D["[com.example, User, name]<br/>Enter Property"]
        D --> E["[com.example, User]<br/>Exit Property"]
        E --> F["[com.example, User, <init>]<br/>Enter Constructor"]
        F --> G["[com.example, User]<br/>Exit Constructor"]
        G --> H["[com.example, User, findById]<br/>Enter Function"]
        H --> I["[com.example, User]<br/>Exit Function"]
        I --> J["[com.example]<br/>Exit Class"]
        J --> K["[]<br/>Exit Package"]
    end
```

## Definition Extraction

Definition extraction happens after FQN building and uses YAML rule matches to identify and classify definitions.

### YAML Rules System

The `definitions.yaml` file defines patterns for each definition type:

```yaml
rule:
  any:
    # Class definition
    - kind: class_declaration
      has:
        field: type_identifier
        pattern: $CLASS_DEF_NAME
    
    # Function definition
    - kind: function_declaration
      has:
        field: simple_identifier
        pattern: $FUNCTION_DEF_NAME
    
    # Property definition
    - kind: variable_declaration
      has:
        field: simple_identifier
        pattern: $PROPERTY_DEF_NAME
```

### DefinitionExtractor Configuration

Each definition type has a dedicated extractor:

```rust
DefinitionExtractor {
    definition_type: KotlinDefinitionType::Class,
    extractor: |env| env.get("CLASS_DEF_NAME").map(|node| node.text.clone()),
    meta_vars: vec!["CLASS_DEF_NAME"],
}

DefinitionExtractor {
    definition_type: KotlinDefinitionType::Function,
    extractor: |env| env.get("FUNCTION_DEF_NAME").map(|node| node.text.clone()),
    meta_vars: vec!["FUNCTION_DEF_NAME"],
}
```

### How to Add a New Definition Type

To add support for a new Kotlin definition type, you need to make changes in **4 places**:

#### 1. Add to `KotlinDefinitionType` Enum (`definitions.rs`)
```rust
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum KotlinDefinitionType {
    // ... existing types
    YourNewType,  // Add your new type here
}
```

#### 2. Define Capture Variables (`definitions.rs`)
```rust
pub mod meta_vars {
    // ... existing vars
    pub const YOUR_NEW_TYPE_NAME: &str = "YOUR_NEW_TYPE_NAME";
}
```

#### 3. Add YAML Rule Pattern (`rules/definitions.yaml`)
```yaml
rule:
  any:
    # ... existing rules
    
    # Your new definition type
    - kind: your_ast_node_kind
      has:
        field: relevant_field
        pattern: $YOUR_NEW_TYPE_NAME
```

#### 4. Add DefinitionExtractor (`definitions.rs`)
```rust
vec![
    // ... existing extractors
    
    DefinitionExtractor {
        definition_type: KotlinDefinitionType::YourNewType,
        extractor: |env| {
            env.get("YOUR_NEW_TYPE_NAME").map(|node| {
                node.text.clone()
            })
        },
        meta_vars: vec!["YOUR_NEW_TYPE_NAME"],
    },
]
```

## Variable Captures

`ast-grep` stores the capture of each configured Pattern in `definitions.yaml` in the `env` field. Each definition captures relevant capture variables:

| Definition Type | Primary Env Vars |
|----------------|------------------|
| **Package** | `PACKAGE_NAME` |
| **Class** | `CLASS_DEF_NAME` |
| **Function** | `FUNCTION_DEF_NAME` |
| **Property** | `PROPERTY_DEF_NAME` |
| **Companion Object** | `COMPANION_OBJECT_DEF` |
| **Constructor** | `CONSTRUCTOR_DEF` |
