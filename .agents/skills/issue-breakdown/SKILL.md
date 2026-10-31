---
name: issue-breakdown
description: Analyze an open-tabboz GitHub issue (task or epic) before any code is written. Checks dependencies and readiness, restates acceptance criteria as testable checks, maps the work onto the architecture boundaries, sizes it, proposes sub-issues when it is too large, and produces a breakdown report with an implementation and test plan. Use when asked to analyze, plan, break down, scope, or triage an issue, or before starting implementation of any non-trivial issue.
---

# Issue Breakdown

Turns a GitHub issue into a plan that `issue-implementation` can execute
without guessing. The result is a **breakdown report**. This skill does not
write production code.

`AGENTS.md` is the source of truth. If this skill disagrees with it,
`AGENTS.md` wins; fix this skill in the same PR.

## Inputs

- An issue number (e.g. `#12`), optional. The repository is
  `giovanni-depalma/open-tabboz`.
  - **Given:** work on that issue (task or epic), whatever its priority.
  - **Not given:** select one with *Phase 0* below.
- Optional: the user's constraints (time box, "only plan the core part", ...).

## Phase 0 — Issue selection (only when no issue is given)

List the open issues (`list_issues`, state `OPEN`) and pick the
highest-priority one that still needs analysis.

**Candidates:** open, not an `epic`, no open PR that references it, not
assigned to someone other than the current user, and without a breakdown
comment (`## Breakdown — #N`) posted after the issue's last update.

**Priority order** (shared with `issue-implementation`; first difference wins):

1. **Unblocked first:** every *Depends on* issue is closed.
2. **Earlier phase first:** `[P0 …]` before `[P1 …]` … before `[P6 …]`.
3. **Unblocks more work first:** more open issues list it under
   *Depends on*.
4. **Lower issue number first.**

Announce the choice in one line with the reason and the next two
candidates, e.g. *"Selected #3 (P0, unblocked, 3 dependents); next: #2,
#4"*, then continue with Phase 1 without asking. If there are no candidates,
say so and stop.

## Phase 1 — Gather context

Read everything before forming an opinion:

1. The issue: title, body, labels, comments.
2. Its parent epic (if any): goal, exit criteria, and sibling sub-issues.
   If the issue *is* an epic, read all its sub-issues.
3. Every issue listed under **Depends on**, and its state (open/closed) and
   closing PR, if any.
4. The repository state relevant to the issue: `AGENTS.md`, `docs/adr/`,
   `docs/scenario-format.md`, `schemas/scenario.schema.json`, and the crates,
   modules, or files the issue touches. Confirm what *actually exists* on the
   default branch; issues are often written ahead of the code.

Use the GitHub MCP tools (`issue_read` with `get`, `get_comments`,
`get_parent`, `get_sub_issues`; `search_pull_requests` for linked PRs).

## Phase 2 — Readiness check

Classify the issue as **Ready**, **Blocked**, or **Needs clarification**:

- **Blocked** if any *Depends on* issue is open and the work truly needs its
  output (an API, a file, a spec section). Say exactly what is missing. A
  dependency that is open but whose needed part already exists on the default
  branch does not block; note it.
- **Needs clarification** if the issue is ambiguous, contradicts `AGENTS.md`,
  an ADR, or the format spec, or leaves a decision open that changes the
  public API or the trajectory. List each open question with the options and
  a recommended answer.
- **Ready** otherwise.

A blocked or unclear issue still gets a full report: the plan states its
assumptions so the work can resume quickly.

## Phase 3 — Acceptance criteria

Restate the issue's tasks and acceptance criteria as a numbered list of
**verifiable checks**. Each check names how it will be proven: a test name, a
command and its expected output, or a file that must exist. Vague criteria
("works well", "is fast") must be turned into something measurable or raised
as an open question.

Always add the implicit criteria that apply to every change:

- Quality gates of `AGENTS.md` §6 pass for every touched area.
- New behavior has tests; bug fixes start from a failing test.
- Public items are documented.
- Golden trajectories are unchanged, unless the issue is about changing them.

## Phase 4 — Design against the boundaries

For each piece of work, decide **where it lives** and justify it with
`AGENTS.md` §2:

