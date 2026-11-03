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

Seeds are **decimal strings**, because a `u64` doesn't fit in a JavaScript
number; every other number is exact as a double.

Checked by:

- `crates/tabboz-core/tests/prng_vectors.rs` (native core);
- `crates/tabboz-wasm/tests/prng_vectors.rs` (the same checks on
  `wasm32-unknown-unknown`, in Node, in the CI `wasm` job);
- `tests/test_prng_vectors.py`, an independent pure-Python reference that
  also regenerates the file (`python tests/test_prng_vectors.py --write`).

The reference demo output for seed `42`, stream `54` is also asserted
directly in the Rust and Python tests, so the vectors are anchored to the
published algorithm and not only to this project's implementation.
