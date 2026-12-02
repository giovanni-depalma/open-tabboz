# 0005. Scenario format v4: presentation-only fields, and version 3 retired

- **Status:** Accepted
- **Date:** 2026-12-02
- **Issue:** #194 (for #190 and the format part of #193)

## Context

The playtest of `outrage_bubble` (#187) found two things a scenario can't
say today:

- **What a stat value means.** A stat is an integer with a label, so the
  player reads "Giorno della settimana (0 lunedì, 6 domenica): 1" and decodes
  the number. #190 proposes optional `value_labels` on a stat.
- **Which status matters most.** The rank drives the whole game, yet adapters
  can't tell it from a perk or a daily trend, because they are
  content-agnostic. #193 proposes an optional headline flag on a status.

Both fields only change how a state is presented. They are still a change to
the set of accepted documents: the loader and the JSON Schema reject unknown
fields, so a document using them is invalid under version `"3"`.
`docs/scenario-format.md` (*Overview and versioning*) requires a new
`schema_version` for such a change, even an additive one, so that a version
stays a fixed contract.

[ADR-0004](0004-format-v3-outcomes-decks-item-effects.md) (*Converging on
version 3*) set the goal of maintaining a single format version, and the
loader, the schema, and the specification now describe only version 3.

## Decision

We will define **scenario format version 4** and retire version 3 in the
same change, the way versions 1 and 2 were retired.

- Version 4 accepts every version 3 document once relabeled. On top of
  version 3 it adds only **presentation-only** optional fields: stat value
  labels (#190) and headline statuses (#193), each in its own change after
  this one. Until they land, the two versions differ only in the label. No such field changes a rule, a
  condition, an effect, a PRNG draw, the observation, the action mask, the
  reward, the saved state, or a trajectory. Adapters may show them; the core
  validates them and passes them through.
- Every version 3 document is a valid version 4 document once relabeled
  `"4"`, and it plays identically.
- The loader accepts only `"4"`. Versions `"1"`, `"2"`, and `"3"` get the
  retired-version error, which tells the author to change the version to
  `"4"`. The JSON Schema's `schema_version` becomes `const: "4"`.
- Every shipped document (scenarios, schema examples, golden scenarios, and
  test fixtures) is relabeled `"4"`. Golden trajectories don't change: in
  `tests/golden/`, only the `schema_version` lines differ.
- The version changes once. #190 and the format part of #193 add their
  fields to version 4 in their own changes; this one only moves the version.
- Player-facing text stays in the scenario `locale`
  (`docs/scenario-format.md`, *Design decisions* 7). `value_labels` are
  literal text, like every other label, not keys that an adapter would
  translate. A future per-locale `strings` table would cover them along with
  the rest of the text.

## Consequences

Positive:

- Scenario authors can make the state readable without hidden statuses or
  extra events, which would add PRNG draws and balance noise.
- The project still maintains a single format version.
- No trajectory, observation, or RL interface changes.

Negative:

- Every v3 file outside the repository stops loading until it is relabeled.
  The loader's message says exactly what to change.
- About 50 shipped documents and fixtures change, each only in its version
  line.
- A version bump for each later batch of fields. Grouping the presentation
  fields of #190 and #193 under one bump keeps this cost to one change here.

## Alternatives

- **Add the fields to version 3.** No relabeling, but `"3"` would accept
  documents it rejected before, which breaks "a version is a fixed
  contract": a v3 file using the new fields would fail on an older build
  with an unknown-field error instead of an unsupported-version one.
  Rejected.
- **Accept unknown fields in a reserved namespace** (for example `x_*` or a
  free `presentation` object). Fields could then be added without a version,
  but typos would load silently and the core could not validate the values
  (a label for a value outside `[min, max]`). Rejected.
- **Keep accepting `"3"` alongside `"4"`.** No file outside the repository
  breaks, but the loader, the schema, and the specification would again
  describe two versions, which ADR-0004 set out to avoid. Since a relabel is
  enough to migrate, rejected.
- **One version per field** (v4 for #190, v5 for #193). Each change stays
  self-contained, but the shipped documents would be relabeled twice for no
  gain. Rejected.
