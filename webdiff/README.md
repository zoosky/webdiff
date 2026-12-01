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

The `crawl` module (the Cargo feature `crawl`, on by default) crawls a site, with a guard against requests to
internal services. A page of a site cannot send the crawl to a cloud metadata service, for example. The crawl
obeys `robots.txt` by default, and `Crawl::robots_disallowed` has the URLs that it did not request because of
the file.

```rust
use webdiff::crawl::{Crawler, Options};

async fn pages() -> webdiff::Result<usize> {
    let options = Options {
        limit: Some(100),
        ..Options::default()
    };
    let crawl = Crawler::new("https://www.example.com/", &options)?
        .on_notice(|notice| eprintln!("{notice}"))
        .run()
        .await;
    Ok(crawl.pages.len())
}
```

The `seo` module (the Cargo feature `seo`, on by default) reads the SEO metadata of a page, and compares an old page with
its new page: the title, the meta description, the meta robots value, the canonical and `hreflang` links,
the first `<h1>`, the Open Graph fields, and the JSON-LD types.

```rust
use webdiff::inventory::Normalizer;
use webdiff::seo::{self, Field, Metadata};
use webdiff::url::Url;

let page = Url::parse("https://www.new.example/about.html").unwrap();
let old = Metadata::parse(b"<title>About us</title>", &page);
let new = Metadata::parse(b"<title>About the shop</title>", &page);

let differences = seo::compare(&old, &new, |url: &Url| url.clone(), &Normalizer::new());
assert_eq!(differences[0].field, Field::Title);
```

`webdiff::seo::robots` reads a `robots.txt` file as RFC 9309 defines it, and gives the rule that decides about
a path for a user agent:

```rust
use webdiff::seo::robots::Robots;

let robots = Robots::parse("User-agent: *\nDisallow: /private/\n");
assert!(!robots.allows("webdiff/0.1", "/private/a.html"));
assert_eq!(robots.decision("webdiff/0.1", "/private/a.html").unwrap().line(), "Disallow: /private/");
```

The `content` module (the Cargo feature `content`, on by default) reads the main text of a page, and compares
the text of an old page with its new page. The text has one line for each block element, so a redesign with
other markup and the same text gives the same lines. `compare` gives a similarity score of the words, from 0
to 1, and a line diff that marks the changed words. `Text::mojibake` finds broken special characters, for
example `Ã¤` in place of `ä`.

```rust
use webdiff::content::{self, Selectors, Text};

// The main text is in the element `#content` of the old site, and in `main` of the new site.
let old_site = Selectors::new("#content").unwrap().with_exclude([".cookie-banner"]).unwrap();
let old = Text::extract(b"<div id=\"content\"><p>We ship in two days.</p></div>", &old_site);
let new = Text::extract(b"<main><p>We ship in five days.</p></main>", &Selectors::default());

let comparison = content::compare(&old, &new);
assert!(comparison.score < 1.0);
// The mojibake check gives the broken run and its repair.
let found = &Text::from_lines(["GrÃ¶ÃŸe"]).mojibake()[0];
assert_eq!((found.text.as_str(), found.repaired.as_deref()), ("Ã¶ÃŸ", Some("öß")));
```

The `site` module (the features `crawl` and `seo`) compares an old site with a new site. It crawls both sites,
and it compares:

- their page inventories,
- the SEO metadata of each page pair,
- the main text of each page pair, and the mojibake of the new site (with the feature `content`),
- their `robots.txt` files and their sitemaps,
- the links and the assets of the new site (`Report::links`): the broken URLs, the URLs on the old host or a
  staging host (`Check::with_staging_hosts`), the mixed content, and the redirects. With
  `Check::with_external_check`, also the broken URLs on other hosts.

`site::snapshot::Snapshot` saves the crawl of a site into a directory (`Snapshot::take`, `Snapshot::write`).
`Check::with_old_snapshot` and `Check::with_new_snapshot` compare a snapshot in place of a live site. With the
feature `visual`, `Take::with_screenshots` also takes a full-page screenshot of the HTML pages in headless
Chrome (f0012). `Snapshot::screenshots` lists them, `Snapshot::screenshot` gives the PNG of a page at a width,
and `Snapshot::screenshot_settings` gives the widths and the hidden selectors.

With the feature `visual`, `Check::with_screenshots` compares the screenshots of the matched pages of the two
sites (`site::visual::VisualCheck`):

- With `Check::with_old_snapshot`, the old screenshots come from the snapshot, with its widths and hidden
  elements.
- With a live old site (f0026), each site gets its own Chrome, with the widths and the hidden elements of the
  settings. `VisualCheck::limit` sets the most page pairs (default 100).
- `Report::visual` gives the share of different pixels of each pair at each width.

`page::PageCheck` compares two single pages, with no crawl (f0020): their HTTP status, their redirect, their SEO
metadata, and their main text. `PageReport` gives the differences as text (`PageReport::text`), as JSON
(`PageReport::to_json`), or with the feature `html` as an HTML report (`PageReport::to_html`) and a content diff
page (`PageReport::content_html`). `PageReport::failed` is true for a difference. With the feature `visual`,
`PageCheck::with_screenshots` also compares screenshots of the two pages in headless Chrome.

`Report::robots_disallowed` marks each missing page and each new page that a `robots.txt` explains: the crawl
found its URL, and `robots.txt` of one site disallowed it. The report gives JSON or text, as `webdiff site` writes them. `Check::with_selectors` gives the selectors of
the main text of each site, and `Check::with_content_threshold` the score below which a pair is `changed`
(default 0.95). With the feature `html`, `Report::to_html` gives the HTML report: one self-contained page with
all results. `Report::content_html` gives the content diff page, which marks the removed and the added words
of each page pair.

```rust
use webdiff::site::{Check, FailClass, Options, Site};
use webdiff::url::Url;

