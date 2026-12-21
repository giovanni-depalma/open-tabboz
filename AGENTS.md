# AGENTS.md — open-tabboz

Canonical guidelines for every contributor, human or AI agent. Tool-specific
files (`CLAUDE.md`, `.cursor/rules/*.mdc`) only import or summarize this file;
if they ever disagree, **this file wins**.

## 1. What this project is

`open-tabboz` is a data-driven, discrete, turn-based life-simulation text RPG
engine. It ships as:

- a **web game** (the engine compiled to WebAssembly, plus a TypeScript frontend),
- a **command-line tool** for playing, validating, and balancing scenarios,
- a **Python package** exposing a [Gymnasium](https://gymnasium.farama.org/)
  environment for reinforcement learning.

It is inspired by the 1997 Italian cult game *Tabboz Simulator*, but contains
no code, text, or assets from it: all scenario content must be original writing.

License: GNU AGPL-3.0-only (see `LICENSE`). Every contribution is accepted
under this license. Because the web game is served over a network, the web UI
must always link to its corresponding source code (AGPL §13).

## 2. Architecture and hard boundaries

There is **one implementation of the game logic**: the Rust crate
`tabboz-core`. Every other component is a thin adapter around it. The
rationale is recorded in
[ADR-0001](docs/adr/0001-rust-core-wasm-pyo3.md).

```
crates/
├── tabboz-core/   # Pure simulation engine (Rust library)
├── tabboz-cli/    # `tabboz` binary: play, validate, fmt, balance
├── tabboz-wasm/   # wasm-bindgen bindings for the web game
└── tabboz-py/     # PyO3 bindings, built with maturin
python/open_tabboz/
├── _core.pyi      # Type stubs for the native module
└── envs/          # TabbozEnv(gymnasium.Env)
web/               # Preact + Vite frontend (ADR-0002), uses tabboz-wasm only
schemas/
└── scenario.schema.json   # JSON Schema for scenario files
scenarios/         # Content: scenario JSON files (the only place for game data)
tests/golden/      # Reference trajectories shared by all adapters
docs/
├── adr/           # Architecture Decision Records (process: docs/adr/README.md)
├── game-record.md   # Saved-game record shared by the adapters
├── scenario-format.md
└── scenario-patterns.md   # How to build common mechanics from the format
```

Dependency direction is strictly one-way:

```
scenarios/*.json ──▶ tabboz-core ◀── tabboz-cli
                          ▲  ▲
               tabboz-wasm   tabboz-py ◀── python/open_tabboz/envs
                    ▲
                  web/
```

Rules (enforced by review, CI, and tests):

1. **`tabboz-core` is pure.** Its only allowed dependencies are `serde`
   and `serde_json` (any addition needs an ADR). No I/O (no filesystem, no
   network, no stdout), no clock, no threads, no `unsafe`
   (`#![forbid(unsafe_code)]`). It receives scenario JSON as a string or a
   parsed value and returns plain data.
2. **`tabboz-core` is content-agnostic.** It never names a concrete stat,
   action, item, or event (`zarria`, `cash`, `study`, `day`, ...) and contains
   no balance numbers. Everything game-specific comes from the scenario JSON.
   A grep for scenario identifiers inside `crates/tabboz-core/src` must be
   empty.
3. **Adapters contain no game rules.** `tabboz-cli`, `tabboz-wasm`,
   `tabboz-py`, `python/open_tabboz`, and `web/` translate data and present
   it. They don't apply deltas, roll events, or decide termination.
   Observation normalization and Gymnasium space construction belong in the
   Python env. The reward formula itself is part of the scenario and is
   evaluated by the core.
4. **Determinism is a contract.** All randomness comes from the project's own
   PRNG implemented in `tabboz-core` (specified in `docs/scenario-format.md`,
   with published test vectors). Don't use the `rand` crate, `HashMap`
   iteration order, the clock, or platform-dependent float functions
   (`sin`, `exp`, `powf`, ...) in game logic. Stats are integers. Same scenario
   + same seed + same action sequence ⇒ identical trajectory on native, WASM,
   and Python. `tests/golden/` enforces this across all adapters.
5. **Validate at the boundary.** Loading a scenario performs schema-level and
   semantic validation and returns a `ScenarioError` whose message includes the
   JSON path of the offending field (e.g.
   `actions[2].effects.cash: unknown stat "money"`). Code after loading may
   trust the data. Don't panic on bad input: return `Result`.

## 3. Language policy

- **English only** for code, identifiers, doc comments, docstrings, comments,
  commit messages, issues, PRs, docs, and agent configuration.
- **Exception:** player-facing strings inside scenario files (`name`, `label`,
  `description`, `text`) may use the scenario's declared `locale` (Italian for
  `small_town_1997`). Scenario *keys and ids* are always English `snake_case`.

## 4. Coding standards

### Rust (`crates/`)
- Stable toolchain pinned in `rust-toolchain.toml`; edition 2021 or later.
- `cargo fmt` clean; `cargo clippy --all-targets --all-features -- -D warnings`
  clean (with `clippy::pedantic` warnings reviewed in `tabboz-core`).
