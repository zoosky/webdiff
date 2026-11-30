# Fixture sites

`webdiff-fixture-server` serves these sites on a free loopback port for the
tests of webdiff. Each directory is one site. A test starts a server for a
site with `FixtureServer::start("site-a")`.

| Site | Role |
|------|------|
| `site-a` | The old site of a migration |
| `site-b` | The new site, with the known differences below |
| `staging` | A small site behind Basic Auth (`review` / `fixture`) with three pages: `/`, `/about.html`, and `/team.html`. They link to each other with relative links (`about.html`, `./`) and with absolute paths (`/`) |

The checks of webdiff assert these differences. A change to a fixture site
must update this file in the same commit, so a test and this list always
agree.

## Known differences between site-a and site-b

| Kind | site-a | site-b |
|------|--------|--------|
| Moved path | `/de/produkte/` | `/de/products/`. `/de/produkte/` redirects there with 301 |
| Missing page | `/team.html` | 404 |
| New page | none | `/blog/` |
| Changed title | `/about.html`: "About us" | `/about.html`: "About Example Shop" (the `<h1>` stays "About us") |
| Changed paragraph | `/contact.html`: "Call us from Monday to Friday." | "Call us from Monday to Saturday." |
| Removed paragraph | `/about.html`: "We answer each mail in one day." | `/about.html`: none |
| Other markup, same text | `/de/produkte/`: `main`, `h1`, `p` | `/de/products/`: more wrappers, classes, and a `span`, with the same text |
| Broken link | none | `/news/2024.html` links to `/news/2023.html`, which gives 404 |
| Link to the old host | none | `/legal.html` links to `http://old.example/legal.html` |
| Broken asset | none | `/about.html` loads `/missing.js`, which gives 404. Its style sheet `/style.css` exists |
| Redirected link | none | `/about.html` links to `/old-contact.html`, which redirects to `/contact.html` with 302 |
| Link to a staging host | none | `/about.html` links to `http://staging.new.example/about.html` |
| Mixed content | none | `/about.html` loads the image `http://cdn.example/logo.png`. Over HTTPS (`Options { tls: true, .. }`), this is mixed content |
| Mojibake | `/faq.html`: "Größe" | `/faq.html`: "GrÃ¶ÃŸe" |
| Changed meta description | `/about.html`: "About us" | `/about.html`: "About Example Shop" |
| Missing meta description | `/contact.html`: "Contact" | `/contact.html`: none |
| New `noindex` | `/faq.html`: no meta robots | `/faq.html`: `noindex` |
| Canonical link to the old host | `/legal.html`: to itself | `/legal.html`: to `http://old.example/legal.html` |
| Missing JSON-LD | `/`: an `Organization` block | `/`: none |
| Same title on two pages | none | `/` and `/blog/`: "Example Shop" |
| Missing URL of the sitemap | `sitemap.xml` lists `/team.html` | `sitemap.xml` does not list it |
| Broken URL of the sitemap | none | `sitemap.xml` lists `/news/2023.html`, which gives 404 |

The SEO metadata of the other fields is the same on both sites, after the
mapping of the old URLs (f0009): the canonical links to the page itself, the
`hreflang` links of `/` (also to `/de/produkte/` and `/de/products/`),
`og:title` of `/`, and `og:image` of `/about.html`.

The link to the old host uses the fixed name `old.example`, because the port
of the site-a server is random. A check that looks for links to the old host
must name `old.example` as that host: the link check (f0011) of a test starts
site-a as `http://old.example:PORT/` with `--resolve`. The links of
`/about.html` to the staging host and to `cdn.example` are on other hosts, so
the link check sends them no request. The links and the assets of
`/about.html` are outside its `main` element, so the text of the page stays
the same.

Both sites have the same `robots.txt` (it disallows `/private/`, and the index
page links to `/private/`), and a `sitemap.xml` with their own pages.

## Route table of site-b

`site-b/_routes.toml` defines these behaviors:

| Path | Behavior |
|------|----------|
| `/de/produkte/` | 301 to `/de/products/` (the moved path) |
| `/old-contact.html` | 302 to `/contact.html` (a temporary redirect) |
| `/temporary-307` | 307 to `/about.html` |
| `/permanent-308` | 308 to `/about.html` |
| `/discontinued.html` | 301 to `/`, the home page, not a matching page |
| `/moved-to-missing` | 301 to `/missing.html`, which does not exist (404) |
| `/absolute` | 301 to `{{origin}}/about.html` (an absolute target) |
| `/chain-1` | 301 to `/chain-2`, then `/chain-3`, then `/about.html` |
| `/loop-a` | 301 to `/loop-b`, which redirects back to `/loop-a` |
| `/error` | 500 |
| `/gone` | 410 |
| `/slow.html` | 400 ms delay, then the page |
| `/truncated.html` | announces the full length, sends 100 bytes, and closes the connection |

## Placeholders and other routes

- The server replaces `{{origin}}` in `.html`, `.xml`, and `.txt` files and in
  redirect targets with its own origin, from the `Host` header of the
  request. Canonical links, `robots.txt`, and `sitemap.xml` use it.
- In a redirect target, `{{port}}` is the port of the server. A test can
  redirect to an other host name of the same server with it, for example
  `http://localhost:{{port}}/new.html`.
- Each site also has the cookie session of the driller fixture server:
  `GET /login?user=example&password=3x4mpl3` sets `sid`, and `GET /counter`
  returns `{"counter":N}`, or 403 without a session.
- Files and directories that start with `_` or `.` are never served.

## Generated sites

`webdiff_fixture_server::generated::generate(dir, articles)` writes the sites
`old` and `new` into `dir`, for a test of a large crawl. Start a server for
each with `Options { sites_dir: dir, .. }`.
Each site has a start page, one section page for each 50 articles, and the
articles. The new site has these differences:

| Kind | old | new |
|------|-----|-----|
| Moved path | `/section-0/` | `/area-0/`. Map it with `generated::MAP_RULE` |
| Missing page | the last article of each full section | 404 |
| New page | none | `new-0.html` in each section |

`generate` returns the counts that `webdiff site` must give.