async fn migration_check() -> webdiff::Result<bool> {
    let old = Site::new(Url::parse("https://www.example.com/").unwrap());
    let new = Site::new(Url::parse("https://new.example.com/").unwrap());
    let options = Options {
        rules: vec!["/de/produkte/=/de/products/".parse()?],
        fail_on: vec![FailClass::Missing],
        ..Options::default()
    };
    let report = Check::new(old, new, options).run().await?;
    print!("{}", report.text());
    Ok(report.failed())
}
```

The `redirects` module checks that each old URL reaches its new page with a permanent redirect. With the
feature `crawl`, `redirects::Check` checks a list of old URLs: from a sitemap, a crawl, a snapshot (with the
feature `seo`), a text file, or a list.
Its report gives JSON or text, as `webdiff redirects` writes them.

```rust
use webdiff::redirects::{Check, CheckOptions, Outcome, Source};
use webdiff::url::Url;

async fn redirect_check() -> webdiff::Result<bool> {
    let old = Source::of("https://www.example.com/sitemap.xml");
    let host = Url::parse("https://new.example.com/").unwrap();
    let options = CheckOptions {
        rules: vec!["/de/produkte/=/de/products/".parse()?],
        fail_on: vec![Outcome::Broken, Outcome::Loop],
        ..CheckOptions::default()
    };
    let report = Check::new(old, host, options).run().await?;
    print!("{}", report.text());
    Ok(report.failed())
}
```

The `visual` module (the Cargo feature `visual`, off by default) takes full-page screenshots in headless Chrome,
and compares them pixel by pixel (f0012). It needs Chrome at run time. Each connection of Chrome goes through a
proxy of webdiff with the rule of the guard of the crawl: only the host of the page can be internal. Chrome runs
the scripts of the pages, so take screenshots of sites that you trust.

```rust,no_run
use webdiff::url::Url;
use webdiff::visual::{Browser, DEFAULT_TOLERANCE, Options, compare};

# async fn run() -> webdiff::Result<()> {
let browser = Browser::launch(Options::default()).await?;
let url = Url::parse("https://www.example.com/").unwrap();
let (old, new) = (browser.screenshot(&url, 375).await?, browser.screenshot(&url, 375).await?);
browser.close().await;
let diff = compare(&old, &new, DEFAULT_TOLERANCE)?;
std::fs::write("diff.png", &diff.image).unwrap();
# Ok(())
# }
```

The `plan` module writes a load test plan for [driller](https://github.com/zoosky/driller) from the pages of a
crawl: one request for each page, against the origin of the site.

```rust
use webdiff::plan::Plan;
use webdiff::url::Url;

let url = |text: &str| Url::parse(text).unwrap();
let origin = url("https://www.new.example/");
let pages = [url("https://www.new.example/"), url("https://www.new.example/about.html")];
let yaml = Plan::new(&origin, pages.iter()).with_users(4).to_yaml();
assert!(yaml.contains("      url: '/about.html'"));
```

Each function of the library that can fail returns `webdiff::Result`, with the error type `webdiff::Error`.
`Error::report` gives the message with each cause.

Each request of the library has a time limit of 30 seconds by default (`webdiff::utils::DEFAULT_TIMEOUT`).
The limit replaces a timeout of the client of the caller. `utils::Limits` and `redirects::Options::timeout`
change it, and `Limits` also has the size limit of a body (64 MiB by default).
