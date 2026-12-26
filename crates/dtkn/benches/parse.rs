//! Time `dtkn::parse` on palettes and on long chains of references, JSON
//! Pointers, and `$extends`.

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use serde_json::Value as Json;

#[path = "support/documents.rs"]
mod documents;
use documents::{TOKENS_PER_HUE, extends_chain, palette, pointer_chain, reference_chain};

/// Parse palettes of 10, 100, and 1,000 hues.
fn benchmark_palette(c: &mut Criterion) {
    let mut group = c.benchmark_group("dtkn/parse/palette");

    for hues in [10, 100, 1_000] {
        let text = parsable(&palette(hues));

        group.throughput(Throughput::Elements(u64::from(hues * TOKENS_PER_HUE)));

        group.bench_with_input(BenchmarkId::from_parameter(hues), &text, |b, text| {
            b.iter(|| dtkn::parse(black_box(text)));
        });
    }

    group.finish();
}

/// Parse chains of references, JSON Pointers, and `$extends`.
fn benchmark_chains(c: &mut Criterion) {
    benchmark_chain(c, "reference_chain", reference_chain, [10, 100, 1_000]);
    benchmark_chain(c, "pointer_chain", pointer_chain, [10, 100, 1_000]);

    // Level `n` copies the `n + 9` tokens above it, so 300 levels make about
    // 45,000 tokens.
    benchmark_chain(c, "extends_chain", extends_chain, [10, 100, 300]);
}

/// Time parsing the document that `generate` makes for each of `lengths`. The
/// results are under `dtkn/parse/{name}`.
fn benchmark_chain(c: &mut Criterion, name: &str, generate: fn(u32) -> Json, lengths: [u32; 3]) {
    let mut group = c.benchmark_group(format!("dtkn/parse/{name}"));

    for length in lengths {
        let text = parsable(&generate(length));

        group.throughput(Throughput::Elements(u64::from(length)));

        group.bench_with_input(BenchmarkId::from_parameter(length), &text, |b, text| {
            b.iter(|| dtkn::parse(black_box(text)));
        });
    }

    group.finish();
}

/// The text of a document. Panics if it is not valid, so that a benchmark never
/// times an error.
fn parsable(document: &Json) -> String {
    let text = document.to_string();

    if let Err(error) = dtkn::parse(&text) {
        panic!("the benchmark document does not parse:\n{error}");
    }

    text
}

criterion_group!(benches, benchmark_palette, benchmark_chains);
criterion_main!(benches);
