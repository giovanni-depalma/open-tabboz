# Scenario design patterns — format version 1

[Format version 1](scenario-format.md) has no built-in time slots, dialogs,
cooldowns, or ending texts. It doesn't need them: each one is a combination of
stats, `requires`, `per_step_effects`, and events, with no engine change.
This guide gives each pattern a minimal JSON example and lists its
pitfalls.

Every snippet comes from
[`crates/tabboz-cli/tests/fixtures/patterns_fixture.json`](../crates/tabboz-cli/tests/fixtures/patterns_fixture.json),
which combines all the patterns in one small game. The tests in
[`crates/tabboz-cli/tests/patterns.rs`](../crates/tabboz-cli/tests/patterns.rs)
play it through `tabboz play` and check each pattern. Snippets show only the
fields that matter, and "flag" means a stat with range `0..1`.

Two rules from the [step order](scenario-format.md#step-order-normative)
explain most of the pitfalls:

- `per_step_effects` (step 5) runs after the action and **before** the events
  (step 7).
- Events run in declaration order, and each one sees the effects of the
  events before it.

## Contents

1. [Cycle](#cycle)
2. [Forced choice](#forced-choice)
3. [Narrative ending](#narrative-ending)
4. [Countdown](#countdown)
5. [Chance after an action](#chance-after-an-action)
6. [Replaceable possession](#replaceable-possession)
7. [Hidden stats and the observation vector](#hidden-stats-and-the-observation-vector)
8. [`tabboz balance` and pattern bookkeeping](#tabboz-balance-and-pattern-bookkeeping)

## Cycle

Time slots, weekdays, seasons. A counter stat is advanced by
`per_step_effects` and reset by a `probability: 1` event.

```json
"stats": [
  { "id": "slot", "label": "Time of day", "min": 0, "max": 3, "initial": 0 }
],
"per_step_effects": { "slot": 1 },
"events": [
  {
    "id": "new_day",
    "label": "A new day",
    "probability": 1,
    "conditions": [ { "stat": "slot", "op": ">=", "value": 3 } ],
    "effects": { "slot": -3 }
  }
]
```

The player sees slots 0, 1, 2, 0, … Use conditions on `slot` to make actions
and events depend on the time of day.

**Pitfalls**

- For `N` slots, use `max: N`, reset on `>= N`, and use a delta of `-N`. The
  value `N` exists only between `per_step_effects` and the reset, so the
  player never sees it. With `max: N - 1` (reset on `>= N - 1`) the last
  slot is the one that is never shown.
- Events declared before the reset see `slot == N`, and events declared after
  it see `0`. Declare the reset first unless an event really needs to see the
  wrap.
- `play` prints every fired event, so the reset appears as `* A new day`.
  Give it a narrative label.

## Forced choice

An encounter that has to be answered before anything else. An event sets a
hidden `pending` stat. Every normal action requires `pending == 0`, and only
the answers to the encounter are legal. Each answer clears the stat.

```json
"stats": [
  { "id": "pending", "label": "Pending encounter", "min": 0, "max": 2, "initial": 0,
    "observable": false }
],
"actions": [
  { "id": "work", "label": "Work",
    "requires": [ { "stat": "pending", "op": "==", "value": 0 } ],
    "effects": { "cash": 3, "health": -1 } },
  { "id": "tip_musician", "label": "Tip the musician",
    "requires": [ { "stat": "pending", "op": "==", "value": 1 },
                  { "stat": "cash", "op": ">=", "value": 1 } ],
    "effects": { "cash": -1, "health": 1, "pending": -1 } },
  { "id": "walk_past", "label": "Walk past",
    "requires": [ { "stat": "pending", "op": "==", "value": 1 } ],
    "effects": { "pending": -1 } }
],
"events": [
  { "id": "musician", "label": "A street musician",
    "text": "A musician plays your favourite song and glances at your pocket.",
    "probability": 1,
    "conditions": [ { "stat": "pending", "op": "==", "value": 0 },
                    { "stat": "slot", "op": "==", "value": 2 } ],
    "effects": { "pending": 1 } }
]
```

The fixture's `musician` also has the end-step guards described under
[Narrative ending](#narrative-ending).

**Several encounters.** Use one `pending` stat holding the encounter number
(`max` = the number of encounters). Encounter `k` sets it to `k` and is
guarded by `pending == 0`, and its answers require `pending == k` and subtract
`k`. A normal action then needs only one condition. The fixture's second
encounter (`neighbour`, `lend_bike`, `keep_bike`) uses `pending == 2`.

**Pitfalls**

- Keep one answer always legal. If every answer is gated (for example, all
  of them cost cash), the game can end as a dead-end failure
  ([termination](scenario-format.md#termination), rule 3).
- Guard each encounter with `pending == 0`, or a second encounter can overwrite
  the first one's number before it is answered.
- Hidden or observable? A hidden `pending` keeps the menu clean in `play`, and
  the action mask already tells an RL agent which actions are legal. Make it
  observable only when the agent must plan around it. See
  [Hidden stats](#hidden-stats-and-the-observation-vector).

## Narrative ending

A text shown just before the end screen. Add a `probability: 1` event with the
same condition as a `failure` or `victory` entry, and declare it last.

```json
"events": [
  { "id": "collapse", "label": "Collapse",
    "text": "Your legs give way and you sleep for a week.",
    "probability": 1,
    "conditions": [ { "stat": "health", "op": "==", "value": 0 } ],
    "effects": { "health": 0 } },
  { "id": "savings_goal", "label": "Savings goal",
    "text": "Your jar is full: you can finally pay the rent.",
    "probability": 1,
    "conditions": [ { "stat": "cash", "op": ">=", "value": 20 },
                    { "stat": "health", "op": ">=", "value": 1 } ],
    "effects": { "health": 0 } }
],
"termination": {
  "failure": [ { "stat": "health", "op": "==", "value": 0 } ],
  "victory": [ { "stat": "cash", "op": ">=", "value": 20 } ]
}
```

**Out of time.** Truncation has no condition to copy, so count the steps in a
hidden stat (`max` = `max_steps`) and fire on the last one:

```json
"stats": [
  { "id": "turns", "label": "Turns", "min": 0, "max": 11, "initial": 0, "observable": false }
],
"per_step_effects": { "turns": 1 },
"events": [
  { "id": "time_up", "label": "Time is up",
    "text": "The month is over and the jar is still not full.",
    "probability": 1,
    "conditions": [ { "stat": "turns", "op": ">=", "value": 11 },
                    { "stat": "health", "op": ">=", "value": 1 },
                    { "stat": "cash", "op": "<=", "value": 19 } ],
    "effects": { "health": 0 } }
]
```

**Pitfalls**

- Events need at least one effect. Use a delta of `0` (`{ "health": 0 }`).
- Declare ending events last. Otherwise an ending text can fire and a later
  event can then undo its condition, so the game goes on after the text.
- Failure wins ties, so guard each victory text with the negation of every
  failure condition (`health >= 1` above), and guard the out-of-time text
  with both.
- Guard other events with text so they don't fire on the ending step: the
  fixture's encounters require `health >= 1`, `cash <= 19`, and
  `turns <= 10`, and its `bike_delivery` passive requires `health >= 1`.
  Otherwise their text prints just before the ending text. An unguarded
  event declared before the ending events can't cancel the ending, but its
  text still shows.

## Countdown

Bans, cooldowns, lost turns. A stat that an action or event raises and
`per_step_effects` lowers, clamped at `min`, gates actions through
`requires`.

```json
"stats": [
  { "id": "ban", "label": "Busking ban", "min": 0, "max": 3, "initial": 0 }
],
"per_step_effects": { "ban": -1 },
"actions": [
  { "id": "busk", "label": "Busk in the square",
    "requires": [ { "stat": "ban", "op": "==", "value": 0 } ],
    "effects": { "cash": 2, "ban": 3 } }
]
```

**Pitfalls**

- A delta set by an **action** blocks for `delta - 1` turns, because
  `per_step_effects` lowers it in the same step: `busk` above blocks for two
  turns. A delta set by an **event** blocks for the full `delta`.
- If the countdown gates every action, the game ends as a dead-end failure.
  Keep one action legal.
- Keep a countdown that the player or agent must plan around observable.

## Chance after an action

An action whose outcome is rolled, such as a lottery ticket or a risky deal.
The action sets a flag, an event rolls on it, and a `probability: 1` event
declared after the roll clears it.

```json
"stats": [
  { "id": "ticket", "label": "Lottery ticket", "min": 0, "max": 1, "initial": 0,
    "observable": false }
],
"actions": [
  { "id": "buy_ticket", "label": "Buy a lottery ticket",
    "requires": [ { "stat": "cash", "op": ">=", "value": 1 } ],
    "effects": { "cash": -1, "ticket": 1 } }
],
"events": [
  { "id": "jackpot", "label": "Jackpot", "text": "Your lottery ticket wins!",
    "probability": 0.5,
    "conditions": [ { "stat": "ticket", "op": "==", "value": 1 } ],
    "effects": { "cash": 6 } },
  { "id": "ticket_discarded", "label": "You throw the ticket away",
    "probability": 1,
    "conditions": [ { "stat": "ticket", "op": "==", "value": 1 } ],
    "effects": { "ticket": -1 } }
]
```

**Silent variant.** The clear event is printed by `play`
(`* You throw the ticket away`). To avoid it, give the flag `max: 2`, have the
action add `2`, and have `per_step_effects` subtract `1`. The flag is `1`
while events roll and drops back to `0` on the next step, with no clear event.
Repeating the action works too: `1 + 2` clamps to `2`, then drops to `1`
again.

**Pitfalls**

- Declare the clear event after every event that rolls on the flag.
- `per_step_effects` can't clear a `0..1` flag set by the action, because it
  runs before the events. Use the clear event or the silent variant.
- Each event uses one PRNG draw per step whatever its conditions, so adding
  or removing an event changes every later roll (and every seed's
  trajectory).

## Replaceable possession

A possession that can be lost, sold, or stolen, then bought again. Use a stat
instead of an item, because items can't be lost or sold in version 1.

```json
"stats": [
  { "id": "bike", "label": "Bike", "min": 0, "max": 1, "initial": 0 }
],
"actions": [
  { "id": "buy_bike", "label": "Buy a bike",
    "requires": [ { "stat": "bike", "op": "==", "value": 0 },
                  { "stat": "cash", "op": ">=", "value": 4 } ],
    "effects": { "cash": -4, "bike": 1 } },
  { "id": "lend_bike", "label": "Lend the bike",
    "requires": [ { "stat": "pending", "op": "==", "value": 2 } ],
    "effects": { "bike": -1, "health": 1, "pending": -2 } }
],
"events": [
  { "id": "bike_delivery", "label": "Bike delivery",
    "text": "You deliver a parcel on the way and earn a coin.",
    "probability": 1,
    "conditions": [ { "stat": "bike", "op": "==", "value": 1 } ],
    "effects": { "cash": 1 } }
]
```

**Pitfalls**

- A stat gets none of an item's checks for free. Add the price to `requires`
  (`cash >= 4`), because only `acquires` checks affordability, and add the
  ownership limit (`bike == 0`) yourself.
- A stat has no `passive_effects`. Use a conditional `probability: 1` event,
  like `bike_delivery` (its end-step guard, `health >= 1`, is left out
  above).
- `play` shows the possession as a stat bar, not in the `Items:` line.

## Hidden stats and the observation vector

`observable: false` hides a stat from the player in `play` and also removes it
from the observation vector
([observation](scenario-format.md#game-state-observation-and-action-mask)).
An RL agent can't see it at all.

- Make **observable** any state the agent must plan around: time slots,
  countdowns, risks that arrive later.
- Leave **hidden** only bookkeeping that the action mask already covers (a
  `pending` encounter whose answers are the only legal actions), or that
  lasts less than one step (a chance flag that is cleared in the same step),
  or that only drives texts (a turn counter for the out-of-time ending).

## `tabboz balance` and pattern bookkeeping

Two `tabboz balance` checks can't hold by construction on pattern
bookkeeping, so the command reports them as N/A (`"result":
"not_applicable"` in `--json`) instead of judging them:

| Check | N/A on | Why |
|-------|--------|-----|
| Events matter but don't dominate | Every event with `probability` `0` or `1` (cycle reset, encounter, clear, ending, passive) | Its rate is fixed: it fires on none or all of the steps where its conditions hold. |
| Stats aren't pinned | Every two-value stat, `max - min == 1` (flags, possessions) | It is always at `min` or `max`. |

The fixture shows both: its `probability: 1` events and its `bike` and
`ticket` stats are N/A. Everything else is judged as usual. `jackpot`
(probability `0.5`) fails, and that is a real tuning question. A wider
bookkeeping stat such as `pending` (`0..2`) is judged too; if it fails,
list it as a deviation in the scenario's validation report.
