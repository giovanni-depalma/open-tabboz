# Golden files

Files in this directory are **cross-adapter contracts**: every
implementation (the Rust core natively and on `wasm32-unknown-unknown`, the
WASM bindings, and the Python package) must reproduce them exactly. Change
them only on purpose, in a dedicated commit that explains why the expected
values changed (`AGENTS.md` §6).

## `prng_vectors.json`

Test vectors for the project PRNG (PCG32), specified in the
[Randomness](../../docs/scenario-format.md#randomness) section of the
format spec. Every case starts from a fresh generator seeded with
`seed` on the default stream (`stream`, `54`).

| Key          | Content |
|--------------|---------|
| `algorithm`  | Always `"pcg32"`. |
| `stream`     | Stream selector used to seed every case. |
| `sequences`  | `seed` and the first raw 32-bit `outputs` (draws). |
| `thresholds` | `probability` and its integer `threshold`, `floor(p * 2^32)`. |
| `rolls`      | `seed`, `probability`, and the `results` of consecutive rolls (one draw each). |
| `bounded`    | `seed`, `bound`, and consecutive unbiased `outputs` in `0..bound`. |
| `deals`      | `seed`, `weights`, `size`, and consecutive feed `deals` from one generator (see below). |
| `mappings`   | `bound`, `weights`, and `picks`: proportional choices for fixed draws (see below). |
| `picks`      | `seed`, `probability`, `weights`, and the `results` of consecutive rolls that also choose an entry (see below). |

Each `deals` case follows [Dealing](../../docs/scenario-format.md#dealing)
(format v2) over fixed weights, so the state doesn't matter:

- `weights` is the clamped weight of every card in declaration order,
  run-length encoded as `[weight, count]` pairs (one case has 32770 cards);
  weight `0` marks an ineligible card;
- `size` is the number of feed slots;
- each entry of `deals` is one deal, taken from the same generator right
  after the previous one: `slots` holds the dealt card indices **in draw
  order, before sorting**, then `null` for each empty slot, and `draws` is
  the number of raw 32-bit draws consumed (an empty slot consumes none, and
  a rejected bounded draw counts).

The `mappings` and `picks` cases follow
[Proportional choice](../../docs/scenario-format.md#proportional-choice)
(format v3), which chooses an outcome or a deck member by weight. Their
`weights` use the same run-length encoding as `deals`, and an entry of
weight `0` is never chosen.

- A `mappings` case needs no generator. Each entry of `picks` has a `draw`
  below `bound`, the value `r = floor(draw * total / bound)`, and the
  `index` of the chosen entry; `r` and `index` are `null` when every weight
  is `0`. The cases cover the boundaries between entries, a bound that is a
  threshold and not a multiple of the total, a bound below the total, the
  bound `1`, and the two size limits (256 outcomes and 65536 deck members
  of weight `65535`), where the product needs all 64 bits.
- A `picks` case takes one draw per entry of `results` from one generator.
  The draw is rolled against the threshold of `probability`; the result is
  `null` when the roll fails, and otherwise the index chosen from the same
  draw with the threshold as `bound`. Probability `1` gives the bound
  `2^32` of action outcomes. Every case has a positive total weight, so
  `null` always means a failed roll.

Seeds are **decimal strings**, because a `u64` doesn't fit in a JavaScript
number; every other number is exact as a double.

Checked by:

- `crates/tabboz-core/tests/prng_vectors.rs` (native core);
- `crates/tabboz-wasm/tests/prng_vectors.rs` (the same checks on
  `wasm32-unknown-unknown`, in Node, in the CI `wasm` job);
- `tests/test_prng_vectors.py`, an independent pure-Python reference that
  also regenerates the file (`python tests/test_prng_vectors.py --write`).

All the sets, `mappings` and `picks` included, are checked by all three.

The reference demo output for seed `42`, stream `54` is also asserted
directly in the Rust and Python tests, so the vectors are anchored to the
published algorithm and not only to this project's implementation.

## Trajectory files

Every other `*.json` file in this directory is a **golden trajectory**: one
episode of a scenario (usually a fixture), replayed step by step. The
fixture scenarios live in [`scenarios/`](scenarios/). They are test data,
not game content, so they are not in the top-level `scenarios/` directory.
They are validated like every other scenario (`tabboz validate`: JSON
Schema, core loader, and `id` equal to the file stem), but they are not
balanced. Fixture ids start with `golden_`, so their files are named
`golden_<name>.json`. Several golden files may share one fixture.

A golden file may also replay a shipped scenario from the top-level
`scenarios/` directory (`scenario_path` `../../scenarios/<id>.json`), as
`tabboz_1997_study_failure.json` does. It pins the real game content across
adapters, so any change to that scenario (a rebalance included) means
regenerating the file in a dedicated commit.

| Key             | Content |
|-----------------|---------|
| `format`        | Always `1`. Readers reject any other value. |
| `scenario_path` | The scenario to load, relative to this directory. |
| `seed`          | The `reset` seed, as a decimal string. |
| `actions`       | The action indices passed to `step`, in order. |
| `initial`       | `state` (the serialized `GameState` after `reset`) and `action_mask`. |
| `expected`      | One entry per action: the serialized `StepResult` (`observation`, `acquired`, `changes`, `events`, `reward`, `terminated`, `truncated`, `outcome`, and, when the scenario declares statuses, `applied`, `cleared`, and `expired`, and, when it declares outcomes, `action_outcome` and `event_outcomes`) plus the new `state` and `action_mask`. |

The first four keys are the **inputs**, written by hand. `initial` and
`expected` are **generated** from the engine. Every recorded value must be
reproduced exactly; that includes `reward`, which is compared without any
tolerance. The `state` includes the PRNG state (`rng`), so a difference in
the number of draws is caught even on steps where no event fires.

Checked by `crates/tabboz-core/tests/golden.rs`, which does the following:

- replays every file (`golden_trajectories_replay`) and reports the first
  difference, for example
  `market_victory.json: step 11 (action 0): reward: expected 6.75, got 1.75`;
- checks that the list of embedded files matches this directory
  (`golden_list_matches_directory`);
- checks that the set as a whole covers fired events, clamping, prices,
  passive effects scaled by an owned count above one, victory, failure, a
  dead end, truncation, and (format v2) status passives and applied,
  cleared, and expired statuses, including a status applied and cleared in
  the same step, action deltas scaled by one and by two active statuses,
  and an event fired while an active status scaled its probability, and
  (format v2) a feed with an empty slot, a free reaction masked out
  because its card is not in the feed, and a feed dealt on a step that
  ends the episode (`golden_set_covers_engine_features`), and (format v3)
  an owned count lowered by item effects, a cooldown value set by a fired
  event, a cooldown value ticked down, an applied action outcome, an action
  with outcomes whose weights were all `0`, an action-outcome delta scaled
  by an active status, an applied event outcome, and an event outcome
  chosen while an active status scaled the event, a fired deck event (also a `once` one, one with a cooldown, and one with
  weight modifiers), a step where no deck event fired although decks are
  declared, and a deck event that chose an outcome (`golden_set_covers_version_3_features`);
- replays every trajectory of a version 1 fixture again with the fixture
  relabeled `"2"`, and every trajectory of a version 1 or 2 fixture with
  the fixture relabeled `"3"`, which must not change anything
  (`golden_trajectories_replay_relabeled_as_version_2` and
  `golden_trajectories_replay_relabeled_as_version_3`).

`memory_item_effects.json` replays the version 3 fixture
`golden_memory.json`. Its states have a `cooldowns` field (one value per
event with `once` or `cooldown`). The tow truck takes the scooter right
after the scooter's passive (step 1) and again later (step 12); an action
sells an item with `item_effects`. Event memory blocks successful rolls:
`drizzle` (`cooldown: 1`) in steps 3 and 5, and the `once` event
`jackpot` after it fired in step 6. Item effects are clamped at
`max_owned` and at `0`.

`outcomes_mixed.json` replays the version 3 fixture `golden_outcomes.json`,
whose actions and events declare `outcomes`. Its steps have
`event_outcomes` and, when an outcome was applied for the action,
`action_outcome`. Since some action declares outcomes, every step takes one
more draw at step 4, whatever the action. `bet` is scaled by `lucky`
together with its outcome (in the fourth step), and one of its outcomes
applies `lucky` itself (in the tenth step); `pray` lowers `mood` before its
weights are computed, which brings them all to `0`; `windfall` chooses its
outcomes from its own roll, including while `lucky` doubles its
probability, and its outcome is never scaled.

`decks_mixed.json` replays the version 3 fixture `golden_decks.json`, whose
three decks take two draws each per step after the independent event
`gull`. `street` has a `once` member (`windfall`, dealt in step 8 and never
again), a member on a cooldown (`busker`, in steps 3 and 13) and a member
whose weight a status raises (`fine` while `alert` is active), with
outcomes chosen from the deck's second draw. `festival` does not deal until
`mood` reaches 2 (steps 0 to 2), although it still takes its two draws.
`harbor` deals with no candidate while `cash` is below 30, so it fires
nothing, and its draws are still taken.

`statuses_mixed.json` replays the version 2 fixture `golden_statuses.json`.
Its scenario declares statuses, so its states have a `statuses` field and
its steps have `applied`, `cleared`, and `expired`; the version 1
trajectories have none of them.

`scaling_stacked.json` replays the version 2 fixture `golden_scaling.json`,
whose statuses scale tagged actions (with `applies_to` and two statuses
stacked in declaration order) and event thresholds (including the cap at
probability `1`).

`feed_dealing.json` replays the version 2 fixture `golden_feed.json`,
whose feed is dealt at reset and after every step. Its states have a `feed`
field and its observations end with the feed slots. Card weights depend on
stats (conditions and modifiers, one of them clamped above `65535`) and on a
status, so the trajectory pins that the deal comes after the status tick.
Some deals leave a slot empty, the static `rest` action is mixed with the
reactions, and the event draws come before the deal's draws.

The replay code is in `crates/tabboz-core/tests/support/golden.rs`. It
embeds the files with `include_str!` and does no I/O, so other test targets
can include it with `#[path]`.

### Adding or regenerating a trajectory

1. To add a trajectory, write a file that contains only the input keys,
   then add it to the `GOLDEN` list in `support/golden.rs`.
2. Regenerate `initial` and `expected`:

   ```bash
   TABBOZ_BLESS=1 cargo test -p tabboz-core --test golden -- --ignored bless
   ```

   Without `TABBOZ_BLESS=1` the command fails instead of writing anything.
   A plain `cargo test` never writes files.
3. Check the new values by hand against *Step order* in
   [`docs/scenario-format.md`](../../docs/scenario-format.md).
4. Commit the regenerated files in a dedicated commit. Its message must
   explain why the trajectories changed.
