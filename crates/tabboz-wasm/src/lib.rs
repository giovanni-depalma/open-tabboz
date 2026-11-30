//! WebAssembly bindings for `tabboz-core`.
//!
//! This crate only translates data between JavaScript and the engine; it
//! contains no game rules. [`WasmEngine`] wraps a [`Session`], which does the
//! translation in plain Rust so it can be tested natively. The values it
//! returns are the mirror types of [`boundary`], whose TypeScript
//! declarations are generated into the `wasm-pack` output (ADR-0002,
//! *Boundary contract*).
//!
//! Strings carry every value that a JavaScript `number` can't hold exactly:
//! seeds are decimal `u64` strings, saved games are opaque strings, game
//! records are JSON strings (`docs/game-record.md`), and stat change deltas
//! are decimal strings. Errors are thrown as [`EngineError`]
//! objects.

pub mod boundary;
pub mod error;
pub mod session;
pub mod view;

use tsify::{Ts, Tsify};
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::wasm_bindgen;

use boundary::{ActionMask, Blockers, GameState, StepResult};
pub use error::{EngineError, ErrorKind};
pub use session::Session;
use view::ScenarioView;

/// Returns the version of the underlying `tabboz-core` engine.
#[wasm_bindgen]
#[must_use]
pub fn version() -> String {
    tabboz_core::version().to_owned()
}

/// Converts an error into the plain object thrown to JavaScript.
fn throw(error: &EngineError) -> JsValue {
    serde_wasm_bindgen::to_value(error).unwrap_or_else(|_| JsValue::from_str(&error.to_string()))
}

/// Converts a boundary value into its typed JavaScript value.
fn to_js<T: Tsify + serde::Serialize>(value: &T) -> Result<Ts<T>, JsValue> {
    value.into_ts().map_err(|err| {
        throw(&EngineError::internal(&format!(
            "cannot convert to JS: {err}"
        )))
    })
}

/// A loaded scenario and its running game, for JavaScript.
///
/// Every method that can fail throws an `EngineError` object.
#[wasm_bindgen]
#[derive(Debug)]
pub struct WasmEngine {
    session: Session,
}

#[wasm_bindgen]
impl WasmEngine {
    /// Loads and validates a scenario from its JSON text. The game starts as
    /// after `reset("0")`.
    ///
    /// # Errors
    ///
    /// Throws a `scenario` error, with the JSON path of the offending value,
    /// when the scenario does not load.
    #[wasm_bindgen(constructor)]
    pub fn new(scenario_json: &str) -> Result<WasmEngine, JsValue> {
        Session::new(scenario_json)
            .map(|session| Self { session })
            .map_err(|err| throw(&err))
    }

    /// Starts a new game from a seed written as a decimal `u64` string, and
    /// returns its initial state.
    ///
    /// # Errors
    ///
    /// Throws an `argument` error when the seed is not a decimal `u64`
    /// string.
    pub fn reset(&mut self, seed: &str) -> Result<Ts<GameState>, JsValue> {
        to_js(&self.session.reset(seed).map_err(|err| throw(&err))?)
    }

    /// Takes the action at index `action` and returns the step result.
    ///
    /// `action` should be a non-negative integer index, as from the action
    /// mask: the wasm-bindgen glue truncates a fractional number and wraps a
    /// negative one (which is then out of range).
    ///
    /// # Errors
    ///
    /// Throws an `action` error when the index is out of range, the action
    /// is not legal, or the episode has ended.
    pub fn step(&mut self, action: usize) -> Result<Ts<StepResult>, JsValue> {
        to_js(&self.session.step(action).map_err(|err| throw(&err))?)
    }

    /// Returns whether each action is legal now, in declaration order.
    ///
    /// # Errors
    ///
    /// Throws an `internal` error if the mask cannot be converted.
    #[wasm_bindgen(js_name = actionMask)]
    pub fn action_mask(&self) -> Result<Ts<ActionMask>, JsValue> {
        to_js(&self.session.action_mask())
    }

    /// Returns why the action at index `action` is not legal now; empty when
    /// it is legal.
    ///
    /// # Errors
    ///
    /// Throws an `action` error when the episode has ended or the index is
    /// out of range.
    pub fn blockers(&self, action: usize) -> Result<Ts<Blockers>, JsValue> {
        to_js(&self.session.blockers(action).map_err(|err| throw(&err))?)
    }

    /// Returns the current state, for display.
    ///
    /// # Errors
    ///
    /// Throws an `internal` error on a boundary type mismatch.
    pub fn state(&self) -> Result<Ts<GameState>, JsValue> {
        to_js(&self.session.state().map_err(|err| throw(&err))?)
    }

    /// Returns the presentation data of the loaded scenario: labels, texts,
    /// stat bounds, and the locale. The UI reads player-facing strings from
    /// it, never from the raw scenario JSON.
    ///
    /// # Errors
    ///
    /// Throws an `internal` error on a boundary type mismatch.
    #[wasm_bindgen(js_name = scenarioView)]
    pub fn scenario_view(&self) -> Result<Ts<ScenarioView>, JsValue> {
        to_js(&self.session.scenario_view().map_err(|err| throw(&err))?)
    }

    /// Returns the current game as an opaque string for `loadState`.
    ///
    /// # Errors
    ///
    /// Throws an `internal` error if the state cannot be serialized.
    #[wasm_bindgen(js_name = saveState)]
    pub fn save_state(&self) -> Result<String, JsValue> {
        self.session.save_state().map_err(|err| throw(&err))
    }

    /// Restores a game saved by `saveState`. On error the current game is
    /// unchanged.
    ///
    /// A saved game holds no history: after it loads, `record()` throws a
    /// `state` error until the next `reset` or `loadRecord`. Store a record
    /// instead when the game must stay exportable.
    ///
    /// # Errors
    ///
    /// Throws a `state` error when the string is not a saved game or does
    /// not fit the loaded scenario.
    #[wasm_bindgen(js_name = loadState)]
    pub fn load_state(&mut self, saved: &str) -> Result<(), JsValue> {
        self.session.load_state(saved).map_err(|err| throw(&err))
    }

    /// Returns the current game as a game record, the JSON that
    /// `tabboz replay` reads (`docs/game-record.md`): scenario id, seed,
    /// action ids, and the current state as `final_state`.
    ///
    /// # Errors
    ///
    /// Throws a `state` error after `loadState`, whose saved game has no
    /// history.
    pub fn record(&self) -> Result<String, JsValue> {
        self.session.record().map_err(|err| throw(&err))
    }

    /// Restores a game, and its history, from a record by replaying its
    /// actions from its seed. The state reached must equal the record's
    /// `final_state` when it has one. On error the current game is
    /// unchanged.
    ///
    /// # Errors
    ///
    /// Throws an `argument` error when the string is not a game record, or a
    /// `state` error when the record was made on another scenario, names an
    /// unknown or illegal action, or reaches another final state.
    #[wasm_bindgen(js_name = loadRecord)]
    pub fn load_record(&mut self, record: &str) -> Result<(), JsValue> {
        self.session.load_record(record).map_err(|err| throw(&err))
    }
}

#[cfg(test)]
mod tests {
    use super::version;

    #[test]
    fn version_matches_core() {
        assert_eq!(version(), tabboz_core::version());
    }
}
