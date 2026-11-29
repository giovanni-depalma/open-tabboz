//! The engine session behind `WasmEngine`, in plain Rust.
//!
//! [`Session`] holds the core engine and returns the boundary types, so the
//! whole translation layer can be tested natively and on `wasm32` with the
//! same code. It contains no game rules: every method delegates to
//! [`SimulationEngine`] and converts the result.

use tabboz_core::{GameState as CoreState, Scenario, SimulationEngine};

use crate::boundary::{ActionMask, Blockers, GameState, StepResult, mirror};
use crate::error::EngineError;
use crate::view::ScenarioView;

/// A loaded scenario and its running game.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    engine: SimulationEngine,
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
    /// # Errors
    ///
    /// Returns a `state` error when the string is not a saved game or does
    /// not fit the loaded scenario; the current game is then unchanged.
    pub fn load_state(&mut self, saved: &str) -> Result<(), EngineError> {
        let state: CoreState = serde_json::from_str(saved)
            .map_err(|err| EngineError::state(&format!("not a saved game: {err}")))?;
        self.engine.load_state(state)?;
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
