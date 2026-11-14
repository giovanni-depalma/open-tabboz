//! The project PRNG: PCG32 (PCG-XSH-RR 64/32), as specified in the
//! "Randomness" section of `docs/scenario-format.md`.
//!
//! Every source of randomness in the engine goes through [`Rng`]. The
//! algorithm is fixed by the format specification and checked against the
//! cross-language vectors in `tests/golden/prng_vectors.json`, so a seed
//! produces the same draws on native, WASM, and Python.

use std::fmt;
use std::num::NonZeroU32;

use serde::{Deserialize, Serialize};

/// LCG multiplier of the PCG32 reference implementation.
const MULTIPLIER: u64 = 6_364_136_223_846_793_005;

/// Stream selector used by [`Rng::new`].
///
/// It is the stream of the PCG reference demo, so `Rng::new(42)` reproduces
/// the reference output for `pcg32_srandom_r(&rng, 42, 54)`.
pub const DEFAULT_STREAM: u64 = 54;

/// `2^32` as a float: the scale of a [`Threshold`].
const TWO_POW_32: f64 = 4_294_967_296.0;

/// Deterministic pseudo-random number generator (PCG32).
///
/// The state is plain data: it serializes to
/// `{"state": "<16 hex digits>", "inc": "<16 hex digits>"}` (strings, because
/// JavaScript numbers can't hold every `u64`), so a game can be saved and
/// restored mid-episode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RngRepr", into = "RngRepr")]
pub struct Rng {
    state: u64,
    /// LCG increment; always odd.
    inc: u64,
}

impl Rng {
    /// Creates a generator from a seed on the [`DEFAULT_STREAM`].
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self::with_stream(seed, DEFAULT_STREAM)
    }

    /// Creates a generator from a seed and a stream selector, exactly like
    /// `pcg32_srandom_r(&rng, seed, stream)` in the reference implementation.
    ///
    /// The top bit of `stream` is ignored, as in the reference.
    #[must_use]
    pub fn with_stream(seed: u64, stream: u64) -> Self {
        let mut rng = Self {
            state: 0,
            inc: (stream << 1) | 1,
        };
        rng.advance();
        rng.state = rng.state.wrapping_add(seed);
        rng.advance();
        rng
    }

    /// Returns the next 32-bit output and advances the generator by one draw.
    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.advance();
        output(old)
    }

    /// Returns a uniform integer in `0..bound`, without modulo bias.
    ///
    /// Uses the rejection method of `pcg32_boundedrand_r`: draws below
    /// `2^32 mod bound` are discarded, so this consumes one or more draws.
    pub fn next_below(&mut self, bound: NonZeroU32) -> u32 {
        let bound = bound.get();
        let reject_below = bound.wrapping_neg() % bound;
        loop {
            let draw = self.next_u32();
            if draw >= reject_below {
                return draw % bound;
            }
        }
    }

    /// Deals up to `size` distinct cards without replacement, as *Dealing*
    /// in `docs/scenario-format.md` specifies, and returns their indices in
    /// `weights` in draw order (not sorted).
    ///
    /// `weights[i]` is the clamped weight of card `i`; a weight of `0` marks
    /// a card that cannot be dealt. For each of the `size` cards to deal,
    /// while the cards not dealt yet have a positive total weight, it takes
    /// one [bounded integer](Self::next_below) `r` in `0..total` and deals
    /// the first card, in index order, at which the running sum of the
    /// remaining weights exceeds `r`. Once the total is `0` it stops without
    /// drawing, so the result can be shorter than `size`.
    ///
    /// Returns `None`, without drawing, when the sum of all the weights is
    /// `2^32` or more (possible only with more than 65536 cards, which the
    /// format forbids), because it is then not a valid bound.
    #[must_use]
    pub fn deal(&mut self, weights: &[u16], size: usize) -> Option<Vec<usize>> {
        let sum: u64 = weights.iter().map(|&w| u64::from(w)).sum();
        let mut total = u32::try_from(sum).ok()?;
        let mut dealt = vec![false; weights.len()];
        let mut order = Vec::with_capacity(size.min(weights.len()));
        while order.len() < size {
            let Some(bound) = NonZeroU32::new(total) else {
                break;
            };
            let r = self.next_below(bound);
            let mut running = 0_u32;
            // `r < total`, the sum of the weights not dealt yet, so some
            // card is always found.
            let found = weights.iter().enumerate().find(|&(i, &weight)| {
                if dealt[i] {
                    return false;
                }
                // The running sum stays at most `total`, so it fits.
                running += u32::from(weight);
                running > r
            });
            let Some((card, &weight)) = found else {
                break;
            };
            dealt[card] = true;
            total -= u32::from(weight);
            order.push(card);
        }
        Some(order)
    }

    /// Consumes exactly one draw and returns whether it lies below
    /// `threshold`, i.e. whether an event with that probability fires.
    pub fn roll(&mut self, threshold: Threshold) -> bool {
        self.roll_draw(threshold).is_some()
    }

    /// Consumes exactly one draw and returns it when it lies below
    /// `threshold` (the roll succeeds), or `None` when the roll fails.
    ///
    /// A returned draw is uniform in `0..threshold`, so it can choose an
    /// entry with [`proportional_choice`] using the threshold as the bound.
    pub fn roll_draw(&mut self, threshold: Threshold) -> Option<u32> {
        let draw = self.next_u32();
        (u64::from(draw) < threshold.get()).then_some(draw)
    }

    fn advance(&mut self) {
        self.state = self.state.wrapping_mul(MULTIPLIER).wrapping_add(self.inc);
    }
}

