# Architecture Decision Records

An Architecture Decision Record (ADR) records one significant decision: the
context that forced it, what was decided, its consequences, and the
alternatives that were rejected. ADRs explain *why* the rules in
[`AGENTS.md`](../../AGENTS.md) exist; `AGENTS.md` states the rules themselves
and stays the source of truth for contributors.

## When an ADR is required

Write an ADR before merging a change that:

- adds a dependency to `tabboz-core` (`AGENTS.md` §2, rule 1);
- chooses or replaces a technology stack (language, framework, build tool);
- changes the repository layout or the dependency direction between
  components (`AGENTS.md` §2);
- changes a cross-component contract (for example how adapters talk to the
  core, or how determinism is guaranteed).

Scenario format details belong in `docs/scenario-format.md`, not in an ADR,
unless the change is architectural (for example replacing JSON).

## Numbering and file names

- ADRs are numbered sequentially with four digits, starting at `0001`.
- File name: `NNNN-kebab-case-title.md`, for example
  `0001-rust-core-wasm-pyo3.md`.
- An issue that names an ADR reserves its number. Reserved numbers are listed
  in the index below so nobody reuses them.
- Numbers are never reused, even if an ADR is rejected or withdrawn.

## Statuses and lifecycle

| Status | Meaning |
|--------|---------|
| `Proposed` | Written down for discussion; not yet in force. |
| `Accepted` | Decided and in force once merged. |
| `Superseded by NNNN` | Replaced by a later ADR, which links back to this one. |
| `Deprecated` | No longer applies, and nothing replaces it. |

An ADR whose PR records a decision that is already settled is written
directly as `Accepted`, dated the day it is written. `Proposed` is for ADRs
merged so the decision can be discussed before it is made.

Once an ADR is `Accepted`, its content is not edited, except to fix typos or
broken links and to change its status. To change a decision, write a new ADR
that supersedes the old one, and update the old one's status in the same PR.

## Template

Copy this into a new file, replacing the placeholders.

```markdown
# NNNN. <Decision title>

- **Status:** Proposed | Accepted | Superseded by NNNN | Deprecated
- **Date:** YYYY-MM-DD
- **Issue:** #<number>

## Context

The forces at play: requirements, constraints, and the problem that needs a
decision.

## Decision

What was decided, stated in full sentences ("We will …").

## Consequences

What becomes easier and what becomes harder. List positive and negative
consequences, and the follow-up work or rules the decision creates.

## Alternatives

Each option that was considered and rejected, and why.
```

## Index

| ADR | Title | Status |
|-----|-------|--------|
| [0001](0001-rust-core-wasm-pyo3.md) | Single Rust core with WASM and PyO3 adapters | Accepted |
| [0002](0002-frontend-stack.md) | Frontend stack: Preact and Vite on top of tabboz-wasm | Accepted |
| [0003](0003-format-v2-feed-statuses-tags.md) | Scenario format v2: action feed, statuses, and tags | Accepted |
| [0004](0004-format-v3-outcomes-decks-item-effects.md) | Scenario format v3: weighted outcomes, event memory, decks, and item effects | Accepted |
| [0005](0005-format-v4-presentation-fields.md) | Scenario format v4: presentation-only fields, and version 3 retired | Accepted |
| [0006](0006-format-v5-presentation-images.md) | Scenario format v5: presentation images and a layered portrait | Accepted (art style superseded by 0007) |
| [0007](0007-art-style-per-scenario.md) | Art style is chosen per scenario | Accepted |
