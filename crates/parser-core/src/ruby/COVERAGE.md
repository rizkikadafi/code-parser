# Ruby Definitions Coverage

This document provides an overview of Ruby definitions that are currently captured by our parser, along with definitions that should be added in future iterations.

## Currently Supported Definitions

| Definition Type | Status | Description | Example | Environment Variables | FQN Support |
|----------------|--------|-------------|---------|---------------------|-------------|
| **Class** | ✅ Supported | Class definitions with inheritance | `class User < ActiveRecord::Base` | `CLASS_DEF_NAME` | ✅ Full |
| **Module** | ✅ Supported | Module definitions and namespaces | `module Authentication` | `MODULE_DEF_NAME` | ✅ Full |
| **Method** | ✅ Supported | Instance and class method definitions | `def authenticate(user, password)` | `METHOD_DEF_NAME` | ✅ Full |
| **Singleton Method** | ✅ Supported | Class methods and singleton methods | `def self.find_by_email(email)` | `SINGLETON_METHOD_DEF_NAME` | ✅ Full |
| **Constant** | ✅ Supported | Constant assignments (excluding lambdas) | `API_VERSION = "v1"` | `CONSTANT_NAME`, `CONSTANT_VALUE` | ✅ Full |
| **Lambda** | ✅ Supported | Lambda expressions assigned to variables/constants | `VALIDATOR = lambda { \|x\| x > 0 }` | `LAMBDA_DEF`, `LAMBDA_CONSTANT_NAME`, `LAMBDA_VARIABLE_NAME`, `LAMBDA_INSTANCE_VAR`, `LAMBDA_CLASS_VAR` | Partial |
| **Block** | ✅ Supported | Do/end blocks with parameters (excluding lambda blocks) | `[1,2,3].each do \|item\|` | `BLOCK_DEF`, `BLOCK_PARAMS` | Partial |
| **Proc** | ✅ Supported | Proc.new expressions | `Proc.new { \|x\| x + 1 }` | `PROC_DEF` | Partial |
| **Attribute** | ✅ Supported | attr_reader, attr_writer, attr_accessor | `attr_reader :name, :email` | `ATTR_METHOD`, `ATTR_SYMBOL`, `ATTR_STRING` | Partial |

## Missing Definitions (Future Roadmap)

| Definition Type | Priority | Description | Example | Complexity | Notes |
|----------------|----------|-------------|---------|------------|-------|
| **Alias** | 🔴 High | Method and constant aliases | `alias new_method old_method` | Low | Essential for method resolution |
| **Alias Method** | 🔴 High | Dynamic method aliasing | `alias_method :new_name, :old_name` | Medium | Common in Rails/metaprogramming |
| **Include** | 🔴 High | Module inclusion | `include Enumerable` | Medium | Critical for inheritance tracking |
| **Extend** | 🔴 High | Module extension | `extend ClassMethods` | Medium | Critical for singleton methods |
| **Prepend** | 🟡 Medium | Module prepending | `prepend Authentication` | Medium | Modern Ruby feature |
| **Define Method** | 🟡 Medium | Dynamic method definition | `define_method(:name) { |args| }` | High | Metaprogramming pattern |
| **Instance Variables** | 🟡 Medium | Instance variable assignments | `@user = User.new` | Low | Useful for state tracking |
| **Class Variables** | 🟡 Medium | Class variable assignments | `@@count = 0` | Low | Less common but important |
| **Global Variables** | 🟢 Low | Global variable assignments | `$global_config = {}` | Low | Generally discouraged |
| **Visibility Modifiers** | 🔴 High | Method visibility declarations | `private :method_name` | Medium | Essential for API analysis |
| **Rescue Clauses** | 🟢 Low | Exception handling blocks | `rescue StandardError => e` | Medium | Error handling patterns |
| **Yield** | 🟢 Low | Block yield statements | `yield(value)` | Low | Block control flow |
| **Super** | 🟡 Medium | Super method calls | `super(args)` | Medium | Inheritance patterns |
| **Delegation** | 🟡 Medium | Method delegation | `delegate :name, to: :user` | High | Rails-specific pattern |

## Definition Categories

### **Core Language Constructs** ✅ Complete
- Classes, Modules, Methods, Constants
- These form the backbone of Ruby's object model and are fully supported

### **Metaprogramming Features** 🔄 Partial
- **Supported**: Lambda, Proc, Block, Attribute declarations
- **Missing**: define_method, alias_method, method visibility modifiers

### **Module System** 🔄 Partial  
- **Supported**: Module definitions
- **Missing**: include, extend, prepend statements

### **Variable Systems** 🔄 Partial
- **Supported**: Constants
- **Missing**: Instance variables, class variables, global variables

### **Framework-Specific** ❌ Not Started
- Rails delegation patterns
- ActiveRecord associations
- Callback definitions

## Testing Coverage

| Definition Type | Unit Tests | Integration Tests | Edge Cases | Complex Examples |
|----------------|------------|-------------------|------------|------------------|
| Class | ✅ | ✅ | ✅ | ✅ |
| Module | ✅ | ✅ | ✅ | ✅ |
| Method | ✅ | ✅ | ✅ | ✅ |
| Singleton Method | ✅ | ✅ | ✅ | ✅ |
| Constant | ✅ | ✅ | ✅ | ✅ |
| Lambda | ✅ | ✅ | ✅ | ✅ |
| Block | ✅ | ✅ | ✅ | ✅ |
| Proc | ✅ | ✅ | ✅ | ✅ |
| Attribute | ✅ | ✅ | ✅ | ✅ |

## Implementation Notes

### Current Architecture Strengths
- **Type-safe environment variable handling**: Uses const strings to prevent typos
- **Rich FQN metadata**: Each FQN part includes AST node kind and byte range information  
- **Unified extraction pipeline**: Single entry point handles all definition types
- **Comprehensive rule matching**: YAML rules capture complex AST patterns
- **Semantic definition filtering**: Lambdas only captured when assigned to named entities (not standalone expressions)

### Current Limitations
- **No alias resolution**: Cannot trace method aliases to original definitions
- **No module inclusion tracking**: Cannot resolve included/extended methods
- **No dynamic method detection**: Cannot capture define_method patterns
- **No visibility tracking**: Cannot determine private/protected/public scope

### Future Enhancement Areas
1. **Alias Resolution System**: Track method and constant aliases for complete call graph
2. **Module Inclusion Tracker**: Build inheritance chains for included/extended modules
3. **Dynamic Method Detection**: Parse metaprogramming patterns for define_method
4. **Visibility Scope Tracking**: Capture method visibility for API boundary analysis
5. **Framework Integration**: Add Rails-specific patterns (associations, callbacks, etc.)

## Usage Examples

See the comprehensive test suite in `definitions.rs` for detailed examples of each supported definition type, including:
- Basic usage patterns
- Complex nested scenarios  
- Edge cases and error conditions
- FQN computation verification
- Environment variable capture validation 