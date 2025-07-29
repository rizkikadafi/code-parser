// Comprehensive Rust definitions test fixture
// This file contains various Rust constructs for testing the parser

// Module definitions
mod utils {
    pub fn helper() -> i32 {
        42
    }
}

pub mod config {
    pub struct Config {
        pub debug: bool,
        pub timeout: u64,
    }
}

// Struct definitions
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone)]
struct Rectangle {
    width: f64,
    height: f64,
}

// Tuple struct
struct Color(u8, u8, u8);

// Unit struct
struct Marker;

// Enum definitions
pub enum Status {
    Active,
    Inactive,
    Pending { since: u64 },
}

#[derive(Debug)]
enum Result<T, E> {
    Ok(T),
    Err(E),
}

// Union definition
union FloatOrInt {
    f: f32,
    i: i32,
}

// Trait definitions
pub trait Display {
    fn fmt(&self) -> String;
}

trait Iterator {
    type Item;
    
    fn next(&mut self) -> Option<Self::Item>;
    
    fn collect<B>(self) -> B
    where
        Self: Sized,
        B: FromIterator<Self::Item>;
}

// Function definitions
pub fn add(a: i32, b: i32) -> i32 {
    a + b
}

async fn fetch_data(url: &str) -> Result<String, Error> {
    // Async function body
    Ok("data".to_string())
}

const fn square(x: i32) -> i32 {
    x * x
}

#[inline]
fn optimized_function() {
    // Function with attribute
}

// Generic function
fn generic_function<T, U>(x: T, y: U) -> (T, U)
where
    T: Clone,
    U: Default,
{
    (x, y)
}

// Implementation blocks
impl Point {
    // Associated function (constructor)
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    
    // Method
    pub fn distance(&self, other: &Point) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        (dx * dx + dy * dy).sqrt()
    }
    
    // Async method
    pub async fn async_operation(&self) -> Result<(), Error> {
        Ok(())
    }
    
    // Mutable method
    pub fn translate(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
    }
}

// Trait implementation
impl Display for Point {
    fn fmt(&self) -> String {
        format!("Point({}, {})", self.x, self.y)
    }
}

// Generic impl
impl<T> From<T> for Box<T> {
    fn from(value: T) -> Self {
        Box::new(value)
    }
}

// Constants and statics
pub const PI: f64 = 3.14159265359;
const MAX_SIZE: usize = 1024;

pub static VERSION: &str = "1.0.0";
static mut COUNTER: AtomicUsize = AtomicUsize::new(0);

// Type aliases
type NodeId = u64;
pub type Result<T> = std::result::Result<T, Error>;
type HashMap<K, V> = std::collections::HashMap<K, V>;

// Macro definitions
macro_rules! vec_of_strings {
    () => {
        Vec::<String>::new()
    };
    ($($x:expr),+ $(,)?) => {
        vec![$($x.to_string()),+]
    };
}

#[macro_export]
macro_rules! assert_approx_eq {
    ($left:expr, $right:expr, $tolerance:expr) => {
        let diff = ($left - $right).abs();
        assert!(
            diff < $tolerance,
            "assertion failed: `(left ≈ right)`\n  left: `{:?}`,\n right: `{:?}`,\n  diff: `{:?}`,\n tolerance: `{:?}`",
            $left, $right, diff, $tolerance
        );
    };
}

// Nested modules with complex hierarchy
pub mod app {
    pub mod models {
        pub struct User {
            pub id: u64,
            pub username: String,
        }
        
        impl User {
            pub fn new(id: u64, username: String) -> Self {
                Self { id, username }
            }
        }
    }
    
    pub mod controllers {
        use super::models::User;
        
        pub struct UserController {
            users: Vec<User>,
        }
        
        impl UserController {
            pub async fn create_user(&mut self, username: String) -> u64 {
                let id = self.users.len() as u64 + 1;
                self.users.push(User::new(id, username));
                id
            }
        }
    }
}

// Associated types and constants
struct Container<T> {
    items: Vec<T>,
}

impl<T> Container<T> {
    const MAX_CAPACITY: usize = 100;
    
    type Item = T;
    
    fn new() -> Self {
        Self { items: Vec::new() }
    }
}

// Lifetime parameters
struct Reference<'a, T> {
    data: &'a T,
}

impl<'a, T> Reference<'a, T> {
    fn new(data: &'a T) -> Self {
        Self { data }
    }
}

// Closure types
fn takes_closure<F>(f: F)
where
    F: Fn(i32) -> i32,
{
    let result = f(42);
    println!("Result: {}", result);
}

// Foreign function interface
extern "C" {
    fn external_function(x: i32) -> i32;
}

// Unsafe functions
unsafe fn unsafe_operation(ptr: *mut i32) {
    *ptr = 42;
}

// Private module with re-exports
mod private {
    pub(super) fn internal_helper() -> &'static str {
        "internal"
    }
}

// Use declarations (not definitions, but included for completeness)
use std::collections::{HashMap as Map, HashSet};
use std::io::{self, Read, Write};