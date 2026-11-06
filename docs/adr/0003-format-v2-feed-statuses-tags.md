# 0003. Scenario format v2: action feed, statuses, and tags

- **Status:** Accepted
- **Date:** 2026-11-06
- **Issue:** #82 (epic #81; the ideas behind it are collected in
  [`docs/ideas.md`](../ideas.md))

## Context

Format v1 (`docs/scenario-format.md`) turned out to be expressive:
`outrage_bubble` builds cycles, forced choices, countdowns, endings, and
replaceable possessions from stats, `requires`, and events
(`docs/scenario-patterns.md`). A design session on making the game more
modern and more fun (see [`docs/ideas.md`](../ideas.md)) produced ideas that
v1 can't express, or can express only with a lot of bookkeeping:

1. **An algorithmic feed instead of a static menu.** Each turn the player sees
   a few randomly dealt "posts" and chooses how to react to one of them. The
   deal is weighted by the player's profile: angry reactions make polarizing
   posts more likely. v1 has a fixed menu, and its only randomness is one
   independent roll per event.
2. **Temporary and permanent modifiers.** A "shadowban" makes online actions
   worth nothing for 3 turns. A "trend of the day" doubles the followers given
   by one kind of action. A passive skill ("quantum parker") makes one event
   40% less likely. In v1 a modifier must be copied into every affected
   action as a variant with a different `requires`, and a probability can't
   change at all.
3. **Groups of actions.** The modifiers above target *kinds* of actions
   ("everything against Brussels", "everything done online"), not single ids.

Other ideas from the same session don't need the engine to change. A
"cognitive dissonance" meter is a hidden stat raised by contradictory
actions. A skill tree is a set of flags set by `probability: 1` events.
Day-of-week trends are a cycle. They are scenario content and pattern
documentation, not part of this decision.

Constraints that any extension must keep (`AGENTS.md` §2, ADR-0001):

- **The core stays content-agnostic and pure.** New concepts are generic:
  "card", "status", "tag", never "post", "shadowban", or "Brussels".
- **Determinism.** Integer arithmetic only, all randomness from the project
  PCG32, and a draw order fixed by the specification.
- **A fixed RL interface.** Gymnasium needs an action space and an
  observation of fixed size for a given scenario. A feed whose contents
  change every turn must not change either.
- **v1 keeps working.** "Supporting an older version means reproducing its
  trajectories exactly" (`docs/scenario-format.md`); existing golden
  trajectories must not change.

This changes cross-component contracts (the observation layout, the saved
state, and when the PRNG is drawn), so it is recorded as an ADR and not only
as a revision of the format document.

## Decision

We will define **scenario format version 2** as a strict superset of
version 1 with three optional concepts: **tags**, **statuses**, and a
**feed** of **cards**. The loader accepts both `schema_version` `"1"` and
`"2"`. A v1 document whose version is changed to `"2"` is a valid v2
document that declares none of the new concepts, and it plays identically.
The engine keeps one code path, and a v1 scenario simply declares none of
the new concepts.

The exact field tables, loader rules, and step order will be written in a v2
revision of `docs/scenario-format.md` and in the JSON Schema, which change
together. This ADR fixes the decisions that cross component boundaries.

### Tags

- A scenario may declare `tags`: a list of *ids*. Actions may list tags in a
  new `tags` field. Every tag used must be declared, so the loader catches
  typos.
- Tags have no effect on their own. Status modifiers use them to select
  actions. Tags are not part of the state or of the observation.

### Statuses

A **status** is a named, optionally timed, modifier. It covers temporary
penalties (shadowban), daily trends, and permanent perks (skill-tree
passives) with one mechanism.

- Declared in a top-level `statuses` list with `id`, `label`, optional
  `description`, optional `duration` (a *positive int*, in steps; absent
  means permanent until cleared), and `observable` (default `true`).
- Actions and events gain `apply_statuses` and `clear_statuses` (lists of
  status ids), applied right after that source's `effects`. Applying a timed
  status sets its remaining steps to `duration` (re-applying refreshes it).
  Clearing sets it to `0`.
