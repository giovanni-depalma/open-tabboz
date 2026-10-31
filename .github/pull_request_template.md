## Summary

<!-- What does this PR change and why? -->

Closes #

## Type of change

- [ ] feat
- [ ] fix
- [ ] docs
- [ ] test
- [ ] refactor
- [ ] chore / ci

## Checklist

- [ ] Quality gates (AGENTS.md §6) pass for every area touched (Rust / Python / Web)
- [ ] `tabboz-core` stays pure: only `serde`/`serde_json`, no I/O, no scenario identifiers or balance constants
- [ ] Adapters (CLI, WASM, PyO3, Python env, web) contain no game rules
- [ ] Golden trajectories unchanged, or regenerated on purpose and explained below
- [ ] New behavior is covered by tests
- [ ] Public items are documented (rustdoc / Google-style docstrings)
- [ ] Code, comments, and docs are in English

## Scenario validation report

<!-- Required if any file in scenarios/ changed. Paste the report from the scenario-validator skill. Otherwise write "N/A". -->
