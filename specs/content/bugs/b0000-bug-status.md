---
title: 'B0000: Bug Status'
alias: b0000
model: tracker
---

Status tracker for all webdiff bug reports. The tables come from the
frontmatter of each bug report: its `state`, `priority`, `affects`, and
`fixed_in`. Do not edit them here. To move a bug from **Open** to
**Closed**, set `state: resolved` and `fixed_in` in its report.

## Open

Bugs with the state `open` or `in_progress`.

{% spec-table model="bug" states=["open", "in_progress"] columns=["id", "title", "status", "priority", "affects"] empty="No open bugs." /%}

## Closed

Bugs with the state `done`, `resolved`, `superseded`, or `historical`.

{% spec-table model="bug" states=["done", "resolved", "superseded", "historical"] columns=["id", "title", "status", "fixed_in"] empty="No closed bugs." /%}
