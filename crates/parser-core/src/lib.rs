// NOTE: this is a placeholder for the actual parser code
pub fn add(a: i32, b: i32) -> i32 {
    a + b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_add_postitive_integers() {
        let result = add(2, 2);
        println!("result: {}", result);
        assert_eq!(result, 4);
    }
}