/// Chooses an entry by weight from a draw, as *Proportional choice* in
/// `docs/scenario-format.md` specifies. Takes no draw of its own.
///
/// `d` is a draw uniform in `0..bound` and `weights[i]` the weight of entry
/// `i`. With `total` the sum of the weights, it computes
/// `r = floor(d * total / bound)` (one `u64` multiplication and one
/// truncating division) and returns the index of the first entry, in list
/// order, at which the running sum of the weights exceeds `r`. An entry of
/// weight `0` is never chosen.
///
/// Callers guarantee `1 <= bound <= 2^32`, `d < bound`, and
/// `total < 2^32` (the format limits the number of outcomes and deck
/// members), so the product fits in a `u64` and `r < total`.
///
/// Returns `None` when `total` is `0`. Out-of-contract input never panics:
/// it returns `None` when `bound` is `0` or the product overflows, and the
/// last entry of positive weight when `d >= bound`.
#[must_use]
pub fn proportional_choice(d: u64, bound: u64, weights: &[u16]) -> Option<usize> {
    let total: u64 = weights.iter().map(|&w| u64::from(w)).sum();
    if total == 0 {
        return None;
    }
    let r = d.checked_mul(total)?.checked_div(bound)?;
    let mut running = 0_u64;
    let mut last_positive = None;
    for (index, &weight) in weights.iter().enumerate() {
        if weight == 0 {
            continue;
        }
        // The running sum stays at most `total`, which fits in a `u64`.
        running += u64::from(weight);
        if running > r {
            return Some(index);
        }
        last_positive = Some(index);
    }
    // Reached only when `d >= bound`, outside the contract.
    last_positive
}

/// PCG XSH-RR output function applied to a pre-advance state.
#[expect(
    clippy::cast_possible_truncation,
    reason = "XSH-RR keeps the low 32 bits of the xorshift and the top 5 bits as the rotation, by definition"
)]
fn output(state: u64) -> u32 {
    let xorshifted = (((state >> 18) ^ state) >> 27) as u32;
    let rotation = (state >> 59) as u32;
    xorshifted.rotate_right(rotation)
}

/// Integer form of a probability: `floor(p * 2^32)`, in `0..=2^32`.
///
/// A draw `d` (a `u32`) succeeds when `d < threshold`, so `0` never succeeds
/// and `2^32` (probability `1`) always does. The conversion is done once, at
/// load time; rolls compare integers only. It serializes as that integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Threshold(u64);

impl Threshold {
    /// Threshold that never succeeds (probability `0`).
    pub const NEVER: Self = Self(0);
    /// Threshold that always succeeds (probability `1`).
    pub const ALWAYS: Self = Self(1 << 32);

