//! Time resolving a resolver document that merges a palette with a theme.

use std::collections::HashMap;
use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use serde_json::json;

#[path = "support/documents.rs"]
#[expect(dead_code, reason = "this benchmark uses only the palette")]
mod documents;
use documents::{TOKENS_PER_HUE, palette};

/// Time a resolver that merges a palette with one of two themes. Each theme is
/// a file that replaces the palette's surface colors.
fn benchmark_resolve(c: &mut Criterion) {
    let resolver = dtkn::Resolver::parse(
        &json!({
            "version": "2025.10",
            "sets": { "base": { "sources": [{ "$ref": "palette.json" }] } },
            "modifiers": {
                "theme": {
                    "contexts": {
                        "light": [{ "$ref": "light.json" }],
                        "dark": [{ "$ref": "dark.json" }],
                    },
                    "default": "light",
                },
            },
            "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/theme" }],
        })
        .to_string(),
    )
    .expect("the resolver is valid");

    let mut group = c.benchmark_group("dtkn/resolve/themes");

    for hues in [10, 100, 1_000] {
        let theme = |step: u32| {
            let roles: serde_json::Map<String, serde_json::Value> = (0..hues)
                .map(|hue| {
                    let surface = json!({ "$value": format!("{{palette.hue{hue}.{step}}}") });

                    (format!("hue{hue}"), json!({ "surface": surface }))
                })
                .collect();

            json!({ "role": roles }).to_string()
        };

        let files = HashMap::from([
            ("palette.json", palette(hues).to_string()),
            ("light.json", theme(2)),
            ("dark.json", theme(11)),
        ]);

        let load = |path: &str| files.get(path).cloned().ok_or("no such file");

        if let Err(error) = resolver.resolve(&[("theme", "dark")], load) {
            panic!("the benchmark resolver does not resolve:\n{error}");
        }

        group.throughput(Throughput::Elements(u64::from(hues * TOKENS_PER_HUE)));

        group.bench_function(BenchmarkId::from_parameter(hues), |b| {
            b.iter(|| resolver.resolve(black_box(&[("theme", "dark")]), load));
        });
    }

    group.finish();
}

criterion_group!(benches, benchmark_resolve);
criterion_main!(benches);
