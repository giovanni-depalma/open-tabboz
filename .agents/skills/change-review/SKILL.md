---
name: change-review
description: Review an open-tabboz change (a PR number, a branch, or a commit range) the way the project's reviewers do — boundaries, determinism, correctness bugs, test coverage against the issue's acceptance criteria, docs, scenarios, language — and produce a findings report with a verdict. Use when asked to review a PR or a diff, and as the review step of the issue-implementation skill.
---

# Change Review

Reviews one change against `AGENTS.md` and the issue it resolves. The result
is a **review report**: findings ranked by severity and a verdict. This skill
does not modify code.

`AGENTS.md` is the source of truth. If this skill disagrees with it,
`AGENTS.md` wins; fix this skill in the same PR.

## Inputs

- The change to review, one of:
  - a PR number (`#36`): read it with `pull_request_read` (`get`,
    `get_diff`, `get_files`);
  - a branch: diff it against the default branch,
    `git diff origin/main...<branch>`;
  - a commit range: `git diff <base>...<head>`.
- The issue it resolves (from `Closes #N` / `Refs #N`, or given). Read its
  tasks and acceptance criteria, and the breakdown report if one exists.
- Optional: the implementation report (gate output, evidence table).

### Independence

When this skill runs as part of `issue-implementation`, run it in a
**subagent with a fresh context**. Give it only: the issue number, the base
and head refs, and the implementation report. Do not pass the implementer's
reasoning or plan beyond what is in the issue and the breakdown report; the
point is a second pair of eyes.

## Phase 1 — Understand the change

- List the touched files and areas (core, cli, wasm, py, web, scenario,
  docs, ci) and the diff size, excluding scenario data and generated files.
- Read every changed hunk **and enough surrounding code** to judge it: the
  callers of a changed function, the tests of a changed module, the spec
  section a change implements.
- Map each acceptance criterion of the issue to the code and tests that
  claim to satisfy it.

## Phase 2 — Review, in the order of `AGENTS.md` §7

### 1. Boundaries
- `tabboz-core`: dependencies only `serde`, `serde_json`; no I/O, clock,
  threads, `unsafe`, `println!`; no scenario identifiers or balance numbers.
  Run the boundary self-check from `CLAUDE.md` if the core changed.
- Adapters: nothing that applies deltas, rolls events, decides termination,
  or computes reward. Normalization and Gymnasium spaces only in the Python
  env.

### 2. Determinism
- Randomness only from the project PRNG; draws happen in the documented
  order.
- No `HashMap`/`HashSet` iteration that affects results; no platform float
  functions; stats stay integers.
- Golden files: unchanged, or regenerated in a dedicated commit whose
  message explains the trajectory change.

### 3. Correctness
Look for real bugs, not style. Areas to probe:

- **Step pipeline:** order of action effects → `per_step_effects` → item
  `passive_effects` → events → termination; clamping after each
  application; failure before victory before truncation.
- **Integer arithmetic:** overflow at `i64` extremes, saturating vs. checked
  semantics as specified, off-by-one in bounds and comparisons (`<` vs `<=`).
- **Validation:** every bad input returns `Result` with the right JSON path;
  no `unwrap()`/`expect()` on untrusted data; no panics reachable from
  public API.
- **Masking:** the mask and `step` agree on legality; illegal actions fail
  with the documented error.
- **Adapters:** faithful translation (indices, types, error mapping), no
  silent truncation or lossy conversion, `_core.pyi` matches the native
  module, TS types match the WASM exports.
- **Edge cases:** empty collections, zero/one-step episodes, probability
  `0` and `1`, `max_owned` reached, stats at `min`/`max`.

For each suspected bug, build a concrete failure scenario (input → wrong
output or crash). If you cannot build one, it is at most a *nit* or a
question, not a bug.

### 4. Tests
- Every acceptance criterion has a test or a stated proof.
- Tests would fail without the change (they assert behavior, not just that
  code runs); bug fixes include the regression test.
- Core unit tests use inline fixtures; no wall-clock, network, or global RNG.
- No test was weakened, skipped, or `#[ignore]`d.

### 5. Docs
- Public items documented (`# Errors` / `# Panics` where relevant;
  Google-style docstrings in Python).
- Format changes update `docs/scenario-format.md`, the JSON Schema, and the
  `scenario-validator` skill together; architectural choices have an ADR.

### 6. Scenarios and language
- Changed scenario files come with a `scenario-validator` report.
- English everywhere except player-facing scenario strings; no `TODO` or
  stub placeholders; no unjustified `#[allow]` / `# type: ignore`.

### Process
- Conventional Commits with scope, subject ≤ 72 characters; one logical
  change; size < 400 lines (or justified).
- Gate output in the implementation report is real and covers every touched
  area.

## Phase 3 — Classify findings

| Severity | Meaning | Effect on verdict |
|----------|---------|-------------------|
| **Blocker** | Boundary or determinism violation, correctness bug with a concrete failure scenario, missing test for an acceptance criterion, red gate | Changes requested |
| **Major** | Likely bug or gap without a full failure scenario, missing docs on public items, spec/schema out of sync | Changes requested |
| **Minor** | Readability, naming, small simplification, test that could be sharper | Approve with comments |
| **Nit / question** | Taste, or something to clarify | Approve with comments |

Report only findings you checked against the code. Drop anything you could
not confirm, or mark it explicitly as a question.

## Output: review report

Present it in the conversation. Post it on a PR (a review or inline
comments) only if the user asks; every GitHub comment must end with the
attribution footer required by the session.

```markdown
## Review — <PR #M | branch | range> (resolves #N)

**Verdict:** Approve | Approve with comments | Changes requested
**Scope:** <areas>, ~<lines> lines

### Acceptance coverage
| # | Criterion | Covered by | OK |
|---|-----------|------------|----|

### Findings
1. **Blocker** — `path/file.rs:42` — <defect>
   - Failure scenario: <input → wrong output / crash>
   - Suggested fix: <short>
2. **Minor** — …

### Checks run
- Boundary self-check: <output summary>
- Other commands: …
```

## Done when

- Every changed file was read, and every acceptance criterion is mapped.
- Every Blocker and Major has a location, a failure scenario or concrete
  gap, and a suggested fix.
- The verdict follows from the severity table.
