//! The criterion benchmarks of the inventory comparison of the library.
//!
//! The data is synthetic, so the benchmarks need no network. Run them with
//! `cargo bench -p webdiff-bench --bench inventory`. `webdiff-bench run`
//! runs them too and adds their results to the result file.

use std::hint::black_box;
use std::time::Duration;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use webdiff::inventory::{CrawledPage, Inventory, MapRule, Normalizer, UrlMapper, compare};
use webdiff::url::Url;

/// The sizes of the synthetic sites, in pages.
const SIZES: [usize; 2] = [1_000, 10_000];

/// The URL of page `index` of `host`, with a query in each tenth URL.
fn page_url(host: &str, index: usize) -> Url {
    let section = index / 50;
    let query = if index.is_multiple_of(10) {
        "?sort=name&page=2"
    } else {
        ""
    };
    Url::parse(&format!(
        "https://{host}/section-{section}/page-{index}.html{query}"
    ))
    .expect("a valid URL")
}

/// The mapping rules of the benchmarks: a prefix rule and a regex rule.
fn rules() -> Vec<MapRule> {
    [
        "/section-0/=/area-0/",
        r"^/section-1/page-(\d+)\.html$=/area-1/$1/",
    ]
    .iter()
    .map(|rule| rule.parse().expect("a valid rule"))
    .collect()
}

/// The inventories of an old site and a new site with `size` pages each.
fn inventories(size: usize) -> (Inventory, Inventory) {
    let old_pages = (0..size)
        .map(|i| CrawledPage::new(page_url("www.old.example", i), 200))
        .collect();
    let new_pages = (0..size)
        .map(|i| CrawledPage::new(page_url("www.new.example", i), 200))
        .collect();
    (
        Inventory::new(&page_url("www.old.example", 0), old_pages),
        Inventory::new(&page_url("www.new.example", 0), new_pages),
    )
}

/// Benchmarks the normalization, the mapping, and the comparison.
fn inventory(c: &mut Criterion) {
    let mut group = c.benchmark_group("inventory");
    // The comparison of 10,000 pages needs more than the default 5 seconds
    // for 100 samples.
    group.measurement_time(Duration::from_secs(8));
    let normalizer = Normalizer::new();
    let urls: Vec<Url> = (0..SIZES[0])
        .map(|i| page_url("www.old.example", i))
        .collect();

    group.bench_function(BenchmarkId::new("key", SIZES[0]), |b| {
        b.iter(|| {
            for url in &urls {
                black_box(normalizer.key(black_box(url)));
            }
        });
    });

    let mapper = UrlMapper::new(&Url::parse("https://www.new.example/").expect("a valid URL"))
        .with_rules(rules());
    group.bench_function(BenchmarkId::new("map", SIZES[0]), |b| {
        b.iter(|| {
            for url in &urls {
                black_box(mapper.map(black_box(url)));
            }
        });
    });

    let rules = rules();
    for size in SIZES {
        let (old, new) = inventories(size);
        group.bench_with_input(BenchmarkId::new("compare", size), &size, |b, _| {
            b.iter(|| black_box(compare(&old, &new, &rules, &normalizer)));
        });
    }
    group.finish();
}

criterion_group!(benches, inventory);
criterion_main!(benches);
