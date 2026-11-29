---
name: issue-implementation
description: Implement an open-tabboz GitHub issue end to end — branch, tests first, minimal code that respects the core/adapter boundaries, docs, quality gates, a single independent review round with fixes, Conventional Commits, push, and (only when asked) a PR from the repository template. Use when asked to implement, fix, work on, or resolve an issue, or to execute a breakdown produced by the issue-breakdown skill.
---

# Issue Implementation

Executes one issue as one logical change. The result is a pushed branch and
an **implementation report** (which becomes the PR description when a PR is
requested).

`AGENTS.md` is the source of truth. If this skill disagrees with it,
`AGENTS.md` wins; fix this skill in the same PR.

## Inputs

- An issue number (e.g. `#12`), optional.
  - **Given:** work on that issue. If it is not ready (Step 0), stop and
    report why; don't switch to another issue.
  - **Not given:** select a ready one with *Issue selection* below.
- A breakdown report for it, from the conversation or an issue comment.
  **If none exists, run the `issue-breakdown` skill first.** For a trivial
  change (typo, one-line fix) a short inline restatement of the acceptance
  criteria is enough.

## Issue selection (only when no issue is given)

List the open issues (`list_issues`, state `OPEN`) and keep only the
**ready** ones:

- open and not an `epic`;
- every issue under *Depends on* is closed;
- no open PR references it, and it is not assigned to someone other than
  the current user;
- its latest breakdown report, if any, does not say *Blocked* or *Needs
  clarification* (unless a later comment resolves the open questions).

Sort them with the **priority order** defined in the `issue-breakdown`
skill (Phase 0) and take the first. Announce it in one line with the reason
and the next two candidates, then continue without asking.

If the selected issue has no breakdown, run `issue-breakdown` on it. If the
breakdown is not *Ready*, report it and move to the next candidate; after
three non-ready candidates in a row, stop and report all of them. If no
issue is ready, say so, list what blocks the top candidates, and stop.

## Step 0 — Preconditions

- The breakdown status is **Ready**. If it is *Blocked* or *Needs
  clarification*, stop and ask the user (or, when the issue was
  auto-selected, move on as described in *Issue selection*); don't implement on assumptions that
  change the public API, the scenario format, or trajectories.
- The issue is a single logical change of reasonable size. If the breakdown
  recommends a split, implement one sub-issue at a time.
- Restate the acceptance checks in the conversation before editing
  (required by `CLAUDE.md`).

## Step 1 — Branch

- If the environment designates a branch, use it.
- Otherwise create `<type>/<issue-number>-<short-slug>` from an up-to-date
  default branch, e.g. `feat/12-engine-step`.
- Never commit to the default branch directly.

## Step 2 — Tests first

For each plan step:

1. Write the test(s) that encode the acceptance check.
2. Run them and confirm they **fail for the expected reason** (not a compile
   error elsewhere, not a typo). For bug fixes this failing test is mandatory.

Test rules (`AGENTS.md` §6):

- Core unit tests use small **inline fixture scenarios**; only smoke tests
  load `scenarios/`.
- No wall-clock time, network, or global RNG state.
- Never weaken, skip, or `#[ignore]` an existing test to get green.

## Step 3 — Implement

Write the smallest change that makes the tests pass, then refactor with the
tests green. Apply the rules of every area you touch:

**`crates/tabboz-core`**
- Only `serde` and `serde_json`; no I/O, clock, threads, `unsafe`,
  `println!`.
- Content-agnostic: no scenario identifiers, no balance numbers.
- Determinism: project PRNG only; integers for stats; checked or saturating
  arithmetic; no `HashMap` iteration in decisions; no platform float
  functions.
- Bad input returns `Result` with a JSON-path message; no panics.
- `#![deny(missing_docs)]`: `///` on every public item, `# Errors` /
  `# Panics` sections where relevant. Public types derive `Debug`, `Clone`,
  `PartialEq` (+ serde when crossing the JSON boundary).

**Adapters** (`tabboz-cli`, `tabboz-wasm`, `tabboz-py`, `python/open_tabboz`,
`web/`)
- Translate and present only. If you find yourself applying a delta, rolling
  an event, or deciding termination, the logic belongs in the core: stop and
  move it (or open an issue).
- Python: full type hints, `mypy --strict`, Google-style docstrings, keep
  `_core.pyi` in sync with the native module.
- TypeScript: `strict: true`, no unjustified `any`; boundary types come
  from `tabboz-wasm`, never hand-written in `web/`.
- Web UI always links to the source code (AGPL §13).

**Scenarios and format**
- Any change in `scenarios/` goes through the `scenario-validator` skill.
- A format change updates `docs/scenario-format.md`, the JSON Schema, and the
  `scenario-validator` skill reference together.

