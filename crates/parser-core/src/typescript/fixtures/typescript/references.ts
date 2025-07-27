// eslint-disable-next-line @typescript-eslint/no-unused-vars
// @ts-nocheck
/* eslint-disable */

// =============================================================================
// TYPESCRIPT REFERENCE RESOLUTION STRESS TEST
// =============================================================================
// Tests reference resolution across scopes, types, generics, and complex patterns

// =============================================================================
// BASIC VARIABLE REFERENCES
// =============================================================================

let globalVar = "global";
const globalConst = 42;
var legacyVar = true;

function basicReferences() {
    // Reference to global
    console.log(globalVar); // -> globalVar (global scope)
    
    let localVar = "local";
    const shadow = "shadows global";
    
    // Reference to local
    return localVar; // -> localVar (function scope)
}

// =============================================================================
// SCOPE CHAIN COMPLEXITY
// =============================================================================

function outerFunction() {
    let outerVar = "outer";
    const outerConst = 100;
    
    function innerFunction() {
        let innerVar = "inner";
        
        // References across scope chain
        console.log(outerVar); // -> outerVar (parent scope)
        console.log(outerConst); // -> outerConst (parent scope)
        console.log(globalVar); // -> globalVar (global scope)
        
        function deeplyNested() {
            // References through multiple scope levels
            return outerVar + innerVar; // -> outerVar (grandparent), innerVar (parent)
        }
        
        return deeplyNested;
    }
    
    return innerFunction;
}

// =============================================================================
// SHADOWING SCENARIOS
// =============================================================================

let shadowTest = "global";

function shadowingComplexity() {
    let shadowTest = "function"; // Shadows global
    
    if (true) {
        let shadowTest = "block"; // Shadows function scope
        console.log(shadowTest); // -> shadowTest (block scope)
        
        {
            let shadowTest = "nested block"; // Shadows block scope
            console.log(shadowTest); // -> shadowTest (nested block scope)
        }
        
        console.log(shadowTest); // -> shadowTest (block scope again)
    }
    
    console.log(shadowTest); // -> shadowTest (function scope)
}

// =============================================================================
// HOISTING REFERENCES
// =============================================================================

function hoistingTest() {
    // Reference before declaration (should resolve due to hoisting)
    console.log(hoistedVar); // -> hoistedVar (undefined due to temporal dead zone)
    console.log(hoistedFunc()); // -> hoistedFunc (function declaration)
    
    var hoistedVar = "hoisted";
    
    function hoistedFunc() {
        return "function hoisted";
    }
    
    // Reference after declaration
    console.log(hoistedVar); // -> hoistedVar (defined value)
}

// =============================================================================
// FUNCTION PARAMETER REFERENCES
// =============================================================================

function parameterReferences(param1: string, param2 = param1) {
    // Reference to parameter
    console.log(param1); // -> param1 (parameter)
    console.log(param2); // -> param2 (parameter with default)
    
    // Destructured parameters
    function withDestructuring({ a, b: renamed }: { a: string; b: number }) {
        console.log(a); // -> a (destructured parameter)
        console.log(renamed); // -> renamed (aliased destructured parameter)
    }
    
    // Rest parameters
    function withRest(first: string, ...rest: number[]) {
        console.log(first); // -> first (parameter)
        console.log(rest); // -> rest (rest parameter)
    }
}

// =============================================================================
// IMPORT/EXPORT REFERENCES
// =============================================================================

import { useState as useReactState } from 'react';
import defaultExport from 'module';
import * as namespace from 'utils';

function importReferences() {
    // Reference to aliased import
    const [state, setState] = useReactState("initial"); // -> useReactState (aliased import)
    
    // Reference to default import
    const instance = defaultExport(); // -> defaultExport (default import)
    
    // Reference to namespace import
    const result = namespace.helper(); // -> namespace (namespace import), helper (member access)
}

// =============================================================================
// TYPE REFERENCES
// =============================================================================

interface User {
    id: string;
    name: string;
}

type UserWithExtra = User & { extra: boolean }; // -> User (type reference)

