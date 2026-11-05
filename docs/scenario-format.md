# Scenario format — version 1

This document is the normative specification of `open-tabboz` scenario files.
The machine-readable part lives in
[`schemas/scenario.schema.json`](../schemas/scenario.schema.json)
(JSON Schema 2020-12); the rules the schema cannot express are listed in
[Loader validation rules](#loader-validation-rules) and are enforced by
`tabboz-core` when a scenario is loaded. The two must always change together.

Examples: [`schemas/examples/minimal.json`](../schemas/examples/minimal.json)
(required fields only) and [`schemas/examples/full.json`](../schemas/examples/full.json)
(every field). [Scenario design patterns](scenario-patterns.md) shows how to
build cycles, forced choices, ending texts, compound endings, countdowns
(per step or per day), chance outcomes, and replaceable possessions from these
fields.

The key words **must**, **must not**, and **may** are normative.

## Contents

1. [Overview and versioning](#overview-and-versioning)
2. [Common types](#common-types)
3. [Top-level fields](#top-level-fields)
4. [Stats](#stats)
5. [Conditions and operators](#conditions-and-operators)
6. [Effects](#effects)
7. [Actions](#actions)
8. [Items](#items)
9. [Events](#events)
10. [Termination](#termination)
11. [Reward](#reward)
12. [Game state, observation, and action mask](#game-state-observation-and-action-mask)
13. [Step order (normative)](#step-order-normative)
14. [Randomness](#randomness)
15. [Loader validation rules](#loader-validation-rules)
16. [Design decisions](#design-decisions)

## Overview and versioning

A scenario is one UTF-8 JSON file that fully describes a game: its stats,
the actions the player can take, items, random events, how an episode ends,
and how it is rewarded. The engine names no stat, action, item, or event:
everything game-specific comes from this file.

`schema_version` is a string holding a positive integer. This document
defines version `"1"`, the only version.

- The loader **must** reject a file whose `schema_version` it does not
  support, and **must not** guess.
- Any change to the set of accepted documents or to their meaning (a new
  field, a removed or renamed field, a new default, a change to the step
  order or to the PRNG) gets a new `schema_version`, a new revision of this
  document, and a matching schema. Because unknown fields are rejected, even
  an additive change is visible to old loaders, so it is versioned too.
- An engine release states which versions it supports. Supporting an older
  version means reproducing its trajectories exactly.

## Common types

| Type | Definition |
|------|------------|
| *id* | String matching `^[a-z][a-z0-9]*(_[a-z0-9]+)*$`, at most 64 characters: English `snake_case`. |
| *text* | Non-empty player-facing string, written in the scenario `locale`. |
| *int* | JSON integer in `[-(2^53-1), 2^53-1]` (`±9007199254740991`), so every value is exact in JavaScript. |
| *positive int* | *int* `>= 1`. |
| *number* | Finite JSON number (floating point). Used only for `probability` and the `reward` fields. |
| *effects* | Object mapping a stat *id* to an *int* delta. |
| *conditions* | Array of [conditions](#conditions-and-operators). |

Integers **must** be written without a fraction or exponent. JSON Schema
accepts `2.0` as an integer; the loader rejects it.

All stats are integers. Engine arithmetic on them is exact; see
[Effects](#effects) for overflow.

## Top-level fields

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `schema_version` | string | yes | — | `"1"` |
| `id` | *id* | yes | — | Equals the file stem (checked by the CLI, which reads the file; the core does no I/O). |
| `name` | *text* | yes | — | Scenario title. |
| `description` | *text* | no | none | Short blurb shown before the game starts. |
| `locale` | string | yes | — | BCP 47 tag matching `^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$`, e.g. `it`, `en-GB`. |
| `max_steps` | *positive int* | yes | — | Truncation limit; see [Termination](#termination). |
| `stats` | array of [stats](#stats) | yes | — | At least one. |
| `per_step_effects` | *effects* | no | `{}` | Applied once at every step, after the action. |
| `actions` | array of [actions](#actions) | yes | — | At least one. Declaration order defines action indices. |
| `items` | array of [items](#items) | no | `[]` | |
| `events` | array of [events](#events) | no | `[]` | Declaration order is the roll order. |
| `termination` | [termination](#termination) | no | `{}` | |
| `reward` | [reward](#reward) | no | `{}` | |

No other field is allowed, at any level (`additionalProperties: false`).

Array order is meaningful everywhere (indices, roll order, reward sum order).
Key order inside JSON objects is never meaningful.

## Stats

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `id` | *id* | yes | — | Unique among stats. |
| `label` | *text* | yes | — | |
| `min` | *int* | yes | — | `min < max`. |
| `max` | *int* | yes | — | |
| `initial` | *int* | yes | — | `min <= initial <= max`. |
| `observable` | boolean | no | `true` | `false` keeps the stat out of the observation vector. |

A stat's value is always within `[min, max]`; see clamping in the
[step order](#step-order-normative). A hidden stat (`observable: false`) is
still part of the game state and **may** be used in any condition, effect,
or reward weight.

## Conditions and operators

A condition compares one value with an integer:

| Field | Type | Required | Constraint |
|-------|------|----------|------------|
| `stat` | *id* | one of `stat` / `item` | A declared stat; compares its current value. |
| `item` | *id* | one of `stat` / `item` | A declared item; compares its owned count. |
| `op` | string | yes | One of the operators below. |
| `value` | *int* | yes | Right-hand side. |

Exactly one of `stat` and `item` **must** be present.

| `op` | True when |
|------|-----------|
| `<` | current `<` value |
| `<=` | current `<=` value |
| `==` | current `==` value |
| `!=` | current `!=` value |
| `>=` | current `>=` value |
| `>` | current `>` value |

A *list* of conditions in `requires` (actions) and `conditions` (events) is a
conjunction: it holds when every condition holds, and an empty list always
holds. The `termination` lists are disjunctions: see
[Termination](#termination). Conditions are always evaluated on the current
state at the moment the step order says so.

## Effects

An *effects* object maps stat ids to integer deltas, e.g.
`{ "lamp_oil": -2, "morale": 1 }`. Applying it adds each delta to its stat and
then clamps each touched stat to `[min, max]`. Each key names a different
stat, so the result doesn't depend on key order. A delta of `0` is allowed and
has no effect. An empty object is allowed except in events.

Arithmetic is exact: the intermediate sum (or, for item passives, product;
see [Items](#items)) is computed with unbounded integers and then clamped.
Implementations **may** use saturating 64-bit arithmetic instead, because
every bound is within `±(2^53-1)`, so saturating and exact arithmetic clamp
to the same value.

## Actions

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `id` | *id* | yes | — | Unique among actions. |
| `label` | *text* | yes | — | |
| `description` | *text* | no | none | |
| `requires` | *conditions* | no | `[]` | All must hold for the action to be legal. |
| `acquires` | *id* | no | none | A declared item: taking the action buys one unit of it. |
| `effects` | *effects* | no | `{}` | Applied when the action is taken. |

The declared actions are exactly the action space: action `k` is the `k`-th
element of `actions` (0-based). The engine never generates actions.

An action is **legal** in a state when the episode has not ended, every
`requires` condition holds, and, if it has `acquires: "x"`:

- the owned count of `x` is less than `x.max_owned`, and
- the price is affordable: for every stat `s` in `x.price`,
  `value(s) - price(s) >= s.min`.

## Items

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `id` | *id* | yes | — | Unique among items. |
| `label` | *text* | yes | — | |
| `description` | *text* | no | none | |
| `price` | object: stat *id* → *positive int* | no | `{}` | Amount subtracted from each stat on acquisition. |
| `passive_effects` | *effects* | no | `{}` | Applied at every step while owned. |
| `max_owned` | *positive int* | no | `1` | Owned count never exceeds it. |
| `observable` | boolean | no | `true` | `false` keeps the owned count out of the observation vector. |

Items are acquired only through an action with `acquires`; there is no
other way to gain, sell, or lose an item in version 1. The owned count of
every item starts at `0` and is part of the game state.

While an item is owned (count `n >= 1`), each delta `d` in its
`passive_effects` is applied once per step as `n * d`, then clamped. An item
acquired during a step applies its passives in that same step.

## Events

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `id` | *id* | yes | — | Unique among events. |
| `label` | *text* | yes | — | |
| `text` | *text* | no | none | Narrative shown when the event fires. |
| `probability` | *number* | yes | — | In `[0, 1]`. Chance of firing at a step where `conditions` hold. |
| `conditions` | *conditions* | no | `[]` | All must hold for the event to fire. |
| `effects` | *effects* | yes | — | At least one entry. |

Events are rolled at every step, in declaration order, each at most once per
step. They are independent: there is no chaining and no mutual exclusion in
version 1. An event's `conditions` are evaluated after the effects of the
earlier events of the same step. Every event consumes exactly one PRNG draw
per step, whether or not its conditions hold and whatever its probability
(including `0` and `1`); see [Randomness](#randomness).

## Termination

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `failure` | *conditions* | no | `[]` | The episode is lost when **any** of them holds. |
| `victory` | *conditions* | no | `[]` | The episode is won when **any** of them holds. |

An episode ends in one of these ways, checked in this order at the end of
every step:

1. **failure** (terminated) when any `failure` condition holds;
2. **victory** (terminated) when any `victory` condition holds;
3. **failure** (terminated) when no action is legal in the new state;
4. **truncated** when the step counter has reached `max_steps`.

Failure wins ties with victory. `terminated` and `truncated` are never both
true. Because the dead-end check comes first, a step that reaches
`max_steps` in a state with no legal action ends as a failure (with
`failure_penalty`), not as a truncation. `max_steps` is required, so every episode ends.

## Reward

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `stat_weights` | object: stat *id* → *bounded number* | no | `{}` | Weight of each stat's change. |
| `victory_bonus` | *bounded number* | no | `0` | Added on a step that ends in victory. |
| `failure_penalty` | *bounded number* | no | `0` | Added on a step that ends in failure. Usually negative. |

A *bounded number* is a finite JSON number in `[-(2^53-1), 2^53-1]`. With
`|Δs| <= 2^54` every term is below `2^107` in magnitude, so the reward is
always finite (never `±inf` or `NaN`).

The reward of a step is computed in IEEE 754 double precision as:

1. `r = +0.0`;
2. for each stat `s` **in stat declaration order** that has a weight `w`:
   `r = r + w * Δs` (a separate multiply, then an add: no fused
   multiply-add), where `Δs` is the value of `s` at the end of the step
   (after every clamp) minus its value at the start, converted to the
   nearest double, ties to even (as Rust's `as f64` does; the conversion is
   exact whenever `|Δs| <= 2^53`);
3. if the step ends in failure (either kind), `r = r + failure_penalty`;
   if it ends in victory, `r = r + victory_bonus`. Truncation adds nothing.

The order is fixed so that every adapter gets bit-identical rewards; JSON key
order is never used.

## Game state, observation, and action mask

`reset(seed)` returns the initial state:

- every stat at its `initial` value;
- every item owned `0` times;
- step counter `0`;
- the PRNG seeded from the `u64` seed (see [Randomness](#randomness));
- episode not ended.

The episode **status** is one of `"running"`, `"victory"`, `"failure"`, or
`"truncated"`; every status but `"running"` means the episode has ended.
Resetting draws nothing from the PRNG, so two resets with the same seed give
equal states, and resets with different seeds differ only in the PRNG state.

The state is plain data and can be saved and restored, PRNG state included
(see [Saved game state](#saved-game-state)).

The **observation** is the integer vector of the values of the observable
stats in declaration order, followed by the owned counts of the observable
items in declaration order. Normalization (for example dividing an owned
count by `max_owned`) belongs to the Python environment, not to the core.

The **action mask** has one boolean per declared action, in declaration
order: `true` when the action is [legal](#actions). In an ended episode every
entry is `false`. A running state with no legal action is never reached by a
reset (loader rule 7) or a step (step 12 ends it as a dead end); if one is
restored, its mask is all `false` too, and every action is rejected by step 1.

### Saved game state

A saved state is a JSON object with exactly these fields (no others):

```json
{
  "stats": [5, -2, 3],
  "items": [2, 0],
  "step": 4,
  "rng": { "state": "0123456789abcdef", "inc": "fedcba9876543211" },
  "status": "running"
}
```

- `stats`: one integer per declared stat, in stat declaration order.
- `items`: one non-negative integer (owned count) per declared item, in item
  declaration order.
- `step`: the number of steps taken since the last reset, a non-negative
  integer.
- `rng`: the PRNG state, in the form given in [Saved state](#saved-state).
- `status`: the episode status, as above.

The state does not name its scenario: an adapter that saves states for
several scenarios stores the scenario `id` next to them. Restoring a state
checks it against the scenario it is loaded into, in this order, and rejects
it (leaving the current state unchanged) when:

1. `stats` does not have one value per declared stat;
2. `items` does not have one count per declared item;
3. a stat value is outside its `[min, max]`;
4. an owned count is greater than the item's `max_owned`;
5. `step` is greater than `max_steps`.
6. `status` is `"running"` and `step` equals `max_steps` (step 13 would
   never truncate it).

These checks make the state safe to play from; they don't replay the episode,
so a state that no sequence of steps could reach (a running state with no
legal action, for example) may still be restored.

## Step order (normative)

`step(action)` performs the following, in this order. "Clamp" means clamping
each stat touched by the source to `[min, max]`.

1. **Check.** If the episode has ended, return an error. If the action index
   is out of range or the action is not legal, return an error. On error the
   state is unchanged.
2. **Snapshot.** Record the value of every stat (for the reward).
3. **Price.** If the action has `acquires: "x"`, subtract `x.price` from its
   stats, clamp, and increment the owned count of `x`.
4. **Action effects.** Apply the action's `effects`, clamp.
5. **Per-step effects.** Apply `per_step_effects`, clamp.
6. **Item passives.** For each item in declaration order with owned count
   `n >= 1`, apply `passive_effects` multiplied by `n`, clamp.
7. **Events.** For each event in declaration order: draw once from the PRNG
   and turn the draw into a yes/no using `probability`; the event fires when
   the draw says yes **and** its `conditions` hold on the current state.
   If it fires, apply its `effects`, clamp, and record its id.
8. **Advance.** Increment the step counter by 1.
9. **Reward.** Compute the stat part of the reward from the snapshot (see
   [Reward](#reward)).
10. **Failure.** If any `failure` condition holds: terminated, outcome
    failure, add `failure_penalty`.
11. **Victory.** Otherwise, if any `victory` condition holds: terminated,
    outcome victory, add `victory_bonus`.
12. **Dead end.** Otherwise, if no action is legal in the new state:
    terminated, outcome failure, add `failure_penalty`.
13. **Truncation.** Otherwise, if the step counter equals `max_steps`:
    truncated.
14. **Return** the observation, the reward, `terminated`, `truncated`, the
    outcome, and the ids of the events fired in step 7, in order.

The **outcome** is one of `"none"` (the episode goes on, or was truncated),
`"victory"` (step 11), or `"failure"` (step 10 or 12). The two kinds of
failure share one outcome; a failure with no `failure` condition holding is
a dead end.

The price step never needs clamping when the action was legal, because
affordability is part of legality; the clamp is stated only so that every
source is treated the same.

## Randomness

All randomness comes from the project PRNG implemented in `tabboz-core`; no
language or library RNG is ever used. This section fixes **when** draws
happen: exactly one draw per declared event per step, in declaration order
(step 7), and none anywhere else. Nothing else in version 1 is random.

### Generator

The PRNG is **PCG32** (PCG-XSH-RR with 64-bit state and 32-bit output) from
M. E. O'Neill, *PCG: A Family of Simple Fast Space-Efficient Statistically
Good Algorithms for Random Number Generation* (2014), exactly as in the
reference `pcg32_random_r` / `pcg32_srandom_r` of `pcg-c-basic`. All
arithmetic is on unsigned 64-bit integers, wrapping modulo `2^64`.

- **State:** two `u64`: `state` and `inc` (always odd).
- **Step:** `state = state * 6364136223846793005 + inc`.
- **Output** (one *draw*, a `u32`): take `old = state`, step, then
  `xorshifted = ((old >> 18) ^ old) >> 27` (low 32 bits) and
  `rot = old >> 59`; the draw is `xorshifted` rotated right by `rot` bits.
- **Seeding from a `u64` seed:** `pcg32_srandom_r(seed, 54)`, that is:
  `inc = (54 << 1) | 1`, `state = 0`, step, `state = state + seed`, step.
  Stream `54` is the one of the reference demo, so seed `42` reproduces its
  published output (`0xa15c02b7`, `0x7b47f409`, `0xba1d3330`, ...).

### Probability rolls

A `probability` `p` becomes an integer **threshold** once, when the scenario
is loaded: `threshold = floor(p * 2^32)`, in `0..=2^32`. The product is
exact in binary floating point (it only changes the exponent) and the floor
of a non-negative value is a truncation, so every IEEE 754 platform agrees.
A roll takes exactly one draw `d` and succeeds when `d < threshold`, an
integer comparison. Probability `0` never succeeds and `1` always does, and
both still consume their draw.

### Bounded integers

A uniform integer in `0..bound` (`1 <= bound < 2^32`) uses the rejection
method of the reference `pcg32_boundedrand_r`: let
`reject_below = (2^32 - bound) mod bound`; draw until `d >= reject_below`,
then return `d mod bound`. There is no modulo bias, and the number of draws
consumed depends on the values drawn. Nothing in version 1 uses it; it is
specified so that adapters (e.g. random policies in tooling) share one
procedure.

### Saved state

The generator state is part of the game state. Serialized, it is
`{"state": "<hex>", "inc": "<hex>"}`, each value exactly 16 lowercase
hexadecimal digits (strings, because JavaScript numbers can't hold every
`u64`). Loading rejects any other form and an even `inc`.

### Test vectors

`tests/golden/prng_vectors.json` publishes, for fixed seeds, the first raw
draws, the threshold of sample probabilities, roll results, and bounded
outputs. It is the cross-language contract: the core (native and
`wasm32-unknown-unknown`) and an independent Python reference are tested
against it. See `tests/golden/README.md`.

### Probability parsing

`probability` is a decimal JSON number. Parsing it **must** be correctly
rounded to the nearest double (in `serde_json`, the `float_roundtrip`
feature), so that every adapter derives the same threshold.

## Loader validation rules

Loading performs schema-level validation, then the semantic checks below.
Any failure returns a `ScenarioError` whose message starts with the JSON
path of the offending field, for example:

```text
schema_version: unsupported version "2" (supported: "1")
stats[1].initial: 120 is outside [0, 100]
actions[2].effects.cash: unknown stat "cash"
actions[3].acquires: unknown item "boat"
events[0].conditions[1]: exactly one of "stat" and "item" is required
items[2]: duplicate id "telescope" (first declared at items[0])
termination.failure[0]: already true in the initial state
actions: no action is legal in the initial state
stats: no stat or item is observable
reward.stat_weights.luck: unknown stat "luck"
events[0].probability: invalid JSON: number out of range at line 3 column 30
```

Paths use `.field` for object members and `[i]` (0-based) for array
elements; a map key appears as a member (`effects.cash`). A key that is not
a plain identifier is quoted (`effects["Bad Key"]`), and the document root is
`$`. A missing field is reported at its own path (`stats[0].label: missing
required field`). A JSON syntax error is reported at the path where parsing
stopped (or `$`), followed by its line and column. The loader reports the
first problem it finds.

Semantic rules (not expressible in the schema):

1. **Duplicate JSON keys** are invalid anywhere in the file.
2. **Unique ids** within each of `stats`, `actions`, `items`, `events`.
3. **References resolve:** every stat id in an `effects` object, `price`,
   `reward.stat_weights`, or condition `stat` is a declared stat; every item
   id in `acquires` or a condition `item` is a declared item.
4. **Bounds:** for every stat `min < max` and `min <= initial <= max`.
5. **Integers** are written without a fraction or exponent and are within
   `±(2^53-1)`.
6. **No instant ending:** no `failure` or `victory` condition holds in the
   initial state.
7. **Playable start:** at least one action is legal in the initial state.
8. **Something to observe:** at least one stat or item is observable, so the
   observation vector is never empty.
9. **Version:** `schema_version` is a supported version.
10. **Finite numbers:** `probability` and the reward numbers are finite
    (JSON has no infinity, but some parsers read `1e999` as one).

After a successful load, the rest of the engine **may** trust the data.

The CLI additionally checks that `id` equals the file stem, because the core
does not know file names.

## Design decisions

These decisions settle the open questions of version 1.

1. **Item acquisition.** An action declares `acquires: "<item>"`; the engine
   never generates buy actions, so the declared actions are exactly the
   action space. The action is masked unless the price is affordable (every
   priced stat stays `>= min` after paying) and the owned count is below
   `max_owned` (default `1`). Items cannot be sold or lost in version 1.
2. **Item ownership.** Owned counts are part of the game state. Items have
   `observable` (default `true`); the Python env normalizes counts by
   `max_owned`. A condition names exactly one of `stat` or `item`.
3. **Events.** No chaining and no exclusivity groups. Events are rolled
   independently in declaration order, each at most once per step;
   conditions see the effects of earlier events of the same step.
4. **PRNG draws.** Every event consumes exactly one draw per step, whatever
   its conditions or probability, including `0` and `1`. Trajectories thus
   stay aligned when a condition changes. The roll procedure is in
   [Probability rolls](#probability-rolls).
5. **Reward.** Per-step reward is `Σ w[s]·Δs` over clamped end-of-step
   minus start-of-step values, summed in stat declaration order, plus
   `victory_bonus` / `failure_penalty` on termination only (truncation gets
   neither). All reward fields are optional and default to `0`.
6. **Hidden stats.** `observable: false` keeps a stat in the state and in
   conditions but out of the observation vector. Default `true`.
7. **Localization.** One `locale` per file. A per-locale `strings` table is
   deferred to a later `schema_version`.
8. **Clamping.** Clamp after each source, in this order: price → action
   effects → `per_step_effects` → each owned item's passives (declaration
   order) → each fired event. Passives of an item acquired this step apply in
   the same step.
9. **No legal action.** A non-terminal state with no legal action ends the
   episode as a failure (terminated, `failure_penalty` applied), checked
   after victory.
10. **Termination order.** Failure is checked before victory, so failure
    wins ties. `truncated` is true only when the episode is not terminated
    and the step counter reaches `max_steps`. `requires` and event
    `conditions` are AND lists (empty is true); the `termination` lists are
    OR lists.
11. **Duplicate keys and unknown fields.** Duplicate JSON keys are invalid;
    the schema can't express it, so the loader detects it (`serde_json`
    would silently keep the last value). Unknown fields are rejected by the
    schema (`additionalProperties: false`) and by the loader.
12. **Example checks.** The examples in `schemas/examples/` are validated
    against the schema by a CI job (#40) and loaded by a core test (#9), so
    they can't drift from the format.
13. **Probabilities.** Decimal numbers in `[0, 1]`, parsed with correct
    rounding (`serde_json` feature `float_roundtrip`, not a new crate); the
    conversion to an integer threshold is in
    [Probability rolls](#probability-rolls).

Also, every integer (stat values, bounds, deltas, prices, counts, condition
values, `max_steps`) is limited to `±(2^53-1)` so it stays exact in
JavaScript.

Two further rules were added while reviewing the specification: reward
numbers are bounded to `±(2^53-1)` so the reward is always finite, and a
scenario must observe at least one stat or item so the observation vector is
never empty.
