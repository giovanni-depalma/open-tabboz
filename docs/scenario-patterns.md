# Scenario design patterns

The [scenario format](scenario-format.md) has no built-in time slots,
dialogs, or ending texts. It doesn't need them: each one is a combination of
stats, `requires`, `per_step_effects`, and events, with no engine change.
Tags, statuses, and a card feed make feeds, timed modifiers, and perks
direct to write. Outcomes, decks, event memory, and item effects cover
random results, rare surprises, one-off events, cooldowns, and possessions
that come and go. This guide gives each pattern a minimal JSON example and
lists its pitfalls. The [core patterns](#cycle), which use only stats,
items, actions, and independent events, come first; the
[feed and status patterns](#feed-and-status-patterns) and the
[outcome, deck, and memory patterns](#outcome-deck-and-memory-patterns)
follow. Every snippet belongs to a document with
`"schema_version": "4"`.

Every core snippet comes from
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

[Feed and status patterns](#feed-and-status-patterns):

11. [Status timing](#status-timing)
12. [Algorithmic feed](#algorithmic-feed)
13. [Free reactions and constrained turns](#free-reactions-and-constrained-turns)
14. [Trend of the day](#trend-of-the-day)
15. [Shadowban](#shadowban)
16. [Passive perk](#passive-perk)
17. [Core patterns with statuses](#core-patterns-with-statuses)

[Outcome, deck, and memory patterns](#outcome-deck-and-memory-patterns):

18. [Action with several results](#action-with-several-results)
19. [Surprise deck](#surprise-deck)
20. [Once-only event](#once-only-event)
21. [Cooldown](#cooldown)
22. [Losing or winning an item](#losing-or-winning-an-item)
23. [Core patterns with outcomes, decks, and memory](#core-patterns-with-outcomes-decks-and-memory)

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

A text that tells why the game ended. Add a `probability: 1` event with the
same condition as a `failure` or `victory` entry, and declare it last. The web
game shows the label and text of every event of the final step in its end
screen, so write the text to explain the ending, not only to color it.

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
instead of an item to build it from the core fields alone; with
[item effects](#losing-or-winning-an-item) an item does the same job.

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

Two `tabboz balance` checks (the event-rate one in two forms) can't hold by construction on pattern
bookkeeping, so the command reports them as N/A (`"result":
"not_applicable"` in `--json`) instead of judging them:

| Check | N/A on | Why |
|-------|--------|-----|
| Events matter but don't dominate | Every event with `probability` `0` or `1` (cycle reset, encounter, clear, ending, passive) | Its rate is fixed: it fires on none or all of the steps where its conditions hold. |
| Events matter but don't dominate (decks) | Every deck with `probability` `0` or `1` | Its rate is fixed: it deals on none or all of the steps where it has a candidate. |
| Stats aren't pinned | Every two-value stat, `max - min == 1` (flags, possessions, a `0..1` ending stat) | It is always at `min` or `max`. |

The fixture shows both: its `probability: 1` events and its `bike`,
`ticket`, and `ending` stats are N/A. Everything else is judged as usual.
`jackpot` (probability `0.5`) fails, and so does `ban`, which sits at `0` on
just over 80 % of random steps. Both are real tuning questions. A wider
bookkeeping stat such as `pending` (`0..2`) is judged too; if it fails,
list it as a deviation in the scenario's validation report.

## Feed and status patterns

These patterns use tags, statuses, and the feed
([ADR-0003](adr/0003-format-v2-feed-statuses-tags.md)). Every snippet comes from
[`crates/tabboz-cli/tests/fixtures/patterns_feed_status_fixture.json`](../crates/tabboz-cli/tests/fixtures/patterns_feed_status_fixture.json),
a small game on a two-day week (three slots a day) with a two-slot feed. The
tests in
[`crates/tabboz-cli/tests/patterns_feed_status.rs`](../crates/tabboz-cli/tests/patterns_feed_status.rs)
play it through `tabboz play` and check each pattern. The fixture also uses
the core [cycle](#cycle) (`slot`, reset by `new_day`) and the silent
variant of [chance after an action](#chance-after-an-action) (`parked`).

## Status timing

Every status change takes effect **from the next step**
([activation timing](scenario-format.md#activation-timing)). The engine
records the active statuses at the start of the step, and only those scale
actions and events or run their `per_step_effects` during the step. So a
status with `duration: n` applied during step `k`, by an action or by an
event, acts on steps `k + 1` to `k + n`. A status cleared during step `k`
still acts until the end of step `k`.

To get an **immediate** effect, put it in the source's own `effects`, which
apply in the same step. The fixture's countermeasure to the
[shadowban](#shadowban) does both: its `effects` reset the followers at once,
and its `clear_statuses` lifts the ban from the next step.

```json
{ "id": "buy_fake_account", "label": "Buy a fake account",
  "requires": [ { "status": "shadowban", "op": ">=", "value": 1 },
                { "stat": "cash", "op": ">=", "value": 5 } ],
  "effects": { "cash": -5, "followers": -50 },
  "clear_statuses": ["shadowban"] }
```

**Pitfalls**

- Conditions are **not** delayed: a `status` condition reads the current
  value, including the changes made earlier in the same step. An event
  declared after the one that applies a status already sees it.
- A status applied on the last step of an episode never acts. That is
  harmless, but a reward that counts on it never comes.
- `play` shows a timed status with the steps it has left
  (`Shadowban (3 steps left)`), counted from the step on screen.

## Algorithmic feed

"The algorithm profiles you." The player's reactions raise a hidden
**profile** stat, and `weight_modifiers` read it: polarizing cards get more
likely, calm ones disappear, and the bubble narrows.

```json
"stats": [
  { "id": "anger", "label": "Anger profile", "min": 0, "max": 3, "initial": 0, "observable": false }
],
"feed": { "size": 2 },
"cards": [
  { "id": "weather", "label": "Weather forecast", "weight": 2,
    "weight_modifiers": [
      { "conditions": [ { "stat": "anger", "op": ">=", "value": 2 } ], "add": -1 } ] },
  { "id": "cricket_flour", "label": "Cricket-flour crackers", "weight": 1,
    "weight_modifiers": [
      { "conditions": [ { "stat": "anger", "op": ">=", "value": 1 } ], "add": 4 } ] },
  { "id": "recipe", "label": "Grandma's recipe", "weight": 2,
    "weight_modifiers": [
      { "conditions": [ { "stat": "anger", "op": ">=", "value": 1 } ], "add": -2 } ] }
],
"actions": [
  { "id": "rage_comment", "label": "Rage comment", "card": "cricket_flour",
    "tags": ["online", "outrage"],
    "requires": [ { "stat": "energy", "op": ">=", "value": 1 } ],
    "effects": { "followers": 3, "energy": -1, "anger": 1 } },
  { "id": "watch_talk_show", "label": "Watch a talk show",
    "requires": [ { "stat": "energy", "op": ">=", "value": 1 } ],
    "effects": { "energy": -1, "anger": 1 } }
]
```

With a calm profile all three cards compete for the two slots. From
`anger >= 1` the recipe weighs `0` and is no longer eligible, so the feed is
always the weather and the crackers. A static action (`watch_talk_show`) can
drive the profile too.

**Pitfalls**

- Unlike statuses, the feed reacts **at once**: the deal runs at the end of
  every step (step 8a), after the action and the events, so a reaction that
  raises the profile already changes the next feed.
- A card is eligible only while its weight is `> 0`. A negative `add` that
  brings a card to `0` removes it from the deal; that is how the bubble
  narrows. The weight is summed exactly and clamped to `0..=65535` only at
  the end, so negative modifiers below `0` still offset any positive
  modifier that holds at the same time (`2 - 5 + 4 = 1` is eligible).
- When no more cards are eligible than there are slots, the deal is forced:
  every eligible card is dealt, in declaration order, whatever the seed. The
  fixture's tests rely on it.
- If nothing lowers the profile, the narrowing is permanent. In the fixture
  that is the point; give the player a way back if it isn't.
- The profile can stay hidden from an RL agent and the player: its effect is
  visible in the feed, which is part of the observation. Make it observable
  only if the agent must plan around a threshold that the feed doesn't show.
- The deal draws from the same PRNG as the events, at least one draw per
  dealt card ([bounded integers](scenario-format.md#bounded-integers) may
  reject a draw and take another).
  Adding a card, or changing a weight, changes every later roll of a seed.

## Free reactions and constrained turns

Two [loader rules](scenario-format.md#feed-and-cards)
([ADR-0003](adr/0003-format-v2-feed-statuses-tags.md)) make sure the deal alone
never leaves the player without a legal action:

1. Every card has at least one **free reaction**: an action with that `card`,
   no `requires`, and no `acquires`.
2. At least one card is **always eligible**: no `conditions`, and its base
   `weight` plus the sum of its negative `add` values is `>= 1`.

A free reaction is legal whenever its card is in the feed, but it can still
cost something. Design it as "scroll on": the reaction that keeps the game
moving, with a small engagement cost, so it is never the best choice.

```json
{ "id": "scroll_weather", "label": "Scroll on", "card": "weather",
  "effects": { "followers": -1 } },
{ "id": "scroll_cricket", "label": "Scroll on", "card": "cricket_flour",
  "effects": { "followers": -1 } },
{ "id": "like_recipe", "label": "Save the recipe", "card": "recipe",
  "effects": { "energy": 1 } }
```

The fixture gives both "scroll on" reactions the same label, so `play`
lists `1. Scroll on` and `4. Scroll on` with no hint of their card. In a
real scenario, name each one after its card.

In the fixture both `weather` (`2 - 1 = 1`) and `cricket_flour` (`1`, no
negative modifier) are always eligible; `recipe` (`2 - 2 = 0`) is not. The
loader rejects a card without a free reaction
(`cards[1]: no free reaction …`) and a feed without an always-eligible card
(`cards: no card is always eligible`).

A **constrained turn** is a step on which only free reactions are legal.
After six talk shows the fixture's player has no energy left on slot 0, so
the menu offers the two `Scroll on` reactions and nothing else. Nothing
breaks, but the player has no real choice. `tabboz balance` measures it, per
policy, in the *Constrained turns* table, next to the *Card deal rates*
table. For the fixture, `tabboz balance --episodes 1000 --seed 0` reports:

```text
| Policy | Constrained % |
|--------|---------------|
| random | 6.9 (822/12000) |
```

**Pitfalls**

- A high constrained share means the cards' other reactions, or the static
  actions, are too often out of reach. Look at the greedy policies with a
  high share: they show which resource runs out. In the fixture,
  `greedy:watch_talk_show` spends all its energy and is constrained on about
  a quarter of its steps. Lower the cost, or add a recovery that is legal at
  more slots than `rest`.
- A static action with no `requires` is legal on every step, so the share is
  always `0`. That is safe, but such an action tends to dominate (ADR-0003
  rejected it as the dead-end guard). Prefer free reactions with a cost.
- The always-eligible check is static: it ignores which modifier
  `conditions` can hold together. A card with base weight `2` and two
  modifiers at `-1` is not always eligible even if they can never apply at
  once.
- An always-eligible card is in the feed most of the time when the feed is
  small (`weather` is dealt on over 90 % of random steps). Make its free
  reaction cheap, since it is often the only one in reach.
- A forced choice still uses the core [pattern](#forced-choice): a card
  can't force a costly answer, because it always has a free reaction.

## Trend of the day

A modifier that lasts exactly one day. A `probability: 1` event declared
after the [cycle](#cycle) reset applies a timed status whose `duration` is
the number of slots in a day. Which trend fires depends on a weekday stat.

```json
"stats": [
  { "id": "slot", "label": "Time of day", "min": 0, "max": 3, "initial": 0 },
  { "id": "weekday", "label": "Weekday", "min": 0, "max": 2, "initial": 0 }
],
"per_step_effects": { "slot": 1 },
"tags": ["online", "outrage", "drive"],
"statuses": [
  { "id": "boiler_directive", "label": "Trend: boiler directive", "duration": 3,
    "action_scaling": [
      { "tags": ["outrage"], "stats": ["followers"], "percent": 200, "applies_to": "positive" } ] },
  { "id": "train_strike", "label": "Trend: train strike", "duration": 3,
    "action_scaling": [
      { "tags": ["drive"], "stats": ["energy"], "percent": 0, "applies_to": "negative" } ] }
],
"events": [
  { "id": "new_day", "label": "A new day", "probability": 1,
    "conditions": [ { "stat": "slot", "op": ">=", "value": 3 } ],
    "effects": { "slot": -3, "weekday": 1 } },
  { "id": "new_week", "label": "A new week", "probability": 1,
    "conditions": [ { "stat": "weekday", "op": ">=", "value": 2 } ],
    "effects": { "weekday": -2 } },
  { "id": "monday_trend", "label": "Trend of the day",
    "text": "Brussels regulates the colour of boilers. The comments explode.",
    "probability": 1,
    "conditions": [ { "stat": "slot", "op": "==", "value": 0 },
                    { "stat": "weekday", "op": "==", "value": 0 } ],
    "apply_statuses": ["boiler_directive"] },
  { "id": "tuesday_trend", "label": "Trend of the day",
    "text": "Regional train strike: the roads are yours.",
    "probability": 1,
    "conditions": [ { "stat": "slot", "op": "==", "value": 0 },
                    { "stat": "weekday", "op": "==", "value": 1 } ],
    "apply_statuses": ["train_strike"] }
]
```

The reset step applies the trend, which then acts on the three steps of the
new day and expires on the next reset, in the same step where the next trend
is applied. On the boiler directive's day a rage comment brings `+6`
followers instead of `+3`; on the strike's day parking costs no energy.

**Pitfalls**

- `duration` counts steps, not days: use the number of slots.
- `slot == 0` holds during the events only on the reset step, because
  `per_step_effects` has already advanced the slot. Declare the trend events
  after `new_day` (and `new_week`) so they see the new day.
- The first day has no trend: no reset runs before step 1. Start the game
  on a day without a trend, or say so in the scenario description (the
  fixture does the latter).
- An event can have `apply_statuses` and no `effects`: it needs no dummy
  stat delta.
- Tag every action the trend should change, and only those: an entry with
  no `tags` scales every action.
- Keep the weekday observable, so the agent can tell which trend comes next.
  The active trend itself is in the observation as a status value.

## Shadowban

A penalty that mutes one kind of action for a while. Overdoing it applies a
timed status whose `action_scaling` brings the positive deltas of the tagged
actions to `0 %`. A countermeasure clears it at a price.

```json
"stats": [
  { "id": "spam_reports", "label": "Spam reports", "min": 0, "max": 2, "initial": 0 }
],
"statuses": [
  { "id": "shadowban", "label": "Shadowban", "duration": 3,
    "action_scaling": [
      { "tags": ["online"], "stats": ["followers"], "percent": 0, "applies_to": "positive" } ] }
],
"actions": [
  { "id": "spam", "label": "Spam the group chats", "tags": ["online"],
    "requires": [ { "stat": "energy", "op": ">=", "value": 1 } ],
    "effects": { "followers": 2, "energy": -1, "spam_reports": 1 } }
],
"events": [
  { "id": "spam_flagged", "label": "Flagged as spam",
    "text": "Your posts stop reaching anyone.",
    "probability": 1,
    "conditions": [ { "stat": "spam_reports", "op": ">=", "value": 2 } ],
    "effects": { "spam_reports": -2 },
    "apply_statuses": ["shadowban"] }
]
```

The countermeasure is `buy_fake_account`, shown under
[Status timing](#status-timing). Spamming twice applies the ban; the next
spams bring no followers, but still cost energy and still count as
reports.

**Pitfalls**

- The step that triggers the ban still pays in full: the status acts from
  the next step. To punish that step too, put the penalty in the event's
  `effects`.
- Reports made during the ban re-apply it, so a player who keeps spamming
  stays banned: the second spam under the ban refreshes it to three steps.
  If that is not wanted, add `{ "status": "shadowban", "op": "==",
  "value": 0 }` to the flagging event's conditions.
- Only the stats in `stats` are scaled, so the energy cost of `spam` is
  never touched. With `applies_to: "all"` the ban would also cancel
  negative deltas on those stats, such as a follower loss of an online
  action; use `"positive"` to mute only the gains.
- A delta scaled to `0` is not a change, so `play` doesn't list it.
- Action scaling changes only the actions' own `effects`. To mute a gain
  that comes from an event, add a `status` condition to the event, or scale
  its probability to `0 %` with `event_scaling`. A gain from
  `per_step_effects` or an item passive can't be conditioned: move it into
  a conditional `probability: 1` event, or offset it with the status's own
  `per_step_effects`.
- Require the status on the countermeasure (`shadowban >= 1`), or the player
  can pay for nothing.
- Keep the report counter observable, so the agent can see the ban coming.

## Passive perk

A permanent bonus unlocked by a threshold. A `probability: 1` event checks
the threshold and applies a status without `duration`. The status can scale
actions, scale events, or have its own `per_step_effects`; this one makes an
event impossible.

```json
"stats": [
  { "id": "parked", "label": "Parked badly", "min": 0, "max": 2, "initial": 0, "observable": false },
  { "id": "parkings", "label": "Parkings", "min": 0, "max": 2, "initial": 0, "observable": false }
],
"per_step_effects": { "parked": -1 },
"statuses": [
  { "id": "quantum_parker", "label": "Quantum parker",
    "event_scaling": [ { "events": ["parking_fine"], "percent": 0 } ] }
],
"actions": [
  { "id": "park", "label": "Park on the crossing", "tags": ["drive"],
    "requires": [ { "stat": "energy", "op": ">=", "value": 1 } ],
    "effects": { "energy": -1, "parked": 2, "parkings": 1 } }
],
"events": [
  { "id": "parking_fine", "label": "Parking fine", "probability": 1,
    "conditions": [ { "stat": "parked", "op": "==", "value": 1 } ],
    "effects": { "cash": -3 } },
  { "id": "quantum_parker_unlocked", "label": "Perk unlocked: quantum parker",
    "probability": 1,
    "conditions": [ { "stat": "parkings", "op": ">=", "value": 2 },
                    { "status": "quantum_parker", "op": "==", "value": 0 } ],
    "apply_statuses": ["quantum_parker"] }
]
```

The first two parkings are fined; the second one unlocks the perk, and from
then on the fine never fires.

**Pitfalls**

- `event_scaling` multiplies the event's threshold: `percent: 60` makes it
  40 % less likely. The fixture uses `0` so that its test doesn't depend on
  the seed. The scaled event still takes its PRNG draw.
- The unlocking step is not covered: the perk acts from the next step.
- Guard the unlock event with `quantum_parker == 0`. Re-applying a permanent
  status changes nothing, but without the guard the event fires on every
  later step, and `play` prints it and `Statuses applied` each time.
- A permanent status can still be lost: `clear_statuses` sets it back to
  `0`.
- Status `per_step_effects` are never scaled, by this status or any other.

## Core patterns with statuses

Some core patterns get simpler with statuses:

- **Countdown** and **day-counted countdown**: a ban that blocks actions
  becomes a timed status and a `status` condition in `requires`, with no
  stat and no `per_step_effects`. A ban measured in days is a status whose
  `duration` is the number of days times the slots per day; it counts
  steps, so a ban applied mid-day ends mid-day. Keep the stat version when
  the countdown must change by other amounts than one per step, or must end
  on a day boundary.
- **Replaceable possession**: its passive no longer needs a conditional
  `probability: 1` event. Apply a permanent status with `per_step_effects`
  when the possession is bought, and clear it when it is lost. The status
  also shows in `play` and in the observation. Unlike the conditional
  event, which pays in the step of the purchase, the status pays from the
  next step.

Others stay core patterns, because statuses and the feed don't model
them:

- **Forced choice**: a card always has a free reaction, so it can't force
  an answer. Use the hidden `pending` stat.
- **Meters and gauges** that go up and down by different amounts, such as a
  cognitive-dissonance meter: they are stats.
- **Skill-tree flags** that gate actions but scale nothing: a `0..1` stat
  works as well as a permanent status. Prefer the status when the perk also
  scales actions or events.
- **Cycle**, **narrative ending**, and **compound ending** are unchanged.

## Outcome, deck, and memory patterns

These patterns use outcomes, decks, event memory, and item effects
([ADR-0004](adr/0004-format-v3-outcomes-decks-item-effects.md)). Every
snippet comes from
[`crates/tabboz-cli/tests/fixtures/patterns_outcome_deck_fixture.json`](../crates/tabboz-cli/tests/fixtures/patterns_outcome_deck_fixture.json),
ten steps of city life with a scooter, a parking permit, and a deck of street
surprises. As in the core patterns, snippets show only the fields that
matter. The tests in
[`crates/tabboz-cli/tests/patterns_outcome_deck.rs`](../crates/tabboz-cli/tests/patterns_outcome_deck.rs)
play it through `tabboz play` with forty seeds and check each pattern:
what must hold on every trajectory, and that each random result shows up
on at least one.

## Action with several results

An action whose result is rolled: parking on the pavement may be fined, go
unnoticed, or get the scooter towed. The action lists its
[outcomes](scenario-format.md#outcomes); one is chosen by weight each time
it is taken, and `play` prints its `text`. A status rules results out
through `weight_modifiers` with a `status` condition: with a permit, the
fine and the tow drop to weight `0`.

```json
"statuses": [
  { "id": "permit", "label": "Parking permit", "duration": 3 }
],
"actions": [
  { "id": "buy_permit", "label": "Buy a parking permit",
    "requires": [ { "stat": "cash", "op": ">=", "value": 2 } ],
    "effects": { "cash": -2 },
    "apply_statuses": ["permit"] },
  { "id": "park", "label": "Park on the pavement",
    "requires": [ { "item": "scooter", "op": ">=", "value": 1 } ],
    "effects": { "mood": 1 },
    "outcomes": [
      { "weight": 2,
        "weight_modifiers": [
          { "conditions": [ { "status": "permit", "op": ">=", "value": 1 } ], "add": -2 } ],
        "text": "A warden tucks a fine under the seat.",
        "effects": { "cash": -3 } },
      { "weight": 3, "text": "Nobody notices." },
      { "weight": 1,
        "weight_modifiers": [
          { "conditions": [ { "status": "permit", "op": ">=", "value": 1 } ], "add": -1 } ],
        "text": "The tow truck takes the scooter away.",
        "item_effects": { "scooter": -1 } }
    ] }
]
```

Without a permit the three results come out 2 : 3 : 1. With one, every
parking goes unnoticed. An outcome may be just a `weight` and a `text`
(`"Nobody notices."`), or even just a `weight`.

**Pitfalls**

- As soon as one action has `outcomes`, **every step** takes one PRNG draw
  for the action result, whatever the action taken. Adding outcomes to the
  first action shifts every later roll of every seed; adding them to a
  second action shifts nothing more.
- A `status` condition in a weight modifier reads the **current** value of
  the status, not the active set that [scaling](#status-timing) uses. A
  status applied earlier in the same step already changes the weights, and
  one cleared earlier in the step already stops changing them; a status
  that expires in the step's tick still counts until then. The permit
  bought on the second turn protects the parkings of turns 3 to 5, and it
  would also protect an outcome chosen later in the second turn itself.
- The outcome of an action is scaled like the action's own `effects`; the
  outcome of an event never is. `item_effects` are never scaled.
- If a modifier can bring every weight to `0`, nothing is chosen and
  nothing more happens. `tabboz balance` reports that as `none` in its
  outcome table.

## Surprise deck

Many rare, unrelated surprises with one overall rate. The events join a
[deck](scenario-format.md#decks) instead of each having a `probability`:
the deck deals on a share of the steps, and then one member is chosen by
weight, so at most one surprise happens per step.

```json
"decks": [
  { "id": "street", "probability": 0.3 }
],
"events": [
  { "id": "lucky_find", "label": "Lucky find", "deck": "street", "weight": 1,
    "once": true },
  { "id": "street_band", "label": "Street band", "deck": "street", "weight": 2,
    "cooldown": 2 },
  { "id": "pickpocket", "label": "Pickpocket", "deck": "street", "weight": 2,
    "conditions": [ { "item": "phone", "op": ">=", "value": 1 } ] },
  { "id": "gossip", "label": "Gossip", "deck": "street", "weight": 1,
    "outcomes": [
      { "weight": 1, "text": "The baker is getting married." },
      { "weight": 1, "text": "The mayor sold his car." },
      { "weight": 1, "text": "The bridge closes next week." }
    ] }
]
```

A member whose `conditions` fail, or which is on cooldown, is not a
candidate, and the others share its weight. `gossip` has no effect at all:
its outcomes only pick one of three texts, which `play` prints under the
event. `tabboz balance --episodes 1000 --seed 0` reports the deal rate of
the deck under the random policy:

```text
| random | 29.3 % (2926/10000) |
```

That is the `0.3` of the deck, because `gossip` is always a candidate, so
every step counts. The event table reports each member on its own, as the
steps it fired divided by the steps where its conditions held and it was
not on cooldown (or spent, for `once`);
the members' rates add up to the deck's only when they are always
candidates.

**Pitfalls**

- A deck takes two PRNG draws at every step, whether it deals or not.
  Adding a member shifts no roll, but it changes which member a given
  roll picks, so seeded trajectories still change; adding a deck shifts the rolls of every
  later deck and of every later step.
- `event_scaling` can't name a deck event (a loader error). To make a
  member more or less likely under a status, give it a weight modifier with
  a `status` condition (see [action with several results](#action-with-several-results)
  for the current-value timing).
- `probability: 1` makes something happen at every step where the deck's
  `conditions` hold and a member is a candidate. `tabboz balance` reports its rate check as N/A, because the
  rate is fixed.
- A deck event fires after every independent event of the step: it sees
  their effects, and they see its own only from the next step.

## Once-only event

An event that happens at most once in the episode: finding a phone on a
bench. `once: true` replaces the status or flag that an
unlock event would otherwise check against itself.

```json
{ "id": "lucky_find", "label": "Lucky find",
  "text": "Someone left a phone on the bench. Nobody claims it.",
  "deck": "street", "weight": 1, "once": true,
  "item_effects": { "phone": 1 } }
```

**Pitfalls**

- No condition can read whether the event has fired: its
  [cooldown value](scenario-format.md#event-memory) is hidden bookkeeping.
  When a later action or event depends on it, keep a stat or a status
  (here the `phone` item plays that role, until it is stolen).
- `once` and `cooldown` can't both be present, even with `once: false`.
- An independent `once` event still takes its PRNG draw at every step after
  it has fired.

## Cooldown

An event that can't repeat right away: the street band, after playing,
moves to another corner for two steps. With `cooldown: n`, an event that
fires on turn `k` can fire again from turn `k + n + 1`, the same window as
a status of `duration: n` applied on turn `k`.

```json
{ "id": "street_band", "label": "Street band",
  "text": "A brass band plays on the corner.",
  "deck": "street", "weight": 2, "cooldown": 2,
  "effects": { "mood": 1 } }
```

**Pitfalls**

- Cooldown values can't be read by conditions, so nothing can react to
  "the band is away" or show a countdown. Use a status with a `duration`,
  applied by the event, when the player or another rule must see it.
- The cooldown counts steps, not days: a cycle stat isn't consulted.
- On a deck member, a cooldown removes it from the candidates, so the
  other members share its weight: while another member is a candidate, the
  deck's rate doesn't drop, only the mix changes. On an independent event,
  the rate drops.

## Losing or winning an item

An item gained or lost by something other than a purchase: the phone is
found and stolen through events, the scooter is towed by an outcome and
sold through an action. [Item effects](scenario-format.md#item-effects)
change the owned count of an item; `acquires` is still the only way to buy.

```json
"items": [
  { "id": "scooter", "label": "Scooter", "price": { "cash": 6 },
    "passive_effects": { "cash": 1 } },
  { "id": "phone", "label": "Phone" }
],
"actions": [
  { "id": "buy_scooter", "label": "Buy a scooter", "acquires": "scooter" },
  { "id": "sell_scooter", "label": "Sell the scooter",
    "requires": [ { "item": "scooter", "op": ">=", "value": 1 } ],
    "effects": { "cash": 4 },
    "item_effects": { "scooter": -1 } }
],
"events": [
  { "id": "pickpocket", "label": "Pickpocket",
    "text": "Your pocket feels lighter.",
    "deck": "street", "weight": 2,
    "conditions": [ { "item": "phone", "op": ">=", "value": 1 } ],
    "item_effects": { "phone": -1 } }
]
```

`play` lists the changes as `Items gained: Phone x1` and
`Items lost: Scooter x1`.

**Pitfalls**

- An action that sells needs `requires` on the item. Item effects never
  make an action illegal: without the guard, selling a scooter you don't
  own pays and leaves the count at `0`.
- Item effects never charge a price; the sale's payment is a plain
  `effects` delta.
- An item lost in step 4 of the
  [step order](scenario-format.md#step-order-normative) (by the action or
  its outcome) gives **no
  passive** in that step: selling the scooter pays exactly `+4`, not `+5`,
  and a towed scooter pays nothing in the step of the tow. An item lost
  through an event (steps 7 and 7′) has already paid that step's passive.
- Guard an event that takes an item with a condition on it, like
  `pickpocket`, or it fires (and prints) with nothing to take. On a deck
  member the guard also keeps it out of the candidates.

## Core patterns with outcomes, decks, and memory

Outcomes, decks, event memory, and item effects replace these patterns:

- **Chance after an action** → [action with several results](#action-with-several-results).
  No flag stat and no clear event: the results are the action's
  `outcomes`.
- **Replaceable possession** → an item with `item_effects`. It is shown in
  the `Items:` line, gets `max_owned` and `price` checks from `acquires`,
  and its passive needs no conditional event.
- **Status-guarded unlock events**, such as the
  [passive perk](#passive-perk)'s `quantum_parker == 0` guard →
  `once: true`, when nothing else needs to read whether it fired.
- **Many rare independent events** → a [surprise deck](#surprise-deck),
  with one rate to tune and at most one surprise per step.
- **`event_scaling`** on an event that becomes an outcome or a deck
  member → `weight_modifiers` with a `status` condition (mind the
  current-value timing).

These stay as they are:

- **Forced choice**: outcomes and decks are random, and neither asks the
  player anything. Use the hidden `pending` stat.
- **Delayed follow-ups**, such as a fine that arrives a few steps after
  the action: a timer stat with `per_step_effects`, or a timed status. A
  cooldown can't trigger anything when it ends.
- **Meters and counters**, **cycle**, **narrative ending**, and
  **compound ending** are unchanged.
