# `webdiff` - Web Diff

Use `webdiff` as library.

The `inventory` module compares the page inventory of an old site and a new site. It does no network I/O:
give it the crawls of the two sites as lists of `CrawledPage` values.

```rust
use webdiff::inventory::{CrawledPage, Inventory, Normalizer, compare};
use webdiff::url::Url;

let url = |text: &str| Url::parse(text).unwrap();
let page = |text: &str| CrawledPage::new(url(text), 200);
let old = Inventory::new(
    &url("http://old.example/"),
    vec![page("http://old.example/"), page("http://old.example/de/produkte/")],
);
let new = Inventory::new(
    &url("http://new.example/"),
    vec![page("http://new.example/"), page("http://new.example/de/products/")],
);

let rules = ["/de/produkte/=/de/products/".parse().unwrap()];
let result = compare(&old, &new, &rules, &Normalizer::new());
assert_eq!(result.matched.len(), 2);
assert!(result.missing.is_empty() && result.new.is_empty());
```
