# Go Parser Coverage

This document provides an overview of Go definitions and features that are currently captured by our parser, along with definitions that should be added in future iterations.

> See the [Go Parser Overview](go_parser_overview.md) documentation for how the parser works.

## Currently Supported Definitions

| Definition Type | Status | Description | Example | FQN Support |
|----------------|--------|-------------|---------|-------------|
| **Function** | ✅ Supported | Function declarations | `func Add(a, b int) int` | ✅ Full |
| **Method** | ✅ Supported | Method declarations with receiver | `func (p *Person) Greet() string` | ✅ Full |
| **Struct** | ✅ Supported | Struct type declarations | `type Person struct { Name string }` | ✅ Full |
| **Interface** | ✅ Supported | Interface type declarations | `type Reader interface { Read() }` | ✅ Full |
| **Type Alias** | ✅ Supported | Type alias and named type declarations | `type MyInt int` | ✅ Full |
| **Constant** | ✅ Supported | Constant declarations | `const Pi = 3.14` | ✅ Full |
| **Variable** | ✅ Supported | Package-level variable declarations | `var count int` | ✅ Full |
| **Generic Type** | ✅ Supported | Generic type declarations (Go 1.18+) | `type Stack[T any] struct { items []T }` | ✅ Full |
| **Generic Function** | ✅ Supported | Generic function declarations (Go 1.18+) | `func Map[T, U any](slice []T, f func(T) U) []U` | ✅ Full |

## Supported Features

### Function and Method Signatures
| Feature | Status | Description | Example |
|---------|--------|-------------|---------|
| **Parameters** | ✅ Supported | Function/method parameters with types | `func Add(a, b int)` |
| **Variadic Parameters** | ✅ Supported | Variable-length parameters | `func Sum(numbers ...int)` |
| **Multiple Parameters** | ✅ Supported | Multiple parameters with shared type | `func Add(a, b, c int)` |
| **Unnamed Parameters** | ✅ Supported | Parameters without names | `func Process(string, int)` |
| **Return Types** | ✅ Supported | Single or multiple return types | `func Divide(a, b int) (int, error)` |
| **Named Returns** | ✅ Supported | Named return values | `func Divide(a, b int) (result int, err error)` |
| **Type Parameters** | ✅ Supported | Generic type parameters with constraints | `func Map[T, U any](...)` |

### Struct Features
| Feature | Status | Description | Example |
|---------|--------|-------------|---------|
| **Struct Fields** | ✅ Supported | Named struct fields with types | `type User struct { Name string }` |
| **Struct Tags** | ✅ Supported | Field tags for metadata | `Name string \`json:"name"\`` |
| **Multiple Fields** | ✅ Supported | Multiple fields with shared type | `X, Y int` |
| **Embedded Fields** | ✅ Supported | Embedded types (composition) | `type Extended struct { Base }` |
| **Generic Structs** | ✅ Supported | Struct with type parameters | `type Pair[K, V any] struct { key K; value V }` |

### Interface Features
| Feature | Status | Description | Example |
|---------|--------|-------------|---------|
| **Interface Methods** | ✅ Supported | Method specifications | `Read(p []byte) (n int, err error)` |
| **Embedded Interfaces** | ✅ Supported | Embedded interface types | `interface { io.Reader; Close() }` |
| **Generic Interfaces** | ✅ Supported | Interface with type parameters | `type Comparable[T any] interface { Compare(T) int }` |

### Import Features
| Feature | Status | Description | Example |
|---------|--------|-------------|---------|
| **Standard Imports** | ✅ Supported | Standard library imports | `import "fmt"` |
| **External Imports** | ✅ Supported | Third-party package imports | `import "github.com/user/repo"` |
| **Local Imports** | ✅ Supported | Relative/local package imports | `import "./local"` |
| **Grouped Imports** | ✅ Supported | Multiple imports in parentheses | `import ( "fmt"; "os" )` |
| **Aliased Imports** | ✅ Supported | Import with custom alias | `import f "fmt"` |
| **Blank Imports** | ✅ Supported | Side-effect only imports | `import _ "database/sql"` |
| **Dot Imports** | ✅ Supported | Imports into current namespace | `import . "math"` |

### Documentation and Metadata
| Feature | Status | Description | Example |
|---------|--------|-------------|---------|
| **Docstrings** | ✅ Supported | Documentation comments | `// HelloWorld greets the world` |
| **Multi-line Docstrings** | ✅ Supported | Multiple comment lines | `// Line 1\n// Line 2` |
| **Package Detection** | ✅ Supported | Extract package name from source | `package main` |
| **FQN Generation** | ✅ Supported | Fully qualified name construction | `main.HelloWorld`, `models.User.GetEmail` |

