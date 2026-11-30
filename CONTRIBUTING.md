# Contributing to Web Diff

Thank you for your help. This file tells you how to report a problem, propose a feature, and send a change.
[AGENTS.md](AGENTS.md) has all the rules of the repository: the quality gate, the test requirements, and the
coding conventions.

## Report a bug

Open an issue on [GitHub](https://github.com/zoosky/webdiff/issues). Give these facts:

- the version of webdiff (`webdiff --version`) and of your operating system,
- the full command, with each secret replaced by a placeholder,
- what webdiff did, and what you expected. Copy the output, and the exit status (`echo $?`).

A small site that shows the problem helps most. Use a placeholder domain, for example `www.example.com`, and
not the domain of a real site. The fixture server of the tests (`fixture-server/`) can serve such a site:

1. Put the HTML files of the site into a directory, for example `repro/mysite/`. An optional `_routes.toml`
   gives redirects, status codes, and delays. The module docs of `fixture-server/src/routes.rs` describe it.
2. Serve the site: `cargo run -p webdiff-fixture-server -- --sites-dir repro --site mysite --port 9000`.
3. Run webdiff against `http://127.0.0.1:9000/`.

Crawl only sites that you own or have permission to test.

## Propose a feature

Open an issue that tells the problem first: what you want to check, and why the current commands cannot do
it. Then give an example: the command, and the result that you expect. A feature that has no agreed design
starts as a feature spec (see below).

## Track the work

The work items are in `specs/`, an Accent CMS site:

- Feature specs: `specs/content/features/`, listed in `f0000-feature-status.md`.
- Bug reports: `specs/content/bugs/`, listed in `b0000-bug-status.md`.

Make each new item with `accent new`, so it gets the next free identifier:

```console
accent new feature "Short title" --path specs/content/features --config specs/config.yaml
accent new bug "Short title" --path specs/content/bugs --config specs/config.yaml
```

The section pages `specs/content/features/README.md` and `specs/content/bugs/README.md` describe the format.

## Send a change

1. Fork the repository, and make a branch: `feature/<name>` or `fix/<name>`.
2. Make the change, with tests. The tests use the fixture server, never a public website.
3. Update the documentation of a change that a user can see: the applicable README, and an entry under
   `## Unreleased` in `CHANGELOG.md`.
4. Update the spec of the change: its state and its status line. The trackers show the change from the
   frontmatter, so do not edit their tables.
5. Run the quality gate. It is the same as CI:

   ```console
   .github/scripts/ci.sh --parallel
   ```

   `ci.sh --help` lists the jobs, and AGENTS.md tells how to install the tools that they need.
6. Open a pull request. One pull request has one feature or one fix.

webdiff follows [Semantic Versioning](https://semver.org/). A change of the public API of the library needs a
new major or minor version. So tell in the pull request when your change breaks an API.

## Write the documentation

The documentation, the comments, the messages of the program, and the commit messages use ASD-STE100
Simplified Technical English. In short:

- Write short sentences: 20 words or fewer in an instruction, 25 words or fewer in a description.
- Use the active voice and the simple tenses.
- Do not use the -ing form of a verb, and do not use a phrasal verb such as "set up" or "find out".
- Use no emoji.

AGENTS.md has the full rules.

## Code of conduct

Be respectful and helpful in each issue, pull request, and review. The GitHub Community Guidelines apply.
