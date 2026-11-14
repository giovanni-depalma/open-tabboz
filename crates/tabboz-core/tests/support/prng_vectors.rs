//! Replays `tests/golden/prng_vectors.json` against [`tabboz_core::Rng`].
//!
//! Shared by the native core test and the `wasm32-unknown-unknown` test of
//! `tabboz-wasm` (included there with `#[path]`), so both targets check the
//! same cross-language contract with the same code.

use std::num::NonZeroU32;

use serde_json::Value;
use tabboz_core::{Rng, Threshold, proportional_choice};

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
    assert_eq!(as_u64(&vectors()["stream"]), tabboz_core::DEFAULT_STREAM);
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

/// Expands the run-length `[weight, count]` pairs of a `deals` case.
fn deal_weights(case: &Value) -> Vec<u16> {
    let mut weights = Vec::new();
    for pair in case["weights"].as_array().expect("weights") {
        let weight = u16::try_from(as_u64(&pair[0]))
            .unwrap_or_else(|_| panic!("weight in 0..=65535: {pair}"));
        let count = usize::try_from(as_u64(&pair[1])).expect("count fits in usize");
        weights.extend(std::iter::repeat_n(weight, count));
    }
    weights
}

/// Counts the draws taken between two generator states, up to `limit`.
fn draws_between(before: &Rng, after: &Rng, limit: u64) -> Option<u64> {
    let mut probe = before.clone();
    for draws in 0..=limit {
        if &probe == after {
            return Some(draws);
        }
        probe.next_u32();
    }
    None
}

/// Consecutive weighted deals: the dealt cards in draw order, the empty
/// slots, and the number of draws each deal consumes.
pub fn check_deals() {
    let doc = vectors();
    for case in cases(&doc, "deals") {
        let mut rng = rng_for(case);
        let weights = deal_weights(case);
        let size = usize::try_from(as_u64(&case["size"])).expect("size fits in usize");
        for (i, expected) in case["deals"].as_array().expect("deals").iter().enumerate() {
            let before = rng.clone();
            let dealt = rng
                .deal(&weights, size)
                .unwrap_or_else(|| panic!("{case} deal {i}: total weight too large"));
            let mut slots: Vec<Value> = dealt.iter().map(|&card| Value::from(card)).collect();
            slots.resize(size, Value::Null);
            assert_eq!(&Value::from(slots), &expected["slots"], "deal {i} slots");
            let want = as_u64(&expected["draws"]);
            assert_eq!(
                draws_between(&before, &rng, want + 1),
                Some(want),
                "deal {i} draws"
            );
        }
    }
}

/// Asserts `value` is `null` or a non-negative integer, and returns it.
fn optional_u64(value: &Value) -> Option<u64> {
    if value.is_null() {
        None
    } else {
        Some(as_u64(value))
    }
}

/// Proportional choices for fixed draws: the value `r` and the index chosen
/// for each `draw` below `bound`, both `null` when every weight is `0`.
pub fn check_mappings() {
    let doc = vectors();
    for case in cases(&doc, "mappings") {
        let bound = as_u64(&case["bound"]);
        let weights = deal_weights(case);
        let total: u64 = weights.iter().map(|&w| u64::from(w)).sum();
        for (i, pick) in case["picks"].as_array().expect("picks").iter().enumerate() {
            let draw = as_u64(&pick["draw"]);
            // `r` is published so a reimplementation can check its
            // arithmetic; recompute it from the specified formula.
            let r = (total > 0).then(|| draw * total / bound);
            assert_eq!(
                r,
                optional_u64(&pick["r"]),
                "bound {bound} pick {i} r: {pick}"
            );
            let expected = optional_u64(&pick["index"]);
            let chosen = proportional_choice(draw, bound, &weights);
            assert_eq!(
                chosen.map(|index| u64::try_from(index).expect("index fits in u64")),
                expected,
                "bound {bound} pick {i}: {pick}"
            );
        }
    }
}

/// Consecutive rolls that also choose an entry from the same draw, with the
/// threshold as the bound: `null` when the roll fails, the index otherwise.
pub fn check_picks() {
    let doc = vectors();
    for case in cases(&doc, "picks") {
        let mut rng = rng_for(case);
        let threshold = threshold_of(case);
        let weights = deal_weights(case);
        for (i, expected) in case["results"]
            .as_array()
            .expect("results")
            .iter()
            .enumerate()
        {
            let before = rng.clone();
            let result = rng
                .roll_draw(threshold)
                .map(|draw| {
                    proportional_choice(u64::from(draw), threshold.get(), &weights)
                        .unwrap_or_else(|| panic!("{case} roll {i}: positive total weight"))
                })
                .map(|index| u64::try_from(index).expect("index fits in u64"));
            assert_eq!(result, optional_u64(expected), "{case} roll {i}");
            assert_eq!(
                draws_between(&before, &rng, 2),
                Some(1),
                "{case} roll {i} draws"
            );
        }
    }
}
