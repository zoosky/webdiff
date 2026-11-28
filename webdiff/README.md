# `webdiff` - Web Diff

Use `webdiff` as library.

The `inventory` module compares the page inventory of an old site and a new site. It does no network I/O:
give it the crawls of the two sites as lists of `CrawledPage` values.

```rust
use webdiff::inventory::{CrawledPage, Normalizer, UrlMapper, compare};
use webdiff::url::Url;

let page = |url: &str| CrawledPage::new(Url::parse(url).unwrap(), 200);
let old = [page("http://old.example/"), page("http://old.example/de/produkte/")];
let new = [page("http://new.example/"), page("http://new.example/de/products/")];

let mapper = UrlMapper::new(&Url::parse("http://new.example/").unwrap())
    .with_rule("/de/produkte/=/de/products/".parse().unwrap());
let result = compare(&old, &new, &mapper, &Normalizer::new());
assert_eq!(result.matched.len(), 2);
assert!(result.missing.is_empty() && result.new.is_empty());
```
