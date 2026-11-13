# 0004. Scenario format v3: weighted outcomes, event memory, decks, and item effects

- **Status:** Accepted
- **Date:** 2026-11-13
- **Issue:** #109 (the limits were found while rewriting `outrage_bubble` in
  #88)

## Context

Format v2 ([ADR-0003](0003-format-v2-feed-statuses-tags.md)) made the menu
random: the feed deals different cards every turn. What happens *after* the
player chooses is still fixed, and a long game shows it. Playing the v2
`outrage_bubble` (270 steps, 47 random events) leaves three complaints:

1. **Fixed effects.** An action or an event always applies the same deltas
   and shows the same text. "This post may go viral or flop" needs the
   *chance after an action* pattern (`docs/scenario-patterns.md`): a hidden
   stat and one follow-up event per result. That is three declarations per
   result, the result arrives as a separate event, and an event that fires
   ten times in a game shows the same sentence ten times.
2. **Events without memory, rolled independently.** Every event is rolled on
   its own at every step. Two things follow:
   - *Repetition.* "Only once" and "not again for a week" are possible today
     with the *countdown* pattern or a hidden status, but each event needs
     its own hidden stat or status, a condition, and an effect. With dozens
     of surprises this is a lot of bookkeeping, and `tabboz balance` then
     judges every hidden counter.
   - *No exclusivity and no fair choice.* Nothing says "at most one surprise
     per step". A hidden flag can emulate it, but then the events declared
     first win, so the choice follows the declaration order instead of
     weights. The rate of "something happens" is spread over many
     probabilities that the author must tune one by one.
3. **Items can't be lost.** An item is acquired by an action and stays
   forever (`docs/scenario-format.md`, design decision 1). No tow truck, no
   seizure, no resale, no prize. The *replaceable possession* pattern only
   replaces one flag stat by another.

The constraints of ADR-0003 still hold: the core stays content-agnostic and
pure, arithmetic is on integers, all randomness comes from the project PCG32
in an order fixed by the specification, the Gymnasium action space and
observation have a fixed size for a scenario, and older versions keep their
exact trajectories.

The change adds PRNG draws, a saved-state field, and step-result fields.
These are cross-component contracts, so it is recorded as an ADR.

## Decision

We will define **scenario format version 3** as a strict superset of
version 2 with four optional concepts: **outcomes**, **event memory**,
**decks**, and **item effects**. The loader accepts `"1"`, `"2"`, and `"3"`.
Versions 1 and 2 stay strict: the new fields are rejected under them. A v2
document relabeled `"3"` is a valid v3 document that declares none of the
new concepts, and it plays identically.

The field tables, loader rules, and step order will be written in a v3
revision of `docs/scenario-format.md` and in the JSON Schema, which change
together. This ADR fixes the decisions that cross component boundaries.

### Converging on version 3

The project intends to maintain **only version 3** in the long run. Because
each version is a strict superset of the previous one, a v1 or v2 document
becomes a v3 document by changing its `schema_version`, and it plays
identically. Once v3 is implemented:

- the shipped scenarios, the examples, and the golden scenarios are
  relabeled `"3"`, and the golden trajectories must pass unchanged;
