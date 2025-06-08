# Ruby Definitions Coverage

This document provides an overview of Ruby definitions that are currently captured by our parser, along with definitions that should be added in future iterations.

> See the [Ruby Parser](ruby_parser_overview.md) documentation for how the parser works.

## Currently Supported Definitions

| Definition Type | Status | Description | Example | Capture Variables | FQN Support |
|----------------|--------|-------------|---------|---------------------|-------------|
| **Class** | ✅ Supported | Class definitions with inheritance | `class User < ActiveRecord::Base` | `CLASS_DEF_NAME` | ✅ Full |
| **Module** | ✅ Supported | Module definitions and namespaces | `module Authentication` | `MODULE_DEF_NAME` | ✅ Full |
| **Method** | ✅ Supported | Instance and class method definitions | `def authenticate(user, password)` | `METHOD_DEF_NAME` | ✅ Full |
| **Singleton Method** | ✅ Supported | Class methods and singleton methods | `def self.find_by_email(email)` | `SINGLETON_METHOD_DEF_NAME` | ✅ Full |
| **Constant** | ✅ Supported | Constant assignments (excluding lambdas) | `API_VERSION = "v1"` | `CONSTANT_NAME`, `CONSTANT_VALUE` | ✅ Full |
| **Lambda** | ✅ Supported | Lambda expressions assigned to variables/constants | `VALIDATOR = lambda { \|x\| x > 0 }` | `LAMBDA_DEF`, `LAMBDA_CONSTANT_NAME`, `LAMBDA_VARIABLE_NAME`, `LAMBDA_INSTANCE_VAR`, `LAMBDA_CLASS_VAR` | ✅ Full |
| **Block** | ✅ Supported | Do/end blocks with parameters (excluding lambda blocks) | `[1,2,3].each do \|item\|` | `BLOCK_DEF`, `BLOCK_PARAMS` | ✅ Full |
| **Proc** | ✅ Supported | Proc.new expressions (assignments and standalone) | `Proc.new { \|x\| x + 1 }` | `PROC_DEF`, `PROC_ASSIGNMENT`, `PROC_CONSTANT_NAME`, `PROC_VARIABLE_NAME`, `PROC_INSTANCE_VAR`, `PROC_CLASS_VAR` | ✅ Full |
| **Attribute** | ✅ Supported | attr_reader, attr_writer, attr_accessor | `attr_reader :name, :email` | `ATTR_METHOD`, `ATTR_SYMBOL`, `ATTR_STRING` | ✅ Full |

## Missing Definitions (Future Roadmap)

| Definition Type | Description | Example | Complexity | Notes |
|----------------|-------------|---------|------------|-------|
| **Alias** | Method and constant aliases | `alias new_method old_method` | Low | Essential for method resolution |
| **Alias Method** | Dynamic method aliasing | `alias_method :new_name, :old_name` | Medium | Common in Rails/metaprogramming |
| **Include** | Module inclusion | `include Enumerable` | Medium | Critical for inheritance tracking |
| **Extend** | Module extension | `extend ClassMethods` | Medium | Critical for singleton methods |
| **Prepend** | Module prepending | `prepend Authentication` | Medium | Modern Ruby feature |
| **Define Method** | Dynamic method definition | `define_method(:name) { |args| }` | High | Metaprogramming pattern |
| **Instance Variables** | Instance variable assignments | `@user = User.new` | Low | Useful for state tracking |
| **Class Variables** | Class variable assignments | `@@count = 0` | Low | Less common but important |
| **Global Variables** | Global variable assignments | `$global_config = {}` | Low | Generally discouraged |
| **Visibility Modifiers** | Method visibility declarations | `private :method_name` | Medium | Essential for API analysis |
| **Rescue Clauses** | Exception handling blocks | `rescue StandardError => e` | Medium | Error handling patterns |
| **Yield** | Block yield statements | `yield(value)` | Low | Block control flow |
| **Super** | Super method calls | `super(args)` | Medium | Inheritance patterns |
| **Delegation** | Method delegation | `delegate :name, to: :user` | High | Rails-specific pattern |

## Definition Categories

### **Core Language Constructs** ✅ Complete
- Classes, Modules, Methods, Constants
- These form the backbone of Ruby's object model and are fully supported

### **Metaprogramming Features** ✅ Complete
- **Supported**: Lambda, Proc, Block, Attribute declarations
- **Missing**: define_method, alias_method, method visibility modifiers

### **Module System** 🔄 Partial  
- **Supported**: Module definitions
- **Missing**: include, extend, prepend statements

### **Variable Systems** 🔄 Partial
- **Supported**: Constants, Lambda/Proc assignments to variables (all types)
- **Missing**: Instance variables, class variables, global variables as standalone definitions

### **Framework-Specific** ❌ Not Started
- Rails delegation patterns
- ActiveRecord associations
- Callback definitions
