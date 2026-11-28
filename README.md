# Web Diff

Web Diff (`webdiff`) is a tool for website migration, redesign verification.

## Compare the pages of an old site and a new site

`webdiff site` crawls two sites at the same time. It maps each page of the old site to the URL where it is
expected on the new site, and prints the pages that are missing on the new site and the pages that are new:

```console
$ webdiff site https://www.old.example/ https://www.new.example/ --map /de/produkte/=/de/products/
Compared 9 pages of https://www.old.example/ with 9 pages of https://www.new.example/.
missing  https://www.old.example/team.html -> https://www.new.example/team.html (not found in the crawl)
new      https://www.new.example/blog/
Matched: 8. Missing: 1. New: 1.
```

See [`cli/README.md`](cli/README.md) for the mapping rules and the options. Crawl only sites that you own or
have permission to test.

## How to run the examples

    cargo run --example example