- the loader may then stop accepting `"1"` and `"2"`, and the specification
  may drop the per-version rules (for example "v1 events need a non-empty
  `effects`").

Dropping the older versions is a separate change with its own issue. Until
then the loader accepts all three.

### Item effects

- Actions, events, and outcomes gain `item_effects`: an object from item id
  to a non-zero integer delta on the owned count. It is applied right after
  the same source's `effects`, and the count is clamped to
  `0..=max_owned`.
- `item_effects` never affects legality and never charges a price. An
  action that sells an item uses `requires` on the item and a positive
  money delta in `effects`. `acquires` is unchanged and remains the only
  way to buy.
- Passives follow from the step order with no new rule: an item lost by the
  action (step 4) gives no passive in that step, and an item lost by an
  event (step 7) has already given it.
- An event may have `item_effects` as its only content, like
  `apply_statuses` in v2.
- No new state: owned counts are already in the saved state and in the
  observation.

### Outcomes

An **outcome** is one of several alternative results of an action or an
event.

- Actions and events gain `outcomes`: a list of at least two entries with
  `weight` (an integer in `1..=65535`), optional `text`, optional
  `weight_modifiers` (as on cards: `{ "conditions": [...], "add": k }`,
  summed onto the base and clamped to `0..=65535`), and optional `effects`,
  `item_effects`, `apply_statuses`, and `clear_statuses`. An outcome may be
  empty apart from its weight ("nothing happens").
- The source's own `effects`, `item_effects`, and status changes are applied
  first, as today. Then the outcome weights are computed on the current
  state, one outcome is chosen, and it is applied as a separate source:
  effects, clamp, item effects, status changes. If every weight is `0`, no
  outcome is applied.
- **Scaling.** The outcome of an action is scaled by `action_scaling`
  exactly like the action's own `effects` (same tags, same active set). The
  outcome of an event is never scaled, like event effects.
- **Legality** ignores outcomes. An action is legal or not from its
  `requires`, `acquires`, and `card` alone.
- **Choosing without extra draws.** The choice maps one 32-bit draw `d`,
  known to be uniform in `0..bound`, onto the total weight `total`:
  `r = floor(d * total / bound)`, then a cumulative walk over the outcomes
  in list order picks the first one whose running sum exceeds `r`. The
  product fits in 64 bits (`d < 2^32`, `total < 2^32`), and the division is
  an integer division.
  - *Event:* the event's existing draw is reused. The event fires when
    `d < threshold` (the scaled threshold), so `d` is uniform in
    `0..threshold` and `bound = threshold`. An event still consumes exactly
    one draw per step. Adding outcomes to an event therefore shifts no
    other roll.
  - *Action:* when the scenario declares at least one action with outcomes,
    step 4 takes exactly one draw at every step, whether or not the action
    taken has outcomes, and `bound = 2^32`. The number of draws doesn't
    depend on the player's choice.
- The mapping is not exactly proportional when `bound` isn't a multiple of
  `total`: the probability of an outcome of weight `w` is off by at most
  `w / bound`. For an action that is below `2^-16`. For an event it matters
  only with a tiny probability and large weights, and the specification
  will state the bound so authors can keep weights small.
- At most 256 outcomes per source, which keeps `total < 2^24`.

### Event memory

- Events gain two mutually exclusive optional fields: `once: true` and
  `cooldown: n` (a positive int, in steps).
- An event with either field has a **cooldown value**: `0` when available.
  An event can fire only while its value is `0`; this check is added to its
  `conditions`. It still consumes its draw.
- When the event fires, the value becomes `n` (or `1` for `once`). Timed
  values tick with the statuses (step 7a): a value that was `> 0` at the
  start of the step decrements. `once` values never tick. So an event with
  `cooldown: n` that fires in step `k` can't fire in steps `k + 1` to
  `k + n`, the same window as a status of duration `n`.
- Conditions can't read cooldown values. A scenario that needs to react to
  "this already happened" still uses a stat or a status.

### Decks

A **deck** is a group of events of which at most one fires per step, chosen
by weight.

- A scenario may declare `decks`: a list with `id`, `probability`, and
  optional `conditions`. An event may name a `deck` and a `weight` (an
  integer in `1..=65535`, with optional `weight_modifiers`) instead of a
  `probability`. Exactly one of `probability` and `deck` is required. A
  deck event may use `once`, `cooldown`, `outcomes`, and every other event
  field.
- **Step.** After the independent events (step 7), each deck is processed
  in declaration order and takes exactly **two draws** per step, whatever
  happens:
  1. The first draw `d1` decides whether the deck deals (`d1 < threshold`
     and the deck's `conditions` hold) and, with the mapping above over the
     total weight, which member fires. A member is a candidate when its
     `conditions` hold, its cooldown value is `0`, and its weight is `> 0`.
     With no candidate, nothing fires.
  2. The second draw `d2`, with `bound = 2^32`, chooses the outcome of the
     fired event, if it has outcomes.
- A fired deck event behaves like any fired event: effects, item effects,
  status changes, outcome, cooldown, and its id in the step result after
  the independent events.
- `event_scaling` can't name a deck event (a loader error). A status changes
  how likely a deck event is through a `weight_modifiers` condition on the
  status.
- Several decks are allowed, so a scenario can keep separate rates for
  separate kinds of surprise, or gate a deck by act with `conditions`.

### Step order

The v3 order extends the v2 steps; the exact text belongs in the
specification.

- **4. Action effects:** effects (scaled), clamp, item effects, status
  changes; then, when any action declares outcomes, one draw and the taken
  action's outcome (scaled), applied as a separate source.
- **7. Events:** as in v2, with the cooldown check; a fired event applies
  its item effects after its effects, then its outcome from the same draw,
  then sets its cooldown value.
- **7′. Decks (new):** each deck in declaration order, two draws each.
- **7a. Status tick:** also ticks the timed cooldown values.

Every other step is unchanged.

### Cross-component contracts

- **Randomness.** The draws of a step become: one for the action outcome
  (only in scenarios that declare action outcomes), one per independent
  event, two per deck, then the deal. All but the deal are constant in
  number for a scenario. A scenario that declares none of the new concepts
  draws exactly as in v2.
- **Observation:** unchanged. Outcomes and deck events show through the
  stats, items, and statuses they change. Cooldown values are hidden
  bookkeeping, like hidden stats.
- **Action space and mask:** unchanged.
- **Saved state** gains `cooldowns`: one integer per event that declares
  `once` or `cooldown`, in event declaration order. The field is absent
  when no event declares either, so v1 and v2 saved states keep their exact
  form. Restoring rejects a value outside `0..=n` (`0..=1` for `once`).
- **Step result** gains `action_outcome` (the index of the chosen outcome,
  or absent when the action has none or all weights were `0`) and
  `event_outcomes` (parallel to the fired events: an index or null). Both
  are absent when the scenario declares no outcomes, so earlier step
  results keep their exact form. Adapters read the outcome `text` by index;
  outcomes have no ids.
- **Reward:** unchanged, computed from stat deltas only.
- **Gymnasium:** spaces don't change. The environment passes the outcome
  indexes through `info`.
- **Golden trajectories:** every v1 and v2 golden stays unchanged. New v3
  goldens cover outcomes on actions and events, cooldowns, decks, and item
  effects on every adapter, and new PRNG vectors cover the mapping.

## Consequences

Positive:

- A result that varies ("viral or flop", three different texts for the
  same scooter) is one declaration instead of a hidden stat plus one event
  per result, and the result belongs to the step that caused it.
- `once` and `cooldown` remove one hidden stat or status per surprise. This
  also removes those counters from the `tabboz balance` pinned-stat checks.
- A deck gives one number for "how often does something happen" and a fair
  weighted choice. Its members can be many and rare without the game
  feeling repetitive or crowded.
- Items can be towed, seized, sold, or won.
- The RL interface doesn't change at all, and no existing trajectory moves.
- The four concepts are independent and can be implemented and shipped one
  at a time.

Negative:

- A third format version to specify and validate. The cost of reproducing
  three versions is temporary (see *Converging on version 3*).
- The proportional mapping is a second way to turn a draw into a choice,
  next to the bounded integers of the deal. It needs its own test vectors,
  and its probabilities are approximate (within `w / bound` per outcome).
- Hidden cooldown values make the future depend on something the
  observation doesn't show. This is already true of hidden stats, but an
  agent can't see that a `once` event is spent.
- In a scenario with action outcomes, every step takes one more draw, so
  adding the *first* action outcome to a scenario shifts all its later
  rolls. Balance reports must be rerun, as after any card change.
- `tabboz balance` needs new measurements: outcome rates, deck deal rates,
  and an event-rate check that makes sense for deck events (their rate
  depends on the deck, not on their own probability).
- Adapters must show the outcome text, and the web game must design for it.

Follow-up work (to be opened as an epic with sub-issues, in the style of
#81):

1. `[P1 Format]` v3 specification and JSON Schema: the four concepts, loader
   rules, step order, saved state, step result, and PRNG vectors for the
   proportional mapping.
2. `[P2 Engine]` Item effects and event memory in `tabboz-core`, with
   goldens.
3. `[P2 Engine]` Outcomes on actions and events in `tabboz-core`, with
   goldens.
4. `[P2 Engine]` Decks in `tabboz-core`, with goldens.
5. `[P3 CLI]` `play`, `validate`, `fmt`, `replay`, and `balance` support for
   v3.
6. `[P3 Scenarios]` v3 patterns in `docs/scenario-patterns.md`, then a
   content pass on `outrage_bubble`: surprises moved into decks with
   several texts each, a tow truck, and posts that go viral or flop.

7. `[P1 Format]` Relabel every shipped document to `"3"` and drop versions
   1 and 2 from the loader, the schema, and the specification.

WASM and PyO3 exposure follows the adapters' own issues, as for v2.

## Alternatives

- **Stay on v2 and use patterns.** Everything except a fair exclusive
  choice is possible today: *chance after an action* for outcomes, a hidden
  stat or status per event for memory, a flag stat for possessions. The
  cost is bookkeeping that grows with the content (three declarations per
  result, one counter per surprise), results that arrive as detached
  events, and a single text per event. Rejected for these mechanics; the
  patterns stay valid.
- **Add the fields to version 2.** Fewer versions, but v2 is specified,
  implemented, and used by a shipped scenario. Changing what `"2"` accepts
  breaks "a version is a fixed contract". Rejected.
- **Exact choice with bounded integers** (the rejection method used by the
  deal). The shares would be exact, but the number of draws would depend on
  the values drawn, and an event would need a second draw. Every outcome
  added to a scenario would then shift later rolls. Rejected for the
  proportional mapping: its error is far below what a player or a balance
  run can measure.
- **Draw the action outcome only when the action has outcomes.** One draw
  fewer on most steps, but the stream would depend on the player's choice,
  and two games that differ in one harmless action would diverge in every
  later event. Rejected.
- **`once` and `cooldown` as generated statuses.** The loader could expand
  them into hidden statuses, with no new state field. But statuses become
  active from the next step and are counted in the observation layout and
  in the status lists of the step result, so the expansion would leak into
  adapters. Rejected for a dedicated, hidden value.
- **One deck per scenario.** Simpler, but a scenario often wants a calm
  background rate and a separate rate for a special situation. A list
  costs two draws per extra deck and no extra concept. Rejected.
- **Exclusivity groups on ordinary events** ("at most one of these fires").
  It keeps one concept, but the events declared first would win, or the
  engine would need to collect the successful rolls and choose among them,
  which is a deck with a less predictable rate. Rejected.
- **`removes: "<item>"` on actions only**, mirroring `acquires`. It covers
  resale but not the tow truck, which is an event. Rejected for
  `item_effects` on every source.
- **Selling as a first-class operation** (a resale price on the item, an
  engine-generated sell action). The engine never generates actions
  (design decision 1), and a sale is just an action with a money delta and
  an item delta. Rejected.
- **Outcomes with ids and conditions.** Ids would add a namespace for
  little gain, since adapters can address an outcome by index. Conditions
  per outcome are covered by `weight_modifiers`, which already bring a
  weight to `0`. Rejected.