**Everywhere**
- English only (except player-facing scenario strings).
- No `TODO`, `todo!()`, `unimplemented!()`, `pass`-only bodies, or
  `NotImplementedError` stubs. Out-of-scope work becomes a proposed issue,
  not a placeholder.
- No `#[allow(...)]` or `# type: ignore` without a reason in a comment.

### Stop and ask when

- the work needs a new `tabboz-core` dependency or another architectural
  decision (needs an ADR);
- a test can only pass by weakening it or by regenerating golden files for a
  reason the issue does not cover;
- the issue turns out to be wrong or much larger than the breakdown said;
- the spec and the issue disagree.

## Step 4 — Quality gates

Run the gates for every touched area and keep the **real output**:

```bash
# Rust
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace

# Python
ruff format --check python tests && ruff check python tests
mypy --strict python tests
pytest

# Web (from web/, ADR-0002)
npm run build:wasm && npm run format:check && npm run lint && npm run typecheck
npm test && npm run build && npm run e2e
```

If `crates/tabboz-core` changed, run the boundary self-check:

```bash
cargo tree -p tabboz-core --edges normal --depth 1   # only serde, serde_json
grep -rniE "zarria|\"cash\"|\"study\"|\"day\"" crates/tabboz-core/src && echo "VIOLATION"
grep -rnE "std::(fs|net|time|thread)|println!|HashMap" crates/tabboz-core/src && echo "REVIEW"
```

The first lists only allowed crates; the second prints nothing; every hit of
the third is justified in the report.

If a gate cannot run (missing toolchain, the area doesn't exist yet), say so
explicitly. Never report a gate as passing without running it.

## Step 5 — Self-check

A quick pass on your own diff before asking for review: diff size (< 400
lines excluding data/generated files), no stray files, no debug output, no
unrelated refactors, every acceptance check has evidence.

## Step 6 — Commit locally

- Conventional Commits with scope (`feat(core): …`, `fix(wasm): …`,
  `test(py): …`, `docs(adr): …`, `ci: …`), imperative mood, subject ≤ 72
  characters. Body explains *why*; reference the issue (`Refs #N`).
- Golden regeneration goes in its own commit explaining the trajectory
  change.
- End every commit message with the attribution trailers required by the
  session.
- Don't push yet.

## Step 7 — Review (exactly one round)

Run the `change-review` skill on `origin/<default-branch>...HEAD` in a
**subagent with a fresh context**, passing only the issue number, the refs,
and the implementation report draft (acceptance evidence and gate output).

There is **one** review round. Do not run `change-review` again after the
fixes.

## Step 8 — Address findings and re-run the gates

- Fix every **Blocker** and **Major**. If you disagree with one, don't fix
  it silently or ignore it: record the reason in the report.
- Fix **Minor** findings when cheap and in scope; otherwise list them as
  follow-ups. Nits are optional.
- A finding that needs out-of-scope work becomes a proposed issue.
- Fixes go in new commits (`fix(<scope>): address review …` or folded into
  a more specific message); don't rewrite already-reviewed history.
- Re-run **all** the gates of Step 4 for the touched areas, including the
  boundary self-check, and update the report with the new output.

## Step 9 — Push

Push with `git push -u origin <branch>`; retry only on network errors.

## Step 10 — Pull request (only when asked)

Open a PR only on explicit request. Fill `.github/pull_request_template.md`:
`Closes #N` in the summary, tick only the checklist items that are actually
true, and paste the `scenario-validator` report or `N/A`. Add the
implementation report below. After opening it, offer to watch the PR for
review comments and CI.

## Output: implementation report

```markdown
## Implementation — #<N> <title>

**Branch:** `<branch>`  **Commits:** <k>

### Acceptance checks
| # | Check | Evidence |
|---|-------|----------|
| 1 | … | test `…` / command output / file |

### Quality gates
- `cargo fmt --all --check`: PASS
- `cargo clippy …`: PASS
- `cargo test --workspace`: PASS (<n> tests)
- Boundary self-check: deps = serde, serde_json; VIOLATION: none; REVIEW: <hits and justification>
- Not run: <gate> — <reason>

### Determinism
Golden files: unchanged | regenerated in <commit> because …

### Review
- Verdict: <verdict from change-review>
- Fixed: <finding> → <commit>
- Not fixed: <finding> — <reason> | follow-up

### Follow-ups
- Proposed issue: <title> — <why it is out of scope>
```

## Done when

- Every acceptance check has evidence in the report.
- One `change-review` round ran; every Blocker and Major is fixed or its
  rejection is justified.
- All relevant gates were re-run after the fixes and pass, or the gaps are
  stated.
- The branch is pushed and the working tree is clean.