- `#![deny(missing_docs)]` in library crates: every public item has a `///`
  doc comment. Public functions that can fail have an `# Errors` section;
  ones that can panic have a `# Panics` section (prefer not panicking).
- Error types are explicit enums implementing `std::error::Error`. No
  `unwrap()`/`expect()` outside tests, except on invariants documented in an
  adjacent comment.
- Public API types derive `Debug`, `Clone`, `PartialEq`, and, where they cross
  the JSON boundary, `serde::{Serialize, Deserialize}`.

### Python (`python/`)
- Python >= 3.11, full type hints, `mypy --strict` clean (the native module
  is typed through `_core.pyi`).
- Google-style docstrings on every public module, class, function, and method
  (`Args:`, `Returns:`, `Raises:`).
- `ruff format` + `ruff check`, line length 100.

### TypeScript (`web/`)
- `strict: true` in `tsconfig.json`; no `any` without a justifying comment.
- Preact + Vite, Node 24 LTS, npm with a committed `package-lock.json`;
  dependency versions pinned exactly ([ADR-0002](docs/adr/0002-frontend-stack.md)).
- Prettier for formatting; ESLint (`typescript-eslint` type-checked rules,
  `eslint-plugin-jsx-a11y`) for linting.
- Types of values crossing the WASM boundary are generated by `tabboz-wasm`,
  never written by hand in `web/`. No integer that can leave ±(2^53 − 1)
  becomes a JS `number`: seeds and stat-change deltas cross as decimal
  strings, and saved games as opaque strings.
- The UI shows the deltas, blockers, and outcomes the engine reports; it
  never computes them.

### All languages
- **No placeholders:** no `TODO`, `todo!()`, `unimplemented!()`, `pass`-only
  bodies, or `NotImplementedError` stubs in merged code. Open an issue instead.
- Prefer small, pure functions. Keep side effects at the edges.

## 5. Environment setup

```bash
# Rust engine, CLI, WASM
rustup show                                  # installs the pinned toolchain
cargo build --workspace
rustup target add wasm32-unknown-unknown && cargo install wasm-pack

# Python package (native module + Gymnasium env)
python -m venv .venv && source .venv/bin/activate
pip install maturin
maturin develop --extras dev        # gymnasium, numpy, pytest, mypy, ruff
maturin develop --extras dev,rl     # + stable-baselines3, sb3-contrib (PyTorch)

# Web game (Node 24 LTS)
(cd web && npm ci && npx playwright install chromium)   # CI adds --with-deps (apt, needs sudo)

# Repository scripts (scripts/) need bash and jq
```

`tabboz-py` is left out of the workspace's `default-members`, so a bare
`cargo build` / `cargo test` from the root works without Python. Building
`--workspace` (as the quality gates in §6 and CI do) needs Python >= 3.11 with
its development headers, because PyO3's build script configures itself from
the interpreter.

Python extras (defined in `pyproject.toml`):

| Extra  | Contents                                                                     |
|--------|------------------------------------------------------------------------------|
| (base) | `gymnasium>=0.29.0`, `numpy>=1.24.0`                                         |
| `rl`   | `stable-baselines3>=2.0.0`, `sb3-contrib>=2.0.0`                             |
| `dev`  | `pytest>=7.4.0`, `pytest-cov`, `mypy`, `ruff`, `check-jsonschema>=0.39,<1.0` |

## 6. Quality gates (run before every commit)

Run the gates for every area you touched:

```bash
# Rust
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
scripts/check_core_purity.sh   # tabboz-core boundaries (§2 rules 1-2)
wasm-pack build crates/tabboz-wasm --target web --profile wasm-release
scripts/check_wasm_types.sh    # every boundary type declared in the .d.ts, no `any`

# Python
ruff format --check python tests && ruff check python tests
mypy --strict python tests
pytest

# Scenario schema, examples, and scenarios (pip install check-jsonschema)
check-jsonschema --check-metaschema schemas/scenario.schema.json
(shopt -s nullglob; check-jsonschema --schemafile schemas/scenario.schema.json \
  schemas/examples/*.json tests/golden/scenarios/*.json web/e2e/scenarios/*.json \
  scenarios/*.json)   # nullglob: scenarios/ may be empty
scripts/check_schema_coverage.sh   # every schema field documented and in a full*.json example
(shopt -s nullglob; cargo run -p tabboz-cli -- validate \
  schemas/examples/*.json tests/golden/scenarios/*.json web/e2e/scenarios/*.json \
  scenarios/*.json)   # schema + core loader + id = file stem
(shopt -s nullglob; files=(scenarios/*.json); if ((${#files[@]})); then \
  cargo run -p tabboz-cli -- fmt --check "${files[@]}"; fi)   # canonical layout

# Web (from web/; scripts defined in web/package.json, ADR-0002)
npm run build:wasm     # wasm-pack build of tabboz-wasm, profile wasm-release (generated);
                       # lint, typecheck, and tests need its .d.ts, so it runs first
npm run format:check   # prettier --check
npm run lint           # eslint
npm run typecheck      # tsc --noEmit
npm test               # vitest run
npm run build          # vite build
npm run e2e            # playwright: end-to-end tests through the UI (golden replay: #24)
```