    /// Converts a probability to its threshold, `floor(p * 2^32)`.
    ///
    /// The product is exact (multiplying by a power of two only changes the
    /// exponent) and the conversion truncates toward zero, which is `floor`
    /// for non-negative values, so every IEEE 754 platform agrees.
    ///
    /// Returns `None` when `p` is NaN or outside `[0, 1]`.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "p is checked to be in [0, 1], so p * 2^32 is an exact value in [0, 2^32]"
    )]
    pub fn from_probability(p: f64) -> Option<Self> {
        if (0.0..=1.0).contains(&p) {
            Some(Self((p * TWO_POW_32) as u64))
        } else {
            None
        }
    }

    /// Scales the threshold by `percent`, capped at probability `1`:
    /// `min(2^32, floor(t * percent / 100))` (*Event scaling* in
    /// `docs/scenario-format.md`). The cap applies on each call, so a chain
    /// of scalings caps at every link.
    ///
    /// `t <= 2^32` and `percent < 2^32`, so the product fits in a `u64`;
    /// saturating keeps it panic-free.
    #[must_use]
    pub fn scaled(self, percent: u32) -> Self {
        let scaled = self.0.saturating_mul(u64::from(percent)) / 100;
        Self(scaled.min(Self::ALWAYS.0))
    }

    /// Returns the threshold value, in `0..=2^32`.
    #[must_use]
    pub fn get(self) -> u64 {
        self.0
    }
}

/// Serialized form of [`Rng`]: fixed-width lowercase hex strings.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RngRepr {
    state: String,
    inc: String,
}

impl From<Rng> for RngRepr {
    fn from(rng: Rng) -> Self {
        Self {
            state: format!("{:016x}", rng.state),
            inc: format!("{:016x}", rng.inc),
        }
    }
}

impl TryFrom<RngRepr> for Rng {
    type Error = RngStateError;

    fn try_from(repr: RngRepr) -> Result<Self, Self::Error> {
        let state = parse_hex_u64("state", &repr.state)?;
        let inc = parse_hex_u64("inc", &repr.inc)?;
        if inc & 1 == 0 {
            return Err(RngStateError::EvenIncrement);
        }
        Ok(Self { state, inc })
    }
}

fn parse_hex_u64(field: &'static str, text: &str) -> Result<u64, RngStateError> {
    let well_formed =
        text.len() == 16 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if !well_formed {
        return Err(RngStateError::InvalidHex { field });
    }
    u64::from_str_radix(text, 16).map_err(|_| RngStateError::InvalidHex { field })
}

/// Error returned when a serialized [`Rng`] state is malformed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RngStateError {
    /// A field is not exactly 16 lowercase hexadecimal digits.
    InvalidHex {
        /// Name of the offending field (`state` or `inc`).
        field: &'static str,
    },
    /// The increment is even, which PCG does not allow.
    EvenIncrement,
}

impl fmt::Display for RngStateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHex { field } => {
                write!(f, "{field}: expected 16 lowercase hexadecimal digits")
            }
            Self::EvenIncrement => write!(f, "inc: must be odd"),
        }
    }
}

impl std::error::Error for RngStateError {}

#[cfg(test)]
mod tests {
    use super::{Rng, RngStateError, Threshold, proportional_choice};
    use std::num::NonZeroU32;

    /// First outputs of the PCG reference demo (`pcg32-demo`, round 1) for
    /// `pcg32_srandom_r(&rng, 42, 54)`.
    const REFERENCE_42_54: [u32; 6] = [
        0xa15c_02b7,
        0x7b47_f409,
        0xba1d_3330,
        0x83d2_f293,
        0xbfa4_784b,
        0xcbed_606e,
    ];

    #[test]
    fn matches_reference_outputs() {
        let mut rng = Rng::with_stream(42, 54);
        let outputs: Vec<u32> = (0..6).map(|_| rng.next_u32()).collect();
        assert_eq!(outputs, REFERENCE_42_54);
    }

    #[test]
    fn default_stream_is_the_reference_stream() {
        assert_eq!(Rng::new(42), Rng::with_stream(42, 54));
    }

    #[test]
    fn different_seeds_differ() {
        assert_ne!(Rng::new(0), Rng::new(1));
        assert_ne!(Rng::new(0).next_u32(), Rng::new(1).next_u32());
    }

    #[test]
    fn threshold_edges() {
        assert_eq!(Threshold::from_probability(0.0), Some(Threshold::NEVER));
        assert_eq!(Threshold::from_probability(1.0), Some(Threshold::ALWAYS));
        assert_eq!(
            Threshold::from_probability(0.5).map(Threshold::get),
            Some(1 << 31)
        );
        // 0.1 * 2^32 = 429496729.6 (for the double nearest to 0.1): floored.
        assert_eq!(
            Threshold::from_probability(0.1).map(Threshold::get),
            Some(429_496_729)
        );
        assert_eq!(
            Threshold::from_probability(f64::MIN_POSITIVE).map(Threshold::get),
            Some(0)
        );
        for bad in [-0.1, 1.000_000_000_000_1, f64::NAN, f64::INFINITY] {
            assert_eq!(Threshold::from_probability(bad), None, "{bad}");
        }
    }

