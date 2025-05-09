use criterion::{black_box, criterion_group, criterion_main, Criterion};
use parser_core::string_concat;

fn bench_string_concat(c: &mut Criterion) {
    let s1 = "hello";
    let s2 = "world";
    c.bench_function("string_concat_hello_world", |b| {
        b.iter(|| string_concat(black_box(s1), black_box(s2)))
    });
}

criterion_group!(benches, bench_string_concat);
criterion_main!(benches);