### Type System
| Feature | Status | Description | Example |
|---------|--------|-------------|---------|
| **Pointer Receivers** | ✅ Supported | Method receivers with pointer types | `func (p *Person) Save()` |
| **Value Receivers** | ✅ Supported | Method receivers with value types | `func (p Person) String()` |
| **Type Constraints** | ✅ Supported | Generic type constraints | `[T comparable]`, `[T any]` |
| **Multiple Type Parameters** | ✅ Supported | Multiple generic parameters | `[K comparable, V any]` |

## Partially Supported Definitions

| Definition Type | Status | Description | Example | Limitations |
|----------------|--------|-------------|---------|-------------|
| **Method Overloading** | ⚠️ Not Applicable | Go doesn't support method overloading | N/A | Go language limitation |

### Reference Tracking
| Feature | Status | Description | Example |
|---------|--------|-------------|---------|
| **Function Calls** | ✅ Supported | Track function invocations | `fmt.Println()`, `processData()` |
| **Method Calls** | ✅ Supported | Track method invocations on objects | `user.GetEmail()`, `person.Save()` |
| **Struct Instantiation** | ✅ Supported | Track struct literal creation | `Person{Name: "Alice"}`, `&User{ID: 1}` |
| **Variable References** | ⚠️ Partial | Basic identifier references (captures many but may have false positives) | `count + 1`, `status == Active` |
| **Type References** | ⚠️ Partial | Type references in declarations (captures some but incomplete) | `var user User`, `int64(value)` |

## Unsupported Definitions (Future Roadmap)

| Definition Type | Description | Example | Complexity | Notes |
|----------------|-------------|---------|------------|-------|
| **Local Functions** | Function declarations inside other functions | `func outer() { func inner() {} }` | High | Requires scope tracking |
| **Labels** | Labels for goto statements | `Label: for { ... }` | Low | Rarely used |
| **Select Cases** | Cases in select statements | `case msg := <-ch:` | Medium | Channel operation tracking |
| **Type Assertions** | Type assertion expressions (in references) | `value.(string)` | Medium | Type inference needed |
| **Type Switches** | Type switch statements | `switch v := x.(type)` | Medium | Type inference needed |

## FQN (Fully Qualified Name) Format

The Go parser generates FQNs in the following formats:

- **Functions**: `package.FunctionName` (e.g., `main.HelloWorld`)
- **Methods**: `package.Type.MethodName` (e.g., `models.User.GetEmail`)
  - Pointer receivers are cleaned: `*User` → `User`
- **Structs/Interfaces**: `package.TypeName` (e.g., `models.Person`)
- **Constants/Variables**: `package.Name` (e.g., `main.Version`)

## Import Classification

Imports are automatically classified into three categories:

1. **Standard Library**: Single-segment paths or multi-segment without domain
   - Examples: `fmt`, `net/http`, `encoding/json`

2. **External Packages**: Imports with domain names
   - Examples: `github.com/user/repo`, `golang.org/x/tools`, `gopkg.in/yaml.v2`

3. **Local Packages**: Relative imports
   - Examples: `./internal`, `../utils`

## Test Coverage

The Go parser includes comprehensive test coverage for:

- ✅ Basic function and method parsing
- ✅ Struct with fields and tags
- ✅ Embedded struct fields
- ✅ Interface with methods
- ✅ Function signatures with variadic parameters
- ✅ Named return values
- ✅ Generic types and functions
- ✅ Multiple type parameters
- ✅ Import classification
- ✅ Docstring extraction
- ✅ FQN generation
- ✅ Reference tracking (function calls, method calls, struct instantiation)
- ✅ Chained method calls
- ✅ Nested function calls
- ✅ Pointer and value receiver method calls
- ✅ Comprehensive fixture file parsing

## Known Limitations

1. **Heuristic-Based Classification**: Function calls vs. method calls are distinguished using heuristics (common package names, expression complexity). Without semantic analysis, some edge cases may be misclassified. For example:
   - `fmt.Println()` correctly identified as function call (package.Function)
   - `user.GetEmail()` correctly identified as method call (variable.Method)
   - Custom package names not in the common list may be misclassified

2. **Variable and Type References**: Variable and type reference extraction is basic and may include false positives (e.g., identifiers in definition contexts). This is a limitation of syntax-only analysis without semantic information.

3. **No Local Function Support**: Functions declared inside other functions are not currently extracted as separate definitions.

4. **No Parameter Type Resolution**: While parameter types are captured as strings, there's no type resolution or inference system in place.

5. **No Scope Tracking**: Variable and constant scopes are not tracked (package-level vs. block-level).

6. **Limited Method Resolution**: When methods have pointer receivers, the receiver type is stored as-is (e.g., `*User`) but cleaned during FQN generation.
