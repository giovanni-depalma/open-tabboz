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
4. [Compound ending](#compound-ending)
5. [Countdown](#countdown)
6. [Day-counted countdown](#day-counted-countdown)
7. [Chance after an action](#chance-after-an-action)
8. [Replaceable possession](#replaceable-possession)
9. [Hidden stats and the observation vector](#hidden-stats-and-the-observation-vector)
10. [`tabboz balance` and pattern bookkeeping](#tabboz-balance-and-pattern-bookkeeping)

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
                    { "stat": "cash", "op": "<=", "value": 19 },
                    { "stat": "ending", "op": "==", "value": 0 } ],
    "effects": { "health": 0 } }
]
```

The `ending == 0` guard keeps it silent after a
[compound ending](#compound-ending).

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
- An ending that needs several conditions at once can't be a `termination`
  entry. See [Compound ending](#compound-ending).

## Compound ending

An ending that needs an AND of conditions, such as "broke **and** on foot".
Each `termination` list is an OR of single conditions, so a hidden `ending`
stat carries the AND: a `probability: 1` event declared last checks all the
conditions and sets the stat, and `termination` checks the stat.

```json
"stats": [
  { "id": "ending", "label": "Ending", "min": 0, "max": 1, "initial": 0, "observable": false }
],
"events": [
  { "id": "stranded", "label": "Stranded",
    "text": "No coins and no bike: you walk home and give up the flat.",
    "probability": 1,
    "conditions": [ { "stat": "cash", "op": "==", "value": 0 },
                    { "stat": "bike", "op": "==", "value": 0 },
                    { "stat": "health", "op": ">=", "value": 1 } ],
    "effects": { "ending": 1 } }
],
"termination": {
  "failure": [ { "stat": "health", "op": "==", "value": 0 },
               { "stat": "ending", "op": "==", "value": 1 } ]
}
```

The text and the termination come from the same event, so the text always
precedes the end screen. With no bike but some cash, the game goes on. (Cash
at 0 with the bike still owned can't happen in the fixture, because
`bike_delivery`, declared earlier, pays a coin on every such step.)

**Several endings.** A content scenario can route every ending through one
stat holding a code: `0` while playing, `1` for victory, `2` and up for each
kind of failure. Use `victory: [ending == 1]` and `failure: [ending >= 2]`,
guard each ending event with `ending == 0`, and declare the failure events
before the victory event, so failure wins ties as it does in `termination`.

**Pitfalls**

- Declare the ending event after every event that changes its conditions,
  as with any [narrative ending](#narrative-ending).
- Guard it against the other endings, and guard the other endings against it.
  `stranded` requires `health >= 1`, so `collapse` keeps its text alone, and
  `time_up`, declared after it, requires `ending == 0`.
- Earlier events with text can't be guarded with the negation of an AND,
  because that negation is an OR. In the fixture, buying a ticket with the
  last coin on slot 1 prints the musician's text before `Stranded`. Guard them
  with a single cheap condition where one exists, or accept the extra line.
- The stat lives for less than one step (termination runs right after the
  events), so keep it hidden and give it no reward weight. Reward the ending
  through the victory or failure bonus instead.
- `tabboz balance` reports a `0..1` ending stat as N/A. A wider code stat
  (`0..N`) is judged, is almost always at `0`, and then fails the pinned-stat
  check: list it as a deviation.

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
- To count days instead of steps, see
  [Day-counted countdown](#day-counted-countdown).

## Day-counted countdown

A ban or a rest period measured in days of a [cycle](#cycle). The cycle-reset
event lowers the countdown, instead of `per_step_effects`, so it drops once
per day whatever the number of slots.

```json
"stats": [
  { "id": "tired", "label": "Tired", "min": 0, "max": 2, "initial": 0 }
],
"actions": [
  { "id": "night_shift", "label": "Night shift",
    "requires": [ { "stat": "pending", "op": "==", "value": 0 },
                  { "stat": "tired", "op": "==", "value": 0 } ],
    "effects": { "cash": 4, "tired": 2 } }
],
"events": [
  { "id": "new_day", "label": "A new day", "probability": 1,
    "conditions": [ { "stat": "slot", "op": ">=", "value": 3 } ],
    "effects": { "slot": -3, "tired": -1 } }
]
```

`night_shift` on slot 0 blocks it until the second `* A new day`: the
countdown keeps its value within a day and drops by 1 on each reset.

**Pitfalls**

- It counts day boundaries crossed, not full days. A countdown set on the
  last slot of a day loses a day at once, because the reset runs in the same
  step. The fixture's `play_along`, an answer to the musician on slot 2, adds
  `2` and shows `Tired: 0 -> 1 (+1)`.
- Events see the old value if they're declared before the reset, and the new
  one if they're declared after it. Declare the reset before the events that
  read the countdown.
- The clamp at `min` makes the extra decrement harmless on days without a
  countdown, so one reset event can lower several countdowns.
- Keep it observable, and keep the slot observable too: the agent needs both
  to know when the countdown ends.
- Keep one action legal. `play_along` requires `tired == 0`, so the
  musician's other answers stay ungated.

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
| Stats aren't pinned | Every two-value stat, `max - min == 1` (flags, possessions, a `0..1` ending stat) | It is always at `min` or `max`. |

The fixture shows both: its `probability: 1` events and its `bike`,
`ticket`, and `ending` stats are N/A. Everything else is judged as usual.
`jackpot` (probability `0.5`) fails, and so does `ban`, which sits at `0` on
just over 80 % of random steps. Both are real tuning questions. A wider
bookkeeping stat such as `pending` (`0..2`) is judged too; if it fails,
list it as a deviation in the scenario's validation report.