| Question | Rule |
|----------|------|
| Is it a game rule (deltas, events, termination, reward)? | `tabboz-core` only. |
| Does it name a stat/action/item or hold a balance number? | Scenario JSON only. |
| Is it translation, presentation, or I/O? | The adapter (`tabboz-cli`, `tabboz-wasm`, `tabboz-py`, `python/open_tabboz`, `web/`). |
| Is it observation normalization or a Gymnasium space? | Python env. |
| Does it need a new crate dependency in `tabboz-core`? | Needs an ADR. Flag it. |
| Does it change the scenario format? | `docs/scenario-format.md` and the JSON Schema change together, and the `scenario-validator` skill is updated. |
| Is it an architectural choice (stack, layout, protocol)? | Needs an ADR in `docs/adr/`. |

Then record:

- **Files and modules** to create or change.
- **Public API sketch**: Rust signatures, error enum variants, Python/TS
  signatures. Keep it minimal and adapter-friendly.
- **Determinism impact**: any new randomness (must use the project PRNG), any
  float math, any iteration order. State whether golden files will change and
  why.
- **Error handling**: which inputs are rejected, with which `ScenarioError`
  JSON-path messages. No panics on bad input.
- **Risks** and anything the reviewer should look at first.

## Phase 5 — Sizing and split

Estimate changed lines (excluding scenario data and generated files) and
count logical changes. Split the issue if any of these hold:

- more than ~400 changed lines;
- more than one logical change (e.g. a format change *and* an engine feature);
- it touches several areas that can land independently (core vs. adapter);
- part of it is blocked and part is not.

For each proposed sub-issue, write the full text in the repository's issue
style:

```markdown
Title: [Px Phase] <imperative summary>
Labels: area:<...>

## Tasks
- [ ] ...

## Acceptance criteria
- ...

## Depends on
- <title> (#N)
```

Use the phase prefixes from `AGENTS.md` §7. Order the sub-issues so each one
leaves the default branch green.

**Do not create, edit, or comment on issues unless the user asks.** Present
the proposed text; create sub-issues (and link them with `sub_issue_write`)
only on explicit request.

### Epics

For an epic, the breakdown is about coverage and ordering, not code:

- Map every exit criterion to the sub-issue(s) that deliver it. Report
  uncovered criteria and propose issues for them.
- Draw the dependency graph between sub-issues and give a recommended order,
  marking which ones can run in parallel.
- Flag sub-issues that are too large (Phase 5) or that overlap.

## Phase 6 — Implementation and test plan

An ordered list of small steps. Each step names the test(s) written first,
the code change, and the command that proves it. Tests follow `AGENTS.md`
§6 *Testing rules*: inline fixture scenarios for core unit tests, no
wall-clock, network, or global RNG.

Also name:

- the commit plan (Conventional Commits with scope; a dedicated commit for
  any golden regeneration);
- the quality gates to run, by area;
- whether the `scenario-validator` skill applies.

## Output: breakdown report

Present this in the conversation. Post it as an issue comment only if the
user asks; a GitHub comment must end with the attribution footer required by
the session.

```markdown
## Breakdown — #<N> <title>

**Status:** Ready | Blocked (by #…) | Needs clarification
**Areas:** core / cli / wasm / py / web / scenario / docs / ci
**Estimated size:** ~<lines> lines, <k> logical change(s) → single PR | split into <k>

### Acceptance checks
1. <check> — proven by <test / command / file>

### Open questions
- <question> — options: A / B — recommended: A, because …

### Design
- Placement and boundary notes
- Files: …
- API sketch: …
- Determinism / golden impact: …
- Errors: …
- ADR / format-spec / schema changes: none | …

### Plan
1. Test `<name>` (red) → change `<file>` → `cargo test -p <crate> <name>`
2. …

### Commits
- `feat(core): …`

### Proposed sub-issues
(only if a split is recommended)

### Risks
- …
```

## Done when

- Every task and acceptance criterion of the issue maps to at least one
  acceptance check, and every check maps to a plan step.
- Every open question has a recommended answer.
- No part of the plan breaks an `AGENTS.md` §2 boundary without an ADR.