function typeReferences() {
    let user: User = { id: "1", name: "John" }; // -> User (type annotation)
    let enhanced: UserWithExtra = { ...user, extra: true }; // -> UserWithExtra (type annotation)
    
    // Generic type references
    function generic<T extends User>(item: T): T { // -> User (generic constraint), T (generic parameter)
        return item; // -> item (parameter), T (return type)
    }
}

// =============================================================================
// CLASS REFERENCES
// =============================================================================

class BaseClass {
    protected baseMethod() {
        return "base";
    }
}

class DerivedClass extends BaseClass { // -> BaseClass (extends reference)
    private field = "private";
    
    method() {
        // Reference to inherited method
        return this.baseMethod(); // -> this (instance), baseMethod (inherited method)
    }
    
    static staticMethod() {
        return DerivedClass.prototype; // -> DerivedClass (class reference)
    }
}

// =============================================================================
// GENERIC REFERENCES
// =============================================================================

interface GenericInterface<T, U = string> {
    process<V>(input: V): Promise<T>; // -> T (generic param), V (method generic), T (return type)
}

class GenericClass<T> implements GenericInterface<T> { // -> GenericInterface (interface reference), T (generic param)
    async process<V>(input: V): Promise<T> { // -> V (method generic), T (class generic)
        return input as unknown as T; // -> input (parameter), T (type assertion)
    }
}

function genericFunction<T extends { id: string }>(items: T[]): T[] { // -> T (generic param and usage)
    return items.filter(item => item.id.length > 0); // -> items (parameter), item (callback param), id (property access)
}

// =============================================================================
// CONDITIONAL TYPE REFERENCES
// =============================================================================

type ConditionalType<T> = T extends string ? string : number; // -> T (multiple references)

type MappedType<T> = {
    [K in keyof T]: T[K] extends Function ? never : T[K]; // -> T (multiple references), K (mapped key)
};

// =============================================================================
// NAMESPACE REFERENCES
// =============================================================================

namespace MyNamespace {
    export interface Config {
        value: string;
    }
    
    export class Service {
        private config: Config; // -> Config (namespace member reference)
        
        constructor(config: Config) { // -> Config (parameter type)
            this.config = config; // -> this (instance), config (parameter), config (assignment target)
        }
    }
    
    export namespace Nested {
        export function helper() {
            return new Service({ value: "test" }); // -> Service (outer namespace reference)
        }
    }
}

function useNamespace() {
    const service = new MyNamespace.Service({ value: "config" }); // -> MyNamespace (namespace), Service (member)
    const result = MyNamespace.Nested.helper(); // -> MyNamespace (namespace), Nested (sub-namespace), helper (function)
}

// =============================================================================
// ENUM REFERENCES
// =============================================================================

enum Status {
    Pending = "pending",
    Approved = "approved"
}

const enum ConstEnum {
    Value = 1
}

function enumReferences() {
    let status: Status = Status.Pending; // -> Status (type and value references), Pending (enum member)
    let value = ConstEnum.Value; // -> ConstEnum (const enum), Value (member - should be inlined)
    
    // Enum in switch
    switch (status) { // -> status (variable reference)
        case Status.Pending: // -> Status (enum), Pending (member)
            return "pending";
        case Status.Approved: // -> Status (enum), Approved (member)
            return "approved";
    }
}

// =============================================================================
// CLOSURE REFERENCES
// =============================================================================

function createClosures() {
    let closureVar = "captured";
    let counter = 0;
    
    return {
        increment: () => {
            counter++; // -> counter (closure variable)
            return counter; // -> counter (closure variable)
        },
        
        getMessage: function() {
            return closureVar; // -> closureVar (closure variable)
        },
        
        nested: function() {
            let nestedVar = "nested";
            
            return function() {
                return closureVar + nestedVar; // -> closureVar (outer closure), nestedVar (inner closure)
            };
        }
    };
}

// =============================================================================
// ASYNC/AWAIT REFERENCES
// =============================================================================

async function asyncReferences() {
    const promise = Promise.resolve("value");
    
    try {
        const result = await promise; // -> promise (variable reference)
        return result; // -> result (variable reference)
    } catch (error) {
        console.error(error); // -> error (catch parameter)
        throw error; // -> error (catch parameter)
    }
}

// =============================================================================
// DESTRUCTURING REFERENCES
// =============================================================================

