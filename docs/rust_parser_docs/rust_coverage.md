# Rust Definition Coverage

This document outlines the coverage of Rust definition types in the parser. For a detailed analysis, see [Detailed Analysis of Rust Definition Coverage](./definitions_analysis.md).

| Definition Type | Covered |
|---|---|
| Struct | ✅ |
| Enum | ✅ |
| Union | ✅ |
| Trait | ✅ |
| Function | ✅ |
| Constant | ✅ |
| Static | ✅ |
| Type Alias | ✅ |
| Module | ✅ |
| Macro | ✅ |
| Derive Attribute | ✅ |
| `extern crate` | ❌ |
| `extern` block | ❌ |
| `impl` block | ⚠️ |

**Legend:**
*   ✅: Fully covered
*   ⚠️: Partially covered or handled differently (see detailed analysis)
*   ❌: Not covered