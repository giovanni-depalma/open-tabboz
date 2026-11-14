//! Checks the core PRNG against the published cross-language vectors when
//! compiled to WebAssembly (`wasm32-unknown-unknown`, run in Node by
//! `wasm-bindgen-test`), and natively otherwise.

#[path = "../../tabboz-core/tests/support/prng_vectors.rs"]
mod prng_vectors;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

#[test]
fn stream() {
    prng_vectors::check_stream();
}

#[test]
fn sequences() {
    prng_vectors::check_sequences();
}

#[test]
fn thresholds() {
    prng_vectors::check_thresholds();
}

#[test]
fn rolls() {
    prng_vectors::check_rolls();
}

#[test]
fn bounded() {
    prng_vectors::check_bounded();
}

#[test]
fn deals() {
    prng_vectors::check_deals();
}

#[test]
fn mappings() {
    prng_vectors::check_mappings();
}

#[test]
fn picks() {
    prng_vectors::check_picks();
}