function destructuringReferences() {
    const obj = { a: 1, b: { c: 2 }, d: [3, 4] };
    const arr = [1, 2, 3, 4, 5];
    
    // Object destructuring
    const { a, b: { c }, d: [first] } = obj; // -> obj (source), a/c/first (destructured vars)
    
    // Array destructuring
    const [x, y, ...rest] = arr; // -> arr (source), x/y/rest (destructured vars)
    
    // Using destructured variables
    console.log(a + c + first + x + y + rest.length); // -> all destructured variables
    
    // Parameter destructuring
    function withDestructuredParams({ prop1, prop2 = prop1 }: { prop1: string; prop2?: string }) {
        return prop1 + prop2; // -> prop1 (parameter), prop2 (parameter with default)
    }
}

// =============================================================================
// TEMPLATE LITERAL TYPE REFERENCES
// =============================================================================

type EventName<T extends string> = `on${Capitalize<T>}`; // -> T (generic reference)

type Handler<T extends string> = {
    [K in EventName<T>]: () => void; // -> EventName (type reference), T (generic reference)
};

// =============================================================================
// METHOD CHAINING REFERENCES
// =============================================================================

class FluentBuilder {
    private value = "";
    
    append(text: string): FluentBuilder { // -> FluentBuilder (return type)
        this.value += text; // -> this (instance), value (property)
        return this; // -> this (instance)
    }
    
    build(): string {
        return this.value; // -> this (instance), value (property)
    }
}

function chainedReferences() {
    const builder = new FluentBuilder(); // -> FluentBuilder (constructor reference)
    
    const result = builder // -> builder (variable)
        .append("hello") // -> append (method)
        .append(" world") // -> append (method)
        .build(); // -> build (method)
    
    return result; // -> result (variable)
}

// =============================================================================
// OVERLOADED FUNCTION REFERENCES
// =============================================================================

function overloaded(x: string): string;
function overloaded(x: number): number;
function overloaded(x: string | number): string | number {
    return x; // -> x (parameter)
}

function useOverloaded() {
    const strResult = overloaded("test"); // -> overloaded (function reference)
    const numResult = overloaded(42); // -> overloaded (function reference)
}

// =============================================================================
// MODULE AUGMENTATION REFERENCES
// =============================================================================

declare module "existing-module" {
    interface ExistingInterface {
        newMethod(): void;
    }
}

// =============================================================================
// COMPUTED PROPERTY REFERENCES
// =============================================================================

const key = "dynamicKey";
const symbol = Symbol("unique");

const objectWithComputedProps = {
    [key]: "value", // -> key (computed property)
    [symbol]: "symbol value", // -> symbol (computed property)
    [`prefix_${key}`]: "prefixed" // -> key (template literal)
};

function computedReferences() {
    console.log(objectWithComputedProps[key]); // -> objectWithComputedProps (object), key (property access)
    console.log(objectWithComputedProps[symbol]); // -> objectWithComputedProps (object), symbol (property access)
}

// =============================================================================
// CONDITIONAL EXPRESSION REFERENCES
// =============================================================================

function conditionalReferences(condition: boolean) {
    const a = "valueA";
    const b = "valueB";
    
    // Ternary operator references
    const result = condition ? a : b; // -> condition (test), a (consequent), b (alternate)
    
    // Logical operators
    const fallback = result || "default"; // -> result (left operand)
    const safe = condition && a; // -> condition (left operand), a (right operand)
    
    return fallback; // -> fallback (variable)
}

// =============================================================================
// COMPLEX MEMBER ACCESS CHAINS
// =============================================================================

interface NestedStructure {
    level1: {
        level2: {
            level3: {
                value: string;
            }[];
        };
    };
}

function memberAccessChains(obj: NestedStructure) { // -> NestedStructure (parameter type)
    // Optional chaining references
    const value = obj?.level1?.level2?.level3?.[0]?.value; // -> obj and all property accesses
    
    // Non-null assertion
    const definiteValue = obj.level1.level2.level3![0].value; // -> obj and all property accesses
    
    return value; // -> value (variable)
}

export { 
    globalVar, 
    outerFunction, 
    DerivedClass, 
    GenericClass, 
    Status, 
    MyNamespace,
    FluentBuilder 
};