- An event needs at least one of `effects`, `apply_statuses`, and
  `clear_statuses`, instead of a non-empty `effects` as in v1. A "trend of
  the day" event that only applies a status needs no dummy stat delta.
- Conditions gain a third subject: `{"status": "<id>", "op": ..., "value": n}`
  compares the remaining steps, where `0` means inactive and a permanent
  active status reads `1`. Conditions always read the current value, which
  includes changes made earlier in the same step.
- While in the active set (see *Activation timing* below), a status may
  carry:
  - `per_step_effects`: applied once per step, like an item passive;
  - `action_scaling`: a list of
    `{ "tags": [...], "stats": [...], "percent": p, "applies_to": "positive" | "negative" | "all" }`.
    Each delta of a matching action (one with any of the `tags`, or any action
    when `tags` is absent) on a listed stat is replaced by
    `trunc(delta * p / 100)`, truncating toward zero and computed exactly.
    `p` is an integer in `0..=10000`. The scaling applies only to the deltas
    with the selected sign (`positive` for deltas `> 0`, `negative` for
    deltas `< 0`), whatever the stat means. Active statuses apply in declaration order, each
    one truncating.
  - `event_scaling`: a list of `{ "events": [...], "percent": p }`. When a
    listed event is rolled, its threshold (`floor(probability * 2^32)`,
    computed at load time) becomes `min(2^32, floor(threshold * p / 100))`,
    an integer operation. The event still consumes exactly one draw.

**Activation timing.** Changes to statuses take effect from the **next
step**, for every kind of effect:

- At the start of each step the engine records the **active set**: the
  statuses whose remaining steps are `> 0`. Action scaling, status
  `per_step_effects`, and event scaling during the step use this set only.
  A status applied during the step has no effect until the next step, and a
  status cleared during the step keeps its effects until the end of that
  step.
- Timed statuses tick once, after the events. The tick decrements each timed
  status that was in the active set and was not applied or refreshed during
  the step. A status that reaches `0` is reported as expired. Permanent
  statuses never tick.
- So a status with `duration: n` applied during step `k` affects exactly the
  steps `k + 1` to `k + n`: actions, status passives, and events alike.
  Refreshing an active status during step `k` makes it last until step
  `k + n`.

The active set is derived from the state at the start of the step, so it
needs no extra saved state.

### Feed and cards

- A scenario may declare `feed: { "size": n }` and a list of `cards`. A card
  has `id`, `label`, optional `text` (the "post"), an integer `weight`
  (base), optional `conditions` (eligibility), and optional
  `weight_modifiers`: a list of `{ "conditions": [...], "add": k }` whose
  `add` values are summed onto the base when their conditions hold. The
  resulting weight is clamped to `0..=65535`.
- An action may name a `card`. Such an action (a **reaction**) is legal only
  while that card is in the feed, in addition to its usual `requires`.
  Actions without `card` form the **static menu** and are unaffected, so a
  scenario can mix a feed with fixed actions ("go to the bar").
- **The action space doesn't change.** It is still exactly the declared
  actions in declaration order. The feed only changes the action mask. This
  keeps `Discrete(len(actions))` with masking for RL.
- **Dealing** draws `size` distinct cards without replacement among the
  eligible cards (conditions hold, weight `> 0`). Each slot takes one PRNG
  bounded integer (the existing `pcg32_boundedrand_r` procedure, until now
  unused) over the total remaining weight, and picks the card by a
  cumulative walk in declaration order. If fewer cards are eligible than
  slots, the remaining slots stay empty. The weight cap keeps the total below
  `2^32` for up to 65536 cards.
- The feed is dealt at **reset** and at the **end of every step** (after the
  status tick and before the termination checks, so the dead-end check sees
  the new feed). Reset draws from the PRNG only when the scenario declares a
  feed, so v1 scenarios still draw nothing at reset.
