# Game record format

A **game record** is a played game saved as JSON: enough to replay it on the
same scenario and check that the replay reaches the same state. `tabboz play
--record` writes one; `tabboz replay` and `tabboz balance --witness` read it.
The format is implemented once, by `GameRecord` in `tabboz-core`
(`crates/tabboz-core/src/record.rs`), so every adapter reads and writes the
same files.

## Fields

A record is a JSON object with these fields and no others:

| Field         | Type               | Required | Meaning |
|---------------|--------------------|----------|---------|
| `format`      | integer            | yes      | Version of this layout. Always `1`. |
| `scenario`    | string             | yes      | `id` of the scenario the game was played on. |
| `seed`        | string             | yes      | Seed the episode was reset with, as a decimal string of an unsigned 64-bit integer (`"0"` to `"18446744073709551615"`). |
| `actions`     | array of strings   | yes      | Ids of the actions taken, in order. |
| `final_state` | object or `null`   | no       | The game state after the last action, as saved by the engine. `null` or absent means it was not recorded. |

The seed is a string, as in the golden files, so that seeds above 2^53 − 1
survive JSON readers that turn numbers into doubles (JavaScript, for one).
Readers accept what Rust's `u64` parser accepts, including a leading `+` and
leading zeros; writers always emit the plain form (`"7"`).

Writers emit `final_state` when they have one and leave it out otherwise.
The CLI writes the object with its keys sorted and two-space indentation.

```json
{
  "actions": [
    "rest",
    "work"
  ],
  "final_state": { "...": "saved GameState" },
  "format": 1,
  "scenario": "tabboz_1997",
  "seed": "42"
}
```

## Reading a record

A reader rejects a record, with a message that starts with the JSON path of
the offending field, when:

- it is not a JSON object (`expected a JSON object at the top level`);
- it has a field not listed above (`comment: unknown field`);
- a required field is missing (`missing field "actions"`);
- `format` is not `1` (`format: unsupported record format 2`);
- `seed` is not a decimal string of a `u64`
  (`seed: expected a decimal string of an unsigned 64-bit integer`);
- a field has the wrong type (`actions[1]: expected an action id`);
- `final_state` is not a well-formed game state (`final_state: ...`).

Checked against a scenario, a record is also rejected when `scenario` is not
the scenario's id (`recorded for scenario "other", not "tabboz_1997"`) or an
action id is not defined by the scenario (`actions[3]: unknown action "x"`).
Action ids map to indices through the order of the scenario's `actions`.
These two checks run only on a record that passed every check of the list
above, so a record with several problems reports its first structural one
(for example a bad `seed` before a wrong `scenario`).

Replaying is the adapter's job: it resets the engine with the seed, takes
each action in turn (an action that is not legal at that point rejects the
record, e.g. `actions[0]: action 2 ("party") is not legal in the current
state`), and compares the reached state with `final_state` when there is one.

## Records in the web game

`WasmEngine` (`crates/tabboz-wasm`) keeps the seed and the actions taken
since the last `reset` (a new engine starts as after `reset("0")`, with
seed `0`). `record()` returns the current game as a record, with
the current state as `final_state`; `loadRecord(record)` replays one with the
checks above and restores the game together with its history, so `record()`
afterwards returns an equal record. On error, `loadRecord` throws an
`argument` error when the string is not a record and a `state` error when the
record does not fit the scenario or does not replay, and leaves the current
game unchanged.

A saved game from `saveState()` holds only the state, not the history: after
`loadState`, `record()` throws a `state` error until the next `reset` or
`loadRecord`. The web game therefore stores records, not saved states, for
games it must be able to export.

The web game keeps the running game in `localStorage` as its record, under
the key `open-tabboz:game:<scenario id>` (`web/src/storage.ts`): stored after
every step, deleted when a new game of that scenario starts, and offered for
resuming on the next visit. Resuming goes through `loadRecord`, so a stored
record that no longer replays (for example after a rebalance) is deleted
with the engine's message. A save that fails (a full storage) deletes the
older record rather than leave a stale step to resume. Without usable
storage the game runs unsaved. A finished game stays stored, so it can still
be exported after a reload. A resumed game shows its state, not the log of
its earlier steps.

The game screen's *Download record* button exports the game on screen,
running or finished: it saves the string `record()` returns, unchanged, as
`<scenario id>-<seed>.json` (`web/src/download.ts`), the same document
`tabboz play --record` writes.

## Records and golden trajectories

Golden trajectories (`tests/golden/`) serve another purpose: they fix the
engine's behavior across adapters, store a scenario path and action indices,
and list every intermediate state. A record is what a player or a tool saves.
