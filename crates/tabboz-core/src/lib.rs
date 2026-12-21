//! Pure, deterministic simulation engine for open-tabboz.
//!
//! This crate holds the only implementation of the game logic. It performs no
//! I/O, reads no clock, spawns no threads, and contains no scenario content:
//! everything game-specific comes from the scenario JSON passed in by an
//! adapter.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod engine;
mod error;
mod record;
mod rng;
mod scenario;

pub use engine::{
    ChangeSource, FiredEvent, GameState, Outcome, SimulationEngine, StatChange, Status, StepResult,
};
pub use error::{
    InvalidActionError, JsonPath, PathSegment, ScenarioError, ScenarioErrorKind, StateError,
};
pub use record::{GameRecord, RecordError};
pub use rng::{DEFAULT_STREAM, Rng, RngStateError, Threshold, proportional_choice};
pub use scenario::{
    Action, ActionId, ActionScaling, AppliesTo, Blocker, Card, CardId, Condition, Deck, DeckId,
    Effects, EventId, EventScaling, Feed, Image, Item, ItemEffects, ItemId, ItemIndex, LayerId, Op,
    Portrait, RandomEvent, Reward, Scenario, ScenarioId, ScenarioStatus, Stat, StatId, StatIndex,
    StatMap, StatusId, StatusIndex, Subject, TagId, Termination, ValueLabel, WeightModifier,
    WeightedOutcome,
};

/// Returns the version of the engine, as declared in its `Cargo.toml`.
///
/// Adapters report this value so that a trajectory can be traced back to the
/// engine that produced it.
#[must_use]
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::version;

    #[test]
    fn version_is_semver_triple() {
        let parts: Vec<&str> = version().split('.').collect();
        assert_eq!(
            parts.len(),
            3,
            "expected MAJOR.MINOR.PATCH, got {}",
            version()
        );
        for part in parts {
            assert!(
                !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()),
                "non-numeric component {part:?} in {}",
                version()
            );
        }
    }
}
