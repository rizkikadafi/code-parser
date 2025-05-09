fn main() {
    for _ in 0..1_000_000 {
        parser_core::string_concat("Hello", "World");
    }
}
