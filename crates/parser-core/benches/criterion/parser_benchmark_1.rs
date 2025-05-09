use criterion::{black_box, criterion_group, criterion_main, Criterion};
// Replace `my_crate::fibonacci` with a function from your `parser-core` crate.
// For example: use parser_core::parse_function;
use parser_core::fibonacci;
fn bench_fib20(c: &mut Criterion) {
    c.bench_function("fib 20", |b| b.iter(|| fibonacci(black_box(20))));
}

criterion_group!(benches, bench_fib20);
criterion_main!(benches);
