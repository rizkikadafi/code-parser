// =============================================================================
// JAVASCRIPT REFERENCE RESOLUTION STRESS TEST
// =============================================================================
// Tests reference resolution in JavaScript without type information

// =============================================================================
// BASIC VARIABLE REFERENCES AND HOISTING
// =============================================================================

// Global declarations
var globalVar = "global";
let globalLet = "global let";
const globalConst = "global const";

function basicReferences() {
    // Reference before declaration (hoisting test)
    console.log(hoistedVar); // -> hoistedVar (undefined due to hoisting)
    console.log(hoistedFunction()); // -> hoistedFunction (function declaration)
    
    var hoistedVar = "hoisted value";
    
    function hoistedFunction() {
        return "hoisted function";
    }
    
    // Reference after declaration
    return hoistedVar; // -> hoistedVar (local scope)
}

// =============================================================================
// SCOPE CHAIN AND CLOSURES
// =============================================================================

function createComplexClosure() {
    let outerVar = "outer";
    var outerVarFunction = "outer function scoped";
    
    function innerFunction() {
        let innerVar = "inner";
        
        // References to outer scope
        console.log(outerVar); // -> outerVar (closure)
        console.log(outerVarFunction); // -> outerVarFunction (closure)
        
        return function deepestFunction(param) {
            // References through multiple closure levels
            return outerVar + innerVar + param; // -> outerVar (grandparent), innerVar (parent), param (current)
        };
    }
    
    return innerFunction;
}

// =============================================================================
// VARIABLE SHADOWING COMPLEXITY
// =============================================================================

let shadowTest = "global";

function shadowingScenarios() {
    var shadowTest = "function scoped"; // Shadows global
    
    if (true) {
        let shadowTest = "block scoped"; // Shadows function scope
        console.log(shadowTest); // -> shadowTest (block scope)
        
        {
            const shadowTest = "nested block"; // Shadows block scope
            console.log(shadowTest); // -> shadowTest (nested block)
        }
        
        console.log(shadowTest); // -> shadowTest (block scope again)
    }
    
    console.log(shadowTest); // -> shadowTest (function scope)
    
    function nestedFunction() {
        let shadowTest = "nested function"; // Shadows parent function scope
        return shadowTest; // -> shadowTest (nested function scope)
    }
    
    return nestedFunction;
}

// =============================================================================
// FUNCTION EXPRESSIONS AND REFERENCES
// =============================================================================

// Function expression references
const functionExpression = function namedExpression(x) {
    if (x > 0) {
        return namedExpression(x - 1); // -> namedExpression (function name, only visible inside)
    }
    return x; // -> x (parameter)
};

// Arrow function references
const arrowFunction = (param1, param2) => {
    return param1 + param2; // -> param1, param2 (parameters)
};

// Immediately Invoked Function Expression
(function iife(global) {
    let local = "iife local";
    global.iifeProp = local; // -> global (parameter), local (local variable)
})(window || global);

// =============================================================================
// OBJECT METHOD REFERENCES
// =============================================================================

const objectWithMethods = {
    property: "object property",
    
    regularMethod: function() {
        return this.property; // -> this (object context), property (object property)
    },
    
    arrowMethod: () => {
        // Arrow function - 'this' is lexical, not object
        return this; // -> this (lexical scope, likely global)
    },
    
    shorthandMethod() {
        return this.property; // -> this (object context), property (object property)
    },
    
    methodWithParams(param) {
        return this.property + param; // -> this (object), property (object property), param (parameter)
    }
};

// =============================================================================
// COMPLEX DESTRUCTURING REFERENCES
// =============================================================================

function destructuringComplexity() {
    const sourceObject = {
        a: 1,
        b: { 
            c: 2, 
            d: { e: 3 } 
        },
        f: [4, 5, 6]
    };
    
    const sourceArray = [10, 20, [30, 40], { nested: 50 }];
    
    // Object destructuring with aliasing
    const { a, b: { c, d: { e: renamed } }, f: [first, ...restArray] } = sourceObject;
    // -> sourceObject (source), a/c/renamed/first/restArray (destructured variables)
    
    // Array destructuring with nesting
    const [x, y, [nested1, nested2], { nested: nestedProp }] = sourceArray;
    // -> sourceArray (source), x/y/nested1/nested2/nestedProp (destructured variables)
    
    // Using destructured variables
    console.log(a + c + renamed + first + x + y + nested1 + nested2 + nestedProp);
    // -> all destructured variables
    
    // Destructuring in parameters
    function withDestructuredParams({ prop1, prop2 = prop1 }, [item1, item2]) {
        return prop1 + prop2 + item1 + item2; // -> all parameter destructured variables
    }
    
    return { a, c, renamed, first, restArray, x, y, nested1, nested2, nestedProp };
}

// =============================================================================
// MODULE PATTERN REFERENCES
// =============================================================================

