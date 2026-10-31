# 0001. Single Rust core with WASM and PyO3 adapters

- **Status:** Accepted
- **Date:** 2026-10-31
- **Issue:** #2

## Context

`open-tabboz` is a data-driven, turn-based life-simulation engine that must
ship to three very different targets:

1. a **web game** that runs fully in the browser, with no backend, served as
   static files;
2. a **command-line tool** to play, validate, format, and balance scenarios;
3. a **Python package** exposing a Gymnasium environment for reinforcement
   learning (RL).

These targets set the following requirements:

- **The same rules everywhere.** A scenario played in the browser, replayed
  with the CLI, and used for training in Python must behave the same way. If
  the targets disagree, balance reports and trained agents don't describe the
  game that people actually play.
- **Determinism.** Same scenario + same seed + same action sequence must give
  an identical trajectory on every target. This makes bug reports
  reproducible, golden tests possible, and RL experiments repeatable.
- **Throughput for RL.** Training needs millions of environment steps, so a
  step must be cheap when called from Python. It should also be possible to
  step many games in one native call later (#32).
- **Small, fast web delivery.** The game must load quickly on a phone over a
  mobile connection.
- **Content separate from code.** Scenarios are JSON data, so the engine must
  be generic and must not contain any specific stat, action, or balance
  number.

## Decision

We will implement the game logic **once**, in a pure Rust library crate,
`tabboz-core`. Every other component is a thin adapter around it:

- `tabboz-cli`: a native binary;
- `tabboz-wasm`: `wasm-bindgen` bindings, used by the web frontend;
- `tabboz-py`: PyO3 bindings built with maturin, used by the Gymnasium
  environment in `python/open_tabboz`.

Dependencies point only toward the core: the scenario JSON is input to the
core, and the adapters depend on the core, never the other way around.
Adapters translate and present data; they don't apply deltas, roll events, or
decide termination. The exact rules and the dependency diagram are in
[`AGENTS.md`](../../AGENTS.md) §2; this ADR records why they exist.

The web frontend reaches the core through `tabboz-wasm` by default. The choice
of frontend stack is ADR-0002 (#22); it may change how the web frontend reaches
the core (for example, a Rust frontend that depends on `tabboz-core` directly).
It may not move game rules out of the core.

### Determinism contract

The core is the only place where randomness and arithmetic decide the outcome,
so it alone has to be deterministic:

- **Own PRNG.** All randomness comes from a PRNG implemented in `tabboz-core`
  and specified, with published test vectors, in the scenario format
  documentation (#8). There is no `rand` crate, no clock, and no reliance on
  `HashMap` iteration order.
- **Integer stats.** Stat values and their changes are integers, with checked
  or saturating arithmetic, so there is no rounding to disagree about.
- **Floats only where unavoidable, and only basic operations.** Floating point
  is limited to evaluating the reward, which uses only IEEE-754 basic
  operations (`+`, `-`, `*`, `/`). These operations are correctly rounded, so
  native and `wasm32` builds produce bit-identical results. Transcendental and
  platform-dependent functions (`sin`, `exp`, `powf`, …) are not used. The
  exact reward formula belongs to the scenario format (#7, #14).
- **Golden trajectories.** Reference trajectories in `tests/golden/` are
  replayed by the native tests, the WASM tests, and the Python tests, so any
  divergence between targets fails CI.

Because there is only one implementation, these guarantees only need to be
proven once. The adapters only have to pass data through unchanged.

## Consequences

Positive:

- **No drift between targets.** One codebase holds the rules, so the web game,
  the CLI, and the Gymnasium environment cannot disagree on them.
- **Fast RL.** Python calls compiled Rust code, and batched stepping can be
  added in the binding crate without touching the core (#32).
- **Small web payload.** The engine compiles to a small `.wasm` module, with
  no language runtime to download.
- **Strong typing at the boundary.** Scenario loading becomes typed Rust data
  with validation errors that name the JSON path, and adapters get generated
  TypeScript types and Python stubs.
- **Purity can be checked mechanically.** The rules for the core can be
  checked automatically: its dependency list, a grep for I/O and for scenario
  ids, and `#![forbid(unsafe_code)]` (#5).

Negative, and how we handle it:

- **Three toolchains.** Contributors need `cargo`, `wasm-pack` (with the
  `wasm32-unknown-unknown` target), and `maturin` with a Python interpreter.
  The Rust toolchain is pinned in `rust-toolchain.toml`, setup is documented
  in `AGENTS.md` §5, and CI runs every gate.
- **Python is a build prerequisite of the workspace.** PyO3 needs an
  interpreter and its headers to build `tabboz-py`. The workspace's default
  members leave out `tabboz-py`, so a bare `cargo build` works without
  Python, while the quality gates and CI still build every crate with
  `--workspace` (#3).
- **`unsafe` is forbidden only in the core.** The `wasm-bindgen` and PyO3
  macros expand to `unsafe` code, so `#![forbid(unsafe_code)]` is a crate
  attribute of `tabboz-core` rather than a workspace-wide lint (#3).
- **Contributors need some Rust.** Changing the rules means writing Rust,
  which is a higher barrier than Python or TypeScript. In return, most content
  work is editing scenario JSON, which needs no Rust at all, and Python users
  of the environment never see Rust.
- **The core can't use convenient crates freely.** Each new core dependency
  needs an ADR. This is deliberate: it keeps the core small, portable to
  `wasm32`, and auditable for determinism.

## Alternatives

### TypeScript core, with a Python port checked by golden tests

The engine would be written in TypeScript for the web, then reimplemented in
Python for the Gymnasium environment, with golden trajectories to keep the two
in sync.

Rejected because there would be **two implementations of every rule**. Golden
tests detect drift only after it happens and only on the paths they cover, and
every rule change has to be made twice, in two languages, by people who know
both. A pure-Python engine would also be slow for RL. Making it fast would mean
a third implementation (for example NumPy-vectorized), or would take us back to
native code.

### Python core, run in the browser with Pyodide

The engine would be written once in Python and run in the browser through
Pyodide, a CPython build for WebAssembly.

Rejected because:

- **Web delivery:** the Python runtime is a download of several megabytes
  before the game starts, and startup is slow, especially on phones.
- **RL throughput:** a pure-Python engine is far slower per step than native
  code, and RL training is the most demanding use of the engine.
- **Determinism:** proving that a Python engine is deterministic is no easier.
  The language makes it easy to rely by accident on things like mixed
  int/float arithmetic.

It would have kept one implementation, but at a cost to both the web and the
RL targets.

### Chosen: Rust core with WASM and PyO3 adapters

Rust compiles to native code for the CLI and Python, and to compact
WebAssembly for the browser, from one source. Its type system and lack of
garbage collection make the cost of a step predictable. Its ecosystem has
mature bindings for both targets: `wasm-bindgen` and PyO3 with maturin. The
cost is the toolchain complexity and learning curve listed under
*Consequences*. We accept that cost to have a single, deterministic
implementation of the rules.
