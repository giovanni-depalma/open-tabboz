# 0006. Scenario format v5: presentation images and a layered portrait

- **Status:** Accepted; its art-style sentence is superseded by [0007](0007-art-style-per-scenario.md)
- **Date:** 2026-12-20
- **Issue:** #257 (for #254)

## Context

Players of the game that inspired this project remember its pictures as
much as its texts: the scooter, the jacket, the shoes, and the portrait of
the character that changed as they bought things. The scenario format has
no way to attach an image to anything, so the web game is text only.

An image only changes how a state is presented, like the stat value labels
and the headline flag of [ADR-0005](0005-format-v4-presentation-fields.md).
It still changes the set of accepted documents, because the loader and the
JSON Schema reject unknown fields, so `docs/scenario-format.md` (*Overview
and versioning*) requires a new `schema_version`.

Three constraints shape the design:

- **The core does no I/O** ([ADR-0001](0001-rust-core-wasm-pyo3.md),
  `AGENTS.md` §2). It cannot open an image or check that one exists.
- **Adapters contain no game rules.** A portrait composed from what the
  player owns must not make the web game decide anything the scenario does
  not say: which pictures are drawn, and in which order, comes from the
  format.
- **All content is original** (`AGENTS.md` §1). Nothing from the 1997 game
  may be used, traced, or adapted.

## Decision

We will define **scenario format version 5** and retire version 4 in the
same change, the way ADR-0005 retired version 3.

- The version moves first, on its own (#257): the loader accepts only
  `"5"`, versions `"1"` to `"4"` get the retired-version error telling the
  author to relabel the document `"5"`, the schema's `schema_version`
  becomes `const: "5"`, and every shipped document is relabeled. Until the
  fields land, versions 4 and 5 differ only in the label.
- Version 5 then adds only **presentation-only** optional fields (#254). No
  such field changes a rule, a condition, an effect, a PRNG draw, the
  observation, the action mask, the reward, the saved state, or a
  trajectory. The core validates them and passes them through.
- **Image.** An optional `image` object with a required `src`, a required
  non-empty `alt` in the scenario `locale`, and an optional `layer`.
  Items, actions, events, weighted outcomes, cards, and statuses may carry
  one, and so may the scenario itself, as its cover. Termination and value
  labels may not: an ending is shown through the event that brings it
  about.
- **Where images live.** `src` is a path relative to a directory named
  after the scenario `id`, next to the scenario file
  (`scenarios/small_town_1997/rondine_50.svg` for
  `scenarios/small_town_1997.json`). The core only checks its shape:
  relative, no `..` segment, no URL scheme, only the characters
  `[a-z0-9_./-]`, and one of the extensions `.svg`, `.png`, or `.webp`.
  `tabboz validate`, which may read files, checks that each one exists
  (#258).
- **Layered portrait.** An optional top-level `portrait` declares a `base`
  image and an ordered list of `layers`. Only item and status images may
  name a layer, and it must be one the portrait declares. The draw order is
  normative, so an adapter decides nothing: the base first, then each layer
  in declared order; within a layer, the images of owned items before those
  of active statuses, each in declaration order.
- **Licensing.** Images are original work, contributed under the
  repository's license (GNU AGPL-3.0-only), like every other file. Their
  provenance must be clear: generated images whose licensing is uncertain
  are not accepted. The preferred art is deliberately crude and hand-made:
  hand-written or hand-edited SVG (small and diffable) or small pixel art.
  AI-generated raster images are not used.
- Every version 4 document is a valid version 5 document once relabeled
  `"5"`, and it plays identically.

## Consequences

Positive:

- Scenarios can carry the pictures that made the original genre funny,
  without any change to the simulation, the RL interface, or the golden
  trajectories.
- Text adapters keep working: they ignore the images or show their `alt`
  text, which is required, so screen-reader players get the joke too.
- The project still maintains a single format version.

Negative:

- Every version 4 file outside the repository stops loading until it is
  relabeled; the loader's message says exactly what to change.
- About 60 shipped documents and test files change, each only in its
  version line.
- Images add weight to the web bundle; the scenario that uses them sets a
  size budget (#256).
- The core cannot tell that a referenced file is missing; only
  `tabboz validate` can, so a scenario loaded without it may point at
  nothing. Adapters must tolerate a missing image.

## Alternatives

- **Add the fields to version 4.** No relabeling, but `"4"` would accept
  documents it rejected before, which breaks "a version is a fixed
  contract" (ADR-0005). Rejected.
- **Images outside the scenario,** in a side file mapping ids to pictures.
  No format change, but nothing would validate that the ids exist, and the
  portrait's draw order would have to live in an adapter. Rejected.
- **Absolute URLs or embedded data.** URLs would make the game depend on the
  network and break the "same files, same game" property; base64 data would
  bloat the JSON and make diffs unreadable. Rejected.
- **Leave the portrait to a later version.** A smaller first step, but a
  second bump only for it, and until then the web game would have to invent
  a composition rule. Rejected.