const ModulePattern = (function() {
    let privateVar = "private";
    let privateCounter = 0;
    
    function privateFunction() {
        return privateVar; // -> privateVar (module scope)
    }
    
    return {
        publicMethod: function() {
            privateCounter++; // -> privateCounter (module scope)
            return privateFunction(); // -> privateFunction (module scope)
        },
        
        getCounter: function() {
            return privateCounter; // -> privateCounter (module scope)
        },
        
        setPrivate: function(value) {
            privateVar = value; // -> privateVar (module scope), value (parameter)
        }
    };
})();

// =============================================================================
// PROTOTYPE AND CONSTRUCTOR REFERENCES
// =============================================================================

function Constructor(initialValue) {
    this.value = initialValue; // -> this (instance), initialValue (parameter)
    this.method = function() {
        return this.value; // -> this (instance), value (instance property)
    };
}

Constructor.prototype.prototypeMethod = function() {
    return this.value; // -> this (instance), value (instance property)
};

Constructor.staticMethod = function() {
    return "static"; // Static method on constructor
};

// Using constructor
function useConstructor() {
    const instance = new Constructor("test"); // -> Constructor (constructor reference)
    
    const result = instance.method(); // -> instance (variable), method (instance method)
    const protoResult = instance.prototypeMethod(); // -> instance (variable), prototypeMethod (prototype method)
    const staticResult = Constructor.staticMethod(); // -> Constructor (constructor), staticMethod (static method)
    
    return { result, protoResult, staticResult }; // -> all local variables
}

// =============================================================================
// CLASS REFERENCES (ES6+)
// =============================================================================

class BaseClass {
    constructor(value) {
        this.baseValue = value; // -> this (instance), value (parameter)
    }
    
    baseMethod() {
        return this.baseValue; // -> this (instance), baseValue (instance property)
    }
    
    static staticBaseMethod() {
        return "static base";
    }
}

class DerivedClass extends BaseClass { // -> BaseClass (extends reference)
    constructor(value, extra) {
        super(value); // -> super (parent constructor), value (parameter)
        this.extra = extra; // -> this (instance), extra (parameter)
    }
    
    derivedMethod() {
        const base = super.baseMethod(); // -> super (parent), baseMethod (parent method)
        return base + this.extra; // -> base (local variable), this (instance), extra (instance property)
    }
    
    static staticDerivedMethod() {
        const baseResult = super.staticBaseMethod(); // -> super (parent class), staticBaseMethod (parent static)
        return baseResult + " derived"; // -> baseResult (local variable)
    }
}

// =============================================================================
// CALLBACK AND HIGHER-ORDER FUNCTION REFERENCES
// =============================================================================

function higherOrderFunction(callback, data) {
    const processed = callback(data); // -> callback (parameter), data (parameter)
    return processed; // -> processed (local variable)
}

function useHigherOrder() {
    const numbers = [1, 2, 3, 4, 5];
    
    // Method references
    const doubled = numbers.map(function(num) {
        return num * 2; // -> num (callback parameter)
    });
    
    const filtered = numbers.filter(num => num > 3); // -> numbers (closure), num (parameter)
    
    // Custom callback
    const result = higherOrderFunction(function(item) {
        return item.toString(); // -> item (callback parameter)
    }, 42);
    
    return { doubled, filtered, result }; // -> all local variables
}

// =============================================================================
// EVENT HANDLER REFERENCES
// =============================================================================

function setupEventHandlers() {
    const button = document.getElementById('myButton');
    const state = { count: 0 };
    
    // Function reference as event handler
    function clickHandler(event) {
        state.count++; // -> state (closure), count (property)
        console.log(event.target); // -> event (parameter), target (property)
    }
    
    // Arrow function as event handler
    const mouseHandler = (event) => {
        console.log(event.type); // -> event (parameter), type (property)
        console.log(state.count); // -> state (closure), count (property)
    };
    
    // Inline function
    button.addEventListener('click', function(e) {
        clickHandler(e); // -> clickHandler (closure), e (parameter)
    });
    
    button.addEventListener('mouseover', mouseHandler); // -> button (variable), mouseHandler (variable)
}

// =============================================================================
// DYNAMIC PROPERTY ACCESS
// =============================================================================

function dynamicPropertyAccess() {
    const obj = { 
        prop1: "value1", 
        prop2: "value2",
        'special-key': "special value"
    };
    
    const key = "prop1";
    const computedKey = "prop" + "2";
    
    // Various property access patterns
    const value1 = obj.prop1; // -> obj (variable), prop1 (property)
    const value2 = obj[key]; // -> obj (variable), key (variable as property)
    const value3 = obj[computedKey]; // -> obj (variable), computedKey (variable as property)
    const value4 = obj['special-key']; // -> obj (variable)
    
    // Dynamic method calls
    const methodName = "toString";
    const result = obj[methodName](); // -> obj (variable), methodName (variable as method)
    
    return { value1, value2, value3, value4, result }; // -> all local variables
}

// =============================================================================
// TEMPORAL DEAD ZONE REFERENCES
// =============================================================================

