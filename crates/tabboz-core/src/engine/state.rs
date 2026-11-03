//! The game state: plain data describing one point of an episode.

use serde::{Deserialize, Serialize};

use crate::rng::Rng;
use crate::scenario::eval::Values;
use crate::scenario::{Scenario, Stat};

/// Whether an episode is still going and, if not, how it ended.
///
/// Serialized as `"running"`, `"victory"`, `"failure"`, or `"truncated"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The episode goes on.
    Running,
    /// The episode was terminated by a `victory` condition.
    Victory,
    /// The episode was terminated by a `failure` condition or a dead end.
    Failure,
    /// The episode reached `max_steps` without terminating.
    Truncated,
}

impl Status {
    /// Returns `true` unless the episode is [`Status::Running`].
    #[must_use]
    pub fn is_ended(self) -> bool {
        self != Self::Running
    }
}

/// The complete state of an episode, PRNG included
/// (`docs/scenario-format.md`, *Game state, observation, and action mask*).
///
/// Stats and items are indexed by declaration order in the scenario that
/// produced the state.
///
/// A deserialized state is checked only for its shape (field names, types,
/// and the PRNG form); it is checked against a scenario by
/// [`SimulationEngine::load_state`](crate::SimulationEngine::load_state)
/// before the engine reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameState {
    pub(crate) stats: Vec<i64>,
    pub(crate) items: Vec<u64>,
    pub(crate) step: u64,
    pub(crate) rng: Rng,
    pub(crate) status: Status,
}

impl GameState {
    /// Builds the state returned by `reset(seed)`: every stat at its
    /// `initial` value, no item owned, step `0`, a freshly seeded PRNG, and
    /// a running episode.
    pub(crate) fn initial(scenario: &Scenario, seed: u64) -> Self {
        Self {
            stats: scenario.stats().iter().map(Stat::initial).collect(),
            items: vec![0; scenario.items().len()],
            step: 0,
            rng: Rng::new(seed),
            status: Status::Running,
        }
    }

    /// Returns the value of every stat, in stat declaration order.
    #[must_use]
    pub fn stats(&self) -> &[i64] {
        &self.stats
    }

    /// Returns the owned count of every item, in item declaration order.
    #[must_use]
    pub fn items(&self) -> &[u64] {
        &self.items
    }

    /// Returns the number of steps taken since the last reset.
    #[must_use]
    pub fn step(&self) -> u64 {
        self.step
    }

    /// Returns the PRNG state.
    #[must_use]
    pub fn rng(&self) -> &Rng {
        &self.rng
    }

    /// Returns the episode status.
    #[must_use]
    pub fn status(&self) -> Status {
        self.status
    }

    /// Returns `true` when the episode has ended (terminated or truncated).
    #[must_use]
    pub fn is_ended(&self) -> bool {
        self.status.is_ended()
    }

    /// Returns the view that conditions read.
    pub(crate) fn values(&self) -> Values<'_> {
        Values {
            stats: &self.stats,
            items: &self.items,
        }
    }
}
