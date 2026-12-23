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

- Path to the scenario file, e.g. `scenarios/small_town_1997.json`.
- The authoritative format: [`docs/scenario-format.md`](../../../docs/scenario-format.md)
  and [`schemas/scenario.schema.json`](../../../schemas/scenario.schema.json).
  If they disagree with the summary below, they win. Update this skill in the
  same PR that changes the format.

## Scenario format summary (schema_version "5")

Read `docs/scenario-format.md` before editing a scenario; this is only a
reminder. `schemas/examples/full.json` shows stats, items, actions, events,
termination, and reward, `schemas/examples/full_feed.json` tags, statuses,
the feed, and cards, and `schemas/examples/full_decks.json` outcomes, event
memory, decks, and item effects.

- Top level: `schema_version` (always `"5"`; a retired `"1"` to `"4"`
  file only needs relabeling to `"5"`, which keeps it valid and plays
  identically), `id` (equals the file stem), `name`, `locale`,
  `max_steps` (`>= 1`), `stats`, and `actions` are required; `description`,
  `image`, `portrait`, `per_step_effects`, `tags`, `statuses`, `feed` and `cards`, `items`,
  `decks`, `events`, `termination` (`failure` / `victory` lists), `reward` (`stat_weights`,
  `victory_bonus`, `failure_penalty`) are optional. Unknown fields are
  errors everywhere.
