//! Replays `tests/golden/prng_vectors.json` against [`tabboz_core::Rng`].
//!
//! Shared by the native core test and the `wasm32-unknown-unknown` test of
//! `tabboz-wasm` (included there with `#[path]`), so both targets check the
//! same cross-language contract with the same code.

use std::num::NonZeroU32;

use serde_json::Value;
use tabboz_core::{Rng, Threshold};

/// The published vectors, embedded at compile time (no I/O at run time).
const VECTORS: &str = include_str!("../../../../tests/golden/prng_vectors.json");

fn vectors() -> Value {
    serde_json::from_str(VECTORS).expect("prng_vectors.json is valid JSON")
}

fn cases<'a>(doc: &'a Value, key: &str) -> &'a [Value] {
    let list = doc[key]
        .as_array()
        .unwrap_or_else(|| panic!("{key} is an array"));
    assert!(!list.is_empty(), "{key} is empty");
    list
}

fn rng_for(case: &Value) -> Rng {
    let seed: u64 = case["seed"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("seed is a decimal u64 string: {case}"));
    Rng::new(seed)
}

fn as_u64(value: &Value) -> u64 {
    value
        .as_u64()
        .unwrap_or_else(|| panic!("not a u64: {value}"))
}

fn threshold_of(case: &Value) -> Threshold {
    let p = case["probability"]
        .as_f64()
        .expect("probability is a number");
    Threshold::from_probability(p).unwrap_or_else(|| panic!("probability out of range: {p}"))
}

/// The vectors use the stream that [`Rng::new`] uses.
pub fn check_stream() {
    assert_eq!(
        as_u64(&vectors()["stream"]),
        tabboz_core::rng::DEFAULT_STREAM
    );
}

/// Raw `next_u32` outputs for each seed.
pub fn check_sequences() {
    let doc = vectors();
    for case in cases(&doc, "sequences") {
        let mut rng = rng_for(case);
        for (i, expected) in case["outputs"]
            .as_array()
            .expect("outputs")
            .iter()
            .enumerate()
        {
            assert_eq!(
                u64::from(rng.next_u32()),
                as_u64(expected),
                "{case} output {i}"
            );
        }
    }
}

/// `floor(p * 2^32)` for each probability.
pub fn check_thresholds() {
    let doc = vectors();
    for case in cases(&doc, "thresholds") {
        assert_eq!(
            threshold_of(case).get(),
            as_u64(&case["threshold"]),
            "{case}"
        );
    }
}

/// Roll results (one draw each) for a seed and a probability.
pub fn check_rolls() {
    let doc = vectors();
    for case in cases(&doc, "rolls") {
        let mut rng = rng_for(case);
        let threshold = threshold_of(case);
        for (i, expected) in case["results"]
            .as_array()
            .expect("results")
            .iter()
            .enumerate()
        {
            let expected = expected.as_bool().expect("result is a bool");
            assert_eq!(rng.roll(threshold), expected, "{case} roll {i}");
        }
    }
}

/// Unbiased bounded outputs for a seed and a bound.
pub fn check_bounded() {
    let doc = vectors();
    for case in cases(&doc, "bounded") {
        let mut rng = rng_for(case);
        let bound = u32::try_from(as_u64(&case["bound"]))
            .ok()
            .and_then(NonZeroU32::new)
            .unwrap_or_else(|| panic!("bound in 1..2^32: {case}"));
        for (i, expected) in case["outputs"]
            .as_array()
            .expect("outputs")
            .iter()
            .enumerate()
        {
            assert_eq!(
                u64::from(rng.next_below(bound)),
                as_u64(expected),
                "{case} output {i}"
            );
        }
    }
}
