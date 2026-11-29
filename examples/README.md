# Examples

The examples use the library `webdiff`. First `git clone https://github.com/zoosky/webdiff.git` and
`cd webdiff`. For the best performance, add `--release` to the commands below.

The examples send real requests to the sites that you name. Crawl only sites that you own or have permission
to test.

## Crawl

- `cargo run --example crawl <http://example.com>` crawls a site through `webdiff::crawl` ([crawl.rs](./crawl.rs)).
  It writes the URL of each page to a `<sanitized-url>.txt` file in the current directory, and to stdout.
  `.gitignore` ignores the file. The crawl obeys `robots.txt`.
  A crawl that finds no page gives exit status 1.

## Site comparison

[site.rs](./site.rs) compares an old site with a new site through `webdiff::site`, in less than 30 lines. It
writes the text report of `webdiff site`. The exit status is 1 when the new site misses a page of the old
site, and 2 for an error.

- `cargo run --example site <OLD> <NEW> [FROM=TO ...]`
- For example: `cargo run --example site https://www.old.example/ https://www.new.example/ /de/produkte/=/de/products/`
