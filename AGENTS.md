# AGENTS.md — open-tabboz

Canonical guidelines for every contributor, human or AI agent. Tool-specific
files (`CLAUDE.md`, `.cursor/rules/*.mdc`) only import or summarize this file;
if they ever disagree, **this file wins**.

## 1. What this project is

`open-tabboz` is a data-driven, discrete, turn-based life-simulation text RPG
engine, plus a [Gymnasium](https://gymnasium.farama.org/) environment that
exposes it to reinforcement-learning agents. It is inspired by the 1997 Italian
cult game *Tabboz Simulator*, but contains no code, text, or assets from it:
all scenario content must be original writing.

License: GNU AGPL-3.0-only (see `LICENSE`). Every contribution is accepted
under this license.

## 2. Architecture and hard boundaries

```
src/open_tabboz/
├── core/            # Pure simulation. Python standard library ONLY.
│   ├── models.py    # Typed dataclasses + from_dict() factories/validation
│   └── engine.py    # SimulationEngine: load, step, events, termination
├── envs/            # Gymnasium adapter. May import gymnasium + numpy.
│   └── tabboz_env.py  # TabbozEnv(gymnasium.Env)
└── schemas/
    └── scenario.schema.json  # JSON Schema for scenario files
scenarios/           # Content: scenario JSON files (the only place for game data)
tests/               # pytest suite
```

Dependency direction is strictly one-way:

```
scenarios/*.json  ──(loaded by)──▶  core  ◀──(wrapped by)──  envs
```

Rules (enforced by review and by tests):

1. **`core/` imports only the standard library** (`json`, `dataclasses`,
   `random`, `math`, `typing`, `enum`, `pathlib`, `collections`, ...).
   No `numpy`, no `gymnasium`, no third-party packages, ever.
2. **`core/` is content-agnostic.** It never names a concrete stat, action,
   item, or event (`"zarria"`, `"cash"`, `"study"`, `"day"`, ...). No magic
   numbers that encode game balance. Everything game-specific comes from the
   scenario JSON. A grep for scenario identifiers inside `core/` must be empty.
3. **`envs/` never contains game rules.** It translates between engine state
   and Gymnasium spaces (normalization, masking, reward plumbing) and nothing
   else.
4. **`core/` never imports from `envs/`.**
5. **Determinism.** All randomness flows through a single `random.Random`
   instance owned by the engine and seeded explicitly. Never use the global
   `random` module functions, `time`, or iteration over unordered collections
   to make decisions. Same scenario + same seed + same action sequence ⇒
   identical trajectory, bit for bit.
6. **Immutability where cheap.** Scenario definition models (`Stat`, `Action`,
   `Item`, `RandomEvent`) are `frozen=True` dataclasses. Only `GameState` is
   mutable, and only the engine mutates it.
7. **Validate at the boundary.** Every `from_dict()` factory validates its input
   and raises `ScenarioError` (a `ValueError` subclass) with a message that
   includes the JSON path of the offending field (e.g.
   `actions[2].effects.cash: unknown stat "money"`). Internals may then trust
   the data.

## 3. Language policy

- **English only** for code, identifiers, docstrings, comments, commit
  messages, issues, PRs, docs, and agent configuration.
- **Exception:** player-facing strings inside scenario files (e.g. `label`,
  `description`, `text` fields in `scenarios/tabboz_1997.json`) may be in the
  scenario's declared `locale` (Italian for `tabboz_1997`). Scenario *keys and
  ids* are always English `snake_case`.

## 4. Coding standards

- Python **>= 3.10**. Use modern syntax: `X | None`, `list[int]`,
  `match` where it clarifies.
- **Full type hints** on every function, method, and module-level constant.
  The code must pass `mypy --strict` with zero errors. No `Any` unless
  justified in a comment; no bare `# type: ignore` (always use a code, e.g.
  `# type: ignore[import-untyped]`, plus a reason).
- **Docstrings:** Google style, on every public module, class, function, and
  method. Include `Args:`, `Returns:`, `Raises:` sections where applicable.
  The first line is a one-sentence imperative summary ending with a period.
- **Formatting and linting:** `ruff format` and `ruff check` (config in
  `pyproject.toml`). Line length 100.
- **Errors:** raise specific exceptions (`ScenarioError`, `InvalidActionError`,
  `ValueError`); never `assert` for runtime validation; never swallow
  exceptions silently.
- **No placeholders:** no `# TODO`, `pass`-only bodies, or
  `NotImplementedError` stubs in merged code. Open an issue instead.
- **Small, pure functions** in `core/` where possible; side effects are
  confined to the engine's `step()` / `reset()`.
- **Public API** is what is re-exported from `open_tabboz/__init__.py`,
  `open_tabboz/core/__init__.py`, and `open_tabboz/envs/__init__.py`. Anything
  else is internal and may change.

## 5. Environment setup

```bash
python -m venv .venv && source .venv/bin/activate
pip install -e ".[dev]"        # engine + gym env + test/lint tooling
pip install -e ".[dev,rl]"     # also stable-baselines3 + sb3-contrib (pulls PyTorch)
```

Optional dependency groups (defined in `pyproject.toml`):

| Extra  | Contents                                             |
|--------|------------------------------------------------------|
| (base) | `gymnasium>=0.29.0`, `numpy>=1.24.0`                 |
| `rl`   | `stable-baselines3>=2.0.0`, `sb3-contrib>=2.0.0`     |
| `dev`  | `pytest>=7.4.0`, `pytest-cov`, `mypy`, `ruff`, `jsonschema` |

## 6. Quality gates (run before every commit)

```bash
ruff format --check .
ruff check .
mypy --strict src tests
pytest                      # configured with --strict-markers, -W error
```

All four must pass. CI runs the same commands; a red CI blocks merge.

### Testing rules

- Every behavior change ships with tests. Bug fixes start with a failing test.
- Engine tests use small **inline fixture scenarios** built in the test, so they
  don't break when `tabboz_1997.json` is rebalanced. Only a few smoke tests
  load real files from `scenarios/`.
- Every file in `scenarios/` is automatically loaded and validated by a
  parametrized test.
- Determinism tests: run the same seed twice and compare full trajectories.
- Gym tests use `gymnasium.utils.env_checker.check_env` plus explicit checks
  of observation bounds, dtype, and the `action_masks()` contract.
- Tests must not depend on wall-clock time, network, or global RNG state.

## 7. Git, issues, and PR workflow

- Work is tracked in **GitHub issues grouped by milestones**. Every PR links
  the issue it resolves (`Closes #N`). Don't start non-trivial work without an
  issue.
- Branch names: `<type>/<issue-number>-<short-slug>`, e.g.
  `feat/12-engine-step`.
- Commits follow **Conventional Commits**: `feat:`, `fix:`, `docs:`, `test:`,
  `refactor:`, `chore:`, `ci:`, with an optional scope:
  `feat(core): add stat clamping`. Imperative mood, ≤ 72-char subject.
- One logical change per PR. Keep PRs reviewable (target < 400 changed lines
  excluding scenario data).

### PR review expectations

A reviewer (human or agent) checks, in this order:

1. **Boundaries:** no third-party imports in `core/`; no scenario identifiers or
   balance constants in `core/`; no game rules in `envs/`.
2. **Correctness and determinism:** seeded behavior is reproducible; clamping
   and termination edge cases are covered.
3. **Tests:** new behavior is tested; the quality gates pass.
4. **Typing and docs:** `mypy --strict` clean; Google-style docstrings present
   and accurate.
5. **Scenario changes:** were validated with the `scenario-validator` skill
   (`.agents/skills/scenario-validator/SKILL.md`), and the PR description
   includes its report.
6. **Language policy** respected.

## 8. Scenario files

Scenarios are the only place where game content lives. Before adding or
changing one, follow the `scenario-validator` skill. Short version:

- Must validate against `src/open_tabboz/schemas/scenario.schema.json` and load
  through `SimulationEngine` without errors.
- All ids unique and `snake_case`; all stat references resolve.
- Balance is checked with seeded random-policy rollouts, not by guessing.