CI (`.github/workflows/ci.yml`) runs all of them, plus a WASM build of
`tabboz-wasm` and its tests on `wasm32-unknown-unknown` in Node (locally:
`cargo install wasm-bindgen-cli --version <wasm-bindgen version in Cargo.lock>`,
then `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner
cargo test -p tabboz-wasm --target wasm32-unknown-unknown`); a red CI blocks
merge.

### Testing rules

- Every behavior change ships with tests. Bug fixes start with a failing test.
- Core unit tests use small **inline fixture scenarios**, so they don't break
  when a scenario in `scenarios/` is rebalanced. Only smoke tests load `scenarios/`.
- Every file in `scenarios/` is loaded and validated by a test.
- **Golden trajectories** (`tests/golden/*.json`: scenario, seed, action
  sequence, expected states) are checked by the core tests, the WASM tests,
  and the Python tests. Regenerate them only on purpose, in a dedicated
  commit, explaining why the trajectory changed.
- The Gymnasium env must pass `gymnasium.utils.env_checker.check_env`.
- Tests must not depend on wall-clock time, network, or global RNG state.

## 7. Git, issues, and PR workflow

- Work is tracked in **GitHub issues**. There are no milestones; phases are
  encoded in the issue title prefix:

  | Prefix           | Phase |
  |------------------|-------|
  | `[P0 Tooling]`   | Repository, toolchains, CI, ADRs |
  | `[P1 Format]`    | Scenario format spec, JSON Schema, PRNG |
  | `[P2 Engine]`    | `tabboz-core` simulation engine |
  | `[P3 CLI]`       | `tabboz-cli` and the baseline `tabboz_1997` scenario |
  | `[P3 Scenarios]` | Original scenarios built with the finished CLI |
  | `[P4 Web]`       | WASM bindings and the web game |
  | `[P5 Gym]`       | PyO3 bindings and the Gymnasium environment |
  | `[P6 RL]`        | RL baselines, training examples, user docs |

  Each phase has one **epic** issue (`[Px ...] Epic: ...`) whose sub-issues
  are the tasks. Phases are ordered, but a task may start as soon as the tasks
  it lists under *Depends on* are closed.
- Every PR links the issue it resolves (`Closes #N`). Don't start non-trivial
  work without an issue.
- Branch names: `<type>/<issue-number>-<short-slug>`, e.g.
  `feat/12-engine-step`.
- Commits follow **Conventional Commits** with a scope: `feat(core): ...`,
  `fix(wasm): ...`, `docs(adr): ...`, `test(py): ...`, `ci: ...`. Imperative
  mood, ≤ 72-character subject.
- One logical change per PR; aim for < 400 changed lines excluding scenario
  data and generated files.

### Agent skills

Reusable agent workflows live in `.agents/skills/<name>/SKILL.md` (symlinked
into `.claude/skills/`):

| Skill | Use it to |
|-------|-----------|
| `issue-breakdown` | Analyze an issue or epic before coding: readiness, acceptance checks, boundary-aware design, sizing, sub-issue proposals, implementation plan. |
| `issue-implementation` | Execute a ready issue: tests first, implementation, gates, one `change-review` round with fixes, commits, PR on request. |
| `change-review` | Review a PR, branch, or commit range: boundaries, determinism, correctness, tests, docs; findings and verdict. |
| `scenario-validator` | Validate, balance, and format a scenario file. |

Non-trivial work goes through `issue-breakdown` first, then
`issue-implementation`. Both take an optional issue number: without one,
`issue-breakdown` picks the highest-priority issue still to analyze and
`issue-implementation` picks the highest-priority ready issue.

### PR review expectations

A reviewer (human or agent) checks, in this order:

1. **Boundaries:** `tabboz-core` dependencies, purity, and content-agnosticism;
   no game rules in adapters.
2. **Determinism:** golden trajectories unchanged, or changed on purpose and
   explained.
3. **Tests:** new behavior is tested; all relevant quality gates pass.
4. **Docs:** public items documented; `docs/scenario-format.md` and the JSON
   Schema updated together when the format changes; an ADR for any
   architectural decision.
5. **Scenario changes:** validated with the `scenario-validator` skill
   (`.agents/skills/scenario-validator/SKILL.md`), with its report in the PR.
6. **Language policy** respected.

## 8. Scenario files

Scenarios are the only place where game content lives. Before adding or
changing one, follow the `scenario-validator` skill. In short:

- Must validate against `schemas/scenario.schema.json` and load through
  `tabboz-core` without errors (`tabboz validate <file>`).
- All ids are unique and `snake_case`; all stat references resolve.
- Balance is checked with seeded rollouts (`tabboz balance <file>`), not by
  guessing.