    #[test]
    fn rolls_at_edges_always_consume_one_draw() {
        let mut never = Rng::new(7);
        let mut always = Rng::new(7);
        let mut plain = Rng::new(7);
        for _ in 0..1000 {
            assert!(!never.roll(Threshold::NEVER));
            assert!(always.roll(Threshold::ALWAYS));
            plain.next_u32();
        }
        assert_eq!(never, plain);
        assert_eq!(always, plain);
    }

    #[test]
    fn next_below_stays_in_range() {
        let mut rng = Rng::new(3);
        for bound in [1, 2, 6, 1_000, (1 << 31) + 1, u32::MAX] {
            let nz = NonZeroU32::new(bound).expect("non-zero test bound");
            for _ in 0..200 {
                assert!(rng.next_below(nz) < bound);
            }
        }
    }

    #[test]
    fn save_and_restore_continues_identically() {
        let mut original = Rng::new(123);
        for _ in 0..5 {
            original.next_u32();
        }
        let saved = serde_json::to_string(&original).expect("serialize");
        let mut restored: Rng = serde_json::from_str(&saved).expect("deserialize");
        assert_eq!(restored, original);
        for _ in 0..100 {
            assert_eq!(restored.next_u32(), original.next_u32());
        }
    }

    #[test]
    fn serialized_form_is_hex_strings() {
        let json = serde_json::to_value(Rng::with_stream(0, 0)).expect("serialize");
        let state = json["state"].as_str().expect("state is a string");
        assert_eq!(state.len(), 16);
        assert_eq!(json["inc"], "0000000000000001");
    }

    #[test]
    fn rejects_malformed_state() {
        let cases = [
            (
                r#"{"state":"0","inc":"0000000000000001"}"#,
                "state: expected 16",
            ),
            (
                r#"{"state":"000000000000000G","inc":"0000000000000001"}"#,
                "state: expected 16",
            ),
            (
                r#"{"state":"0000000000000000","inc":"000000000000000A"}"#,
                "inc: expected 16",
            ),
            (
                r#"{"state":"0000000000000000","inc":"0000000000000002"}"#,
                "inc: must be odd",
            ),
            (
                r#"{"state":"0000000000000000","inc":"0000000000000001","x":"0"}"#,
                "unknown field",
            ),
            (r#"{"inc":"0000000000000001"}"#, "missing field"),
        ];
        for (json, message) in cases {
            let err = serde_json::from_str::<Rng>(json).expect_err(json);
            assert!(err.to_string().starts_with(message), "{json}: {err}");
        }
        assert_eq!(RngStateError::EvenIncrement.to_string(), "inc: must be odd");
    }

    #[test]
    fn roll_draw_returns_the_draw_of_a_successful_roll() {
        let mut rolled = Rng::new(5);
        let mut plain = Rng::new(5);
        let half = Threshold::from_probability(0.5).expect("valid probability");
        for _ in 0..200 {
            let draw = plain.next_u32();
            let expected = (u64::from(draw) < half.get()).then_some(draw);
            assert_eq!(rolled.roll_draw(half), expected);
        }
        assert_eq!(rolled, plain);
        assert_eq!(Rng::new(5).roll_draw(Threshold::NEVER), None);
        assert!(Rng::new(5).roll_draw(Threshold::ALWAYS).is_some());
    }

    #[test]
    fn proportional_choice_skips_zero_weights_and_handles_bad_input() {
        let weights = [0, 2, 0, 1, 0];
        assert_eq!(proportional_choice(0, 3, &weights), Some(1));
        assert_eq!(proportional_choice(1, 3, &weights), Some(1));
        assert_eq!(proportional_choice(2, 3, &weights), Some(3));
        assert_eq!(proportional_choice(0, 1, &[0, 0]), None);
        assert_eq!(proportional_choice(0, 1, &[]), None);
        // Out of contract: no panic.
        assert_eq!(proportional_choice(0, 0, &weights), None);
        assert_eq!(proportional_choice(9, 3, &weights), Some(3));
        assert_eq!(proportional_choice(u64::MAX, u64::MAX, &weights), None);
    }
}