- **No dead ends caused by the deal.** In v1 a running state with no legal
  action ends the episode as a failure. With a feed, the deal alone could
  cause this (every dealt card has only reactions whose `requires` fail),
  which would be a defeat by bad luck. The loader prevents it with two
  rules:
  1. Every card has at least one **free reaction**: an action with that
     `card`, no `requires`, and no `acquires`, so it is legal whenever the
     card is in the feed ("scroll on", "ignore"). It can still have effects,
     so ignoring a post can cost engagement.
  2. At least one card is **always eligible**: it has no `conditions`, and
     its base `weight` plus the sum of its negative `add` values is `>= 1`,
     so the feed is never empty.

  Together they guarantee that a scenario with a feed always has a legal
  action while running, so the v1 dead-end check can only fire in scenarios
  without a feed. They also replace the seed-dependent "playable start"
  check for scenarios with a feed.
- **Measuring constrained turns.** `tabboz balance` reports, per card, how
  often it is dealt. It also reports the share of steps in which the only
  legal actions are free reactions. A high share means the cards' other
  reactions are too often out of reach, a balance problem even though no
  episode ends because of it.
- "The algorithm profiles you" is scenario content, not engine logic.
  Reactions raise hidden profile stats, and `weight_modifiers` read them.

### Step order

The v2 step order inserts three phases into the v1 order and extends four
others (the exact text belongs in the v2 specification):

1. **Check:** legality includes feed membership for reactions.
2. **Snapshot:** stat values (for the reward) and the active set.
3. **Price**, as in v1.
4. **Action effects:** scaled by the active set, clamp; then the action's
   `apply_statuses` and `clear_statuses`.
5. **Per-step effects**, as in v1.
6. **Item passives**, as in v1.
7. **Status passives (new):** each status of the active set, in declaration
   order, applies its `per_step_effects`, clamp.
8. **Events:** each threshold scaled by the active set. A fired event
   applies its `effects`, clamp, then its `apply_statuses` and
   `clear_statuses`.
9. **Status tick (new)**, as described above.
10. **Advance** the step counter.
11. **Deal (new):** when a feed is declared, deal a new feed.
12. **Reward and termination**, as in v1 (reward, failure, victory, dead
    end, truncation).

### Cross-component contracts

- **Observation:** observable stats, then observable item counts (as in v1),
  then the remaining steps of observable statuses in declaration order, then
  one integer per feed slot (`0` for empty, otherwise `1 +` the card's
  declaration index). Its length stays fixed for a scenario. One-hot
  encoding of the feed slots belongs to the Python environment.
- **Saved state** gains `statuses` (one integer per declared status) and
  `feed` (one integer per slot, encoded as in the observation). Each field
  is absent (not empty) when the scenario declares no statuses or no feed,
  so v1 saved states keep their exact form.
- **Step result:** in addition to the fired events, the step returns the ids
  of the statuses applied, cleared, and expired, so adapters can show them
  without re-deriving rules.
- **Reward:** unchanged. It is still computed from stat deltas only.
- **Golden trajectories:** the existing v1 goldens must pass unchanged. New
  v2 goldens cover dealing, scaling, and ticking on every adapter.

## Consequences

Positive:

- The feed idea, shadowbans, trends, and skill-tree passives become short,
  declarative scenario data instead of combinatorial copies of actions.
- The RL interface stays simple: fixed `Discrete` actions with a mask and a
  fixed-length integer observation.
- Each concept can be implemented and shipped separately (tags, then
  statuses, then the feed), each with its own goldens. v1 scenarios need no
  migration.
- The bounded-integer PRNG procedure, already specified and tested by
  vectors, gets its first real use.

Negative:

- The step order gains new phases (status passives, status tick, deal), and
  the number of PRNG draws per step now depends on the deal (rejection
  sampling). Trajectories stay deterministic, but a small scenario edit can
  shift every later draw. Balance reports must be rerun after any card
  change.
