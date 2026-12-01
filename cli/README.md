# webdiff - Web Diff

Use webdiff as command line program. To install it, see [Install](../README.md#install).

## Compare the page inventory of two sites

```bash
webdiff site [<OLD> <NEW>] [--map <RULE>]... [--strict-trailing-slash]
             [--format text|json|html] [--output <FILE>] [--content-diff <FILE>] [--fail-on <CLASSES>]
             [--screenshots | --no-screenshots] [--widths <PX,...>] [--hide <SELECTOR>]...
             [--screenshot-limit <N>] [--visual-threshold <PERCENT>] [--visual-diff <DIR>]
             [--chrome <PATH>] [--no-chrome-sandbox]
```

The command crawls the old site and the new site at the same time, with the same crawl settings. Then it
does these steps for each page of the old site:

1. It replaces the scheme, the host, and the port of the URL with those of the new site. When `<NEW>`
   redirects to an other origin, for example from `http://new.example/` to `https://www.new.example/`, the
   crawl continues there, and the mapping uses that origin.
2. It applies the first `--map` rule that matches the path.
3. It looks for the result in the crawl of the new site.

Each page goes into one class:

| Class | Meaning |
|-------|---------|
| matched | The expected URL has a 2xx status on the new site. A redirect to a page counts as a match |
| missing | The crawl of the new site did not find the expected URL, or the URL has an other status |
| new | A page of the new site that no page of the old site maps to |

A page is a response with a 2xx status. A broken link (for example a 404) is not a page of either site. A
page on an other host, for example the target of a link that redirects to another site, is not part of the
comparison. The output says how many of these pages the comparison ignores.

The text output (`--format text`, the default) has one line for each missing page, each new page, each SEO
result, each content result, and each link result, and the counts. It lists the first 20 entries of each class, and says how many other entries
there are:

```text
Compared 9 pages of https://www.old.example/ with 9 pages of https://www.new.example/.
missing  https://www.old.example/team.html -> https://www.new.example/team.html (not found in the crawl)
new      https://www.new.example/blog/
seo      https://www.old.example/about.html -> https://www.new.example/about.html: title changed from "About us" to "About Example Shop"
content  https://www.old.example/about.html -> https://www.new.example/about.html: the text changed, score 0.81 (1 removed line)
links    broken asset https://www.new.example/missing.js (HTTP 404) on https://www.new.example/about.html
Matched: 8. Missing: 1. New: 1. SEO: 1. Content: 1. Links: 1.
```

`--format json` writes the full JSON report (see [JSON report](#json-report)). `--format html` writes the
HTML report (see [HTML report](#html-report)). `--output <FILE>` writes the result into a file, in each
format, and nothing to stdout. The logs of `--verbose` go to stderr, so stdout holds only the result.

### HTML report

`--format html` writes one self-contained HTML page for a person who does not read JSON. Examples are a project
manager, an editor, or a member of the SEO team. Open the page in a browser, or send it as a file:

```bash
webdiff site https://www.old.example/ https://www.new.example/ --format html --output report.html
```

- A summary gives the count of each result class, and which classes of `--fail-on` make the check fail.
- A check box for each class shows or hides its results. The filter needs no script.
- A table for each check:
  - the missing pages and the new pages,
  - the SEO differences of each field, and the SEO problems of the new site,
  - the matched pages.

  Each status is a text, not only a color.
- The content diffs, as on the content diff page (see [Content diff page](#content-diff-page)).

The page has inline CSS and no script, and it loads nothing, so it opens with no network access. Each table
shows at most 1,000 rows, and each content section at most 500 page pairs. An SEO problem shows at most 20
pages, and the mojibake section at most 200 pages with 5 findings each. The JSON report lists all of them.
The filter hides sections only on a screen, so a printed report has all sections. The exit status is the
same as with the other formats.

### SEO metadata

A migration can keep each URL and still lose its search rankings. So `webdiff site` also compares the SEO
metadata of each matched page pair (f0009). The crawl reads it from the HTML of each page, so the check sends
no extra request. The fields:

- The `<title>`, the meta description, and the meta robots value.
- The canonical link and the `hreflang` links.
- The first `<h1>`.
- `og:title`, `og:description`, and `og:image`.
- The `@type` values of the JSON-LD blocks.

A field of the new page is `changed`, `missing_on_new`, or `new_on_new`. A URL field of an old page goes
through the mapping rules first, so a canonical link of each page to itself is no difference. The check
also reports these problems of the new site:

- A canonical link to an other host, for example to the old host or to a staging host.
- A `noindex` on a page whose old page has none.
- The same title on more than one page.

`webdiff site` also reads `robots.txt` and `/sitemap.xml` of each site, with the options of that site (f0023).
It reports these problems, also as SEO results:

- The pages of the old site that the old `robots.txt` allows, and whose URL on the new site the new
  `robots.txt` disallows, grouped by the rule of the new file, for example `Disallow: /`.
- Each URL of the old sitemap whose URL on the new site the new sitemap does not list. An old URL that the old
  crawl found with an error status does not count, and an old URL that redirects counts with its target.
- Each URL of the new sitemap that the crawl of the new site found with a status other than 2xx.
- A new site with no sitemap (4xx), when the old site has one.

The `robots.txt` comparison follows RFC 9309, for the user agent of the crawl. A rule and a path compare in
one percent-encoding, and a `robots.txt` with a 5xx status disallows each path. A sitemap that lists no URL
on the origin of its crawl, for example the production URLs on a staging site, gives no comparison. A file
that cannot be read gives a message on stderr, and its comparison has no effect. With the respect for `robots.txt` (the
default), a new site with `Disallow: /` gives an error before the crawl. `--ignore-robots` crawls the site,
and the comparison names the rule.

The SEO results do not change the exit status by default. `--fail-on missing,seo` gives exit status 1 for an
SEO result too.

### Page content

A page can exist on the new site and still have lost content: a paragraph, the rows of a table, or its special
characters. So `webdiff site` also compares the main text of each matched page pair (f0010). The crawl reads
the text from the HTML of each page, so the check sends no extra request.

- The text comes from the `main` element of each page. It has one line for each block element, for example a
  paragraph, a list item, or a table cell.
- The text has no `script`, `style`, embedded content, menus, or hidden elements.
- A page with no `main` element gives the text of the whole page, with no `header`, `nav`, `footer`, and
  `aside`. A line on stderr gives the number of these page pairs.
- The score compares the words of the two texts, from 0 to 1. The same text in other markup has the score 1,
  so a redesign alone gives no result.
- A pair with a score below 0.95 is `changed`. A pair with a score from 0.95 to 1 (not 1) is `edited`. The
  text output lists the changed pairs with their score, and the count of the edited pairs.
- A page of the new site with mojibake is a result, for example `GrÃ¶ÃŸe` in place of `Größe`. The result
  tells when the old page has the same mojibake, because then the migration did not cause it.

The JSON report has the diff of each pair. The diff has the changed lines with two lines of context, and it
marks the removed and added words of each changed line. The content results do not change the exit status by
default. `--fail-on missing,content` gives exit status 1 for a `changed` pair, or for a page with mojibake that
its old page does not have.

The project file gives the element of the main text of each site, and the threshold (see
[Project file](#project-file)):

```yaml
sites:
  old:
    url: https://www.old.example/
    content:
      main_selector: "#content"         # The default is `main`.
      exclude: [".cookie-banner"]       # Elements to remove from the text.
  new:
    url: https://www.new.example/
content:
  threshold: 0.9                        # The default is 0.95.
```

A selector can be a type, a class, an ID, or an attribute, and it can use `E F`, `E > F`, `:not`, and
`:nth-child`. `+`, `~`, and `:has` are not supported. A selector that is not valid is an error with its line
in the project file.

### Content diff page

`--content-diff <FILE>` also writes an HTML page for a visual inspection of the text changes:

- Each `changed` and `edited` page pair, by score, with its diff. A removed word is struck through on a red
  background, and an added word is underlined on a green background. Each changed line also has the label
  `removed` or `added`.
- Each page of the new site with mojibake, with the broken text marked in its line, and the repaired text.

The page has inline CSS and loads nothing, so it opens with no network access. Each URL hides its password,
as in the other output, and the start URLs are text, not links. The page writes the text of the sites as
text, never as HTML. Each section shows at most 500 page pairs, and the JSON report lists all of them.

`--content-diff` and `--output` must name two files. A path that is a directory is an error before the
crawl.

### Links and assets

`webdiff site` also checks the links and the assets of the new site (f0011). The crawl of the new site
reads the links (`a` and `area`) and the assets (images, scripts, style sheets, icons, media files, frames,
and objects) of each page. Each URL with a problem gets one result, with the pages where it occurs:

| Result | Meaning | Counts for `--fail-on links` |
|--------|---------|------------------------------|
| `broken` | A URL on the new site with a 4xx or 5xx status, or no response | yes |
| `to_old_host` | A URL on the host of the old site | yes |
| `to_staging` | A URL on a host of `--staging-host` | yes |
| `mixed_content` | An `http://` asset on an `https://` page | yes |
| `redirected` | A URL on the new site that goes through a redirect | no, it is information only |

```text
links    broken asset https://www.new.example/missing.js (HTTP 404) on https://www.new.example/about.html
links    to_old_host link https://www.old.example/legal.html on https://www.new.example/legal.html and 2 other pages
links    redirected link https://www.new.example/old-contact.html (redirects to https://www.new.example/contact.html) on https://www.new.example/about.html
```

- The status of a link comes from the crawl. The crawl does not request the assets. So the check sends one
  `HEAD` request for each asset on the new site, with the delay, the concurrency, and the credentials of the
  crawl. A server that refuses `HEAD` with 405 or 501 gets a `GET`.
- The check also requests a link in the scope of the crawl that the crawl did not request, for example a
  PDF file.
- The check sends no request to an other host, and none that `robots.txt` or `--exclude` disallow. A link
  outside `--include` or `--depth`, or after the page limit, gets no request. The report counts these URLs
  as `unchecked`.
- The check follows a redirect only on the origin of the new site. A redirect to an other origin, or to a
  URL of `--exclude`, gives `redirected` with its target, and no request to it.
- `--check-external` (or `site.check_external` of the project file) also requests the links and the assets
  on other hosts. These requests go to third parties, so the check is slow and polite:
  - One request at a time for each host, and at least 1 second from the end of one request to the start of
    the next one. A longer `--delay` replaces the second. A host that answers 429 or 503 gets no more
    requests.
  - No header, no cookie, and no Basic Auth of the site go to an other host. A site with credentials can
    need them on its own host with an other scheme or port, and on a staging host. These URLs get no request.
  - The check of the certificates stays on, also with `--accept-invalid-certs`, as in a browser.
  - The guard refuses an internal service, a proxy, and a URL of `--exclude`. Such a URL gets no request.
  - A URL on an other host can only be `broken`. A redirect there is no result. A 401, 403, 429, or 503
    status is no proof of a broken link: a login page, a bot protection, or a rate limit gives it.
  - A URL with no status counts in `external_unchecked`. A redirect loop is `broken`.
- `to_old_host` compares the host, with no port. When the old site and the new site have the same host,
  no URL is on the old host.
- `--staging-host <HOST>` names a staging host, for example `staging.new.example`, or
  `staging.new.example:8443` for one port only. Give the option one time for each host. A value with a
  scheme, a path, or no host is an error before the crawl. The host of the new site never counts, so a check
  of the staging site itself has no `to_staging` result.

`links` is not in the default `--fail-on missing`. Add it with `--fail-on missing,links`.

### Visual check

`--screenshots` compares the screenshots of the matched pages of the new site with the screenshots of the old
site (f0012). The old screenshots come from a snapshot, or from the live old site (f0026).

With a snapshot, take it with `webdiff snapshot --screenshots` (see [Screenshots](#screenshots)):

```bash
webdiff snapshot https://www.example.com/ --output before --screenshots --hide '#cookie-banner'
# Later, for example after a release:
webdiff site snapshot:before https://www.example.com/ --screenshots --visual-diff visual \
  --format html --output report.html --fail-on missing,visual
```

The new screenshots use the widths and the hidden elements of the snapshot, and Chrome gets the access of the
new site, as for `webdiff snapshot`.

With two live sites, for example a staging site against the production site before a release, both sites get
screenshots:

```bash
webdiff site https://www.example.com/ https://staging.example.com/ --screenshots --widths 375,1280 \
  --hide '#cookie-banner' --screenshot-limit 50 --fail-on missing,visual
```

Each site gets its own Chrome, with the access of its site:

- The old site gets the access of `--old-header`, `--old-cookie`, and `sites.old`.
- The new site gets the access of `--header`, `--cookie`, and `sites.new`.

The check takes the first `--screenshot-limit` matched pairs (default 100), sorted by the old URL. The two pages
of each pair must give a 2xx status and HTML. With a delay of the crawl, the screenshots of a pair come one after
the other. A reason of a failed screenshot names the old page or the new page.

A pair counts as visually changed when more than `--visual-threshold` percent of its pixels differ, after a
tolerance for anti-aliasing. The default is 0.1. A redesign changes each page, so the check is for a regression
of a site against an earlier state of itself, or of a staging site against the live site.

| Option | Effect |
|--------|--------|
| `--visual-threshold <PERCENT>` | The share of different pixels above which a pair is changed, from 0 to 100. The default is 0.1 |
| `--widths <PX,...>` | With a live old site: the viewport widths. The default is 375,768,1280 |
| `--hide <SELECTOR>` | With a live old site: the elements to hide, for example a cookie banner. Give it one time for each selector |
| `--screenshot-limit <N>` | With a live old site: the most page pairs with screenshots. The default is 100 |
| `--no-screenshots` | Make no visual check, also with a `screenshots` section in the project file |
| `--visual-diff <DIR>` | Write the images of each changed pair into this directory: `NAME-old.png`, `NAME-new.png`, and `NAME-diff.png`. The diff image is the new screenshot in light gray, with each different pixel in red. The HTML report links to them |
| `--chrome <PATH>`, `--no-chrome-sandbox` | As for `webdiff snapshot` |

- The new site must be a live site. Chrome starts before the crawl, so a missing Chrome or a snapshot with no
  screenshots stops the command before a request.
- With a snapshot, `--widths`, `--hide`, and `--screenshot-limit` are an error: the snapshot has its own.
- `--fail-on visual` needs the visual check: `--screenshots`, or a `screenshots` section in the project file.
  With no visual check, no pair could fail.
- The images stay in memory only with `--visual-diff`, so a change of each page of a large site needs no
  memory for them.
- `NAME` is the name of the screenshot of the old page, as in a snapshot, with the width, for example
  `de-produkte_9e2b5f4a3c1d7e60_375`.
- A pair with no comparison, for example because the new page does not load, gives a line on stderr, and the
  report gives its reason. It does not count for `--fail-on visual`.
- The text report lists the changed pairs, with the share of different pixels. The HTML report has a section
  for them, and the JSON report has each pair.

### Mapping rules

A rule has the form `FROM=TO`. The first `=` separates FROM and TO. Give `--map` one time for each rule:

| Rule | Example | Effect |
|------|---------|--------|
| Path prefix: FROM starts with `/` | `/de/produkte/=/de/products/` | `/de/produkte/tisch.html` becomes `/de/products/tisch.html`. The prefix matches at a segment boundary, so `/de/produkte-alt/` does not change |
| Regular expression: FROM starts with `^` | `^/news/(\d+)/(.*)$=/blog/$1-$2` | `/news/2024/launch.html` becomes `/blog/2024-launch.html`. TO can use the capture groups (`$1`, `${name}`) |

A rule changes only the path. The query stays as it is, so TO cannot have a `?`, a `#`, or a host. Write
`\x3D` for an `=` in a regular expression.

In a regular expression rule, each group in TO must exist in FROM, or the rule is a usage error. A name after
`$` includes all the ASCII letters, digits, and `_` that follow, so `$1x` is the group `1x`. Write `${1}x`
for the group 1 and the text `x`, and `${größe}` for a name with other letters. Write `$$` for a `$`. A
prefix rule uses TO as it is, with each `$`.

A rule matches the decoded path. Write `--map /de/größe/=/de/size/` or `--map "/my page/=/pages/"`, not the
percent-encoded form. A prefix rule also accepts the encoded form.

### URL normalization

Before the comparison, webdiff gives each URL a normal form:

- The scheme and the host are in lower case. The normal form has no default port.
- The normal form has no credentials and no fragment. Its query parameters are in the order of their names.
- `/blog/` and `/blog` are the same page. `--strict-trailing-slash` treats them as different pages.

### Exit status

| Status | Meaning |
|--------|---------|
| 0 | The comparison is complete, and no class of `--fail-on` has an entry |
| 1 | The comparison is complete, and a class of `--fail-on` has one or more entries |
| 2 | The run failed: an invalid argument, or a site with no reachable page |

`--fail-on` names the result classes that give exit status 1, separated by commas: `missing`, `new`,
`seo`, `content`, `links`, and `visual`. The default is `missing`. `--fail-on none` gives exit status 0 for each complete comparison. With exit
status 1, a line on stderr names the classes and their counts:

```text
webdiff: the comparison found 1 missing page. The exit status is 1, because of --fail-on missing.
```

A CI job can use the exit status directly:

```bash
webdiff site https://www.old.example/ https://staging.new.example/ --map /de/produkte/=/de/products/ \
  --format json --output webdiff-report.json
```

### JSON report

The report has the schema version 1. A change of the meaning of a field, or the removal of a field, gives a
new version. A new field does not. `cli/tests/data/site-report.json` is a complete example, from the fixture sites.

| Field | Content |
|-------|---------|
| `schema_version` | `1` |
| `tool` | `name` (`webdiff`) and `version` |
| `command` | `site` |
| `sites.old`, `sites.new` | `start` (the start URL, in the normal form of the URL parser), `origin` (where the crawl landed), `pages`, `other_hosts` (the crawled URLs on other hosts, which the comparison ignores), `limit` (the page limit of its crawl, or `null`), `limit_reached` (`true` when the crawl stopped at `--limit`), and `robots_disallowed` (the number of links that the crawl found and did not follow, because `robots.txt` of the site disallowed them) |
| `options` | `rules` (the mapping rules in the form `FROM=TO`, in order), `trailing_slash` (`ignore` or `keep`), and `limit` (the page limit of both crawls, or `null` when there is none or when each site has its own limit) |
| `summary` | The counts `matched`, `missing`, `new`, `seo`, `content` (the `changed` pairs, and the pages with mojibake that their old page does not have), `links` (the link results that count for `--fail-on links`), and with `--screenshots` `visual` (the visually changed pairs) |
| `fail_on` | The classes of `--fail-on`. `--fail-on none` gives `[]` |
| `failed` | `true` when the exit status is 1 |
| `results.matched` | `old`, `new` (the URL on the new site that matched the expected URL), and `redirect` (the final URL when `new` redirects, else `null`) |
| `results.missing` | `old`, `expected` (the expected URL on the new site), `status` (its HTTP status, or `null` when the crawl did not find it), and `robots_disallowed` (`true` when `robots.txt` of the new site disallows the expected URL, so the crawl did not request it) |
| `results.new` | `url`, `robots_disallowed` (`true` when `robots.txt` of the old site disallows a URL of the old site that maps to the page), and `old` (that URL of the old site, or `null`) |
| `results.seo` | One list for each field of the SEO metadata (`title`, `description`, `robots`, `canonical`, `hreflang`, `h1`, `og_title`, `og_description`, `og_image`, and `json_ld`), also an empty list. Each entry has `old`, `new`, `change` (`changed`, `missing_on_new`, or `new_on_new`), `old_value`, and `new_value` |
| `results.content` | `threshold` (the score below which a pair is `changed`), `compared` (the pairs with a text on both sides), and `fallback` (the pairs whose text comes from the whole page) |
| `results.content.changed`, `results.content.edited` | The pairs whose words differ, by score: `old`, `new`, `score` (from 0 to 1), `old_source` and `new_source` (`main` or `body`), `truncated` (`true` when a text was longer than 512 KiB), and `diff` |
| `diff` of a pair | `truncated` (`true` when the diff had more than 200 lines), and `hunks`: lists of lines, each with `kind` (`same`, `removed`, or `added`), `old_line` and `new_line` (from 1, or `null`), and `spans`. A span has `text` and `changed` (`true` for removed or added text) |
| `results.content.mojibake` | The pages of the new site with mojibake: `url`, `on_old_page` (`true` when each finding is also on an old page of the page), and `findings`. A finding has `kind` (`encoding` or `replacement`), `line`, `text` (the broken text), `repaired` (or `null`), and `before` and `after` (the context) |
| `results.links` | `internal` (the distinct URLs on the new site that its pages refer to), `requested` (the requests to the new site), `external` (the requests to other hosts, 0 without `--check-external`), `unchecked` (the URLs on the new site with no status), `external_unchecked` (the URLs on other hosts with no status), and `problems` |
| `results.links.problems` | The URLs with a problem, by result, then by URL: `result` (`broken`, `to_old_host`, `to_staging`, `mixed_content`, or `redirected`), `kind` (`link` or `asset`), `url`, `status` (the HTTP status of a `broken` URL, or `null`), `detail` (the URL after the redirects, for `redirected` and for a `broken` URL that redirects, or the reason of a request with no response, or `null`), and `pages` (the pages of the new site where the URL occurs) |
| `results.visual` | With `--screenshots` only: `threshold_percent`, `compared` (the pairs with a comparison), and `pairs` |
| `results.visual.pairs` | Each page pair at each width, sorted by the old URL: `old`, `new`, `width`, `name` (the name of its images), `percent` (the different pixels in percent, or `null` with no comparison), `changed` (`true` above the threshold), and `error` (the reason of a pair with no comparison) |
| `results.seo.checks` | The problems of the new site: `check` (`canonical_other_host`, `noindex`, `duplicate_title`, `robots_disallow`, `sitemap_missing`, `sitemap_broken`, or `no_sitemap`), `pages` (URLs of the new site), and `detail` (the canonical link, the meta robots value, the title, the rule of `robots.txt`, the old URL of `sitemap_missing`, or the HTTP status) |

The lists are sorted by URL. Each URL hides its password (`***`), as in the text output.

The output hides the password of a URL with credentials, for example `https://review:***@staging.example/`.

The user name and the password of a start URL go to each request of the crawl as Basic Auth. An example is
`https://review:secret@staging.example/` for a staging site. The crawl then stays on the origin of the start
URL:

- It follows no link and no redirect to an other host, scheme, or port. So give the start URL on its final
  origin, for example `https://` and not `http://`.
- `--tld` is an error.

No log shows the credentials.

A staging site often needs a header, a cookie, or an address with no DNS entry:

- `--header` and `--cookie` go with each request. No log shows their values, also not an error message.
  A cookie with a line break at the end is accepted.
- An `Authorization` header, a `Cookie` header, or `--cookie` carries credentials. Then the crawl stays on the
  origin of its start URL, as with a user name and a password in the URL. Each other header goes to each
  host of the crawl.
- `--header` refuses `Host`, `User-Agent`, and the headers that HTTP sets. Use `--resolve` and
  `--user-agent` instead.
- `--resolve` replaces the DNS answer of a host for each port. The guard checks the address as a DNS answer:
  an internal address is permitted for a start host only. Through a proxy, the proxy resolves the names, so
  `--resolve` has no effect, and a message on stderr says so.
- A header name or a host of `--resolve` that comes two times is an error.
- A header of the command line replaces the header with the same name of the project file. A cookie of the
  command line replaces each cookie of the project file, also a `Cookie` header of `crawl.headers`. When the
  project file sets `resolve`, a message on stderr names each host and its address.

The crawl of each site sends at most 16 requests at the same time (the default of `--concurrency`), and
reuses its connections. It follows a
redirect on its own host and port, also when the host is internal. Examples are a staging site on
`10.0.0.5:8080` or on `localhost`. An other port or scheme of the same host is an other site, because an old
site and a new site can run on one host. The crawl refuses a redirect to an other internal site or service,
for example a cloud metadata service. Start the crawl of an internal site with its final URL, for example
with `https://`.

The crawl checks the host in the URL. At each connection, it also checks the addresses that a host name
resolves to. A host name that resolves to an internal address does not pass, with two exceptions: the exact
start host and the proxy hosts. The start host keeps the internal addresses of its first answer. So a later
answer cannot add an other internal address.

With a proxy (`HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`, or the proxy settings of the system), the proxy
resolves the names of the targets. Then the crawl checks only the URLs of the redirects, not the addresses
of the names. The crawl refuses a redirect to a proxy host, by its name or by its IP address. Before the
crawl starts, webdiff resolves the start host and each proxy name. When the lookup of the start host fails,
the crawl refuses a redirect to an other port or scheme of it. When the lookup of a proxy fails, the crawl
refuses a redirect to an IP address.

The crawl follows links with the same rules. It does not follow a link to these hosts:

- An other port or scheme of an internal start host.
- A proxy host.
- A name that is internal by its form, for example `localhost` or `printer.local`.
- An IP address other than the start host.

The global options apply to the crawls of both sites, except the credentials. Put them before `site`, for
example `webdiff --delay 200 site <OLD> <NEW>`. The old site and the new site of a CMS migration have
different credentials:

- `--cookie`, and an `Authorization` or `Cookie` header of `--header`, go only to the new site. An other
  header goes to both sites.
- `--old-header` and `--old-cookie` go only to the old site. An `--old-header` replaces the `--header` with
  the same name.
- The credentials in the URL of a site go to that site.

`webdiff crawl` has one site, so it refuses `--old-header` and `--old-cookie`. In `webdiff redirects`, the
source of the old URLs gets the options of the old site, and the check gets those of the new site.

| Option | Effect |
|--------|--------|
| `--tld` | The crawl also follows links to the other hosts of the root domain of the start host: its last two labels. For `www.example.com`, this is each host that ends in `.example.com`. For `www.example.co.uk`, it is each host that ends in `.co.uk`, also of other owners. The comparison ignores the pages on other hosts |
| `--delay <MS>` | The crawl waits this number of milliseconds between two requests |
| `--limit <N>` | The crawl of each site requests at most N pages. N must be 1 or more. See the note below |
| `--depth <N>` | The crawl requests no URL with more than N path segments, except the start URL. `--depth 2` crawls `/blog/post.html`, but not `/blog/2024/post.html`. 0 means no limit, and the default is 25 |
| `-b`, `--exclude <REGEX>` | The crawl does not request a URL that matches the regular expression, for example `/private/`. This applies to the links and to the redirects. Give the option one time for each expression. A pattern that matches a start URL is an error. `--blacklist-url` is the old name, and it stays as an alias |
| `--include <REGEX>` | The crawl requests only the URLs that match one of the regular expressions, and the start URL. Give the option one time for each expression. `--exclude` applies first |
| `--concurrency <N>` | The crawl of each site sends at most N requests at the same time, 1 or more. The default is 16. See the note below |
| `--user-agent <TEXT>` | The `User-Agent` header of each request. The default is `webdiff/<version>`. A control character, for example a line break, is an error |
| `--ignore-robots` | The crawl does not read `robots.txt`. Use it only for a site that you operate. See the note below |
| `--from-sitemap` | The crawl also requests the URLs of `/sitemap.xml` of the start origin, and the links of their pages. So it finds the pages that no link reaches |
| `-H`, `--header <NAME: VALUE>` | An HTTP header for each request, for example `X-Debug: 1`. Give the option one time for each header. See the note below |
| `--cookie <NAME=VALUE>` | A cookie for each request to the new site. Give the option one time for each cookie. The cookies are one `Cookie` header |
| `--old-header <NAME: VALUE>` | An HTTP header for each request to the old site, for example its own token. See the note below |
| `--old-cookie <NAME=VALUE>` | A cookie for each request to the old site |
| `--resolve <HOST:PORT:ADDRESS>` | The address of a host with no DNS entry, as in curl, for example `staging.example:443:10.0.0.5`. Give more than one address with commas, and an IPv6 address in brackets |
| `-a`, `--accept-invalid-certs` | The crawl accepts a TLS certificate that is not valid, for example the self-signed certificate of a staging host |

A crawl that stops at `--limit` does not reach each page. So the comparison is partial: a page that the
crawl did not reach shows as missing or new. The text report and a message on stderr say so, and the JSON
report has `limit_reached`. The exit status follows `--fail-on`, as for a complete comparison.

`--accept-invalid-certs` disables a security check, and it applies to both sites, also to the production site.
Use it only for sites that you trust.

By default, the crawl reads `robots.txt` of each site first:

- The crawl requests no URL that `robots.txt` disallows for its user agent. A message on stderr gives the
  number of these URLs for each site.
- A start URL that `robots.txt` disallows is an error. The request of `robots.txt` must not give HTTP 401
  or 403, so the user name and the password of a staging site must be correct.
- The crawl waits the `Crawl-delay` of the file (at most 60 seconds) between two requests, when it is
  longer than `--delay`. A message on stderr gives the wait.

The two sites of a migration often have different `robots.txt` files, for example when the staging site
disallows a part of the site. Then a page that only one site disallows is in only one crawl, so it shows as
missing or new. The report marks such a page (f0022):

```text
missing  https://www.old.example/de/ -> https://staging.new.example/de/ (robots.txt of the new site disallows it)
new      https://staging.new.example/shop/ (robots.txt of the old site disallows https://www.old.example/shop/)
```

The marks come from the links that the crawl did not follow, and from the rules of each `robots.txt`. So a
page below a disallowed directory gets a mark, also when the crawl found no link to it. For a new page, the
rules of the old site apply to the same path, and to the old path of each prefix rule that maps to it.

The JSON report has `robots_disallowed` for each missing page and each new page, and the number of
disallowed links of each site. The HTML report has the same marks. A marked page still counts for
`--fail-on`: the crawl did not request it, so the check cannot say that the page exists. For a site that you
operate, `--ignore-robots` disables the respect for `robots.txt`, so the crawl requests the page.

`webdiff site` crawls the two sites at the same time, so it sends up to 2 × N requests in total. A low
`--concurrency` is polite to a small server, and a high value finishes a large site sooner. With 1, the crawl
sends 1 request at a time.

`--from-sitemap` runs a second crawl after the first one. It starts from the URLs of the sitemap that the
first crawl did not reach. The sitemap is `/sitemap.xml` of the origin where the start page landed, for
example `https://www.new.example/` for a start URL `http://new.example/` that redirects. The second crawl
uses only the URLs on that origin. A sitemap index gives the URLs of at most 50 sitemaps. The two crawls together
stay in `--limit`, and `robots.txt`, `--include`, `--exclude`, and `--depth` apply to both. A sitemap that
cannot be read, or that lists no URL on the origin, gives a message on stderr. Then the comparison uses the
pages of the first crawl.

## Check the redirects of the old URLs

```bash
webdiff redirects [--from <SOURCE>] [--host <ORIGIN>] [--target <ORIGIN>] [--map <RULE>]...
                  [--max-redirects <N>] [--strict-trailing-slash]
                  [--format text|json] [--output <FILE>] [--fail-on <RESULTS>]
```

After a migration, each old URL must reach its new page with a permanent redirect. The command sends the
path and the query of each old URL to `--host`, and follows the redirect chain, one step at a time. The
chain must end at the old URL with the `--map` rules, on the origin of `--target`. The default target is
`--host`.

- Before the cutover, give a staging host as `--host`.
- After the cutover, give the old domain as `--host`, and the new domain as `--target`.

`--from` names the old URLs by its form:

| `--from` | Source |
|----------|--------|
| An `http` or `https` URL that ends with `.xml` | A sitemap. A sitemap index gives the URLs of up to 50 sitemaps |
| An other `http` or `https` URL | A crawl of that site, with the global crawl options. The source is its pages with a 2xx status |
| `snapshot:DIR` | A snapshot of `webdiff snapshot` (see [Save a snapshot](#save-a-snapshot)): each page of it with a 2xx status, in the order of its URLs. `--exclude` and `--include` apply to them, as to a crawl. After the cutover, the old site is gone, and the check sends it no request. A line on stderr names the snapshot and its time |
| A path | A text file with one URL on each line. An empty line and a line that starts with `#` do not count |

Each URL gets one result, the worst that applies:

| Result | Meaning |
|--------|---------|
| `loop` | The chain comes back to a URL that it requested before |
| `broken` | The chain ends with 4xx or 5xx, with no response, or with a redirect that has no valid `Location` |
| `chain_too_long` | The chain has more redirects than `--max-redirects` (default 2). The check stops after 10 |
| `wrong_target` | The chain ends at an other URL than the expected URL |
| `not_permanent` | A redirect of the chain is not 301 or 308, for example 302 or 307 |
| `ok` | The chain ends at the expected URL with 2xx, with no other problem |

For example:

```console
$ webdiff redirects --from urls.txt --host https://staging.new.example --map /de/produkte/=/de/products/
Checked 3 old URLs of urls.txt on https://staging.new.example/. The chains must end on https://staging.new.example/.
broken         https://www.old.example/team.html -> https://staging.new.example/team.html
    301 https://staging.new.example/team.html -> https://staging.new.example/about/team.html
    404 https://staging.new.example/about/team.html
2 ok, 0 not_permanent, 0 wrong_target, 0 chain_too_long, 1 broken, 0 loop.
```

The guard of the crawl also decides about each step. It trusts the origins of `--host` and `--target`, which
you name, also when they are internal. So a chain cannot reach an other internal service, and a refused step
is `broken`, with the reason. The user name and the password of `--host`, for example
`https://review:secret@staging.new.example`, go to each request as Basic Auth, also after a redirect on the
same origin.

`--accept-invalid-certs`, `--user-agent`, `--concurrency`, `--header`, `--cookie`, and `--resolve` apply to
the requests. A header with credentials goes only to the requests on the origin of `--host`. Each other
header goes to each step. The source of the old URLs, for example a crawl of the old site, gets no header
with credentials and no cookie. A source on the origin of `--host` gets them. The check sends no request for an old URL that matches `--exclude`, and the report
counts it as `skipped`. The other global options apply to a crawl source.

The exit status is the same as for `site`. `--fail-on` names the results that give exit status 1, separated
by commas. The default is each result other than `ok`, and `--fail-on none` gives exit status 0 for each
complete check.

`--format json` writes a report with the schema version 1:

| Field | Content |
|-------|---------|
| `schema_version`, `tool` | As for `site` |
| `command` | `redirects` |
| `source` | The source of the old URLs |
| `options` | `host`, `target`, `rules`, `max_redirects`, and `trailing_slash` |
| `summary` | `urls`, `skipped` (the URLs that match `--exclude`, with no request), and the count of each result |
| `fail_on`, `failed` | As for `site` |
| `results` | For each old URL: `old`, `request`, `expected`, `result`, `final` (the last URL), `error` (or `null`), and `steps`, each with `url`, `status` (or `null` with no response), and `location` (the next URL, or `null`) |

## Write a load test plan

A migration also needs a load test of the new site before the cutover. `webdiff plan` crawls the new site and
writes a plan for [driller](https://github.com/zoosky/driller), `benchmark.yml`:

```bash
webdiff plan https://staging.new.example/ --output benchmark.yml --users 4
driller run --benchmark benchmark.yml --stats
```

- The plan has one request for each page of the crawl with a 2xx status, in the order of the crawl. Each
  request has the path and the query of the page, against the `base` of the site, where the crawl landed.
- With no URL, the command crawls `sites.new` of the project file, with its crawl settings.
- The crawl options apply, for example `--limit`, `--exclude`, and `--resolve`.

| Option | Effect |
|--------|--------|
| `--output <FILE>` | Write the plan into this file, not to stdout |
| `--iterations <N>` | How many times driller runs the plan. The default is 1, or the value of `--users` |
| `--users <N>` | How many iterations run at the same time: the `concurrency` of driller. It must not be more than `--iterations`. Without it, driller runs each iteration at the same time |

The plan has no secret. For a site behind Basic Auth, each request gets the header
`Authorization: 'Basic {{ WEBDIFF_BASIC_AUTH }}'`, and driller takes the value from the environment:

```bash
export WEBDIFF_BASIC_AUTH="$(printf 'review:secret' | base64 | tr -d '\n')"
driller run --benchmark benchmark.yml
```

Some settings of the crawl cannot go into the plan. A message on stderr names each one that the crawl used:

- The headers and the cookies (`--header`, `--cookie`, or the crawl section of the project file). Add them to
  the plan when the load test needs them.
- The addresses of `--resolve`. driller sends its requests to the address that DNS gives for the host, so
  before a cutover the load test can reach the old site.
- `--accept-invalid-certs`: run driller with `--no-check-certificate`.
- `--user-agent`: driller sends its own user agent.

When the crawl stops at `--limit`, a message says that the plan is partial.

## Save a snapshot

After the cutover, the old site is gone. A regression check compares a site with an earlier state of itself. So
`webdiff snapshot` saves the crawl of a site into a directory, and `webdiff site` reads it in place of a live
site (f0013):

```bash
webdiff snapshot https://www.old.example/ --output old-2026-11-30
# Later, after the cutover:
webdiff site snapshot:old-2026-11-30 https://www.new.example/ --map /de/produkte/=/de/products/
```

| Option | Effect |
|--------|--------|
| `--output <DIR>` | The directory of the snapshot: a new or empty directory, or a snapshot, which the new one replaces. webdiff checks it before the crawl |
| `--site <old\|new>` | The site of the project file: the default URL, the crawl settings, and the content selectors. The default is `old` |
| `--screenshots` | Also take a full-page screenshot of each HTML page with a 2xx status, in headless Chrome (f0012). See [Screenshots](#screenshots) |

The crawl options apply, as for `webdiff site`. `--header` and `--cookie` are for the saved site, also with
`--site old`. The snapshot has the same crawl as a comparison:

- the status and the redirect of each URL,
- the SEO metadata, the main text, and the links and the assets of each page,
- `robots.txt` and the sitemap of the site.

A comparison with the snapshot gives the same report as the comparison with the live site at the time of the
snapshot.

The directory has these files. git and a diff tool show the changes between two snapshots:

- `manifest.json`: the schema version, the version of webdiff, the time (`created`, in UTC), the crawl
  settings, and each page with its file.
- `pages/<slug>_<hash>.json`, for example `pages/de-produkte_9e2b5f4a3c1d7e60.json`: one file for each
  requested URL. The slug comes from the path. The 64-bit hash of the URL keeps two URLs apart that give one
  slug, for example two queries of one path.
- `robots.txt` and `sitemap.json`, when the site has them.
- `screenshots/<slug>_<hash>_<width>.png`, with `--screenshots`: the screenshot of a page at a width. Its name
  is the name of the page file, with the width.

Two snapshots of the same content are the same, byte for byte, except for `created`. A snapshot keeps no
credentials: no password of a URL, no header, and no cookie.

With no `screenshots` directory, for example in a clone of a git repository that ignores `*.png`, the rest of
the snapshot stays readable.

A snapshot replaces only a directory with the entries of a snapshot and a `manifest.json` of webdiff. A
directory with other files, for example the `public` directory of a web app, is an error. The new files go into
a new directory next to `DIR` first, which takes the place of `DIR` at the end. So an error leaves the old
snapshot as it was. A symbolic link in a snapshot is an error, also on a read.

`snapshot:DIR` can be the old site or the new site of `webdiff site`. The path is relative to the working
directory, and each character of it counts, also `#`, `?`, and `%`. With a snapshot of the new site, the link check sends no request, because the site can be gone. Its
assets then count as `unchecked`. The text, the crawl settings, and the selectors of a snapshot are those of the
time of the snapshot.

### Screenshots

`--screenshots` takes a full-page screenshot of the pages of the snapshot, at each viewport width (f0012).
Chrome or Chromium must be installed. A later step compares the screenshots of the new site with them.

```bash
webdiff snapshot https://www.example.com/ --output before-redesign --screenshots --hide '#cookie-banner'
```

| Option | Effect |
|--------|--------|
| `--widths <PX,...>` | The viewport widths, in CSS pixels, from 1 to 3840. The default is `375,768,1280`: a phone, a tablet, and a desktop |
| `--hide <SELECTOR>` | A CSS selector of the elements to hide, for example a cookie banner or a carousel. They keep their place. Give the option one time for each selector |
| `--screenshot-limit <N>` | The most pages with screenshots: the first HTML pages with a 2xx status, sorted by URL. The default is 100 |
| `--chrome <PATH>` | The Chrome executable. The default is a search in the usual places |
| `--no-chrome-sandbox` | Start Chrome with no sandbox, for example in a container with no user namespaces |
| `--no-screenshots` | Take no screenshots, also with a `screenshots` section in the project file |

Each flag needs the screenshots: `--screenshots`, or a `screenshots` section in the project file (see
[Screenshots in the project file](#screenshots-in-the-project-file)). Chrome starts before the crawl, so a missing
Chrome stops the command before it sends a request. For each page, at each width, webdiff:

1. Opens the page in a new browser context, with no cookie or cache of an earlier page.
2. Loads the lazy images at once, and scrolls through the page once, for the content that a script loads.
3. Waits until no request is open for 500 ms (at most 10 s), and until the fonts are ready.
4. Shows each animation at its end state, and hides the elements of `--hide`.
5. Takes a screenshot of the whole page, at most 16,384 px high.

Four pages get their screenshots at the same time, but not more than `--concurrency`. With `--delay`, the
pages come one after the other, with the delay between them. A screenshot takes about 1 to 3 s, so a line on
stderr gives the progress after each 10 pages. A failed screenshot, for example of a page with HTTP 404 or a
page that does not load in 30 s, gives a line on stderr, and the manifest keeps its reason. The other
screenshots continue.

The pages are those with an HTML content type. A URL that redirects shows the page of its target, so it gets
no screenshot of its own. A width that comes again in `--widths` counts once. Chrome uses its own user agent,
unless `--user-agent` gives one.

Chrome gets the access of the site: `--header`, `--cookie`, the credentials of the URL, `--resolve`, and
`--accept-invalid-certs`. As in the crawl, a credential header goes only to the origin of the page. A page
that redirects to an other origin while a credential header is set has no screenshot.

Chrome loads each resource of a page, also from an other host. So the guard of the crawl applies to Chrome too:

- Each TCP connection of Chrome goes through a SOCKS5 proxy of webdiff on loopback, also of a frame, a worker,
  or a WebSocket. Chrome uses no QUIC, and no UDP for WebRTC.
- The host of a page can be internal, for example a staging site on `10.0.0.5`. A connection to an other host
  fails when the host has an internal address or is a name of a local network. For example, an image or a
  frame of `http://192.168.1.1/` or of a cloud metadata service does not load.
- Each screenshot has its own browser context with its own listener of the proxy. So the internal host of one
  page is not open to an other page.
- The proxy resolves each name, with `--resolve`, and connects to the address that it checked. As in the
  crawl, the host of a page keeps the internal addresses of its first answer, so a later DNS answer with a new
  internal address cannot pass.
- An asset of a staging site on an other internal host does not load, as in the crawl. Its place stays empty
  in the screenshot.

Chrome runs the scripts of the pages, so take screenshots of sites that you trust.

## Compare two pages

```bash
webdiff page <OLD> <NEW> [--map <RULE>]... [--format text|json|html] [--output <FILE>] [--content-diff <FILE>]
             [--screenshots | --no-screenshots] [--widths <PX,...>] [--hide <SELECTOR>]...
             [--visual-threshold <PERCENT>] [--visual-diff <DIR>] [--chrome <PATH>] [--no-chrome-sandbox]
```

`webdiff page` fetches two single pages, with no crawl of their sites, and compares them (f0020):

| Difference | When |
|------------|------|
| `status` | The two pages give different HTTP statuses, for example 200 and 404 |
| `redirect` | Only one of the two pages redirects. The report gives the final URL of each page |
| `content_type` | Both pages give a 2xx status, and only one of them is HTML, for example a page that became a PDF |
| `seo` | A field of the SEO metadata differs, as in `webdiff site` (see [SEO metadata](#seo-metadata)). The canonical link of a page to itself is no difference. The other URLs of the old site go through the `--map` rules and the `map` of the project file |
| `content` | The main text changed below the threshold of the project file (default 0.95), as in `webdiff site` (see [Page content](#page-content)) |
| `visual` | With `--screenshots`: the screenshots at a width differ by more than the threshold (default 0.1 % of the pixels) |

The metadata and the text are compared only when both pages give a 2xx status and HTML (a `Content-Type` with
`html`). Two pages that are not HTML, for example two PDF files, are compared only by their status and their
redirect.

| Exit status | When |
|-------------|------|
| 0 | The pages have no difference |
| 1 | The pages have a difference |
| 2 | A page cannot be fetched, or Chrome cannot start for `--screenshots`. No result is written |
| 2 | Neither page gives a 2xx status. Then webdiff has no page to compare. The result is written first |

```console
$ webdiff page https://www.old.example/about.html https://www.new.example/about.html
Compared https://www.old.example/about.html (HTTP 200) with https://www.new.example/about.html (HTTP 200).
seo      title changed from "About us" to "About Example Shop"
seo      description changed from "About us" to "About Example Shop"
content  the text changed, score 0.8108 (1 removed line)
Differences: 3.
```

`--format json` writes the JSON report:

- `pages` has the URL, the final URL (`location`), the status, and the `content_type` of each page.
- `differences` has one entry for each difference, with its `kind` (`status`, `redirect`, `content_type`, `seo`,
  `content`, or `visual`). Two equal pages give an empty list. The fields of some kinds:
  - `seo`: `field`, `change`, `old_value`, and `new_value`.
  - `content`: `score` and `threshold`.
  - `visual`: `width`, `percent`, and `threshold_percent`.
- `content` has the comparison of the texts. It is `null` when webdiff did not compare the texts. It also has a
  text that differs only a little. Its fields:
  - `score` and `threshold`.
  - `changed`: true for a difference.
  - `old_source` and `new_source`: `main` or `body`.
  - `truncated`, and the `diff`, as in the JSON report of `webdiff site`.

`--format html` writes the HTML report: one self-contained page with the two pages, the differences, and the
diff of the texts. `--content-diff FILE` writes only the diff of the texts as an HTML page. It also shows a text
that differs only a little, as `webdiff site --content-diff` does for a site. `--output` and `--content-diff`
must name two files.

`--screenshots` compares full-page screenshots of the two pages in headless Chrome, at each width of `--widths`
(default 375, 768, and 1280). Chrome or Chromium must be installed. Each page gets its own Chrome, with the
access of its site, also its headers and its `basic_auth`.

- A width with more than `--visual-threshold` percent different pixels is a `visual` difference.
- `--hide` hides the elements of a CSS selector, for example a cookie banner. They keep their place.
- `--visual-diff DIR` writes the images of each changed width: `NAME_WIDTH-old.png`, `NAME_WIDTH-new.png`, and
  `NAME_WIDTH-diff.png`. NAME has the path of the old page and a hash of the two URLs, so several comparisons
  can share a directory. The HTML report links to the images.
- The JSON report has the object `visual`, in the form of the visual check of `webdiff site`.
- webdiff takes the screenshots only when both pages give a 2xx status and HTML. Else `visual` is `null`.
- A failed screenshot gives a width with no comparison, and a line on stderr. It is no difference.
- A `screenshots` section in the project file also activates the screenshots, and `--no-screenshots` stops
  them (see [Screenshots in the project file](#screenshots-in-the-project-file)).

Chrome runs the scripts of the pages, so take screenshots of sites that you trust.

The old page gets the settings of `sites.old` of the project file, and `--old-header` and `--old-cookie`. The
new page gets those of `sites.new`, and `--header` and `--cookie`, as in `webdiff site`:

- The `basic_auth` of a site goes to a page on the origin of its `url`.
- The credentials in the URL of a page go to that page.
- The guard of the crawl applies to each fetch.
- `webdiff page` does not read `robots.txt`. It requests only the two URLs that you give.

Before f0020, `webdiff page --url1 <URL1>` listed the pages of a site. That list is now `webdiff crawl`, and
`--url1` and `--url2` are gone.

## List the pages of a site

```bash
webdiff crawl <URL>
```

`webdiff crawl` crawls the site of `URL` and prints the URLs of its pages on stdout, one on each line, sorted.
A page is as `webdiff site` counts it, with the default rule for a trailing slash: a URL with a 2xx status on
the origin where the crawl landed, at its final location, one time. So a URL that redirects, that gives an
error status, or that is on an other origin is not in the list, also with `--tld`.

The global options of the crawl apply, for example `--limit`, `--header`, and `--cookie`. Put them before
`crawl`, for example `webdiff --limit 50 crawl <URL>`. A crawl that finds no page with a 2xx status gives exit
status 2.

## Project file

A migration check has many inputs. `webdiff.yml` holds them, so a team can commit the check next to its
migration plan, and run it the same way each time:

```bash
webdiff init                      # writes a commented example of webdiff.yml
webdiff site --config webdiff.yml
webdiff redirects --config migration.yml
```

webdiff reads a project file only with `--config <FILE>`. A `webdiff.yml` in the current directory, for
example of a cloned repository, does nothing until you name it. Then webdiff trusts its hosts as it trusts
the hosts of the command line: a staging host can be internal. `OLD` and `NEW` of `site`, and `--from` and
`--host` of `redirects`, are optional with a project file. An option of the command line overrides the same
value of the file:
`--map` replaces the rules of the file, and `--exclude` replaces `crawl.exclude`. A switch, for example
`--tld`, can only turn a value on.

```yaml
sites:
  old:
    url: https://www.old.example/
  new:
    url: https://staging.new.example/
    basic_auth:
      user: review
      password: ${WEBDIFF_NEW_PASSWORD}

map:
  - prefix: /de/produkte/
    to: /de/products/
  - regex: ^/news/(\d{4})/(.*)$
    to: /blog/$1-$2

crawl:
  limit: 5000
  delay_ms: 100
  concurrency: 4
  exclude: [/search, /cart]

site:
  fail_on: [missing]

redirects:
  from: https://www.old.example/sitemap.xml
  fail_on: [loop, broken, wrong_target]
```

| Key | Content |
|-----|---------|
| `sites.old`, `sites.new` | `url`, an optional `basic_auth` with `user` and `password`, an optional `crawl` with the keys of `crawl`, an optional `content` with `main_selector` and `exclude` (see [Page content](#page-content)), and an optional `screenshots` with `hide`. `site` compares the two sites |
| `map` | The mapping rules, in order. Each rule has `prefix` or `regex`, and `to`. A regular expression starts with `^` |
| `crawl` | `limit`, `delay_ms`, `depth`, `tld`, `exclude` and `include` (lists of regular expressions), `accept_invalid_certs`, `concurrency`, `user_agent`, `ignore_robots`, `from_sitemap`, `headers` (a mapping of names to values), `cookie` (a list), and `resolve` (a list), as the global options. A value of `headers` or `cookie` can have a placeholder `${NAME}` |
| `content` | `threshold`: the score below which a page pair is `changed`, from 0 to 1. The default is 0.95 |
| `screenshots` | `widths`, `hide`, `limit`, `threshold_percent`, and `diff`, as `--widths`, `--hide`, `--screenshot-limit`, `--visual-threshold`, and `--visual-diff`. The section activates the screenshots. See [Screenshots in the project file](#screenshots-in-the-project-file) |
| `site` | `strict_trailing_slash`, `format`, `output`, `content_diff`, `fail_on`, `staging_hosts` (a list, as `--staging-host`), and `check_external`, as the options of `site`. A path of `output` and `content_diff` is relative to the directory of the project file, and it must stay in it |
| `redirects` | `from`, `host`, `target`, `max_redirects`, `strict_trailing_slash`, `format`, `output`, and `fail_on`, as the options of `redirects`. The default of `from` is a crawl of `sites.old`, and the default of `host` is `sites.new`. `from` can be `snapshot:DIR`, with `DIR` relative to the directory of the project file. A `host` on the origin of `sites.new` gets its `basic_auth` |

### Screenshots in the project file

A `screenshots` section activates the screenshots of `webdiff snapshot`, `webdiff site`, and `webdiff page`
(f0026). A notice on stderr says so, because Chrome runs the scripts of the pages.

```yaml
screenshots:
  widths: [375, 1280]
  hide: ["#cookie-banner"]
  limit: 50                # The most pages of a snapshot, or page pairs of two live sites.
  threshold_percent: 0.5   # As --visual-threshold.
  diff: visual             # A directory, relative to the project file, as --visual-diff.
sites:
  old:
    url: https://www.example.com/
    screenshots:
      hide: [".carousel"]
```

- A flag of the command line overrides its key. `--hide` replaces each `hide` of the file.
- `--no-screenshots` overrides the section.
- The `hide` of the section and the `hide` of each site join, and they apply to the screenshots of both sites.
  So `webdiff snapshot`, two live sites, and `webdiff page` hide the same elements.
- `threshold_percent` is in percent, as `--visual-threshold`. `content.threshold` is a share from 0 to 1.
- A `screenshots:` line with each key in a comment is no section.
- With a snapshot of the old site, `webdiff site` takes the widths, the hidden elements, and the pages from the
  snapshot, not from the file. When only the file activates the check, it gives no check, with a notice, in two
  cases: the new site is a snapshot, or the snapshot of the old site has no screenshots. So an offline
  comparison of two snapshots still works.
- The `diff` directory and its parents can be new. Its real path must stay in the directory of the file.
- The section has no key for the Chrome executable. A project file can come from an other person, and such a
  key could run any program. Give `--chrome` on the command line.

The `crawl` section of a site, for example `sites.old.crawl`, overrides the `crawl` section for that site, key
by key. A header of it overrides the header with the same name. The credentials of the `crawl` section, a
cookie or an `Authorization` header, go only to the new site, as those of the command line. The credentials
of the section of a site go only to the origin of its `url`. So give the credentials of the old site in
`sites.old.crawl`:

```yaml
sites:
  old:
    url: https://www.old.example/
    crawl:
      headers:
        Authorization: Bearer ${WEBDIFF_OLD_TOKEN}
  new:
    url: https://staging.new.example/
    crawl:
      cookie: ["session=${WEBDIFF_NEW_SESSION}"]
```

Write no secret into the file. A placeholder `${NAME}` in `basic_auth`, `headers`, or `cookie` takes the
value of the environment variable `NAME`. The name must start with `WEBDIFF_`. When the variable does not exist, the run fails with a
message that names it. The reports hide the password.

A project file can come from an other person, for example in a cloned repository. So the file has limits
for your local files and your secrets:

- A placeholder reads only a variable that starts with `WEBDIFF_`, so the file cannot send an other secret
  of your environment to a site of its choice.
- An `output` of the file is a relative path in the directory of the file, with no `..`, no part that starts
  with `.`, and no `~` or `:`, so it cannot write into `.git/hooks/`, also with a Windows short name such as
  `GIT~1`. Before the write, webdiff checks the real directory of the output, so a symbolic link cannot
  lead out of the directory. `--output` on the command line has no limit.
- A path in `redirects.from` has the same limits, and it is relative to the directory of the file too. So
  the file cannot print a local file in an error message, for example `/proc/self/environ`.
- When the file sets `crawl.accept_invalid_certs`, a message on stderr says that the check of TLS
  certificates is off. When it sets `crawl.ignore_robots`, a message says that the crawl does not read
  `robots.txt`.

An unknown key or a value of the wrong type is an error that names its position, for example:

```text
webdiff.yml:12:3: unknown key `limt` in `crawl`. The keys are: limit, delay_ms, depth, tld, exclude, include, accept_invalid_certs, concurrency, user_agent, ignore_robots, from_sitemap, headers, cookie, resolve
```
