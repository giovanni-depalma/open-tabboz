# 0002. Frontend stack: Preact and Vite on top of tabboz-wasm

- **Status:** Accepted
- **Date:** 2026-11-29
- **Issue:** #22

## Context

The web game (epic #21) is a text and stat UI on top of the Rust engine:
- stat bars;
- action buttons driven by the action mask, with the reason an action is
  unavailable;
- an event log and an end screen;
- save and restore;
- export of a finished game as a record (#24).

[ADR-0001](0001-rust-core-wasm-pyo3.md) left open how the frontend reaches
the core: through `tabboz-wasm`, or directly from a Rust frontend.

The spike in #22 built the same throwaway prototype on `tabboz_1997` with
four candidates: vanilla TypeScript, Svelte 5, and Preact 10 (each through a
small `wasm-bindgen` bridge), and Leptos 0.8 (client-side rendering with
`trunk`, calling `tabboz-core` directly). One Playwright script drove all four
through the same checks, and all four passed them:
- replaying the `tabboz_1997_study_failure` golden trajectory through the UI,
  with the stats checked after every step;
- save, new game, then load;
- keyboard-only play.

The measurements are on the unmerged branch `spike/22-frontend-prototypes`
(`spike-22/RESULTS.md`). The rows that matter for this decision:

| Metric | Vanilla TS | Svelte | Preact | Leptos |
|--------|-----------|--------|--------|--------|
| Total transfer, gzip | 110.7 KB | 124.7 KB | 115.9 KB | 158.7 KB |
| First load, Slow 4G + 4× CPU (median of 5) | 1264 ms | 1335 ms | 1266 ms | 1290 ms |
| Edit → visible in the browser (median of 5) | 157 ms, state lost | 43 ms, HMR | 44 ms, HMR | 2511 ms, state lost |
| UI code, excluding the shared layer | 40 lines | 42 lines | 46 lines | 153 lines (includes its own engine glue and i18n) |
| Shared TS layer (engine glue, i18n, payload types) | 104 lines | 104 lines | 104 lines | n/a |
| Boundary layer needed | bridge + TS types | same | same | none |
| Third-party packages | 17 npm | 47 npm | 90 npm | 223 crates |

Two findings shape the decision:
- **No difference for players.** About 105 KB gzip of every bundle is the
  engine plus `serde_json`, and every option ships it. First-load times are
  within 6% of each other, and the UI is a few dozen elements, so no option
  is noticeably faster to use. The options differ only for the people (and
  agents) who build the UI.
- **The trade-off is boundary safety against iteration speed and
  familiarity.**
  - Leptos removes the JS↔WASM layer, and the compiler checks the core types
    all the way into the UI.
  - The TypeScript options need the full #23 bindings, and their JSON
    payload types can drift from the Rust types unless they are generated
    and tested.
  - In exchange, Vite's hot reload keeps the game state and is about 50
    times faster than a Leptos rebuild, and the API has been stable for
    years. Counted with their shared glue, the TypeScript options and Leptos
    need about the same number of lines (about 150 each). Line count doesn't
    decide; the difference is that the Preact components are plain JSX,
    while Leptos puts everything in `view!` and `engine.with(...)` code.

The owner rated the subjective criteria:

| Criterion | Vanilla TS | Svelte | Preact | Leptos |
|-----------|-----------|--------|--------|--------|
| Contributor familiarity | medium | low | **high** (React) | low |
| Learning value | low | medium | low | **high** |
| Difficulty for someone new to Rust | low | low | low | high |
| Fit for AI-agent-driven development | medium | medium | **high** | low |

The last row is new. Most of the web work will be done by AI agents and
reviewed by the owner. That changes the weight of the criteria:
- An agent produces correct React-style code far more reliably than code for
  a 0.x framework whose API changed in each recent minor release, especially
  when the macro errors are hard to read.
- The owner can review a Preact change confidently. A Leptos change would
  put reactive closures and macros in front of a reviewer who is still
  learning Rust.

## Decision

We will build the web game with **Preact and Vite in strict TypeScript**,
reaching the engine only through **`tabboz-wasm`**. The architecture in
`AGENTS.md` §2 is unchanged: `web/` depends on `tabboz-wasm`, never on
`tabboz-core` directly, and contains no game rules.

### Boundary contract (scope of #23)

The type safety that Leptos would give for free becomes a requirement on the
bindings:

- **Generated payload types.** The TypeScript types of every value crossing
  the boundary (step result, blockers, the displayed state, errors) are
  generated from Rust types in `tabboz-wasm`. They are never written by hand
  in `web/`.
  - `tabboz-core` keeps only `serde` and `serde_json`. Any type-generation
    derive lives in `tabboz-wasm`, on *mirror types* of the core's serialized
    output.
  - Production values go through the mirror types, so the generated `.d.ts`
    describes exactly what the UI receives.
  - A core value reaches its mirror by a serde round trip: core `Serialize`,
    then mirror `Deserialize` with unknown fields rejected. Hand-written
    `From` conversions are not allowed. Several core enums are
    `#[non_exhaustive]`, so matching them from another crate needs a
    wildcard arm, which would silently absorb a new variant.
- **Drift is a test failure.** The conformance tests of `tabboz-wasm` cover
  every payload type:
  - every step of every file in `tests/golden/`;
  - the blockers of every action at every golden step;
  - the errors from a small set of invalid-input fixtures (scenario, state,
    and action errors).

  A core change that adds or renames a serialized field or variant then
  fails CI instead of silently reaching the UI.
- **64-bit integers.** No integer that can leave ±(2^53 − 1) reaches a
  JavaScript `number`.
  - Seeds cross as decimal strings, the same form `tabboz play --record`
    writes.
  - A stat change's `delta` crosses as a decimal string. It is the product
    of a passive delta and an owned count, which the format bounds only
    separately, so it can exceed 2^53 even in a valid scenario. The UI only
    displays it.
  - Other integers in the payloads (stat values, steps, owned counts, status
    and feed values) are bounded by the format to ±(2^53 − 1), so they cross
    as `number`. A future format change that lifts such a bound must revisit
    this list.
- **Saved games** cross as opaque strings (`saveState()` / `loadState()`).
  This keeps them a byte-for-byte round trip of the core's saved state, and
  the save format stays the core's business. The typed state from `state()`
  is for display only.
- **Errors** become JS exceptions carrying the core message and, for
  scenario errors, its JSON path.

### Tooling and versions

| Concern | Choice |
|---------|--------|
| Runtime and package manager | Node 24 LTS (the active LTS line; the spike ran on 22) and npm, with a committed `package-lock.json` and `npm ci` in CI. |
| Framework and bundler | Preact 10 and Vite, starting from the versions the spike measured (Preact 10.29.8, Vite 8.3.8, TypeScript 5.9.3), pinned exactly. |
| WASM build | `wasm-pack build crates/tabboz-wasm --target web`. The output is generated and not committed. |
| Format | Prettier. |
| Lint | ESLint (flat config) with `typescript-eslint` type-checked rules and `eslint-plugin-jsx-a11y`. |
| Unit tests | Vitest, for UI logic that doesn't need a browser (i18n table, record export, formatting). |
| End-to-end tests | Playwright, driving the UI through the DOM and ARIA roles, as in the spike. |

Updating a dependency within these choices (including Preact 10 → 11, or
the next Node LTS line) is a normal change, not a new ADR.

The web quality gates, run from `web/`, are fixed in `AGENTS.md` §6. #24
creates the `package.json` scripts that implement them and adds them to CI.

## Consequences

- **Easier:**
  - fast UI iteration with hot reload that keeps the game state;
  - code that both the agents and the owner know well;
  - the JS ecosystem available for UI polish (transitions, components);
  - a small UI codebase.
- **Harder:**
  - #23 has to be done in full: bindings, generated mirror types, the
    64-bit integer scheme, and conformance tests;
  - the repository gains a second toolchain (Node and npm) and a new set of
    gates, which `AGENTS.md`, CI, and the agent skills must cover.
- **Boundary vigilance.** Nothing in TypeScript stops a component from
  re-deriving a rule (for example computing a stat change for display).
  Reviewers apply `AGENTS.md` §2 rule 3 to `web/`, as to every adapter. The
  UI shows the deltas and blockers the engine reports and never computes
  them.
- **Record export (#24).** The record format is currently built in
  `tabboz-cli`. #24 decides whether that construction moves to a shared Rust
  place reachable from `tabboz-wasm`, or whether the format is specified and
  reproduced in `web/`. Either way an exported record must pass
  `tabboz replay`.
- **Learning Rust** happens in the core, the CLI, and `tabboz-wasm`, not in
  the UI.
- The branch `spike/22-frontend-prototypes` is deleted once this ADR is
  merged.

## Alternatives

- **Leptos (client-side rendering).** Rejected. It has the strongest
  architecture: one language, compile-time types up to the UI, and #23
  reduced to a golden test under `wasm32`. These costs decided against it:
  - an edit loop of about 2.5 s that loses the game state;
  - every UI line written in `view!` and `engine.with(...)` code, where the
    Preact components are plain JSX;
  - API churn across 0.x releases;
  - hard-to-read `view!` macro errors;
  - lower reliability of AI agents on its current API;
  - a harder review for the owner.

  The type-safety gap is closed instead by the boundary contract above.
- **Svelte 5.** Rejected. It is as fast to iterate as Preact. But the
  owner doesn't know it, the bundle is larger, and the spike already hit a
  runes subtlety (`state_referenced_locally`) on the first draft. That kind
  of trap is costly when agents write the code.
- **Vanilla TypeScript.** Rejected. It has the smallest bundle and no
  framework churn. But it re-renders by hand, every edit reloads the page and
  loses the game state, and the hand-written DOM code grows quickly once the
  MVP adds a scenario picker, a log, and an end screen.