- Stats: `id`, `label`, `min`, `max`, `initial`, optional `observable`
  (default `true`; hidden stats stay usable in conditions), optional
  `listed` (presentation only, default `true`; `false` leaves an
  observable stat out of the front ends' stat list, needs `observable`),
  and optional `value_labels`: a non-empty list of `{ "value": int, "label": text }`
  naming some or all values (each within `[min, max]`, no value twice; any
  order). Presentation only: they never change a trajectory. Use them for
  counters whose numbers mean something (days, time slots, ranks).
- Images (presentation only, never change a trajectory): an optional
  `image` `{ "src", "alt", "layer"? }` on the root (cover), actions, items,
  events, outcomes, statuses, and cards. `src` is relative to
  `<scenario dir>/<scenario id>/`: lowercase segments of `a-z0-9_.-` not
  starting with `.`, ending in `.svg`, `.png`, or `.webp`. `alt` is required
  text in the scenario locale. Only item and status images may name a
  `layer`, which the optional root `portrait` (`base` image, non-empty
  `layers` list from bottom to top) must declare. Every `src` must name an
  existing file (checked by `tabboz validate`). Each scenario has its own
  art style (ADR-0007); the art is original, and no AI-generated raster
  images are used.
- Conditions: exactly one of `stat` / `item` (owned count) / `status`
  (remaining steps, `1` for an active permanent status), `op` in
  `"<"`, `"<="`, `"=="`, `"!="`, `">="`, `">"`, and an integer `value`.
  `requires` and event `conditions` are AND; `termination` lists are OR.
- Actions: `id`, `label`, optional `description`, `requires`, `effects`,
  `acquires` (an item id: the only way to buy items; masked unless
  affordable and below `max_owned`), `item_effects`, `tags`, `card` (a
  reaction, legal only while that card is in the feed), `answers` (an
  event id; presentation only: a front end may show the action with that
  event while it is legal; never together with `card`), `apply_statuses`,
  `clear_statuses`, and `outcomes`. No status in both lists of one source.
- Items: `id`, `label`, optional `description`, `price` (positive ints),
  `passive_effects` (each delta applied once per step, multiplied by the owned count), `max_owned` (default 1),
  `observable` (default `true`).
- `item_effects` on actions, events, and outcomes: item id → non-zero
  delta on the owned count, clamped to `0..=max_owned`. It never affects
  legality and never charges a price (`acquires` is still the only way
  to buy), so a selling action also needs `requires` on the item.
- Events: `id`, `label`, optional `text`, exactly one of `probability` in
  `[0, 1]` (an independent event) or `deck` with `weight` (`1..=65535`,
  optional `weight_modifiers`; a deck event), optional `conditions`,
  `effects`, `item_effects`, `apply_statuses`, `clear_statuses`,
  `outcomes`, and event memory: `once: true` (fires at most once per
  episode) or `cooldown: n` (can't fire for `n` steps after firing), never
  both. Memory is hidden: conditions can't read it. Every event needs some
  content: non-empty `effects`, `item_effects`, `apply_statuses`, or
  `clear_statuses`, or `outcomes`.
- `outcomes` on actions and events: 2 to 256 entries with `weight`
  (`1..=65535`), optional `weight_modifiers`, `text`, `effects`,
  `item_effects`, `apply_statuses`, `clear_statuses`. One is chosen by
  weight after the source's own content and applied as a separate
  source; an action's outcome is scaled like the action. Addressed by
  index, no ids.
- Decks (`id`, `probability`, optional `conditions`): at most one member
  fires per step. Every deck needs a member, and `event_scaling` can't name
  a deck event.
- Tags: top-level ids that actions may carry, used by status
  `action_scaling`.
- Statuses: `id`, `label`, optional `description`, `duration` (absent:
  permanent), `observable`, `headline` (presentation only, default
  `false`, needs `observable`), `per_step_effects`, `action_scaling`
  (`tags`, `stats`, `percent` in `0..=10000`, `applies_to`), and
  `event_scaling` (`events`, `percent`). Changes take effect from the
  next step.
- Feed (`{ "size": n }`) and cards, always together. Cards: `id`, `label`,
  optional `text`, `weight` in `0..=65535`, `conditions`,
  `weight_modifiers` (`conditions`, `add`). Every card needs a free
  reaction (no `requires`, no `acquires`), and one card must be always
  eligible (no `conditions`, base weight plus its negative `add`s `>= 1`).
- All stat values, bounds, deltas, prices, and condition values are integers
  within `±(2^53-1)`. Only `probability` and the `reward` numbers are floats.

The step order is normative (`docs/scenario-format.md`, "Step order"); in
short: check legality → pay price → action `effects` (scaled by the
statuses active at the start of the step), `item_effects`, status changes,
then its chosen outcome (one PRNG draw per step when any action has
`outcomes`) → `per_step_effects` → item passives (declaration order) →
status passives → independent events in declaration order (one PRNG draw
each, always; thresholds scaled; each fired event applies `effects`,
`item_effects`, status changes, then its outcome) → decks in declaration
order (two PRNG draws each, always) → status and cooldown tick → step
counter + 1 → deal the feed → `failure` → `victory` → no legal action
(failure) → `max_steps` truncation. Every stat is clamped to `[min, max]`
after each source. Reward is `Σ w·Δstat` in stat declaration order, plus
the bonus or penalty on termination only. Adding the first action with
`outcomes`, or a deck, adds draws and shifts every later roll: rerun the
balance report.

## Phase 1 — Structural validation

```bash
cargo run -p tabboz-cli -- validate scenarios/<file>.json
```

The command validates the file against the JSON Schema, loads it through
`tabboz-core`, checks that `id` equals the file stem, and checks that every
image file exists under `scenarios/<scenario id>/`. All must succeed.

## Phase 2 — Semantic checks

Verify each item and record pass/fail in the report:

- [ ] `id` equals the file stem; all ids are unique within their collection
      and are `snake_case` English.
- [ ] Every stat referenced in `effects`, `requires`, `conditions`,
      `per_step_effects`, `price`, `passive_effects`, `termination`, and
      `reward.stat_weights` is declared in `stats`.
- [ ] Every item referenced in `acquires`, in condition `item` fields, and
      in `item_effects` is declared in `items`.
- [ ] No JSON object has duplicate keys (rejected by `tabboz validate` and
      `tabboz fmt`).
- [ ] At least one stat, item, or status is observable, or a feed is
      declared.
- [ ] For every stat, `min < max` and `min <= initial <= max`.
- [ ] Every `value_labels` value lies in its stat's `[min, max]`, appears
      once, and has a non-empty label in the scenario `locale`.
- [ ] Every independent event `probability` lies in `[0, 1]`, and every
      event has a non-empty `effects`, `item_effects`, `apply_statuses`, or
      `clear_statuses`, or an `outcomes` list (all enforced by the schema).
- [ ] Every tag, status, card, scaled event, and answered event
      referenced is declared; no action has both `card` and `answers`;
      every card has a free reaction and at least one card is always
      eligible.
- [ ] Every event has exactly one of `probability` and `deck`, and
      never both `once` and `cooldown`; every deck is declared and has at
      least one member; no `event_scaling` names a deck event; every
      `outcomes` list has 2 to 256 entries; the total weight of an
      independent event's outcomes, and of a deck's members, is at most a
      thousandth of `probability * 2^32` (for an event, after any
      `event_scaling`). Outcomes of actions and of deck events have no
      such limit.
- [ ] No failure condition is already true in the initial state; no victory
      condition is already true in the initial state.
- [ ] At least one action is legal in the initial state (without a feed;
      with one, the two feed rules above replace this check).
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
cargo run --release -p tabboz-cli -- balance scenarios/<file>.json --episodes 1000 --seed 0 \
  [--witness <record>.json ...]
```

A **witness** is a game recorded with `tabboz play --record` that proves the
scenario can be won when no policy wins by chance (long or tightly
sequenced scenarios). Each `--witness` is replayed like `tabboz replay`:
`balance` exits with 1, naming the file and the reason, if a record doesn't
load, was made on another scenario, takes an illegal action, or doesn't reach
its recorded final state. Commit the witnesses under
`scenarios/witnesses/<scenario_id>/`, never directly in `scenarios/`, where
every `*.json` file is treated as a scenario; record them again when a scenario
change breaks them. Keep the recorded `final_state` (it is optional, as in
`tabboz replay`) so a scenario change that alters the game is caught. The report
lists them in a *Witnesses* table (`witnesses` in JSON); one that ends in
victory passes *Game is winnable*, the others are listed and don't count. `cargo
test` replays every committed witness and requires at least one victory per
scenario directory.

For long, multi-stage scenarios where no policy gets far, add
`--policy rollout:<samples>x<depth>` (repeatable; e.g. `rollout:4x10`) to see
how far a guided player gets. Before each step, the rollout policy tries
every legal action on a copy of the engine, plays `samples` random
continuations of up to `depth` steps, and takes the action with the most
summed scenario reward. It plays its own `--rollout-episodes` episodes
(default 20), because it costs seconds per episode on long scenarios. Its
rows are **informational**: no threshold below judges them. The copy shares
the engine's future random draws for that seed, so a win it finds is a real
game but its rates are optimistic. Paste its rows only as context, never as
winnability evidence (that is what witnesses are for).

To measure an ending or a mechanic that needs deliberate play (a fail-state
behind a hidden stat, a status that needs a stat kept high), add
`--policy max:<stat id>` or `--policy min:<stat id>` (repeatable). Before
each step it takes the legal action that declares the largest (or smallest)
change of that stat: its `effects`, minus the `price` of the item it buys.
Ties are broken at random on the policy stream. It plays `--episodes`
episodes, like `random`. Outcomes and status `action_scaling` depend on the
state and are not counted, so it is a blunt "push this stat every turn"
player, not an optimal one. Its rows are **informational**, like the
rollout rows: no threshold judges them. Read its event table for the
endings and statuses you care about. An unknown stat id exits with 2.

Report, per policy: mean/median episode length, win rate, loss rate,
truncation rate, mean final value of each stat, and per-event trigger rate.
For a scenario with statuses or a feed, also report, per policy: each card's deal rate (share of
steps with the card in the feed), each status's uptime (share of steps with
the status active, hidden ones included), and, with a feed, the share of
**constrained turns** (steps where every legal action is a free reaction,
ADR-0003). They are sampled on the state the policy acts on, before each
step. These are informational: no threshold judges them yet, but explain a
high constrained share in the report.
For a scenario with outcomes or decks, also report, per policy: for every action and event that
declares `outcomes`, the share of times each outcome was chosen and the share
of `none` (every weight was `0`), over the times the action was taken or the
event fired; and, per deck, its **deal rate**: the steps where one of its
members fired over the steps where at least one member was a candidate (deck
conditions hold, and the member's conditions hold, its cooldown value is `0`,
and its weight is `> 0`). A deal on a step with no candidate is not
observable, so those steps are left out of the denominator. Outcome rates are
informational; the deal rate is judged below.

`tabboz balance` prints all of this as Markdown (add `--json` for machine
use), evaluates every threshold below, and prints PASS, FAIL, or N/A per
check (`"result": "pass" | "fail" | "not_applicable"` in JSON; the top-level
`"passed"` is `true` when no check fails).
Episode `e` uses seed `seed + e`; policy choices use a separate PRNG stream,
so they never shift the engine's event rolls. The event and pinned-stat
checks are measured under the random policy only (not the greedy policies,
the rollout or stat-targeting policies, or the witnesses); an event whose conditions never held under it, or a
deck that never had a candidate under it, fails its check, unless the check
is N/A.

Acceptance thresholds (defaults; a scenario may justify deviations in its PR):

| Check | Threshold |
|-------|-----------|
| Random policy does not trivially win | win rate < 50 % |
| Game is winnable | at least one random or greedy policy has win rate > 0 %, or a committed witness ends in victory |
| No single dominant action | no greedy policy has win rate > 90 % |
| Episodes aren't instant | random-policy median length ≥ 10 % of `max_steps` |
| Events matter but don't dominate | each independent event triggers in 1 %–40 % of steps where its conditions hold; N/A for `probability` `0` or `1` |
| Events matter but don't dominate (decks) | each deck deals in 1 %–40 % of steps where it has at least one candidate; N/A for deck `probability` `0` or `1`. Deck members aren't judged one by one: their trigger rates stay informational, since a member's share of its deck is just its weight ratio |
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
  mean final stats, event trigger rates, the feed, status, outcome, and deck tables when present,
  pinned shares, and the checks)
- Threshold deviations and justification: ...
- Balance changes made in this PR: ...
```
