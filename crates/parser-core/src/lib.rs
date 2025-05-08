use tracing::info;

// NOTE: this is a placeholder for the actual parser code
pub fn add(a: i32, b: i32) -> i32 {
    a + b
}

// Placeholder function - replace with your actual function
pub fn fibonacci(n: u64) -> u64 {
    info!("fibonacci: {}", n);
    match n {
        0 => 1,
        1 => 1,
        n => fibonacci(n - 1) + fibonacci(n - 2),
    }
}

// Replace this with a function from your `parser-core` crate.
// For example: use parser_core::some_string_processing_function;
pub fn string_concat(s1: &str, s2: &str) -> String {
    let mut res = String::new();
    res.push_str(s1);
    res.push_str(s2);
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_add_postitive_integers() {
        let result = add(2, 2);
        info!("result: {}", result);
        assert_eq!(result, 4);
    }
}
