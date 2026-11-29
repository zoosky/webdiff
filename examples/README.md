# Examples

First `git clone https://github.com/zoosky/webdiff.git` and `cd webdiff`. Use the release flag for the best performance `--release` when running the examples below.

## Crawl

- `cargo run --example crawl <http://example.com>` crawls a site through `webdiff::crawl` ([crawl.rs](./crawl.rs)).
  It writes the URL of each page to a `<sanitized-url>.txt` file and to stdout. The crawl obeys `robots.txt`.
  A crawl that finds no page gives exit status 1.

## Site comparison

[site.rs](./site.rs) compares an old site with a new site through `webdiff::site`, in less than 30 lines. It
writes the text report of `webdiff site`. The exit status is 1 when the new site misses a page of the old
site, and 2 for an error.

- `cargo run --example site <OLD> <NEW> [FROM=TO ...]`
- For example: `cargo run --example site https://www.old.example/ https://www.new.example/ /de/produkte/=/de/products/`

Crawl only sites that you own or have permission to test.
