# Examples

The examples use the library `webdiff`. First `git clone https://github.com/zoosky/webdiff.git` and
`cd webdiff`. For the best performance, add `--release` to the commands below.

The examples send real requests to the sites that you name. Crawl only sites that you own or have permission
to test.

## Crawl

- `cargo run --example crawl <http://example.com>` crawls a site through `webdiff::crawl` ([crawl.rs](./crawl.rs)).
  It writes the URL of each page to a `<sanitized-url>.txt` file in the current directory, and to stdout.
  For example, `https://www.example.com/` gives `https_www.example.com.txt`. `.gitignore` ignores such a file
  in each directory of the repository.
- The crawl obeys `robots.txt`, and it sends at most 16 requests at the same time. It has no delay between
  two requests, as the CLI with no `--delay`, unless `robots.txt` asks for one.
- The exit status is 0 when the crawl finds a page, and 1 for an error, also for a crawl that finds no page.

## Site comparison

[site.rs](./site.rs) compares an old site with a new site through `webdiff::site`, in less than 30 lines. It
writes the text report of `webdiff site`. The exit status is 1 when the new site misses a page of the old
site, and 2 for an error.

- `cargo run --example site <OLD> <NEW> [FROM=TO ...]`
- For example: `cargo run --example site https://www.old.example/ https://www.new.example/ /de/produkte/=/de/products/`
