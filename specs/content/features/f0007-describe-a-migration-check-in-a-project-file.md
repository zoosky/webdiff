---
title: 'F0007: Describe a migration check in a project file'
alias: f0007
state: done
priority: p2
group: migration_check
complexity: medium
dependencies: [f0004]
acceptance: []
file_refs:
  - cli/src/project/mod.rs
  - cli/src/project/reader.rs
  - cli/src/project/template.yml
  - cli/src/main.rs
related: [f0008, f0006]
uid: 01a21f0e-67be-730d-b328-e93bf1f3c2af
---

# F0007: Describe a migration check in a project file

**Status:** Done (2026-11-28, PR #26)
**Priority:** P2
**Dependencies:** f0004

## Problem

A migration check has many inputs: two sites, mapping rules, include and
exclude patterns, crawl limits, credentials for staging, and thresholds. On
the command line, these inputs are long and difficult to repeat. A team must
be able to commit the check next to the migration plan, and run it the same
way each time.

## Proposal

- webdiff reads a project file: `webdiff.toml` in the current directory by
  default, or the file that `--config <PATH>` names. TOML, because Rust users
  know it from Cargo.
- The file has these sections:
  - `[sites.old]` and `[sites.new]`: the base URL, credentials, and headers.
  - `[[map]]`: the mapping rules of f0004, in order.
  - `[crawl]`: limits, delay, concurrency, include, and exclude (f0008).
  - `[checks]`: the checks to run, and their thresholds (f0006).
- A secret comes from an environment variable, for example
  `${WEBDIFF_NEW_PASSWORD}`. Never write a secret into the file.
- A CLI flag overrides the same value from the file.
- `webdiff init` writes a commented example file.

Example:

```toml
[sites.old]
url = "https://www.old.example"

[sites.new]
url = "https://staging.new.example"
basic_auth = { user = "review", password = "${WEBDIFF_NEW_PASSWORD}" }

[[map]]
prefix = "/de/produkte/"
to = "/de/products/"

[crawl]
limit = 5000
delay_ms = 100
exclude = ["/search", "/cart"]

[checks]
fail_on = ["missing", "broken"]
```

## Design

The user decided these points on 2026-11-28. They change the proposal
above:

- **YAML, not TOML.** The file is `webdiff.yml`, and the library is
  [yqr](https://github.com/zoosky/yqr) of the user. driller, the load
  tester of the user, reads YAML plans too, so the files share one style.
  A later feature writes a driller plan from the URLs of a check (f0021).
- **`site` and `redirects`** read the file. `sites.old` and `sites.new`
  feed `site`, a `redirects` section feeds `redirects`, and `map` and
  `crawl` apply to both.
- **A mapping rule** has `prefix` or `regex`, and `to`.
- **Only with `--config`.** The user first chose `webdiff.yml` of the
  current directory as the default. The code review of PR #26 found that
  the guard trusts the hosts of the file, so a `webdiff.yml` of a cloned
  repository could send the crawl to an internal service. The user then
  decided on 2026-11-28 that webdiff reads a project file only with
  `--config <PATH>`. `webdiff init` writes `webdiff.yml` by default.

The implementation follows these rules:

- yqr has no feature on: `validate::check_str` gives the syntax errors
  with their line and column, and `fidelity::open` gives the value tree
  with the position of each node. So an unknown key names its line, with
  no JSON Schema library.
- A placeholder `${NAME}` applies only to the values of `basic_auth`. A
  `to` of a mapping rule can have the group reference `${name}`, so a
  placeholder there would change the rule.
- A CLI flag overrides the same value of the file. `--map` replaces the
  rules of the file, and `--blacklist-url` replaces `crawl.exclude`.

Example:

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
  exclude:
    - /search
    - /cart

site:
  fail_on: [missing]

redirects:
  from: https://www.old.example/sitemap.xml
  fail_on: [loop, broken, wrong_target]
```

## Acceptance criteria

- [x] `webdiff site --config webdiff.yml` runs the same check as the
      equivalent command line. A test compares both reports
      (`the_project_file_runs_the_same_check_as_the_command_line`).
- [x] An unknown key is an error that names the key and its line
      (`an_unknown_key_names_the_key_and_its_line`).
- [x] A secret placeholder with no environment variable is an error that
      names the variable
      (`a_placeholder_with_no_variable_names_the_variable`).
- [x] `webdiff init` writes a file that `webdiff site --config` accepts
      (`init_writes_a_file_that_site_accepts`).

## Resolution

- `cli/src/project/` reads the file. `reader.rs` walks the value tree of
  yqr, and it gives each error the position of its node or of its key.
  yqr has no feature on, so the file adds three crates: `yqr`, `noyalib`,
  and `serde_ignored`. The `schema` feature of yqr would add 24 crates
  for JSON Schema, and the reader needs none of them.
- `validate::check_str` of yqr, in strict mode, checks the syntax first.
  So a key that a mapping has two times is an error too.
- `main.rs` loads the file, gives the `crawl` section to the global
  options, and takes each value of `site` and `redirects` from the
  command line, else from the file, else from the default. So the
  options `--format`, `--fail-on`, and `--max-redirects` have no default
  of clap any more.
- `--config` is global, so it can come after the subcommand:
  `webdiff site --config webdiff.yml`. `webdiff init --config <PATH>`
  writes that file.
- `webdiff init` writes `cli/src/project/template.yml`. A unit test loads
  the template, and a CLI test runs `site` with it.
- f0021 records the driller plan, which the user wants as a later
  feature.
- An automated security review found that a file of an other person, for
  example in a cloned repository, could read each environment variable,
  write its report over each file, and disable the certificate check with
  no sign. Now a placeholder reads only a variable with the prefix
  `WEBDIFF_`. An `output` of the file is a relative path with no `..`, in
  the directory of the file. When the file sets
  `crawl.accept_invalid_certs`, stderr says so.
- A second review found two ways around the limit of `output`: a symbolic
  link of the repository, for example `reports -> ~/.ssh`, and a path in
  `.git/hooks/`, which git runs. Now no part of the path can start with
  `.`, and `Project::check_output` checks the real directory of the
  output before the write. A symbolic link as the output is refused.
- A third review found that a Windows short name, for example `GIT~1`,
  names `.git` with no `.`. Now the check of the real path refuses each
  part that starts with `.`, and a path of the file cannot have `~` or
  `:`, which also stops an NTFS alternate data stream.

The code review of PR #26 found these points too, and the PR closes them:

- A regex rule with an escaped `\=` stopped matching, because the rewrite
  of `=` to `\x3D` also changed the `=` after the backslash.
  `escape_equals` reads the escapes now.
- A section with each key in a comment is YAML null. The reader reads it
  as an empty mapping, and an error of a value with no text has the
  position of its key.
- `redirects.from` has the limits of `output`, and it is relative to the
  directory of the file. So a file cannot print `/proc/self/environ` in
  an error message.
- `fail_on` of the file cannot be empty or have `none` with an other
  value, and the message has the position, not the name of a flag.
- A `redirects.host` on the origin of `sites.new` gets its `basic_auth`.
- The usage lines of `cli/README.md` show `OLD`, `NEW`, `--from`, and
  `--host` as optional.

## The keys that f0008 adds

f0008 adds its crawl controls to the project file in two steps (the
decision of the user of 2026-11-29):

1. The crawl controls: `crawl.concurrency`, `crawl.user_agent`,
   `crawl.ignore_robots`, `crawl.include`, and `crawl.from_sitemap`. The
   existing `crawl.exclude` is the key of `--exclude`. Done: the reader
   accepts these keys, and `cli/tests/crawl_controls.rs` tests them.
2. The staging access: `crawl.headers`, `crawl.cookie`, and
   `crawl.resolve`, and the settings of one site, `sites.old.crawl` and
   `sites.new.crawl`, which override `crawl` for that site. Done for the
   three keys (step 2a): `crawl.headers` is a mapping of names to values,
   and `crawl.cookie` and `crawl.resolve` are lists. Done for the settings
   of one site (step 2b): a `crawl` section of a site has each key of
   `crawl`.

