//! Checks the core PRNG against the published cross-language vectors.

mod support {
    pub mod prng_vectors;
}

use support::prng_vectors;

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