- Every card must have a free reaction, and one card must be always
  eligible. This constrains authors: a post can never force a costly
  choice by itself. A forced choice still uses the v1 pattern (a hidden
  `pending` stat and static actions).
- Status changes are delayed by one step. For example, an action that
  applies a shadowban is not itself scaled by it, and a perk unlocked by an
  event affects that event's probability only from the next step. Authors
  who need an immediate effect put it in the source's own `effects`.
- Adapters must render a feed and statuses. The web game must design for
  them, and the CLI's `play` output must show them.
- Large action spaces (every reaction of every card is an action) are fine
  for masked policies but make `tabboz play` menus longer. The CLI should
  list only the reactions of the cards in the feed.

Follow-up work (sub-issues of epic #81):

1. #83 `[P1 Format]` v2 specification and JSON Schema: tags, statuses, feed,
   loader rules, step order, observation, and saved state.
2. #84 `[P2 Engine]` Tags and statuses in `tabboz-core`, with goldens.
3. #85 `[P2 Engine]` Feed dealing in `tabboz-core`, with goldens and PRNG
   vectors for weighted dealing.
4. #86 `[P3 CLI]` `play`, `validate`, `fmt`, and `balance` support for v2.
5. #87 `[P3 Scenarios]` Patterns for the feed, trends, shadowbans, and perks,
   then #88, a feed-based revision of `outrage_bubble`.

## Alternatives

- **Statuses active from the step they are applied in.** This is closer to
  "right away", but whether a status affects the current step would depend
  on whether it was applied by the action or by an event, and on the order
  of events. That is the off-by-one found in the review of PR #80 (a
  3-step status scaling events for 4 steps). Rejected for the single "from
  the next step" rule.
- **Static fallback action instead of free reactions.** A static action
  with no `requires` also prevents dead ends and allows posts with only
  costly reactions. But a choice that is always available tends to become
  the dominant one for RL agents, and it breaks the feed metaphor. Rejected
  as a rule. Scenarios may still have static actions.
- **Re-dealing when no reaction is legal.** It's invisible to the player,
  but it adds a retry loop to the core (it needs a bound in case no card is
  ever playable), and it makes the number of draws per step depend on
  legality too. Rejected: the loader rules avoid the problem statically.
- **Only measuring dead ends in `tabboz balance`.** No constraint on
  authors, but defeats by bad luck stay possible and are found only after
  the fact. Kept as a measurement (constrained turns), rejected as the only
  safeguard.

- **Stay on v1 and use patterns only.** Shadowbans and trends are possible
  with flag stats and one copy of each action per active modifier, but the
  copies multiply (actions × modifiers), and nothing in v1 can make an event
  more or less likely. A random feed can't be built at all, because v1 events
  can't choose among alternatives. Rejected for these mechanics, but kept as
  the rule for everything that v1 patterns already express well.
- **Feed slots as actions** ("react A/B/C to slot 1..3", an action space of
  `size × reactions`). Every slot would need the same number of reactions,
  and the meaning of an action index would change every turn, which makes
  RL credit assignment harder and the CLI menu confusing. Rejected in favor
  of reactions as ordinary declared actions, masked by feed membership.
- **Floating-point multipliers** for scaling (`"multiplier": 1.5`). They're
  simpler to write, but they break the "stats are integers, arithmetic is
  exact" rule and risk differences between adapters. Rejected for integer
  percentages with truncation toward zero.
- **A general expression language** (formulas for weights, scaling, and
  conditions). It's very flexible, but it's a large surface to specify,
  validate, and keep deterministic, and it's hard to read for scenario
  authors. Rejected for now. Linear weights (for example weight `+= k ×
  stat`) are noted as a possible later addition in `docs/ideas.md`.
- **Engine-side profiling** (the engine counts how often each tag was
  chosen and biases the deal). It's convenient, but it hard-codes one
  recommender design into the core. Rejected: profiling is scenario data
  (hidden stats plus `weight_modifiers`), so each scenario decides how its
  "algorithm" behaves.