function temporalDeadZoneTest() {
    // This would throw ReferenceError if executed
    // console.log(letVar); // -> letVar (temporal dead zone)
    // console.log(constVar); // -> constVar (temporal dead zone)
    
    let letVar = "let value";
    const constVar = "const value";
    
    // These references work
    console.log(letVar); // -> letVar (defined)
    console.log(constVar); // -> constVar (defined)
    
    {
        // Nested scope with same names
        let letVar = "nested let"; // Shadows parent scope
        console.log(letVar); // -> letVar (block scope)
    }
    
    console.log(letVar); // -> letVar (function scope again)
}

// =============================================================================
// COMPLEX EXPRESSION REFERENCES
// =============================================================================

function complexExpressions() {
    const a = 10;
    const b = 20;
    const arr = [1, 2, 3];
    const obj = { x: 5, y: 10 };
    
    // Complex binary expressions
    const result1 = a + b * arr.length + obj.x; // -> a, b, arr (length), obj (x)
    
    // Conditional expressions
    const result2 = a > b ? arr[0] : obj.y; // -> a, b, arr (index 0), obj (y)
    
    // Logical expressions with short-circuiting
    const result3 = obj && obj.x && arr && arr[0]; // -> obj (multiple), arr (multiple)
    
    // Function call in expression
    const result4 = Math.max(a, b, ...arr); // -> a, b, arr (spread)
    
    return { result1, result2, result3, result4 }; // -> all local variables
}

// =============================================================================
// TRY-CATCH REFERENCES
// =============================================================================

function tryCatchReferences() {
    let outsideVar = "outside";
    
    try {
        let tryVar = "try block";
        console.log(outsideVar); // -> outsideVar (parent scope)
        console.log(tryVar); // -> tryVar (try block scope)
        
        throw new Error("test error");
    } catch (error) {
        console.log(error.message); // -> error (catch parameter), message (property)
        console.log(outsideVar); // -> outsideVar (parent scope)
        
        let catchVar = "catch block";
        console.log(catchVar); // -> catchVar (catch block scope)
    } finally {
        console.log(outsideVar); // -> outsideVar (parent scope)
        
        let finallyVar = "finally block";
        console.log(finallyVar); // -> finallyVar (finally block scope)
    }
}

// =============================================================================
// GENERATOR AND ASYNC REFERENCES
// =============================================================================

function* generatorFunction(param) {
    let localVar = "generator local";
    
    yield param; // -> param (parameter)
    yield localVar; // -> localVar (local variable)
    
    const received = yield* anotherGenerator(); // -> anotherGenerator (function reference)
    return received; // -> received (local variable)
}

function* anotherGenerator() {
    yield "from another generator";
}

async function asyncFunction(param) {
    let localVar = "async local";
    
    try {
        const result = await Promise.resolve(param); // -> param (parameter)
        return result + localVar; // -> result, localVar (local variables)
    } catch (error) {
        console.error(error); // -> error (catch parameter)
        throw error; // -> error (catch parameter)
    }
}

// =============================================================================
// LOOP VARIABLE REFERENCES
// =============================================================================

function loopReferences() {
    const items = ['a', 'b', 'c'];
    const obj = { x: 1, y: 2, z: 3 };
    
    // For loop with var (function scoped)
    for (var i = 0; i < items.length; i++) { // -> items (closure), length (property), i (loop variable)
        console.log(items[i]); // -> items (closure), i (loop variable)
    }
    
    // For loop with let (block scoped)
    for (let j = 0; j < items.length; j++) { // -> items (closure), j (loop variable)
        console.log(items[j]); // -> items (closure), j (loop variable)
    }
    
    // For-of loop
    for (const item of items) { // -> items (closure), item (loop variable)
        console.log(item); // -> item (loop variable)
    }
    
    // For-in loop
    for (const key in obj) { // -> obj (closure), key (loop variable)
        console.log(obj[key]); // -> obj (closure), key (loop variable)
    }
    
    // Loop variables in callbacks
    const callbacks = [];
    for (let k = 0; k < 3; k++) { // -> k (loop variable)
        callbacks.push(function() {
            return k; // -> k (closure from loop)
        });
    }
    
    return callbacks; // -> callbacks (local variable)
}

// =============================================================================
// COMPUTED PROPERTY AND METHOD NAMES
// =============================================================================

function computedPropertiesAndMethods() {
    const methodName = "dynamicMethod";
    const propName = "dynamicProp";
    
    const obj = {
        [propName]: "dynamic property value", // -> propName (computed property)
        
        [methodName]() { // -> methodName (computed method name)
            return this[propName]; // -> this (object), propName (computed property access)
        },
        
        [`${methodName}2`]() { // -> methodName (template literal)
            return "method 2";
        }
    };
    
    // Accessing computed properties and methods
    const value = obj[propName]; // -> obj (variable), propName (computed access)
    const result = obj[methodName](); // -> obj (variable), methodName (computed method call)
    
    return { value, result }; // -> value, result (local variables)
}

// Export some functions for module testing
if (typeof module !== 'undefined' && module.exports) {
    module.exports = {
        basicReferences, // -> basicReferences (function reference)
        createComplexClosure, // -> createComplexClosure (function reference)
        DerivedClass, // -> DerivedClass (class reference)
        ModulePattern // -> ModulePattern (object reference)
    };
}