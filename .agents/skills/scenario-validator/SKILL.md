---
name: scenario-validator
description: Validate, balance, and format an open-tabboz scenario JSON file (scenarios/*.json) against the scenario schema. Use whenever a scenario file is created or modified, or when asked to review, rebalance, or debug a scenario.
---

# Scenario Validator

A workflow every agent must follow before committing a new or changed file in
`scenarios/`. The result is a **validation report**, which goes into the PR
description.

Do not skip phases. If a phase fails, fix the scenario (not the engine, not the
schema) unless the issue explicitly asks for an engine or schema change.

## Inputs

- Path to the scenario file, e.g. `scenarios/tabboz_1997.json`.
- The authoritative format: [`docs/scenario-format.md`](../../../docs/scenario-format.md)
  and [`schemas/scenario.schema.json`](../../../schemas/scenario.schema.json).
  If they disagree with the summary below, they win. Update this skill in the
  same PR that changes the format.

## Scenario format summary (schema_version "1")

Read `docs/scenario-format.md` before editing a scenario; this is only a
reminder. `schemas/examples/full.json` shows every field.

- Top level: `schema_version` (`"1"`), `id` (equals the file stem), `name`,
  optional `description`, `locale`, `max_steps` (required, `>= 1`), `stats`,
  optional `per_step_effects`, `actions`, optional `items`, `events`,
  `termination` (`failure` / `victory` lists), `reward` (`stat_weights`,
  `victory_bonus`, `failure_penalty`). Unknown fields are errors everywhere.
- Stats: `id`, `label`, `min`, `max`, `initial`, optional `observable`
  (default `true`; hidden stats stay usable in conditions).
- Conditions: exactly one of `stat` / `item` (owned count), `op` in
  `"<"`, `"<="`, `"=="`, `"!="`, `">="`, `">"`, and an integer `value`.
  `requires` and event `conditions` are AND; `termination` lists are OR.
- Actions: `id`, `label`, optional `description`, `requires`, `effects`, and
  `acquires` (an item id: the only way to obtain items; masked unless
  affordable and below `max_owned`).
- Items: `id`, `label`, optional `description`, `price` (positive ints),
  `passive_effects` (each delta applied once per step, multiplied by the owned count), `max_owned` (default 1),
  `observable` (default `true`).
- Events: `id`, `label`, optional `text`, `probability` in `[0, 1]`, optional
  `conditions`, non-empty `effects`.
- All stat values, bounds, deltas, prices, and condition values are integers
  within `±(2^53-1)`. Only `probability` and the `reward` numbers are floats.

The step order is normative (`docs/scenario-format.md`, "Step order"); in
short: check legality → pay price → action `effects` → `per_step_effects` →
item passives (declaration order) → events in declaration order (one PRNG
draw each, always) → step counter + 1 → `failure` → `victory` → no legal
action (failure) → `max_steps` truncation. Every stat is clamped to
`[min, max]` after each source. Reward is `Σ w·Δstat` in stat declaration
order, plus the bonus or penalty on termination only.

## Phase 1 — Structural validation

```bash
cargo run -p tabboz-cli -- validate scenarios/<file>.json
```

The command validates the file against the JSON Schema, loads it through
`tabboz-core`, and checks that `id` equals the file stem. All must succeed.

## Phase 2 — Semantic checks

Verify each item and record pass/fail in the report:

- [ ] `id` equals the file stem; all ids are unique within their collection
      and are `snake_case` English.
- [ ] Every stat referenced in `effects`, `requires`, `conditions`,
      `per_step_effects`, `price`, `passive_effects`, `termination`, and
      `reward.stat_weights` is declared in `stats`.
- [ ] Every item referenced in `acquires` and in condition `item` fields is
      declared in `items`.
- [ ] No JSON object has duplicate keys (rejected by `tabboz validate` and
      `tabboz fmt`).
- [ ] At least one stat or item is observable.
- [ ] For every stat, `min < max` and `min <= initial <= max`.
- [ ] Every event `probability` lies in `[0, 1]` and every event has a
      non-empty `effects` object (both enforced by the schema).
- [ ] No failure condition is already true in the initial state; no victory
      condition is already true in the initial state.
- [ ] At least one action is legal in the initial state.
- [ ] Every action is legal in *some* reachable state (no dead actions).
- [ ] At least one failure condition and one victory condition exist
      (`max_steps` is required, so episodes always end, but a scenario that
      can only be truncated is rarely intended).
- [ ] Player-facing strings use the declared `locale`; keys and ids are
      English. Content is original (not copied from the 1997 game).

## Phase 3 — Balance checks (seeded rollouts)

Run seeded rollouts with at least these policies: uniform random over legal
actions, and one "greedy" policy per action (always pick action *k* if legal,
otherwise random legal). Use fixed seeds `0..999` so results are reproducible.

```bash
cargo run --release -p tabboz-cli -- balance scenarios/<file>.json --episodes 1000 --seed 0
```

Report, per policy: mean/median episode length, win rate, loss rate,
truncation rate, mean final value of each stat, and per-event trigger rate.

`tabboz balance` prints all of this as Markdown (add `--json` for machine
use), evaluates every threshold below, and prints PASS, FAIL, or N/A per
check (`"result": "pass" | "fail" | "not_applicable"` in JSON; the top-level
`"passed"` is `true` when no check fails).
Episode `e` uses seed `seed + e`; policy choices use a separate PRNG stream,
so they never shift the engine's event rolls. The event and pinned-stat
checks are measured under the random policy; an event whose conditions never
held under it fails its check, unless the check is N/A.

Acceptance thresholds (defaults; a scenario may justify deviations in its PR):

| Check | Threshold |
|-------|-----------|
| Random policy does not trivially win | win rate < 50 % |
| Game is winnable | at least one policy has win rate > 0 % |
| No single dominant action | no greedy policy has win rate > 90 % |
| Episodes aren't instant | random-policy median length ≥ 10 % of `max_steps` |
| Events matter but don't dominate | each event triggers in 1 %–40 % of steps where its conditions hold; N/A for `probability` `0` or `1` |
| Stats aren't pinned | no stat sits at `min` or `max` for > 80 % of steps under random policy; N/A for two-value stats (`max - min == 1`) |

The N/A cases are pattern bookkeeping (`probability: 1` events and `0..1`
flags), where the threshold can't hold by construction; see
`docs/scenario-patterns.md` (*`tabboz balance` and pattern bookkeeping*).
They need no justification in the report. Wider bookkeeping stats (a `0..2`
state) are still judged: report a FAIL on them as a deviation.

If a threshold fails, adjust numbers in the scenario (deltas, probabilities,
initial values) and rerun. Change one knob at a time and note it in the report.

## Phase 4 — Formatting

```bash
cargo run -p tabboz-cli -- fmt scenarios/<file>.json           # rewrite in place
cargo run -p tabboz-cli -- fmt --check scenarios/<file>.json   # what CI runs
```

`tabboz fmt` validates the file first (like Phase 1) and leaves it untouched
if it fails. The canonical layout: UTF-8 without escaping, 2-space
indentation, trailing newline, every non-empty object and array expanded;
keys in the order of the field tables in `docs/scenario-format.md`, and
stat-keyed maps (`per_step_effects`, `effects`, `price`, `passive_effects`,
`stat_weights`) in stat declaration order. Arrays keep their declaration order
(it is semantically meaningful for event rolls), and optional fields are never
added or removed. Floats are rewritten in their shortest form (`0.050` →
`0.05`) with the same value.

## Phase 5 — Tests

- `cargo test --workspace` passes. The scenario-loading test picks up every
  file in `scenarios/` automatically; if it doesn't, fix the test discovery,
  don't bypass it.
- If the scenario introduces a new mechanic, add a focused `tabboz-core` test
  using an inline fixture scenario (not the real file).
- Golden trajectories built from a real scenario must be regenerated in a
  dedicated commit that explains the change.

## Output: validation report

Paste this into the PR description:

```markdown
### Scenario validation report — `<scenario id>`
- Schema validation: PASS/FAIL
- Engine load: PASS/FAIL
- Semantic checks: N/N passed (list failures)
- Balance: paste the `tabboz balance` Markdown report below this list
  (`### Balance report — <id>`: episodes and seeds, the
  `| Policy | Win % | Loss % | Trunc % | Mean len | Median len |` table,
  mean final stats, event trigger rates, pinned shares, and the checks)
- Threshold deviations and justification: ...
- Balance changes made in this PR: ...
```
