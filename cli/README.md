# webdiff - Web Diff

Use webdiff as command line program.

## Compare the page inventory of two sites

```bash
webdiff site <OLD> <NEW> [--map <RULE>]... [--strict-trailing-slash]
```

The command crawls the old site and the new site at the same time, with the same crawl settings. Then it
does these steps for each page of the old site:

1. It replaces the scheme, the host, and the port of the URL with those of `<NEW>`.
2. It applies the first `--map` rule that matches the path.
3. It looks for the result in the crawl of the new site.

Each page goes into one class:

| Class | Meaning |
|-------|---------|
| matched | The expected URL has a 2xx status on the new site. A redirect to a page counts as a match |
| missing | The crawl of the new site did not find the expected URL, or the URL has an other status |
| new | A page of the new site that no page of the old site maps to |

A page is a response with a 2xx status. A broken link (for example a 404) is not a page of either site.

The output has one line for each missing page and each new page, and the counts:

```text
Compared 9 pages of https://www.old.example/ with 9 pages of https://www.new.example/.
missing  https://www.old.example/team.html -> https://www.new.example/team.html (not found in the crawl)
new      https://www.new.example/blog/
Matched: 8. Missing: 1. New: 1.
```

### Mapping rules

A rule has the form `FROM=TO`. The first `=` separates FROM and TO. Give `--map` one time for each rule:

| Rule | Example | Effect |
|------|---------|--------|
| Path prefix: FROM starts with `/` | `/de/produkte/=/de/products/` | `/de/produkte/tisch.html` becomes `/de/products/tisch.html`. The prefix matches at a segment boundary, so `/de/produkte-alt/` does not change |
| Regular expression: FROM starts with `^` | `^/news/(\d+)/(.*)$=/blog/$1-$2` | `/news/2024/launch.html` becomes `/blog/2024-launch.html`. TO can use the capture groups (`$1`, `${name}`) |

A rule changes only the path. The query stays as it is. Write `\x3D` for an `=` in a regular expression.

### URL normalization

Before the comparison, webdiff gives each URL a normal form:

- The scheme and the host are in lower case, and the default port is removed.
- The fragment is removed, and the query parameters are sorted by name.
- `/blog/` and `/blog` are the same page. `--strict-trailing-slash` treats them as different pages.

### Exit status

| Status | Meaning |
|--------|---------|
| 0 | The comparison is complete. Missing pages and new pages do not change the status yet (f0006) |
| 2 | An invalid argument, or a site with no reachable page |

The global options `--tld` and `--delay` apply to the crawls of both sites. Put them before `site`, for
example `webdiff --delay 200 site <OLD> <NEW>`.
