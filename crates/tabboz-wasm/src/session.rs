//! The engine session behind `WasmEngine`, in plain Rust.
//!
//! [`Session`] holds the core engine and returns the boundary types, so the
//! whole translation layer can be tested natively and on `wasm32` with the
//! same code. It contains no game rules: every method delegates to
//! [`SimulationEngine`] and converts the result.
//!
//! A session also remembers the game's history (its seed and the actions
//! taken), so that it can export the game as a [`GameRecord`]
//! (`docs/game-record.md`) and restore one by replaying it.

use serde_json::Value;
use tabboz_core::{GameRecord, GameState as CoreState, RecordError, Scenario, SimulationEngine};

use crate::boundary::{ActionMask, Blockers, GameState, StepResult, mirror};
use crate::error::EngineError;
use crate::view::ScenarioView;

/// A loaded scenario and its running game.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    engine: SimulationEngine,
    /// How the current game was played; `None` after
    /// [`load_state`](Self::load_state), whose saved game has no history.
    history: Option<History>,
}

/// The seed of a game and the indices of the actions taken since.
#[derive(Debug, Clone, PartialEq, Eq)]
struct History {
    seed: u64,
    actions: Vec<usize>,
}

impl History {
    fn new(seed: u64) -> Self {
        Self {
            seed,
            actions: Vec::new(),
        }
    }
}

impl Session {
    /// Loads and validates a scenario. The game starts as after
    /// `reset("0")`.
    ///
    /// # Errors
    ///
    /// Returns a `scenario` error, with the JSON path of the offending value,
    /// when the scenario does not load.
    pub fn new(scenario_json: &str) -> Result<Self, EngineError> {
        let scenario = Scenario::from_json_str(scenario_json)?;
        Ok(Self {
            engine: SimulationEngine::new(scenario),
            history: Some(History::new(0)),
        })
    }

    /// Starts a new game from a seed given as a decimal `u64` string, and
    /// returns its initial state.
    ///
    /// # Errors
    ///
    /// Returns an `argument` error when the seed is not a decimal `u64`
    /// string, or an `internal` error on a boundary type mismatch.
    pub fn reset(&mut self, seed: &str) -> Result<GameState, EngineError> {
        let seed = parse_seed(seed)?;
        self.history = Some(History::new(seed));
        mirror(self.engine.reset(seed))
    }

    /// Takes the action at `action` (an index into the scenario's actions).
    ///
    /// # Errors
    ///
    /// Returns an `action` error when the index is out of range, the action
    /// is not legal, or the episode has ended; or an `internal` error on a
    /// boundary type mismatch.
    pub fn step(&mut self, action: usize) -> Result<StepResult, EngineError> {
        let result = self.engine.step(action)?;
        if let Some(history) = &mut self.history {
            history.actions.push(action);
        }
        mirror(&result)
    }

    /// Returns whether each action is legal now, in declaration order.
    #[must_use]
    pub fn action_mask(&self) -> ActionMask {
        ActionMask(self.engine.action_mask())
    }

    /// Returns why the action at `action` is not legal now; empty when it is
    /// legal.
    ///
    /// # Errors
    ///
    /// Returns an `action` error when the episode has ended or the index is
    /// out of range, or an `internal` error on a boundary type mismatch.
    pub fn blockers(&self, action: usize) -> Result<Blockers, EngineError> {
        let blockers = self.engine.blockers(action)?;
        mirror(&blockers)
    }

    /// Returns the current state, for display.
    ///
    /// # Errors
    ///
    /// Returns an `internal` error on a boundary type mismatch.
    pub fn state(&self) -> Result<GameState, EngineError> {
        mirror(self.engine.state())
    }

    /// Returns the presentation data of the loaded scenario: labels, texts,
    /// stat bounds, and the locale.
    ///
    /// # Errors
    ///
    /// Returns an `internal` error on a boundary type mismatch.
    pub fn scenario_view(&self) -> Result<ScenarioView, EngineError> {
        mirror(self.engine.scenario())
    }

    /// Returns the current game as an opaque string, to be passed back to
    /// [`load_state`](Self::load_state).
    ///
    /// # Errors
    ///
    /// Returns an `internal` error if the state cannot be serialized, which
    /// does not happen for a state built by the engine.
    pub fn save_state(&self) -> Result<String, EngineError> {
        serde_json::to_string(self.engine.state())
            .map_err(|err| EngineError::internal(&format!("cannot save the state: {err}")))
    }

