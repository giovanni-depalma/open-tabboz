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
- The authoritative format: `docs/scenario-format.md` and
  `schemas/scenario.schema.json`. If they disagree with the reference below,
  they win. Update this skill in the same PR that changes the format.

## Scenario format reference (schema_version "1")

```jsonc
{
  "schema_version": "1",
  "id": "tabboz_1997",                 // snake_case, equals the file stem
  "name": "Tabboz 1997",               // player-facing, may use locale
  "locale": "it",                      // BCP-47 language of player-facing strings
  "max_steps": 90,                     // truncation limit (> 0)

  "stats": [
    {
      "id": "study", "label": "Studio",
      "min": 0, "max": 100, "initial": 60,
      "observable": true               // included in the observation vector (default true)
    }
  ],

  "per_step_effects": { "day": 1 },    // passive deltas applied after every action

  "actions": [
    {
      "id": "study", "label": "Studia",
      "description": "...",
      "requires": [ { "stat": "cash", "op": ">=", "value": 0 } ],   // masking preconditions
      "effects": { "study": 6, "zarria": -2 }                       // deltas, clamped to [min, max]
    }
  ],

  "items": [
    {
      "id": "scooter", "label": "Motorino",
      "price": { "cash": 400 },        // stat costs paid on purchase
      "passive_effects": { "zarria": 1 },  // applied each step while owned
      "max_owned": 1
    }
  ],

  "events": [
    {
      "id": "police_checkpoint", "label": "Posto di blocco",
      "text": "...",
      "probability": 0.08,             // per-step roll, in [0, 1]
      "conditions": [ { "stat": "zarria", "op": ">=", "value": 30 } ],
      "effects": { "cash": -50, "zarria": -5 }
    }
  ],

  "termination": {
    "failure": [ { "stat": "study", "op": "<=", "value": 0 } ],   // any → terminated, loss
    "victory": [ { "stat": "day", "op": ">=", "value": 90 } ]     // any → terminated, win
  },

  "reward": {
    "stat_weights": { "zarria": 0.01, "study": 0.005 },  // per-step reward = Σ w * Δstat
    "victory_bonus": 10.0,
    "failure_penalty": -10.0
  }
}
```

Allowed `op` values: `"<"`, `"<="`, `"=="`, `"!="`, `">="`, `">"`.

All stat values, bounds, deltas, prices, and condition values are **integers**.
Only `probability` and the `reward` numbers are floats. Event rolls use the
project PRNG defined in `docs/scenario-format.md`, never a language's built-in RNG.

The engine's step order is fixed (and is the order validators reason about):
1. Check `requires` for the chosen action (invalid ⇒ `InvalidActionError`).
2. Apply action `effects`, then `per_step_effects`, then item `passive_effects`.
3. Roll `events` in declaration order with the engine RNG; apply those that
   pass `conditions` and the probability roll.
4. Clamp every stat to `[min, max]` after each application.
5. Evaluate `failure`, then `victory`, then the `max_steps` truncation.

## Phase 1 — Structural validation

```bash
cargo run -p tabboz-cli -- validate scenarios/<file>.json
```

The command validates the file against the JSON Schema and then loads it
through `tabboz-core`. Both must succeed. If the CLI doesn't exist yet
(phase P3), run at least the schema check:

```bash
python -c "import json, jsonschema; jsonschema.validate(json.load(open('scenarios/<file>.json', encoding='utf-8')), json.load(open('schemas/scenario.schema.json', encoding='utf-8')))"
```

## Phase 2 — Semantic checks

Verify each item and record pass/fail in the report:

- [ ] `id` equals the file stem; all ids are unique within their collection
      and are `snake_case` English.
- [ ] Every stat referenced in `effects`, `requires`, `conditions`,
      `per_step_effects`, `price`, `passive_effects`, `termination`, and
      `reward.stat_weights` is declared in `stats`.
- [ ] For every stat, `min < max` and `min <= initial <= max`.
- [ ] Every event `probability` lies in `[0, 1]`; no event has an empty
      `effects` object.
- [ ] No failure condition is already true in the initial state; no victory
      condition is already true in the initial state.
- [ ] At least one action is legal in the initial state.
- [ ] Every action is legal in *some* reachable state (no dead actions).
- [ ] At least one failure condition and one victory condition or a
      `max_steps` limit exist, so episodes always end.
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

Acceptance thresholds (defaults; a scenario may justify deviations in its PR):

| Check | Threshold |
|-------|-----------|
| Random policy does not trivially win | win rate < 50 % |
| Game is winnable | at least one policy has win rate > 0 % |
| No single dominant action | no greedy policy has win rate > 90 % |
| Episodes aren't instant | random-policy median length ≥ 10 % of `max_steps` |
| Events matter but don't dominate | each event triggers in 1 %–40 % of steps where its conditions hold |
| Stats aren't pinned | no stat sits at `min` or `max` for > 80 % of steps under random policy |

If a threshold fails, adjust numbers in the scenario (deltas, probabilities,
initial values) and rerun. Change one knob at a time and note it in the report.

## Phase 4 — Formatting

- UTF-8, 2-space indentation, trailing newline, no trailing whitespace.
- Top-level keys in the order of the reference above; collections keep
  their declaration order (it is semantically meaningful for event rolls).
- Normalize with `cargo run -p tabboz-cli -- fmt scenarios/<file>.json`.
  Before the CLI exists:
  ```bash
  python -c "import json,sys; p=sys.argv[1]; d=json.load(open(p, encoding='utf-8')); open(p,'w',encoding='utf-8').write(json.dumps(d, ensure_ascii=False, indent=2)+'\n')" scenarios/<file>.json
  ```
  (`ensure_ascii=False` keeps accented Italian characters readable.)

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
- Balance (1000 episodes, seeds 0..999):
  | Policy | Win % | Loss % | Trunc % | Median len |
  |--------|-------|--------|---------|------------|
- Event trigger rates: ...
- Threshold deviations and justification: ...
- Balance changes made in this PR: ...
```
