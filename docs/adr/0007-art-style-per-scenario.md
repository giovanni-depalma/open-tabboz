# 0007. Art style is chosen per scenario

- **Status:** Accepted
- **Date:** 2026-12-20
- **Issue:** #255, #256, #260

## Context

[ADR-0006](0006-format-v5-presentation-images.md) added presentation
images to the scenario format. Its *Licensing* bullet also set one art style
for every scenario: "deliberately crude and hand-made: hand-written or
hand-edited SVG (small and diffable) or small pixel art".

That style came from a mockup for `small_town_1997`, a scenario set in a
1997 small town, where drawings that look made in a 16-colour paint program
are part of the joke. Other scenarios satirize other worlds. In
`outrage_bubble` the satire is about chain messages and social-network
outrage, and its natural look is the one of "good morning" images, glittery
greetings, word-art headlines, and fake screenshots, not 1997 drawings. One
style for the whole project would make each new scenario borrow a joke that
is not its own.

The scenario format is not involved: an image is a file referenced by `src`,
and the core and the format know nothing about its style.

## Decision

We will let **each scenario choose its own art style**. This supersedes only
the art-style sentence of ADR-0006's *Licensing* bullet; every other
decision of ADR-0006 stands.

- The rules that protect the repository still apply to every scenario:
  images are original work under GNU AGPL-3.0-only, their provenance is
  clear, nothing is taken from the 1997 game or from real brands, and
  AI-generated raster images are not used.
- Each scenario's art direction (style, palette, formats, size budget) is
  written in the issue that adds its art, and the PR that adds the art shows
  it. Hand-made SVG stays the recommended medium, because it is small,
  diffable, and scales, but a scenario may use small raster images when its
  style needs them, within the formats ADR-0006 allows.
- `small_town_1997` keeps the style of its mockup: a 16-colour paint
  palette, aliased edges, and a slight wobble of the line (#256).
- Adapters must not impose a style. The web game shows images as they are,
  with no filter, forced pixelation, or era-specific frame applied to every
  scenario (#255). A per-scenario frame or theme would need its own issue.

## Consequences

Positive:

- Each scenario's pictures can carry its own satire.
- No format, core, or adapter rule changes.

Negative:

- The project has no single visual identity across scenarios; the web
  game's own interface has to stay neutral enough to host them all.
- Reviewers judge an image against its scenario's art direction, so each art
  issue must state one before drawing starts.

## Alternatives

- **Keep one style for every scenario** (ADR-0006 as written). Consistent,
  but it forces a 1997 joke on scenarios set elsewhere. Rejected.
- **A style field in the scenario format.** The engine has nothing to do
  with it, and an adapter could not turn a style name into pictures anyway.
  Rejected.
