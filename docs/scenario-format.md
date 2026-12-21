# Scenario format

This document is the normative specification of `open-tabboz` scenario files.
The machine-readable part lives in
[`schemas/scenario.schema.json`](../schemas/scenario.schema.json)
(JSON Schema 2020-12); the rules the schema cannot express are listed in
[Loader validation rules](#loader-validation-rules) and are enforced by
`tabboz-core` when a scenario is loaded. The two must always change together.

Examples: [`schemas/examples/minimal.json`](../schemas/examples/minimal.json)
(required fields only), [`schemas/examples/full.json`](../schemas/examples/full.json)
(stats, items, actions, events, termination, and reward),
[`schemas/examples/full_feed.json`](../schemas/examples/full_feed.json) (tags,
statuses, the feed, and cards), and
[`schemas/examples/full_decks.json`](../schemas/examples/full_decks.json) (outcomes,
event memory, decks, and item effects). [Scenario design patterns](scenario-patterns.md)
shows how to build cycles, forced choices, ending texts, compound endings,
countdowns (per step or per day), chance outcomes, and replaceable
possessions from these fields.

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
10. [Outcomes](#outcomes)
11. [Decks](#decks)
12. [Tags](#tags)
13. [Statuses](#statuses)
14. [Feed and cards](#feed-and-cards)
15. [Images](#images)
16. [Termination](#termination)
17. [Reward](#reward)
18. [Game state, observation, and action mask](#game-state-observation-and-action-mask)
19. [Step order (normative)](#step-order-normative)
20. [Randomness](#randomness)
21. [Loader validation rules](#loader-validation-rules)
22. [Design decisions](#design-decisions)

## Overview and versioning

A scenario is one UTF-8 JSON file that fully describes a game: its stats,
the actions the player can take, items, random events, how an episode ends,
and how it is rewarded. The engine names no stat, action, item, or event:
everything game-specific comes from this file.

`schema_version` is a string holding a positive integer. This document
defines version `"5"`, the only version the loader accepts; older files are
covered by the [migration note](#migrating-from-versions-1-to-4).

Several concepts are optional: [tags](#tags), [statuses](#statuses), a
[feed](#feed-and-cards) of cards, [item effects](#item-effects), weighted
[outcomes](#outcomes), [event memory](#event-memory) (`once` and
`cooldown`), and [decks](#decks) of events.
[ADR-0003](adr/0003-format-v2-feed-statuses-tags.md) and
[ADR-0004](adr/0004-format-v3-outcomes-decks-item-effects.md) record why
they were added. A scenario that declares none of these concepts has saved states and step
results without the fields they add: `statuses`, `feed`, `applied`,
`cleared`, `expired`, `cooldowns`, `action_outcome`, and `event_outcomes`
are absent (see [Saved game state](#saved-game-state) and
[Step result](#step-result)). Item effects and decks add no field to
either.

[Images](#images) and the layered portrait
([ADR-0006](adr/0006-format-v5-presentation-images.md)) are presentation
only, like stat value labels and the headline flag
([ADR-0005](adr/0005-format-v4-presentation-fields.md)): no rule, random
draw, observation, action mask, reward, saved state, or trajectory reads
them.

### Migrating from versions 1 to 4

Versions `"1"`, `"2"`, `"3"`, and `"4"` are retired
([ADR-0004](adr/0004-format-v3-outcomes-decks-item-effects.md), *Converging
on version 3*, [ADR-0005](adr/0005-format-v4-presentation-fields.md), and
[ADR-0006](adr/0006-format-v5-presentation-images.md)). Each version accepts
every document of the previous one once relabeled, so every version 1 to 4
document is a valid version 5 document once its `schema_version` is changed
to `"5"`, and it plays identically: same
observations, action masks, PRNG draws, rewards, and trajectories. The
loader rejects the old versions with a message that says so (rule 9):

```text
schema_version: version "4" is no longer supported; change it to "5" (every version 1, 2, 3, or 4 document is a valid version 5 document and plays identically)
```

The JSON Schema only reports that `"5"` was expected; `tabboz validate`
reports the loader's message instead.

`tabboz-core` implements the whole format described here.

General rules:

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
| *percent* | *int* in `0..=10000`. `100` means "unchanged". |
| *number* | Finite JSON number (floating point). Used only for `probability` and the `reward` fields. |
| *effects* | Object mapping a stat *id* to an *int* delta. |
| *item effects* | Object mapping an item *id* to a non-zero *int* delta on its owned count. |
| *conditions* | Array of [conditions](#conditions-and-operators). |
| *id list* | Array of distinct *id*s. |
| *image* | An [image](#images) object. |

Integers **must** be written without a fraction or exponent. JSON Schema
accepts `2.0` as an integer; the loader rejects it.

All stats are integers. Engine arithmetic on them is exact; see
[Effects](#effects) for overflow.

## Top-level fields

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `schema_version` | string | yes | — | `"5"`. Versions `"1"` to `"4"` are retired; see [Migrating from versions 1 to 4](#migrating-from-versions-1-to-4). |
| `id` | *id* | yes | — | Equals the file stem (checked by the CLI, which reads the file; the core does no I/O). |
| `name` | *text* | yes | — | Scenario title. |
| `description` | *text* | no | none | Short blurb shown before the game starts. |
| `image` | *image* | no | none | Cover picture. Names no `layer`. |
| `portrait` | [portrait](#portrait) | no | none | The player character drawn from layers. |
| `locale` | string | yes | — | BCP 47 tag matching `^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$`, e.g. `it`, `en-GB`. |
| `max_steps` | *positive int* | yes | — | Truncation limit; see [Termination](#termination). |
| `stats` | array of [stats](#stats) | yes | — | At least one. |
| `per_step_effects` | *effects* | no | `{}` | Applied once at every step, after the action. |
| `tags` | *id list* | no | `[]` | The tags actions may carry; see [Tags](#tags). |
| `statuses` | array of [statuses](#statuses) | no | `[]` | Declaration order is the order in which statuses apply. |
| `feed` | [feed](#feed-and-cards) | no | none | Present exactly when `cards` is present. |
| `cards` | array of [cards](#feed-and-cards) | no | none | 1 to 65536 cards, present exactly when `feed` is present. Declaration order defines card indices and the walk order of the deal. |
| `actions` | array of [actions](#actions) | yes | — | At least one. Declaration order defines action indices. |
| `items` | array of [items](#items) | no | `[]` | |
| `decks` | array of [decks](#decks) | no | `[]` | Declaration order is the order in which the decks are processed. |
| `events` | array of [events](#events) | no | `[]` | Declaration order is the roll order, and the order of the members inside a deck. |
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
| `listed` | boolean | no | `true` | `false` asks a front end to leave the stat out of the stat list; see below. `false` requires `observable: true` (rule 27). **Presentation only**: no rule, PRNG draw, observation, or trajectory depends on it. |
| `value_labels` | array of value labels | no | `[]` | At least one entry when present; see [Value labels](#value-labels). |

A stat's value is always within `[min, max]`; see clamping in the
[step order](#step-order-normative). A hidden stat (`observable: false`) is
still part of the game state and **may** be used in any condition, effect,
or reward weight.

An unlisted stat (`listed: false`) is observable, but a front end leaves it
out of the stat list and of the stat changes it shows for each step, for
example because a headline status already shows the same value. It is
still named, with its value labels, wherever it explains something, such as
a requirement that blocks an action. Use it to avoid showing one value
twice; use `observable: false` to keep a value from the player.

### Value labels

`value_labels` gives a player-facing name to some or all of a stat's values,
such as the days of a week counter or the grades of a rank:

```json
{ "id": "weekday", "label": "Giorno", "min": 0, "max": 6, "initial": 0,
  "value_labels": [ { "value": 0, "label": "lunedì" }, { "value": 1, "label": "martedì" } ] }
```

| Field | Type | Required | Constraint |
|-------|------|----------|------------|
| `value` | *int* | yes | Within the stat's `[min, max]`; distinct within the list. |
| `label` | *text* | yes | In the scenario `locale`, like every other label. |

Entries may come in any order, and values without an entry have no name.
Value labels are **presentation only**: no condition, effect, observation,
action mask, reward, PRNG draw, saved state, or step result reads them, so
a scenario steps identically with or without them. Adapters show the label
of the current value next to (or instead of) the number.

## Conditions and operators

A condition compares one value with an integer:

| Field | Type | Required | Constraint |
|-------|------|----------|------------|
| `stat` | *id* | one of `stat` / `item` / `status` | A declared stat; compares its current value. |
| `item` | *id* | one of `stat` / `item` / `status` | A declared item; compares its owned count. |
| `status` | *id* | one of `stat` / `item` / `status` | A declared status; compares its [value](#status-values) (remaining steps; `0` when inactive, `1` for an active permanent status). |
| `op` | string | yes | One of the operators below. |
| `value` | *int* | yes | Right-hand side. |

Exactly one of `stat`, `item`, and `status` **must** be present.

| `op` | True when |
|------|-----------|
| `<` | current `<` value |
| `<=` | current `<=` value |
| `==` | current `==` value |
| `!=` | current `!=` value |
| `>=` | current `>=` value |
| `>` | current `>` value |

A *list* of conditions in `requires` (actions) and `conditions` (events,
cards, decks, and weight modifiers) is a conjunction: it holds when every condition
holds, and an empty list always holds. The `termination` lists are
disjunctions: see [Termination](#termination). Conditions are always
evaluated on the current state at the moment the step order says so,
including the changes made earlier in the same step.

## Effects

An *effects* object maps stat ids to integer deltas, e.g.
`{ "lamp_oil": -2, "morale": 1 }`. Applying it adds each delta to its stat and
then clamps each touched stat to `[min, max]`. Each key names a different
stat, so the result doesn't depend on key order. A delta of `0` is allowed and
has no effect. An empty object is allowed.

Arithmetic is exact: the intermediate sum (or, for item passives, product;
see [Items](#items)) is computed with unbounded integers and then clamped.
Implementations **may** use saturating 64-bit arithmetic instead, because
every bound is within `±(2^53-1)`, so saturating and exact arithmetic clamp
to the same value.

The deltas of an action's `effects`, and those of the `effects` of the
[outcome](#outcomes) chosen for it, may first be scaled by the active
statuses; see [Action scaling](#action-scaling). No other effects are ever scaled.

## Actions

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `id` | *id* | yes | — | Unique among actions. |
| `label` | *text* | yes | — | |
| `description` | *text* | no | none | |
| `image` | *image* | no | none | Picture shown with it; see [Images](#images). Names no `layer`. |
| `requires` | *conditions* | no | `[]` | All must hold for the action to be legal. |
| `acquires` | *id* | no | none | A declared item: taking the action buys one unit of it. |
| `effects` | *effects* | no | `{}` | Applied when the action is taken. |
| `item_effects` | *item effects* | no | `{}` | Declared items; applied right after the action's `effects`. See [Item effects](#item-effects). |
| `tags` | *id list* | no | `[]` | Declared tags; [action scaling](#action-scaling) selects actions by them. |
| `card` | *id* | no | none | A declared card: the action is a **reaction** to it, legal only while the card is in the feed. |
| `answers` | *id* | no | none | A declared event the action **answers**; see below. Not with `card` (rule 28). **Presentation only**: no rule, PRNG draw, observation, action mask, reward, saved state, or trajectory depends on it. |
| `apply_statuses` | *id list* | no | `[]` | Declared statuses applied right after the action's `item_effects`. |
| `clear_statuses` | *id list* | no | `[]` | Declared statuses cleared right after `apply_statuses`. No id may be in both lists. |
| `outcomes` | array of [outcomes](#outcomes) | no | none | 2 to 256 alternative results. One is chosen by weight and applied after everything above. |

The declared actions are exactly the action space: action `k` is the `k`-th
element of `actions` (0-based). The engine never generates actions, and a
feed never changes the action space, only the action mask.

An action is **legal** in a state when the episode has not ended, every
`requires` condition holds, and:

- if it has `acquires: "x"`:
  - the owned count of `x` is less than `x.max_owned`, and
  - the price is affordable: for every stat `s` in `x.price`,
    `value(s) - price(s) >= s.min`;
- if it has `card: "c"`: the card `c` is in the current feed.

Actions without `card` form the **static menu**; a feed does not affect them,
so a scenario can mix reactions and fixed actions. A **free reaction** to a
card is a reaction with no `requires` (absent or `[]`) and no `acquires`: it
is legal whenever its card is in the feed and the episode is running. It may
still have effects and apply or clear statuses.

Legality never depends on `item_effects` or `outcomes`: an action is
legal or not from its `requires`, `acquires`, and `card` alone. A free
reaction may have both.

An action with `answers: "e"` is an **answer** to the event `e`: the
scenario says that the action is how the player responds to that event,
for example an encounter whose possible replies are made legal by a
status or a hidden stat the event sets. The field changes nothing in the
simulation: legality still comes from `requires` and `acquires` alone, and
the action stays in the action space at its declared index. For a front
end, while an answer is legal it may be shown together with its event (the
event's label and the text of its latest firing), apart from the static
menu; a blocked answer is explained like any other blocked action. An
action answers an event or reacts to a card, not both (rule 28): a
reaction is shown under its post, so the two placements conflict.

## Items

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `id` | *id* | yes | — | Unique among items. |
| `label` | *text* | yes | — | |
| `description` | *text* | no | none | |
| `image` | *image* | no | none | Picture shown with it; see [Images](#images). May name a portrait `layer`. |
| `price` | object: stat *id* → *positive int* | no | `{}` | Amount subtracted from each stat on acquisition. |
| `passive_effects` | *effects* | no | `{}` | Applied at every step while owned. |
| `max_owned` | *positive int* | no | `1` | Owned count never exceeds it. |
| `observable` | boolean | no | `true` | `false` keeps the owned count out of the observation vector. |

Items are bought only through an action with `acquires`;
[item effects](#item-effects) are the only other way to gain, sell, or lose
an item. The owned count
of every item starts at `0` and is part of the game state.

While an item is owned (count `n >= 1`), each delta `d` in its
`passive_effects` is applied once per step as `n * d`, then clamped. An item
acquired during a step applies its passives in that same step.

### Item effects

An *item effects* object maps item ids to integer deltas on their
owned counts, e.g. `{ "handcart": -1 }`. Actions, events, and
[outcomes](#outcomes) may have one in `item_effects`. Applying it adds each
delta to the owned count of its item, computed exactly, and then clamps the
count to `0..=max_owned`. Each key names a different item, so the result
doesn't depend on key order. A delta of `0` is rejected.

A source applies its `item_effects` right after its own `effects` (and
their clamp) and before its status changes.

- Item effects never affect legality and never charge a price. An action
  whose `item_effects` takes an item the player doesn't own is still legal,
  and the count stays at `0`; one that gives an item already at `max_owned`
  leaves the count there. An action that sells an item therefore uses
  `requires` on the item, a positive delta in `effects`, and a negative
  delta in `item_effects`. `acquires` is unchanged and is still the only
  way to buy: it alone charges the `price` and masks the action.
- Item effects are never scaled.
- Passives follow from the [step order](#step-order-normative), with no
  rule of their own. An owned count changed by the action or by its outcome
  (step 4) is the count the item passives of the same step use (step 6): an
  item lost there gives no passive in that step, and an item gained there
  gives it. An item gained or lost through an event (steps 7 and 7′) has
  already given or missed the passive of that step.
- Item effects add no state: owned counts are already in the saved state
  and in the observation.

## Events

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `id` | *id* | yes | — | Unique among events. |
| `label` | *text* | yes | — | |
| `text` | *text* | no | none | Narrative shown when the event fires. |
| `image` | *image* | no | none | Picture shown with it; see [Images](#images). Names no `layer`. |
| `probability` | *number* | one of `probability` / `deck` | — | In `[0, 1]`. Chance of firing at a step where `conditions` hold and the event is not on cooldown. An event with a `probability` is an **independent event**. |
| `deck` | *id* | one of `probability` / `deck` | — | A declared [deck](#decks): the event is a **deck event**, a member of that deck, and has no probability of its own. |
| `weight` | *int* | with `deck`: yes | — | Base weight in `1..=65535`. Required with `deck`, not allowed without. |
| `conditions` | *conditions* | no | `[]` | All must hold for the event to fire. |
| `weight_modifiers` | array of [weight modifiers](#feed-and-cards) | no | `[]` | Summed onto the base weight, as for cards. Allowed only with `deck`. |
| `once` | boolean | no | `false` | `true`: the event fires at most once per episode. Not allowed together with `cooldown`. See [Event memory](#event-memory). |
| `cooldown` | *positive int* | no | none | Number of steps during which the event can't fire again after it fires. |
| `effects` | *effects* | no | `{}` | See below. |
| `item_effects` | *item effects* | no | `{}` | Declared items; applied right after the event's `effects`, when it fires. See [Item effects](#item-effects). |
| `apply_statuses` | *id list* | no | `[]` | Declared statuses applied right after the event's `item_effects`, when it fires. |
| `clear_statuses` | *id list* | no | `[]` | Declared statuses cleared right after `apply_statuses`, when it fires. No id may be in both lists. |
| `outcomes` | array of [outcomes](#outcomes) | no | none | 2 to 256 alternative results. When the event fires, one is chosen by weight and applied after everything above. |

An event needs at least one of a non-empty `effects`, a non-empty
`item_effects`, a non-empty `apply_statuses`, a non-empty `clear_statuses`,
and an `outcomes` list (rule 21). So an event that only applies a status
("trend of the day") needs no dummy stat delta, and an event may only take
an item away, or only choose between several texts.

Independent events are rolled at every step, in declaration order, each at
most once per step. They are independent: there is no chaining and no mutual
exclusion (for "at most one of these", use a [deck](#decks)).
An event's `conditions` are evaluated after the effects (and status changes)
of the earlier events of the same step. Every independent event consumes
exactly one PRNG draw per step, whether or not its conditions hold and
whatever its probability (including `0` and `1`); see
[Randomness](#randomness). The active statuses may
[scale](#event-scaling) the threshold of the roll, never the number of
draws. A deck event is never rolled on its own: its deck draws for it.

### Event memory

An event **has memory** when it has `once: true` or a `cooldown`.
Each such event has an integer **cooldown value** in the game state. It
starts at `0` at reset.

- An event with memory can fire only while its cooldown value is `0`. The
  check is added to its `conditions`: an independent event still consumes
  its draw, and a deck event whose value is not `0` is not a candidate.
- When the event fires, its value becomes `cooldown`, or `1` for
  `once: true`.
- **Tick** (step 7a): every cooldown value of an event with `cooldown` that
  is `> 0` is decremented by 1, except the value of an event that fired in
  this step. This is the same as decrementing the values that were `> 0` at
  the start of the step, because an event fires only from `0`. The value of
  a `once` event never ticks.
- So an event with `cooldown: n` that fires in step `k` can't fire in steps
  `k + 1` to `k + n` and can fire again in step `k + n + 1`, the same window
  as a status of `duration: n`. An event with `once: true` that has fired
  never fires again in the episode.

`once: false` means the same as leaving `once` out, except that `once`
and `cooldown` can't both be present, whatever the value of `once`.

Cooldown values are hidden bookkeeping: they are not in the observation,
and no condition can read them. A scenario that must react to "this already
happened" still uses a stat or a status. They are part of the
[saved state](#saved-game-state).

## Outcomes

An **outcome** is one of several alternative results of an action or
of an event, which is its **source**. `outcomes` lists 2 to 256 of them, and
each time the source is applied (the action is taken, or the event fires)
at most one is chosen, by weight.

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `weight` | *int* | yes | — | Base weight in `1..=65535`. |
| `weight_modifiers` | array of [weight modifiers](#feed-and-cards) | no | `[]` | Summed onto the base weight, as for cards. |
| `text` | *text* | no | none | Narrative shown when the outcome is chosen. |
| `image` | *image* | no | none | Picture shown with it; see [Images](#images). Names no `layer`. |
| `effects` | *effects* | no | `{}` | Applied when the outcome is chosen. |
| `item_effects` | *item effects* | no | `{}` | Declared items; applied right after the outcome's `effects`. |
| `apply_statuses` | *id list* | no | `[]` | Declared statuses applied right after the outcome's `item_effects`. |
| `clear_statuses` | *id list* | no | `[]` | Declared statuses cleared right after `apply_statuses`. No id may be in both lists. |

An outcome may be empty apart from its `weight` ("nothing happens"), or
have only a `text`. Outcomes have no ids: the
[step result](#step-result) names the chosen one by its 0-based index in
the list, and adapters read its `text` by that index.

The **weight** of an outcome in a state is its base `weight` plus the `add`
of every modifier whose conditions hold, computed exactly and then clamped
to `0..=65535`, as for a [card](#feed-and-cards). A modifier can therefore
bring a weight to `0`, which rules the outcome out in that state.

When the source is applied:

1. The source's own `effects`, `item_effects`, and status changes are
   applied first, as without outcomes.
2. The weight of every outcome is computed on the current state, which
   includes step 1.
3. One outcome is chosen by [proportional choice](#proportional-choice) over
   these weights, in list order, from the draw that the
   [step order](#step-order-normative) assigns to the source. If every
   weight is `0`, no outcome is chosen and nothing more is applied.
4. The chosen outcome is applied as a separate source: its `effects`, clamp,
   its `item_effects`, then its `apply_statuses` and `clear_statuses`.

Because the outcome is a separate source, the lists of the source and of
the outcome are checked separately: an outcome may clear a status that its
source applies, and then the last change wins, as between any two sources.

The `effects` of the outcome of an **action** are
[scaled](#action-scaling) exactly like the action's own `effects`: with the
action's `tags` and the same active set. The outcome of an **event** is
never scaled, like event effects. `item_effects` are never scaled.

Outcomes never affect legality, the action space, or the observation
layout. They show through the stats, items, and statuses they change.

Which draw chooses the outcome depends on the source:

- **Action.** When the scenario declares at least one action with
  `outcomes`, step 4 takes exactly one draw at every step, whether or not
  the action taken has outcomes. The number of draws therefore doesn't
  depend on the player's choice. The draw is uniform in `0..2^32`.
- **Independent event.** The event's own roll is reused, so an event still
  consumes exactly one draw per step, and adding outcomes to an event shifts
  no other roll. The event fires when the draw is below its (scaled)
  threshold, so the draw is uniform below that threshold.
- **Deck event.** The second draw of its [deck](#decks), uniform in
  `0..2^32`.

## Decks

A **deck** is a group of events of which at most one fires per step,
chosen by weight. It gives one number for "how often does something
happen", and its members can be many and rare.

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `id` | *id* | yes | — | Unique among decks. |
| `probability` | *number* | yes | — | In `[0, 1]`. Chance that the deck deals at a step where its `conditions` hold. |
| `conditions` | *conditions* | no | `[]` | All must hold for the deck to deal. |

The **members** of a deck are the events that name it in `deck`, in event
declaration order. A deck has 1 to 65536 members. A deck event may use
`conditions`, `once`, `cooldown`, `outcomes`, and every other event field
except `probability`.

The **weight** of a deck event in a state is its base `weight` plus the
`add` of every `weight_modifiers` entry whose conditions hold, computed
exactly and then clamped to `0..=65535`, as for a
[card](#feed-and-cards). A member is a **candidate** when its `conditions`
hold, its [cooldown value](#event-memory) is `0` (when it has memory), and
its weight is `> 0`.

After the independent events (step 7′ of the
[step order](#step-order-normative)), each deck is processed in declaration
order:

1. Take two draws, `d1` then `d2`. A deck takes exactly two draws per step,
   whatever happens next.
2. The deck **deals** when `d1` is below the deck's
   [threshold](#probability-rolls) **and** its `conditions` hold on the
   current state. Otherwise no member fires.
3. Find the candidates on the current state. The weight of a member that is
   not a candidate counts as `0`. If there is no candidate, no member
   fires.
4. Otherwise one member is chosen by
   [proportional choice](#proportional-choice) over these weights, in event
   declaration order, from `d1`, which is uniform below the threshold.
5. The chosen member fires like any fired event: its `effects`, clamp, its
   `item_effects`, its status changes; then, if it has `outcomes`, one is
   chosen from `d2` and applied as described in [Outcomes](#outcomes); then
   its cooldown value is set, if it has memory. Its id is recorded in the
   step result, after the independent events.

A deck sees the changes made by the independent events and by the earlier
decks of the same step.

The threshold of a deck is never scaled, and `event_scaling` can't name a
deck event (a loader error). A status changes how likely a deck event is
through a weight modifier with a condition on the status. Such a condition
reads the current value of the status, like every condition, and not the
active set that scaling uses (see [Activation timing](#activation-timing)).

Several decks are allowed, so a scenario can keep separate rates for
separate kinds of surprise, or switch a deck on and off with `conditions`.

## Tags

`tags` declares a list of tag ids, and an action lists the tags it
carries in its own `tags` field. Every tag used by an action or by an
[action scaling](#action-scaling) entry **must** be declared, so the loader
catches typos.

Tags have no effect on their own: [statuses](#statuses) use them to select
actions. Tags are not part of the game state or of the observation. A
declared tag that no action carries is allowed.

## Statuses

A status is a named, optionally timed, modifier: a temporary penalty,
a daily trend, or a permanent perk.

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `id` | *id* | yes | — | Unique among statuses. |
| `label` | *text* | yes | — | |
| `description` | *text* | no | none | |
| `image` | *image* | no | none | Picture shown with it; see [Images](#images). May name a portrait `layer`. |
| `duration` | *positive int* | no | none | Number of steps the status affects once applied. Absent: **permanent**, active until cleared. |
| `observable` | boolean | no | `true` | `false` keeps the status out of the observation vector. |
| `headline` | boolean | no | `false` | `true` marks a status a front end may show prominently, such as the player's rank. Requires `observable: true` (rule 26). **Presentation only**: no rule, PRNG draw, observation, or trajectory depends on it. |
| `per_step_effects` | *effects* | no | `{}` | Applied once per step while the status is in the active set (step 6a). Never scaled. |
| `action_scaling` | array of action scaling entries | no | `[]` | Applied in list order; see [Action scaling](#action-scaling). |
| `event_scaling` | array of event scaling entries | no | `[]` | Applied in list order; see [Event scaling](#event-scaling). |

### Status values

Every declared status has an integer **value** in the game state. It starts
at `0` at reset.

- `0` means inactive.
- A timed status that is active has its remaining steps, in
  `1..=duration`.
- A permanent status that is active reads `1`. Its value is always `0` or
  `1`, and it never ticks.

The value is what a `status` condition compares, what the observation shows,
and what the saved state stores, so the three always agree.

**Applying** a status sets its value to `duration`, or to `1` when it is
permanent. Applying an active status refreshes it the same way. **Clearing**
a status sets its value to `0`; clearing an inactive status changes nothing.
A source (an action, a fired event, or a chosen [outcome](#outcomes))
applies its `apply_statuses` in list order, then clears its
`clear_statuses` in list order, right after its own `effects` and
`item_effects`.

When several sources change the same status in one step, they act in step
order, so the **last change wins**. "The last change" of a status in a step
is the last apply or clear of it, in step order, even when it didn't change
the value.

### Activation timing

Status changes take effect from the **next step**, for every kind of
effect:

- At the start of each step (step 2) the engine records the **active set**:
  the statuses whose value is `> 0`. Action scaling, status
  `per_step_effects`, and event scaling during the step use this set only. A
  status applied during the step has no effect until the next step, and a
  status cleared during the step keeps its effects until the end of that
  step.
- **Tick** (step 7a): every timed status whose value is `> 0` is decremented
  by 1, except a status whose last change in the step was an apply. A
  status that reaches `0` in the tick has **expired**. Permanent statuses
  never tick.
- So a status with `duration: n` applied during step `k` affects exactly the
  steps `k + 1` to `k + n`: actions, status passives, and events alike.
  Refreshing an active status during step `k` makes it last until step
  `k + n`.

Conditions are not delayed: a `status` condition reads the current value,
including the changes made earlier in the same step.

The active set is derived from the state at the start of the step, so it
needs no saved state of its own.

### Action scaling

An action scaling entry changes the deltas of matching actions:

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `tags` | *id list* | no | none | Declared tags, at least one. An action matches when it carries any of them. Absent: every action matches. |
| `stats` | *id list* | yes | — | Declared stats, at least one. Only the deltas on these stats are scaled. |
| `percent` | *percent* | yes | — | Scale factor, in percent. |
| `applies_to` | string | no | `"all"` | `"positive"` scales only deltas `> 0`, `"negative"` only deltas `< 0`, `"all"` both. It refers to the sign of the delta, whatever the stat means. |

When an action is taken (step 4), each delta `d` of its `effects` on a stat
`s` is computed as follows, before it is added to the stat:

1. For each status of the active set, in status declaration order:
2. for each entry of its `action_scaling`, in list order:
3. if the action matches the entry's `tags`, `s` is in the entry's `stats`,
   and `d` has the sign selected by `applies_to`, then
   `d = trunc(d * percent / 100)`, clamped to `[-(2^53-1), 2^53-1]`.

`trunc` truncates toward zero. The product is computed exactly; with the
clamp after every link, `|d * percent| < 2^67`, so a 128-bit integer is
enough. Truncating at every link makes the order meaningful, and the order
above is fixed. One entry scales a delta at most once (its `tags` are
any-of, and its `stats` are distinct), but several entries, of one status or
of several, stack.

Since `percent >= 0`, scaling never flips a sign, so testing `applies_to` on
the current or on the original delta gives the same result. A delta scaled
to `0` stays `0`.

For example, with `d = -5`, a first entry at `200` with `applies_to:
"negative"` and a second at `50` give `-10`, then `-5`. With `d = 5` and a
single entry at `50`, the result is `2` (`2.5` truncated). With `d = -5` and
the same entry, it is `-2`.

Action scaling applies only to the deltas of the action's own `effects`
and to those of the `effects` of the
[outcome](#outcomes) chosen for it, each delta on its own. It never applies
to an item `price`, to `per_step_effects`, to item or status passives, to
`item_effects`, or to the effects of an event or of its outcome.

### Event scaling

An event scaling entry changes the probability of the listed events:

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `events` | *id list* | yes | — | Declared independent events, at least one. A [deck event](#decks) is rejected. |
| `percent` | *percent* | yes | — | Scale factor of the threshold, in percent. |

When an event is rolled (step 7), its [threshold](#probability-rolls) `t`
(computed at load time) is scaled first:

1. For each status of the active set, in status declaration order:
2. for each entry of its `event_scaling` that lists the event, in list
   order: `t = min(2^32, floor(t * percent / 100))`.

The cap at `2^32` (probability `1`) applies at **every link**, so the order
matters. For example, an event with probability `0.75` has
`t = 3221225472`. An active status at `200` followed by one at `50` gives
`min(2^32, 6442450944) = 4294967296`, then `2147483648` (probability `0.5`).
The opposite order gives `1610612736`, then `3221225472` (`0.75`).
`t * percent < 2^46`, so 64-bit integers are enough.

The scaled event still consumes exactly one draw. The scaled
threshold is also the bound of the event's
[outcome choice](#proportional-choice).

## Feed and cards

A feed is a set of slots that the engine fills with randomly dealt
**cards** at reset and at the end of every step. A card is shown to the
player (a "post") and the actions with that `card` are the possible
reactions to it.

`feed`:

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `size` | *positive int* | yes | — | Number of slots, at most the number of cards (and so at most 65536). |

Each element of `cards`:

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `id` | *id* | yes | — | Unique among cards. |
| `label` | *text* | yes | — | |
| `text` | *text* | no | none | The card's content, shown while it is in the feed. |
| `image` | *image* | no | none | Picture shown with it; see [Images](#images). Names no `layer`. |
| `weight` | *int* | yes | — | Base weight in `0..=65535`. |
| `conditions` | *conditions* | no | `[]` | All must hold for the card to be eligible. |
| `weight_modifiers` | array of weight modifiers | no | `[]` | Summed onto the base weight. |

Each weight modifier (on cards, and also on [deck events](#decks) and
[outcomes](#outcomes)):

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `conditions` | *conditions* | yes | — | At least one. All must hold for the modifier to count. |
| `add` | *int* | yes | — | Added to the base weight while the conditions hold. May be negative. |

The **weight** of a card in a state is its base `weight` plus the `add` of
every modifier whose conditions hold, computed exactly and then clamped to
`0..=65535`. A card is **eligible** when its `conditions` hold and its weight
is `> 0`.

The **feed** is the list of the dealt cards, sorted by card declaration index,
followed by the empty slots. A slot stays empty only when fewer cards are
eligible than there are slots. The deal is specified in
[Dealing](#dealing). It happens at reset and at step 8a of every step, also
on a step that ends the episode.

"The algorithm profiles you" is scenario content: reactions raise hidden
profile stats, and `weight_modifiers` read them.

Two loader rules make sure that the deal alone never leaves the player
without a legal action:

1. every card has at least one [free reaction](#actions);
2. at least one card is **always eligible**: it has no `conditions`, and its
   base `weight` plus the sum of its negative `add` values is `>= 1`.

So the feed is never empty, and while the episode runs at least one free
reaction is legal. The dead-end check (step 12) can't fire in a scenario
with a feed.

## Images

An image is a picture that a front end may show with an entity. Images are
**presentation only**: the loader validates them and passes them through,
and nothing else in the engine reads them. A front end that cannot show
pictures shows the `alt` text, or nothing. The art style is chosen per
scenario ([ADR-0007](adr/0007-art-style-per-scenario.md)).

The scenario itself (its cover), the [portrait](#portrait) `base`, and every
action, item, event, outcome, status, and card may have one `image`:

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `src` | string | yes | — | Path of the image file; see below. |
| `alt` | *text* | yes | — | Text alternative in the scenario `locale`, meant to work on its own. |
| `layer` | *id* | no | none | A layer declared by the `portrait`. Only item and status images may name one (rule 30). |

`src` is a path relative to a directory named after the scenario `id`, next
to the scenario file: `rondine_50.svg` in `scenarios/small_town_1997.json`
names `scenarios/small_town_1997/rondine_50.svg`. It is at most 256 bytes
of `/`-separated segments; each segment is made of `a-z`, `0-9`, `_`, `-`,
and `.`, is not empty, and does not start with `.`; the path ends in
`.svg`, `.png`, or `.webp` (rule 29). Such a path is relative and never
leaves its directory. The core does no I/O, so it never checks that the
file exists; `tabboz validate` does, and reports each missing file at the
path of its `src`.

### Portrait

The optional top-level `portrait` draws the player character from layers:

| Field | Type | Required | Default | Constraint |
|-------|------|----------|---------|------------|
| `base` | *image* | yes | — | Drawn first, under every layer. Names no `layer`. |
| `layers` | *id list* | yes | — | At least one. The layers from the bottom to the top. |

The images of items and statuses that name a `layer` are drawn on it. The
draw order is **normative**, so a front end decides nothing:

1. the `base`;
2. then each layer in the order of `layers`; on a layer, first the images
   of the items the player owns (at least one), in item declaration order,
   then the images of the active statuses, in status declaration order.

An owned item is drawn once, whatever its owned count. An item or status
image without a `layer` is not part of the portrait. A declared layer with
no image on it draws nothing.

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
`failure_penalty`), not as a truncation. `max_steps` is required, so every
episode ends. With a feed, rule 3 never applies (see
[Feed and cards](#feed-and-cards)).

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
order is never used. Statuses and the feed never enter the reward directly.

## Game state, observation, and action mask

`reset(seed)` returns the initial state:

- every stat at its `initial` value;
- every item owned `0` times;
- every status at value `0` (inactive);
- every [cooldown value](#event-memory) at `0`;
- step counter `0`;
- the PRNG seeded from the `u64` seed (see [Randomness](#randomness));
- with a feed, a first feed dealt from that PRNG on the initial state (see
  [Dealing](#dealing));
- episode not ended.

The episode **status** (the saved-state field `status`, not to be confused
with the scenario's `statuses`) is one of `"running"`, `"victory"`, `"failure"`, or
`"truncated"`; every status but `"running"` means the episode has ended.
Resetting draws from the PRNG only to deal the feed, so a scenario without a
feed draws nothing at reset. Either way, two resets with the same seed give
equal states.

The state is plain data and can be saved and restored, PRNG state included
(see [Saved game state](#saved-game-state)).

The **observation** is an integer vector, in this order:

1. the values of the observable stats, in stat declaration order;
2. the owned counts of the observable items, in item declaration order;
3. the [values](#status-values) of the observable statuses, in status
   declaration order;
4. one integer per feed slot, in slot order: `0` for an empty slot,
   otherwise `1 +` the declaration index of the card.

The observation's length is fixed for a scenario. Item effects change the
owned counts already listed, and cooldown values are hidden, so neither
adds to it. Normalization (for example dividing an
owned count by `max_owned`) and one-hot encoding of the feed slots belong to
the Python environment, not to the core.

The **action mask** has one boolean per declared action, in declaration
order: `true` when the action is [legal](#actions). In an ended episode every
entry is `false`. A running state with no legal action is never reached by a
reset (loader rule 7, or the feed rules 16 and 17) or a step (step 12 ends
it as a dead end); if one is restored, its mask is all `false` too, and
every action is rejected by step 1.

### Saved game state

A saved state is a JSON object with exactly these fields (no others):

```json
{
  "stats": [5, -2, 3],
  "items": [2, 0],
  "statuses": [3, 0, 1],
  "feed": [1, 4],
  "cooldowns": [0, 5, 1],
  "step": 4,
  "rng": { "state": "0123456789abcdef", "inc": "fedcba9876543211" },
  "status": "running"
}
```

- `stats`: one integer per declared stat, in stat declaration order.
- `items`: one non-negative integer (owned count) per declared item, in item
  declaration order.
- `statuses`: one [status value](#status-values) per declared status,
  in status declaration order. Present exactly when the scenario declares at
  least one status.
- `feed`: one integer per feed slot, encoded as in the observation.
  Present exactly when the scenario declares a feed.
- `cooldowns`: one [cooldown value](#event-memory) per event that has
  memory (`once: true` or a `cooldown`), in event declaration order;
  independent and deck events share the one list. Present exactly when at
  least one event has memory.
- `step`: the number of steps taken since the last reset, a non-negative
  integer.
- `rng`: the PRNG state, in the form given in [Saved state](#saved-state).
- `status`: the episode status, as above.

A scenario without statuses, a feed, and event memory therefore has a saved
state with only `stats`, `items`, `step`, `rng`, and `status`.

The state does not name its scenario: an adapter that saves states for
several scenarios stores the scenario `id` next to them. Restoring a state
checks it against the scenario it is loaded into, in this order, and rejects
it (leaving the current state unchanged) when:

1. `stats` does not have one value per declared stat;
2. `items` does not have one count per declared item;
3. a stat value is outside its `[min, max]`;
4. an owned count is greater than the item's `max_owned`;
5. `step` is greater than `max_steps`;
6. `status` is `"running"` and `step` equals `max_steps` (step 13 would
   never truncate it).
7. `statuses` is present without declared statuses, absent with them, or
   does not have one value per declared status;
8. a timed status value is outside `0..=duration`, or a permanent status
   value is outside `0..=1`;
9. `feed` is present without a declared feed, absent with one, or does not
   have `size` values;
10. a feed value is outside `0..=len(cards)`, the non-zero values are not
    strictly increasing, or an empty slot (`0`) comes before a non-empty one;
11. `cooldowns` is present without an event that has memory, absent with
    one, or does not have one value per event that has memory;
12. a cooldown value is outside `0..=cooldown`, or outside `0..=1` for an
    event with `once: true`.

These checks make the state safe to play from; they don't replay the episode,
so a state that no sequence of steps could reach (a running state with no
legal action, or a feed holding an ineligible card, for example) may still
be restored.

### Step result

A step returns the observation, the reward, `terminated`, `truncated`, the
episode outcome (the field `outcome`; see the
[step order](#step-order-normative)), and `events`: the ids of the events
fired in the step, in the order they fired. That is the independent events
in declaration order (step 7), then the deck events in deck declaration
order (step 7′). When the
scenario declares at least one status, it also returns three lists of status
ids, each in status declaration order and with each id at most once:

- `applied`: the statuses whose last change in the step was an apply
  (including refreshes);
- `cleared`: the statuses whose last change in the step was a clear, and
  that at least one clear in the step changed from `> 0` to `0`. This
  includes a status that was inactive at the start of the step, applied,
  then cleared in the same step, even though it never entered the active
  set;
- `expired`: the statuses that reached `0` in the tick (step 7a).

A status is in at most one of the three lists. The three fields are absent
when the scenario declares no status.

When the scenario declares `outcomes` on at least one action or event,
the step result also reports the chosen [outcomes](#outcomes), each as the
0-based index of the outcome in its source's list:

- `action_outcome`: the index of the outcome applied for the action taken
  (step 4). The field is absent when no outcome was applied: the action has
  no `outcomes`, or every weight was `0`.
- `event_outcomes`: a list parallel to `events`, with one entry per fired
  event: the index of the outcome applied for it, or `null` when the event
  has no `outcomes` or every weight was `0`. The list is always present in
  such a scenario, and empty when no event fired.

Both fields are absent when the scenario declares no outcomes. These two
fields are not the episode outcome, which stays in `outcome`.

## Step order (normative)

`step(action)` performs the following, in this order. "Clamp" means clamping
each stat touched by the source to `[min, max]`. Steps 6a and 8a, and
the status tick of step 7a, do nothing in a scenario without statuses or a
feed. Step 7′ and the parts of steps 4, 7, and 7a about item effects,
outcomes, and event memory do nothing, and draw nothing, in a scenario
without them. The step numbers are stable (7′ sits between 7 and 7a)
because other documents and code comments cite them.

- **1. Check.** If the episode has ended, return an error. If the action
  index is out of range or the action is not legal (for a reaction, this
  includes its card being in the feed), return an error. On error the state
  is unchanged.
- **2. Snapshot.** Record the value of every stat (for the reward) and the
  active set of statuses (see [Activation timing](#activation-timing)).
- **3. Price.** If the action has `acquires: "x"`, subtract `x.price` from its
  stats, clamp, and increment the owned count of `x`. The price is never
  scaled.
- **4. Action effects.** Apply the action's `effects`, each delta first
  [scaled](#action-scaling) by the active set, clamp. Then apply its
  `item_effects`, then apply its `apply_statuses` and clear its
  `clear_statuses`.

  Then, if the scenario declares at least one action with
  `outcomes`, draw once from the PRNG, whatever the action taken. If the
  action taken has `outcomes`, [choose](#outcomes) one from that draw with
  bound `2^32`, on the current state. If one is chosen, apply it as a
  separate source (its `effects`, scaled like the action's, clamp; its
  `item_effects`; its `apply_statuses` and `clear_statuses`) and record its
  index.
- **5. Per-step effects.** Apply `per_step_effects`, clamp.
- **6. Item passives.** For each item in declaration order with owned count
  `n >= 1`, apply `passive_effects` multiplied by `n`, clamp.
- **6a. Status passives.** For each status of the active set, in declaration
  order, apply its `per_step_effects`, clamp.
- **7. Events.** For each independent event in declaration order: draw once
  from the PRNG and turn the draw into a yes/no using its threshold, first
  [scaled](#event-scaling) by the active set; the event fires when the draw
  says yes **and** its `conditions` hold on the current state **and**
  its [cooldown value](#event-memory), if it has memory, is `0`. If
  it fires, apply its `effects`, clamp, then apply its `item_effects`,
  then apply its `apply_statuses` and clear its `clear_statuses`,
  and record its id.

  A fired event with `outcomes` then [chooses](#outcomes) one from
  the same draw, with the scaled threshold as bound, on the current state.
  If one is chosen, it is applied as a separate source, never scaled, and
  its index is recorded. Last, a fired event with memory sets its cooldown
  value. Deck events are skipped in this step: they take no draw here.
- **7′. Decks.** For each [deck](#decks) in declaration order: draw
  twice from the PRNG, then deal as described in [Decks](#decks). At most
  one member fires. It is applied exactly like a fired event of step 7
  (effects, clamp, item effects, status changes, outcome, cooldown value),
  with its outcome chosen from the second draw with bound `2^32`, and its
  id is recorded after the ids of step 7.
- **7a. Status tick.** Decrement the timed statuses as described in
  [Activation timing](#activation-timing), and record the expired ones.
  Then decrement the cooldown values as described in
  [Event memory](#event-memory).
- **8. Advance.** Increment the step counter by 1.
- **8a. Deal.** If the scenario declares a feed, [deal](#dealing) a new feed
  on the current state, replacing the previous one.
- **9. Reward.** Compute the stat part of the reward from the snapshot (see
  [Reward](#reward)).
- **10. Failure.** If any `failure` condition holds: terminated, outcome
  failure, add `failure_penalty`.
- **11. Victory.** Otherwise, if any `victory` condition holds: terminated,
  outcome victory, add `victory_bonus`.
- **12. Dead end.** Otherwise, if no action is legal in the new state (with
  the new feed): terminated, outcome failure, add `failure_penalty`.
- **13. Truncation.** Otherwise, if the step counter equals `max_steps`:
  truncated.
- **14. Return** the [step result](#step-result).

The **episode outcome** (the step-result field `outcome`, called "the
outcome" in steps 10 to 12) is one of `"none"` (the episode goes on, or was
truncated), `"victory"` (step 11), or `"failure"` (step 10 or 12). The two
kinds of failure share one outcome; a failure with no `failure` condition
holding is a dead end. It is unrelated to the
[outcomes](#outcomes) of actions and events, which the step result reports
in `action_outcome` and `event_outcomes`.

The price step never needs clamping when the action was legal, because
affordability is part of legality; the clamp is stated only so that every
source is treated the same.

[ADR-0003](adr/0003-format-v2-feed-statuses-tags.md) lists the step
order, before ADR-0004, in 12 phases. They map onto the steps above as: phases 1–6 to
steps 1–6, phase 7 to step 6a, phase 8 to step 7, phase 9 to step 7a,
phase 10 to step 8, phase 11 to step 8a, and phase 12 to steps 9–13.
[ADR-0004](adr/0004-format-v3-outcomes-decks-item-effects.md) uses the step
numbers of this section.

Within one source the order is always the same: `effects`, clamp,
`item_effects`, `apply_statuses`, `clear_statuses`. A chosen outcome is a
second source that follows its own source at once.

## Randomness

All randomness comes from the project PRNG implemented in `tabboz-core`; no
language or library RNG is ever used. This section fixes **when** draws
happen, and nothing else is random:

- exactly one draw per step for the outcome of the action (step 4),
  only in a scenario that declares at least one action with `outcomes`, and
  then whatever the action taken;
- exactly one draw per declared independent event per step, in declaration
  order (step 7); the same draw also chooses the outcome of
  the event;
- exactly two draws per declared deck per step, in deck declaration
  order (step 7′);
- with a feed, the draws of a [deal](#dealing): at reset, and at
  step 8a of every step.

These are all the draws of a step, in this order. All but the deal are
constant in number for a scenario: they depend neither on the state nor on
the action taken. A scenario without a feed draws nowhere else, and in
particular not at reset.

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
both still consume their draw. The threshold of a roll may
first be [scaled](#event-scaling), with integer arithmetic only.

### Bounded integers

A uniform integer in `0..bound` (`1 <= bound < 2^32`) uses the rejection
method of the reference `pcg32_boundedrand_r`: let
`reject_below = (2^32 - bound) mod bound`; draw until `d >= reject_below`,
then return `d mod bound`. There is no modulo bias, and the number of draws
consumed depends on the values drawn. The [deal](#dealing) of the feed uses it.
Adapters (e.g. random policies in tooling) use the same procedure.

### Dealing

A deal fills the `size` slots of the feed with distinct cards, on a
given state:

1. For each card, in declaration order, compute its
   [weight and eligibility](#feed-and-cards) on the state. Nothing changes
   the state during a deal, so the weights are computed once.
2. For each slot, in order:
   1. let `total` be the sum of the weights of the eligible cards not dealt
      yet;
   2. if `total` is `0`, this slot and every later one stay empty, and no
      draw is taken;
   3. otherwise take `r`, a [bounded integer](#bounded-integers) in
      `0..total`, and walk the eligible cards not dealt yet in declaration
      order, summing their weights; the dealt card is the first one at which
      the running sum exceeds `r`.
3. The feed is the dealt cards sorted by declaration index, then the empty
   slots.

With at most 65536 cards of weight at most 65535, `total < 2^32`, so it is a
valid bound. Sorting the slots doesn't change which cards are dealt, and it
gives every set of cards one observation.

The slot order is the engine's, not a display order: a front end may show
the cards in another order without changing the state. The web game shows
the posts the player has seen least recently first (a card counts as seen
when it was in the feed at the start of a step), with ties in slot order.

### Proportional choice

[Outcomes](#outcomes) and the members of a [deck](#decks) are chosen
by weight with a mapping that takes no draw of its own. Its inputs are a
draw `d` that is known to be uniform in `0..bound` (`1 <= bound <= 2^32`)
and a list of weights, each in `0..=65535`:

1. let `total` be the sum of the weights; if `total` is `0`, nothing is
   chosen;
2. otherwise `r = floor(d * total / bound)`, which is in `0..total`;
3. walk the list in order, summing the weights; the chosen entry is the
   first one at which the running sum exceeds `r`. An entry of weight `0`
   is never chosen.

The draw and the bound of each use are:

| Choice | `d` | `bound` |
|--------|-----|---------|
| Outcome of an action (step 4) | the draw of step 4 | `2^32` |
| Outcome of an independent event (step 7) | the event's own roll, which succeeded | the event's threshold, after [scaling](#event-scaling) |
| Member of a deck (step 7′) | the deck's first draw, which was below its threshold | the deck's threshold |
| Outcome of a deck event (step 7′) | the deck's second draw | `2^32` |

A roll succeeds when `d < threshold`, so in the second and third rows `d`
is uniform in `0..threshold` and `bound >= 1`.

**Limits.** All arithmetic is on integers: one multiplication and one
truncating division. `d < 2^32`, and `total < 2^32` because of the limits
of the format: at most 256 outcomes per source
(`total <= 256 * 65535 < 2^24`), and at most 65536 members per deck
(`total <= 65536 * 65535 < 2^32`), with every weight at most `65535`. So
`d * total < 2^64`, and the product fits in an unsigned 64-bit integer.

**Error bound.** The mapping is exactly proportional only when `bound` is a
multiple of `total`. In general, an entry of weight `w` whose earlier
entries sum to `a` is chosen for
`ceil((a + w) * bound / total) - ceil(a * bound / total)` of the `bound`
values of `d`. That count differs from `w * bound / total` by less than 1,
so the probability of the entry differs from `w / total` by less than
`1 / bound`.

- With `bound = 2^32` (action outcomes, and outcomes of deck events) the
  error is below `2^-32`.
- With a threshold as bound (outcomes of independent events, and deck
  members) the error is below `1 / threshold`, about `2^-32 / p` for a
  probability `p`. For `p = 0.001` it is below `2.4e-7`. For an
  independent event the threshold is the one after
  [event scaling](#event-scaling), so a status that scales the event down
  to a hundredth makes the error a hundred times larger.
- When `total > bound`, some entries can never be chosen. For example, with
  `bound = 4` and ten entries of weight `1`, only the entries `0`, `2`,
  `5`, and `7` can be. The loader does not reject this. An author keeps the
  total weight far below the threshold: with `total <= threshold / 1000`,
  every probability is within a thousandth of the smallest possible share
  (`1 / total`). Small weights with any realistic probability satisfy this:
  a total of `100` is enough for every (scaled) `p >= 0.0001`.

The error is far below what a player or a balance run can measure. What
matters is that every implementation computes the same `r`.

### Saved state

The generator state is part of the game state. Serialized, it is
`{"state": "<hex>", "inc": "<hex>"}`, each value exactly 16 lowercase
hexadecimal digits (strings, because JavaScript numbers can't hold every
`u64`). Loading rejects any other form and an even `inc`.

### Test vectors

`tests/golden/prng_vectors.json` publishes, for fixed seeds, the first raw
draws, the threshold of sample probabilities, roll results, bounded
outputs, weighted [deals](#dealing) over fixed weights, and
[proportional choices](#proportional-choice): `mappings` over fixed draws,
bounds, and weights, and seeded `picks` in which one draw is both the roll
and the choice. It is the
cross-language contract: the core (native and `wasm32-unknown-unknown`) and
an independent Python reference are tested against it. See `tests/golden/README.md`.

### Probability parsing

`probability` is a decimal JSON number. Parsing it **must** be correctly
rounded to the nearest double (in `serde_json`, the `float_roundtrip`
feature), so that every adapter derives the same threshold.

## Loader validation rules

Loading performs schema-level validation, then the semantic checks below.
Any failure returns a `ScenarioError` whose message starts with the JSON
path of the offending field, for example:

```text
schema_version: unsupported version "6" (supported: "5")
stats[1].initial: 120 is outside [0, 100]
stats[0].value_labels[1].value: 9 is outside [0, 6]
stats[0].value_labels[2].value: duplicate value 1 (first labeled at stats[0].value_labels[0])
actions[2].effects.cash: unknown stat "cash"
actions[3].acquires: unknown item "boat"
events[0].conditions[1]: exactly one of "stat", "item", and "status" is required
items[2]: duplicate id "telescope" (first declared at items[0])
termination.failure[0]: already true in the initial state
actions: no action is legal in the initial state
stats: nothing is observable (no observable stat, item, or status, and no feed)
reward.stat_weights.luck: unknown stat "luck"
events[0].probability: invalid JSON: number out of range at line 3 column 30
actions[3].tags[0]: unknown tag "onlin"
actions[5].card: unknown card "post_x"
statuses[0].event_scaling[0].events[1]: unknown event "storm"
actions[4].apply_statuses[1]: duplicate status "muted" (first listed at actions[4].apply_statuses[0])
events[2].clear_statuses[0]: status "muted" is also in apply_statuses
feed.size: 4 is greater than the number of cards (3)
cards[2]: no free reaction (an action with card "post_c", no requires, no acquires)
cards: no card is always eligible
events[3]: exactly one of "probability" and "deck" is required
events[3].weight: missing required field
events[1].weight: not allowed without "deck"
events[1].weight_modifiers: not allowed without "deck"
events[4].deck: unknown deck "street"
events[2].cooldown: not allowed with "once"
events[1]: no content (expected a non-empty effects, item_effects, apply_statuses, or clear_statuses, or outcomes)
actions[1].item_effects.boat: unknown item "boat"
actions[1].item_effects.handcart: the delta must not be 0
actions[0].outcomes: 1 outcome (expected 2 to 256)
actions[0].outcomes[2].weight: 0 is outside [1, 65535]
events[5].weight: 70000 is outside [1, 65535]
decks[1]: no event names deck "wardens"
decks[0]: 65537 events name deck "street" (at most 65536)
statuses[0].event_scaling[0].events[1]: event "tow_truck" is in a deck
statuses[2].headline: a headline status must be observable
stats[1].listed: only an observable stat can be unlisted
actions[3].answers: unknown event "x"
actions[2]: an action answers an event or reacts to a card, not both
items[0].image.src: invalid image path "../jacket.svg" (expected a relative path of segments made of a-z, 0-9, "_", "-", and ".", none starting with ".", ending in .svg, .png, or .webp, at most 256 bytes)
items[0].image.layer: unknown layer "hat"
actions[1].image.layer: only item and status images can name a layer
```

Paths use `.field` for object members and `[i]` (0-based) for array
elements; a map key appears as a member (`effects.cash`). A key that is not
a plain identifier is quoted (`effects["Bad Key"]`), and the document root is
`$`. A missing field is reported at its own path (`stats[0].label: missing
required field`). A JSON syntax error is reported at the path where parsing
stopped (or `$`), followed by its line and column. The loader reports the
first problem it finds.

Which problem is first is **informative**: an implementation must report a
problem with a correct path, not necessarily the same one. `tabboz-core`
checks in a fixed order:

1. Problems found while parsing, in the order they appear in the file:
   syntax errors, duplicate keys (rule 1), and integers that fit in 64 bits
   but are outside `±(2^53-1)` (rule 5). A larger integer is reported as out
   of range later, where its field is decoded.
2. The root is an object; `schema_version` (rule 9), so a retired or
   unknown version is reported before any field a newer version may
   define; then unknown root fields.
3. The root fields `id`, `name`, `description`, `image`, `portrait`,
   `locale`, `max_steps`,
   `stats`, `per_step_effects`, `tags`, `statuses`, `items`, `feed`,
   `cards`, `actions`, `decks`, and `events`, in that order (not the order
   of the field table). Right after `cards`, rule 15 checks that `feed` and
   `cards` are both present (the absent one is reported as a missing
   field) and that `feed.size` is at most the number of cards. Right after
   `events`, rule 24 checks the number of members of every deck, in deck
   declaration order.
4. The `events` of every status `event_scaling`, which can only be resolved
   once `events` is decoded (rules 3 and 25), then the `answers` of every
   action, in action declaration order (rule 3). Rule 28 is checked while
   the action is decoded, so an action with both `card` and an unknown
   `answers` reports rule 28.
5. `termination`, then `reward`.
6. Rule 6; then rule 7 without a feed, or rules 16 (cards in declaration
   order) and 17 with one; then rule 8.

Within an object (after `schema_version` at the root), unknown fields are
reported first, in the order they appear in the file, then the known
fields in a fixed order; array elements are checked by index. The entries of an object keyed by stat
id (`effects`, `per_step_effects`, `passive_effects`, `price`, and
`reward.stat_weights`) or by item id (`item_effects`) are checked one at a
time, in the order they appear
in the file. So the order of keys matters only for syntax errors, duplicate
keys, unknown fields, and the entries of those objects. Because of step 4,
an unknown or repeated event in an `event_scaling` is reported after any
problem in a later status, in `items`, `actions`, or `events`, even though
it comes earlier in the file. Tools
that run the JSON Schema first (such as `tabboz validate`) may report a
different first problem.

Semantic rules (not expressible in the schema, or repeated from it because
the core does not use the schema):

1. **Duplicate JSON keys** are invalid anywhere in the file.
2. **Unique ids** within each of `stats`, `actions`, `items`, `events`,
   `tags`, `statuses`, `cards`, and `decks`. Independent and
   deck events share the one `events` namespace. The top-level `tags` list declares
   tags, so a repeated tag there is a duplicate declaration
   (`tags[2]: duplicate id "quiet" (first declared at tags[0])`), not a
   rule 13 error.
3. **References resolve:** every stat id in an `effects` object, `price`,
   `reward.stat_weights`, condition `stat`, or action scaling `stats`
   is a declared stat; every item id in `acquires` or a condition `item` is
   a declared item. Every tag in an action's `tags` or an
   action scaling `tags` is a declared tag; every status in
   `apply_statuses`, `clear_statuses`, or a condition `status` is a declared
   status; every event in an event scaling `events` or an action
   `answers` is a declared event; every action `card` is a declared card;
   every image `layer` is a layer of the `portrait`. Every key of
   an `item_effects` object is a declared item, and every event `deck` is a
   declared deck. All of this applies inside outcomes and inside the weight
   modifiers of deck events and outcomes too
   (`actions[0].outcomes[1].effects.cash: unknown stat "cash"`).
4. **Bounds:** for every stat `min < max` and `min <= initial <= max`.
   Every `value_labels` entry has a `value` within `[min, max]`, and no
   value is labeled twice in the same list; both are checked after the
   stat's own bounds.
5. **Integers** are written without a fraction or exponent and are within
   `±(2^53-1)`.
6. **No instant ending:** no `failure` or `victory` condition holds in the
   initial state.
7. **Playable start:** in a scenario without a feed, at least one action is
   legal in the initial state. With a feed, rules 16 and 17 replace it,
   because the initial feed depends on the seed.
8. **Something to observe:** at least one stat, item, or status is
   observable, or a feed is declared, so the observation vector is
   never empty.
9. **Version:** `schema_version` is `"5"`. A retired version, `"1"`,
   `"2"`, `"3"`, or `"4"`, gets the migration error shown in
   [Migrating from versions 1 to 4](#migrating-from-versions-1-to-4); any
   other version is unsupported (`schema_version: unsupported version "6"
   (supported: "5")`).
10. **Finite numbers:** every `probability` (of an event or of a
    deck) and the reward numbers are finite (JSON has no infinity, but some
    parsers read `1e999` as one), and every `probability` is in `[0, 1]`.
11. *Removed* (it applied only to a retired version). The number is kept
    so that references to later rules stay valid.
12. *Removed* (replaced by rule 21).
13. **Distinct lists**: no id appears twice in an action `tags`, an
    `apply_statuses`, a `clear_statuses`, or an action or event scaling
    `tags`, `stats`, or `events` list, or in the portrait `layers`
    (`actions[1].tags[2]: duplicate tag "costly" (first listed at
    actions[1].tags[0])`). The scaling lists and the portrait `layers` are
    non-empty. The lists of every outcome are checked too.
14. **Apply or clear**: no status is in both `apply_statuses` and
    `clear_statuses` of the same action or event, or of the same
    outcome. An outcome and its source are different sources, so a status
    may be in one list of the source and in the other list of an outcome.
15. **Feed bounds**: `feed` and `cards` are both present or both
    absent; there are 1 to 65536 cards; `1 <= feed.size <= len(cards)`;
    every card `weight` is in `0..=65535`; every `percent` is in
    `0..=10000`; every weight modifier has at least one condition.
16. **Free reactions**: every card has at least one free reaction: an
    action with that `card`, no `requires` (absent or `[]`), and no
    `acquires`.
17. **Always-eligible card**: with a feed, at least one card has no
    `conditions` and a base `weight` plus the sum of its negative `add`
    values that is `>= 1`.
18. *Removed* (it applied only to retired versions).
19. **Event source**: every event has exactly one of
    `probability` and `deck`; with both or neither the error is at the
    event (`events[3]: exactly one of "probability" and "deck" is
    required`). An event with `deck` has a `weight`
    (`events[3].weight: missing required field`). An event without `deck`
    has no `weight` and no `weight_modifiers`
    (`events[1].weight: not allowed without "deck"`).
20. **Event memory**: no event has both `once` and `cooldown`, whatever
    the value of `once` (`events[2].cooldown: not allowed with "once"`).
21. **Event content**: every event has at least one of a
    non-empty `effects` object, a non-empty `item_effects` object, a
    non-empty `apply_statuses` list, a non-empty `clear_statuses` list, and
    an `outcomes` list (`events[1]: no content (expected a non-empty
    effects, item_effects, apply_statuses, or clear_statuses, or
    outcomes)`).
22. **Item effects**: every delta of an `item_effects` object is not
    `0` (`actions[1].item_effects.handcart: the delta must not be 0`). Its
    keys are checked by rule 3.
23. **Outcomes**: an `outcomes` list has 2 to 256 entries
    (`actions[0].outcomes: 1 outcome (expected 2 to 256)`); every outcome
    `weight` and every deck event `weight` is in `1..=65535`
    (`actions[0].outcomes[2].weight: 0 is outside [1, 65535]`); every weight
    modifier of an outcome or of a deck event has at least one condition.
24. **Deck members**: every deck is named by at least one event and by
    at most 65536 (`decks[1]: no event names deck "wardens"`).
25. **No scaling of deck events**: no event scaling `events` list names
    a deck event (`statuses[0].event_scaling[0].events[1]: event
    "tow_truck" is in a deck`).
26. **Visible headline**: no status has both `headline: true` and
    `observable: false` (`statuses[2].headline: a headline status must be
    observable`): a front end must not single out a value the player is not
    meant to see. The flag changes nothing else, so this rule is the only
    one that reads it.
27. **Observable unlisted stat**: no stat has both `listed: false` and
    `observable: false` (`stats[1].listed: only an observable stat can be
    unlisted`): a hidden stat is never shown, so the pair says nothing. The
    flag changes nothing else, so this rule is the only one that reads it.
28. **Answer or reaction**: no action has both `card` and `answers`
    (`actions[2]: an action answers an event or reacts to a card, not
    both`). Apart from rule 3, this rule is the only one that reads
    `answers`.
29. **Image paths**: every image `src` is a well-formed relative path
    ending in `.svg`, `.png`, or `.webp`, as described in
    [Images](#images) (`items[0].image.src: invalid image path
    "../jacket.svg" (expected ...)`).
30. **Layers on items and statuses**: only the image of an item or a
    status names a `layer`; the cover, the portrait `base`, and the images
    of actions, events, outcomes, and cards do not
    (`actions[1].image.layer: only item and status images can name a
    layer`). Apart from rule 3, rules 29 and 30 are the only ones that read
    images.

Item effects, outcomes, event memory, and decks change nothing in rules 6,
7, 8, 16, and 17: legality ignores `item_effects` and `outcomes`, so a reaction that has them is still
a free reaction, and cooldown values are not observable.

After a successful load, the rest of the engine **may** trust the data.

The CLI additionally checks that `id` equals the file stem, because the core
does not know file names. `tabboz validate` then checks that every image
`src` names a regular file in the scenario's image directory
([Images](#images)), reporting each missing one as
`actions[0].image.src: image file not found: <path looked for>`, sorted by
path.

## Design decisions

These decisions settle the open questions of the first format revision. The
two subsections after them cover the additions of ADR-0003 and ADR-0004.

1. **Item acquisition.** An action declares `acquires: "<item>"`; the engine
   never generates buy actions, so the declared actions are exactly the
   action space. The action is masked unless the price is affordable (every
   priced stat stays `>= min` after paying) and the owned count is below
   `max_owned` (default `1`). [Item effects](#item-effects) give or take
   items; a sale adds a stat delta.
2. **Item ownership.** Owned counts are part of the game state. Items have
   `observable` (default `true`); the Python env normalizes counts by
   `max_owned`. A condition names exactly one of `stat`, `item`, or
   `status` (see [Conditions and operators](#conditions-and-operators)).
3. **Events.** No chaining and no exclusivity groups. Events are rolled
   independently in declaration order, each at most once per step;
   conditions see the effects of earlier events of the same step.
   [Decks](#decks) give exclusive, weighted choices.
4. **PRNG draws.** Every independent event consumes exactly one draw per
   step, whatever its conditions or probability, including `0` and `1`. (A deck
   event takes no draw of its own: its deck takes two
   draws per step, whatever its members.) Trajectories thus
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
   the same step. Status passives come after the item passives;
   see the [step order](#step-order-normative).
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
scenario must observe something (rule 8: a stat, an item, a status, or a
feed) so the observation vector is never empty.

### Tags, statuses, and the feed

[ADR-0003](adr/0003-format-v2-feed-statuses-tags.md) records the decision
to add tags, statuses, and a feed, and the contracts that cross component
boundaries. The entries below settle the open points of the PR #80 review.

14. **Combination order** (review finding 5). Action scaling goes through
    the active statuses in declaration order, and through each status's
    `action_scaling` entries in list order. Each matching entry replaces
    the delta with `trunc(d·p/100)`, clamped to `±(2^53-1)`. Event scaling
    follows the same order, with `min(2^32, floor(t·p/100))` at every
    link. One entry scales a given delta at most once, and several entries
    stack. Because truncation and the cap apply at every link, the order is
    part of the format. See [Action scaling](#action-scaling) and
    [Event scaling](#event-scaling) for worked examples. The clamp of each
    scaled delta to `±(2^53-1)` refines ADR-0003, which says "computed
    exactly": without it, chained scalings of up to `10000` would overflow
    any fixed-width integer. It can change a result (for example,
    `d = 10^14` scaled by `10000`, then by `1`, gives `90071992547409`, not
    `10^14`), and this specification is authoritative.
15. **Permanent statuses** (review finding 6). A permanent status has value
    `1` when active and `0` otherwise. That is what conditions compare, what
    the observation shows, and what the saved state stores. Restoring a
    state rejects a permanent status value outside `0..=1` and a timed one
    outside `0..=duration`.
16. **Optional fields stay absent** (review finding 7). A scenario without
    statuses and without a feed has no `statuses` or `feed` field in its
    saved state and no `applied`, `cleared`, or `expired` field in its step
    results.
17. **Edge rules** (review finding 8).
    - The loader rejects a status listed in both `apply_statuses` and
      `clear_statuses` of one source, and a duplicate inside one list.
    - Between different sources in one step, the last change wins. The tick
      skips a status whose last change was an apply or a refresh.
    - Scaling never touches `price`.
    - An empty slot (no eligible card left, `total` is `0`) consumes no
      draw.
    - Reset draws from the PRNG only when a feed is declared.
    - The deal also happens on a step that ends the episode.
18. **Scope of scaling and slot order** (review finding 9).
    - `action_scaling` applies only to the deltas of the action's own
      `effects`. It never applies to `price`, `per_step_effects`, item
      passives, status passives, or event effects. Events change only
      through `event_scaling`, which changes their probability and never
      their effects.
    - Dealt slots are sorted by card declaration index, with empty slots
      last. The observation is then canonical for a set of cards, and the
      draws don't depend on the sorting.
19. **Step result.** Steps report `applied`, `cleared`, and `expired` status
    ids in declaration order, each id at most once. `cleared` lists a status
    only when a clear actually deactivated it. The fields are absent when no
    status is declared (see entry 16).
20. **No dead end by bad luck.** With a feed, the free-reaction and
    always-eligible rules (loader rules 16 and 17) replace the
    seed-dependent playable-start rule. A scenario with a feed always has a
    legal action while it runs.

### Item effects, outcomes, event memory, and decks

[ADR-0004](adr/0004-format-v3-outcomes-decks-item-effects.md) records the
decision to add item effects, outcomes, event memory, and decks, and the
contracts that cross component boundaries. The entries below settle the
points the ADR left to this specification.

21. **Optional fields stay absent.** A scenario without event memory has
    no `cooldowns` field in its saved state, and a scenario without outcomes
    has no `action_outcome` or `event_outcomes` field in its step results.
22. **Step numbers.** Decks are step 7′, between steps 7 and 7a, as in the
    ADR, and the action outcome is part of step 4. No existing step is
    renumbered, so every reference to a step keeps its meaning.
23. **Error bound of the proportional choice.** The ADR bounds the error of
    an entry of weight `w` by `w / bound`. The exact count of draws gives
    the tighter `1 / bound`, whatever the weight, and this specification
    states that one (see [Proportional choice](#proportional-choice)). When
    the total weight is above the bound some entries can't be chosen; the
    loader accepts it, because the bound of an event depends on statuses
    through `event_scaling` and is not known at load time. A deck's bound
    is known at load time, but decks follow the same rule so that the two
    uses of the mapping stay uniform.
24. **Deck size.** A deck has at most 65536 members, like `cards`, so its
    total weight stays below `2^32` and the product of the mapping fits in
    64 bits. A deck with no member is rejected: it would take two draws per
    step for nothing, and it is most likely a mistake.
25. **`once` is a boolean.** `once: false` means the same as no `once`, as
    for every boolean with a default. The exclusion with `cooldown` is on
    the presence of the two keys, so that the schema can express it and no
    document has a `cooldown` that silently does nothing.
26. **Step-result form.** `action_outcome` is absent, not `null`, when no
    outcome was applied for the action, as in the ADR. `event_outcomes` is
    present in every step of a scenario that declares outcomes, with `null`
    for a fired event without a chosen outcome, so that it stays parallel
    to `events`.
27. **Two meanings of "outcome".** The step result already had `outcome`
    for how the episode ended when outcomes were added, and it was not
    renamed. This document says *episode outcome* for it, and the error for
    an event without content says "no content" (rule 21).
28. **Edge rules.**
    - Within a source, item effects come after the clamp of `effects` and
      before the status changes. They are never scaled and never checked
      against the owned count: the count is clamped to `0..=max_owned`.
    - The weights of outcomes are computed after the source's own content,
      so a modifier can read what the source just changed.
    - If every outcome weight is `0`, nothing is chosen. The draw of the
      action outcome is still taken, and the event's roll is unchanged.
    - A deck takes its two draws before it looks at anything, so they never
      depend on the state.
    - A fired event sets its cooldown value after its outcome is applied.
      No condition reads cooldown values, so nothing can observe the
      difference.
    - The tick skips the cooldown value of an event that fired in the same
      step, like a status applied in the same step.
    - A deck's threshold is never scaled. A status makes a deck event more
      or less likely through a weight modifier.
