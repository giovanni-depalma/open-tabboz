//! The error thrown to JavaScript.

use serde::{Deserialize, Serialize};
use tabboz_core::{InvalidActionError, ScenarioError, StateError};
use tsify::Tsify;

/// An error thrown by `WasmEngine`, as a plain object.
///
/// The core error types are not serializable and the UI only shows their
/// text, so this is built from their `Display` (and, for scenario errors,
/// their JSON path). It is the documented exception to the serde round trip
/// of ADR-0002: a new core error variant changes only the message, never the
/// shape of this object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
pub struct EngineError {
    /// Which kind of input was rejected.
    pub kind: ErrorKind,
    /// A human-readable message, in English.
    pub message: String,
    /// For a scenario error, the JSON path of the offending value (empty
    /// for the document root).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub path: Option<String>,
}

/// Which kind of input an [`EngineError`] rejects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// The scenario JSON failed to load.
    Scenario,
    /// A saved game failed to load, a game record does not fit the
    /// scenario or does not replay, or the game's history is unknown (after
    /// `loadState`) so it cannot be recorded.
    State,
    /// The action index is out of range or not legal, or the episode ended.
    Action,
    /// An argument is malformed, for example a seed that is not a decimal
    /// `u64` string, or a string that is not a game record.
    Argument,
    /// The engine output did not match the boundary types. The conformance
    /// tests keep this from happening in a release.
    Internal,
}

impl EngineError {
    fn new(kind: ErrorKind, message: String) -> Self {
        Self {
            kind,
            message,
            path: None,
        }
    }

    /// Builds an `argument` error.
    #[must_use]
    pub fn argument(message: &str) -> Self {
        Self::new(ErrorKind::Argument, message.to_owned())
    }

    /// Builds a `state` error from a message (a saved game that is not the
    /// JSON of a game state).
    #[must_use]
    pub fn state(message: &str) -> Self {
        Self::new(ErrorKind::State, message.to_owned())
    }

    /// Builds an `internal` error.
    #[must_use]
    pub fn internal(message: &str) -> Self {
        Self::new(ErrorKind::Internal, message.to_owned())
    }
}

impl From<ScenarioError> for EngineError {
    fn from(error: ScenarioError) -> Self {
        Self {
            kind: ErrorKind::Scenario,
            message: error.kind.to_string(),
            path: Some(error.path.to_string()),
        }
    }
}

impl From<StateError> for EngineError {
    fn from(error: StateError) -> Self {
        Self::new(ErrorKind::State, error.to_string())
    }
}

impl From<InvalidActionError> for EngineError {
    fn from(error: InvalidActionError) -> Self {
        Self::new(ErrorKind::Action, error.to_string())
    }
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.path {
            Some(path) => write!(f, "{path}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for EngineError {}
