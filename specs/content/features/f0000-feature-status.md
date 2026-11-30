---
title: 'F0000: Feature Status Overview'
alias: f0000
model: tracker
---

Status tracker for all webdiff feature specifications, organized by group.
The counts and the tables come from the frontmatter of each spec: its
`group`, `state`, and `priority`. Do not edit the tables here. Change the
frontmatter of the spec.

**Legend:**

- Done -- the feature is shipped
- In Progress -- work has started
- Open -- accepted, but work has not started
- Proposed -- under consideration, not yet accepted
- Superseded -- replaced by another spec

---

## Foundation

CI, tests, and a clean library: the base for every other feature.

{% spec-table model="feature" group="foundation" progress=true /%}

---

## Migration check

The smallest useful product: compare two sites, verify redirects, report to people and CI.

{% spec-table model="feature" group="migration_check" progress=true /%}

---

## Page comparison

Checks on each matched page pair.

{% spec-table model="feature" group="page_comparison" progress=true /%}

---

## Visual and regression

Screenshots, saved baselines, and a report for people.

{% spec-table model="feature" group="visual_and_regression" progress=true /%}

---

## Library and distribution

A public API, releases, user documentation, and the performance record across releases.

{% spec-table model="feature" group="library_and_distribution" progress=true /%}

---

## Unassigned

New features that have no group yet. `accent new` files a feature here. Set
the `group` field of each one.

{% spec-table model="feature" group="unassigned" empty="None. Each feature has a group." /%}

---

## Summary

{% spec-summary groups=[{key: "foundation", title: "Foundation"}, {key: "migration_check", title: "Migration check"}, {key: "page_comparison", title: "Page comparison"}, {key: "visual_and_regression", title: "Visual and regression"}, {key: "library_and_distribution", title: "Library and distribution"}, {key: "unassigned", title: "Unassigned"}] /%}