    /// Restores a game saved by [`save_state`](Self::save_state).
    ///
    /// A saved game holds no history, so after a successful load the history
    /// is unknown and [`record`](Self::record) fails until the next
    /// [`reset`](Self::reset) or [`load_record`](Self::load_record). Use
    /// records to keep a game that must stay exportable.
    ///
    /// # Errors
    ///
    /// Returns a `state` error when the string is not a saved game or does
    /// not fit the loaded scenario; the current game is then unchanged.
    pub fn load_state(&mut self, saved: &str) -> Result<(), EngineError> {
        let state: CoreState = serde_json::from_str(saved)
            .map_err(|err| EngineError::state(&format!("not a saved game: {err}")))?;
        self.engine.load_state(state)?;
        self.history = None;
        Ok(())
    }

    /// Returns the current game as a game record (`docs/game-record.md`):
    /// the scenario id, the seed, the ids of the actions taken, and the
    /// current state as `final_state`.
    ///
    /// # Errors
    ///
    /// Returns a `state` error when the history is unknown, after
    /// [`load_state`](Self::load_state); or an `internal` error if the record
    /// cannot be serialized.
    pub fn record(&self) -> Result<String, EngineError> {
        let history = self.history.as_ref().ok_or_else(|| {
            EngineError::state(
                "the history of a game restored with loadState is unknown, so it cannot be \
                 recorded; start a new game or load a record",
            )
        })?;
        let record = GameRecord::new(
            self.engine.scenario(),
            history.seed,
            &history.actions,
            self.engine.state(),
        );
        serde_json::to_string(&record)
            .map_err(|err| EngineError::internal(&format!("cannot save the record: {err}")))
    }

    /// Restores a game from a record by replaying its actions from its seed,
    /// with the checks of `tabboz replay`: the record must be made on the
    /// loaded scenario, every action must be legal when taken, and the state
    /// reached must equal `final_state` when the record has one. The history
    /// is restored too, so [`record`](Self::record) returns an equal record.
    ///
    /// # Errors
    ///
    /// Returns an `argument` error when the string is not a game record
    /// (not JSON, or a malformed record), or a `state` error when the record
    /// does not fit the loaded scenario: another scenario id, an unknown or
    /// illegal action, or a different final state. The message is the core
    /// one, prefixed by the JSON path inside the record when there is one.
    /// The current game is then unchanged.
    pub fn load_record(&mut self, record: &str) -> Result<(), EngineError> {
        let value: Value = serde_json::from_str(record)
            .map_err(|err| EngineError::argument(&format!("not a game record: {err}")))?;
        let parsed = GameRecord::from_value(&value)
            .map_err(|err| EngineError::argument(&err.to_string()))?;
        let actions = parsed
            .action_indices(self.engine.scenario())
            .map_err(|err: RecordError| EngineError::state(&err.to_string()))?;
        let mut engine = self.engine.clone();
        engine.reset(parsed.seed);
        for (position, &action) in actions.iter().enumerate() {
            engine
                .step(action)
                .map_err(|err| EngineError::state(&format!("actions[{position}]: {err}")))?;
        }
        if parsed
            .final_state
            .is_some_and(|expected| &expected != engine.state())
        {
            return Err(EngineError::state("final state differs from the recording"));
        }
        self.engine = engine;
        self.history = Some(History {
            seed: parsed.seed,
            actions,
        });
        Ok(())
    }
}

/// Parses a seed written as a decimal `u64` string.
fn parse_seed(seed: &str) -> Result<u64, EngineError> {
    if seed.is_empty() || !seed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(EngineError::argument(&format!(
            "seed {seed:?} is not a decimal u64 string"
        )));
    }
    seed.parse()
        .map_err(|_| EngineError::argument(&format!("seed {seed:?} does not fit in a u64")))
}

#[cfg(test)]
mod tests {
    use super::parse_seed;
    use crate::error::ErrorKind;

    #[test]
    fn seeds_are_decimal_u64_strings() {
        assert_eq!(parse_seed("0"), Ok(0));
        assert_eq!(parse_seed("18446744073709551615"), Ok(u64::MAX));
        for bad in ["", "-1", "+1", " 1", "0x10", "1e3", "18446744073709551616"] {
            let err = parse_seed(bad).expect_err(bad);
            assert_eq!(err.kind, ErrorKind::Argument, "{bad:?}");
        }
    }
}
