//! Game records: a played game as plain data, shared by the adapters.
//!
//! A [`GameRecord`] holds what is needed to replay a game: the scenario id,
//! the seed, the ids of the actions taken, and optionally the state reached.
//! It serializes as the JSON object documented in `docs/game-record.md`:
//! `format` (always `1`), `scenario`, `seed` (a decimal string, so that
//! every `u64` survives JSON readers limited to 53-bit integers), `actions`,
//! and `final_state` (left out when there is none). Unknown fields are
//! rejected.
//!
//! The record names no stat, action, or item of its own: action ids are
//! resolved against the scenario by [`GameRecord::action_indices`]. Taking
//! the actions (and checking that each one is legal) stays with the caller,
//! through [`SimulationEngine`](crate::SimulationEngine).

use std::fmt;

use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::engine::GameState;
use crate::scenario::Scenario;

/// Version of the record layout written by [`GameRecord`]'s serializer.
const FORMAT: u64 = 1;

/// The top-level fields a record may have.
const FIELDS: [&str; 5] = ["format", "scenario", "seed", "actions", "final_state"];

/// A recorded game: scenario id, seed, action ids, and the state reached.
///
/// Build one with [`GameRecord::new`] while playing, or parse one with
/// [`GameRecord::from_value`] (also used by its `Deserialize` impl).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "Value")]
pub struct GameRecord {
    /// Id of the scenario the game was played on.
    pub scenario: String,
    /// Seed the episode was reset with.
    pub seed: u64,
    /// Ids of the actions taken, in order.
    pub actions: Vec<String>,
    /// State after the last action, if recorded.
    pub final_state: Option<GameState>,
}

impl GameRecord {
    /// Records a game of `scenario` reset with `seed`, in which the actions
    /// at `actions` (indices into [`Scenario::actions`]) were taken and
    /// `state` was reached.
    ///
    /// # Panics
    ///
    /// Panics if an index in `actions` is not an action of `scenario`; the
    /// indices come from steps the engine accepted, so they always are.
    #[must_use]
    pub fn new(scenario: &Scenario, seed: u64, actions: &[usize], state: &GameState) -> Self {
        Self {
            scenario: scenario.id().as_str().to_owned(),
            seed,
            actions: actions
                .iter()
                .map(|index| scenario.actions()[*index].id().as_str().to_owned())
                .collect(),
            final_state: Some(state.clone()),
        }
    }

    /// Parses a record from its JSON value.
    ///
    /// A `final_state` of `null` is the same as no `final_state`. The state
    /// is checked only for its shape, as when deserializing a [`GameState`].
    ///
    /// # Errors
    ///
    /// Returns a [`RecordError`] when `value` is not an object, has an
    /// unknown or missing field, declares a format other than `1`, has a
    /// seed that is not a decimal string of a `u64`, or has a field of the
    /// wrong type.
    pub fn from_value(value: &Value) -> Result<Self, RecordError> {
        let fields = value.as_object().ok_or(RecordError::NotAnObject)?;
        if let Some(key) = fields.keys().find(|key| !FIELDS.contains(&key.as_str())) {
            return Err(RecordError::UnknownField(key.clone()));
        }
        let format = field(fields, "format")?;
        if format.as_u64() != Some(FORMAT) {
            return Err(RecordError::UnsupportedFormat(format.to_string()));
        }
        let scenario = field(fields, "scenario")?
            .as_str()
            .ok_or_else(|| wrong_type("scenario", "a string"))?
            .to_owned();
        let seed = field(fields, "seed")?
            .as_str()
            .and_then(|text| text.parse::<u64>().ok())
            .ok_or(RecordError::BadSeed)?;
        let actions = field(fields, "actions")?
            .as_array()
            .ok_or_else(|| wrong_type("actions", "an array of action ids"))?
            .iter()
            .enumerate()
            .map(|(position, id)| {
                id.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| wrong_type(&format!("actions[{position}]"), "an action id"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let final_state = match fields.get("final_state") {
            None | Some(Value::Null) => None,
            Some(state) => Some(
                GameState::deserialize(state)
                    .map_err(|error| RecordError::InvalidState(error.to_string()))?,
            ),
        };
        Ok(Self {
            scenario,
            seed,
            actions,
            final_state,
        })
    }

    /// Checks that the record was made on `scenario` and returns the index
    /// in [`Scenario::actions`] of each recorded action, in order.
    ///
    /// # Errors
    ///
    /// Returns [`RecordError::WrongScenario`] when the record names another
    /// scenario, or [`RecordError::UnknownAction`] for the first action id
    /// the scenario does not define.
    pub fn action_indices(&self, scenario: &Scenario) -> Result<Vec<usize>, RecordError> {
        let expected = scenario.id().as_str();
        if self.scenario != expected {
            return Err(RecordError::WrongScenario {
                recorded: self.scenario.clone(),
                expected: expected.to_owned(),
            });
        }
        self.actions
            .iter()
            .enumerate()
            .map(|(position, id)| {
                scenario
                    .action_index(id)
                    .ok_or_else(|| RecordError::UnknownAction {
                        position,
                        id: id.clone(),
                    })
            })
            .collect()
    }
}

impl Serialize for GameRecord {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        /// The serialized layout; field order is the documented one.
        #[derive(Serialize)]
        struct Wire<'a> {
            format: u64,
            scenario: &'a str,
            seed: String,
            actions: &'a [String],
            #[serde(skip_serializing_if = "Option::is_none")]
            final_state: Option<&'a GameState>,
        }
        Wire {
            format: FORMAT,
            scenario: &self.scenario,
            seed: self.seed.to_string(),
            actions: &self.actions,
            final_state: self.final_state.as_ref(),
        }
        .serialize(serializer)
    }
}

impl TryFrom<Value> for GameRecord {
    type Error = RecordError;

    fn try_from(value: Value) -> Result<Self, RecordError> {
        Self::from_value(&value)
    }
}

/// Returns the field `key` of a record, or [`RecordError::MissingField`].
fn field<'a>(fields: &'a Map<String, Value>, key: &'static str) -> Result<&'a Value, RecordError> {
    fields.get(key).ok_or(RecordError::MissingField(key))
}

/// Builds a [`RecordError::WrongType`].
fn wrong_type(path: &str, expected: &'static str) -> RecordError {
    RecordError::WrongType {
        path: path.to_owned(),
        expected,
    }
}

/// Why a record could not be parsed or does not fit a scenario.
///
/// Each message starts with the JSON path of the offending field inside the
/// record when there is one, e.g. `actions[3]: unknown action "x"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordError {
    /// The record is not a JSON object.
    NotAnObject,
    /// The record has a top-level field the format does not define.
    UnknownField(String),
    /// A required field is missing.
    MissingField(&'static str),
    /// `format` is not `1`; holds the value found, as JSON.
    UnsupportedFormat(String),
    /// `seed` is not a decimal string of an unsigned 64-bit integer.
    BadSeed,
    /// A field has the wrong JSON type.
    WrongType {
        /// Path of the field inside the record (`actions[2]`).
        path: String,
        /// What was expected there (`an action id`).
        expected: &'static str,
    },
    /// `final_state` is not a valid game state; holds the reason.
    InvalidState(String),
    /// The record was made on another scenario.
    WrongScenario {
        /// The scenario id in the record.
        recorded: String,
        /// The id of the scenario it was checked against.
        expected: String,
    },
    /// An action id the scenario does not define.
    UnknownAction {
        /// 0-based position in `actions`.
        position: usize,
        /// The unknown id.
        id: String,
    },
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAnObject => f.write_str("expected a JSON object at the top level"),
            Self::UnknownField(key) => write!(f, "{key}: unknown field"),
            Self::MissingField(key) => write!(f, "missing field {key:?}"),
            Self::UnsupportedFormat(found) => {
                write!(f, "format: unsupported record format {found}")
            }
            Self::BadSeed => {
                f.write_str("seed: expected a decimal string of an unsigned 64-bit integer")
            }
            Self::WrongType { path, expected } => write!(f, "{path}: expected {expected}"),
            Self::InvalidState(reason) => write!(f, "final_state: {reason}"),
            Self::WrongScenario { recorded, expected } => {
                write!(f, "recorded for scenario {recorded:?}, not {expected:?}")
            }
            Self::UnknownAction { position, id } => {
                write!(f, "actions[{position}]: unknown action {id:?}")
            }
        }
    }
}

impl std::error::Error for RecordError {}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{GameRecord, RecordError};
    use crate::{Scenario, SimulationEngine};

    fn scenario() -> Scenario {
        let document = json!({
            "schema_version": "3", "id": "fixture", "name": "Fixture", "locale": "en",
            "max_steps": 5,
            "stats": [ { "id": "alpha", "label": "Alpha", "min": 0, "max": 10, "initial": 5 } ],
            "actions": [
                { "id": "wait", "label": "Wait" },
                { "id": "push", "label": "Push", "effects": { "alpha": 1 } }
            ]
        });
        Scenario::from_json_str(&document.to_string()).expect("fixture loads")
    }

    /// Plays `actions` on the fixture with `seed` and records the game.
    fn played(seed: u64, actions: &[usize]) -> GameRecord {
        let scenario = scenario();
        let mut engine = SimulationEngine::new(scenario.clone());
        engine.reset(seed);
        for index in actions {
            engine.step(*index).expect("legal action");
        }
        GameRecord::new(&scenario, seed, actions, engine.state())
    }

    fn parse(value: &Value) -> Result<GameRecord, String> {
        GameRecord::from_value(value).map_err(|error| error.to_string())
    }

    #[test]
    fn round_trip() {
        let record = played(7, &[1, 0, 1]);
        assert_eq!(record.scenario, "fixture");
        assert_eq!(record.actions, ["push", "wait", "push"]);
        let value = serde_json::to_value(&record).expect("serializes");
        assert_eq!(value["format"], 1);
        assert_eq!(value["actions"], json!(["push", "wait", "push"]));
        assert_eq!(GameRecord::from_value(&value), Ok(record.clone()));
        let text = serde_json::to_string(&record).expect("serializes");
        let back: GameRecord = serde_json::from_str(&text).expect("deserializes");
        assert_eq!(back, record);
        assert_eq!(back.action_indices(&scenario()), Ok(vec![1, 0, 1]));
    }

    #[test]
    fn final_state_is_optional() {
        let mut record = played(3, &[0]);
        record.final_state = None;
        let value = serde_json::to_value(&record).expect("serializes");
        assert!(value.get("final_state").is_none(), "{value}");
        assert_eq!(GameRecord::from_value(&value), Ok(record.clone()));
        let mut with_null = value;
        with_null["final_state"] = Value::Null;
        assert_eq!(GameRecord::from_value(&with_null), Ok(record));
    }

    #[test]
    fn seed_is_a_decimal_string() {
        let record = played(u64::MAX, &[]);
        let value = serde_json::to_value(&record).expect("serializes");
        assert_eq!(value["seed"], json!("18446744073709551615"));
        assert_eq!(GameRecord::from_value(&value).map(|r| r.seed), Ok(u64::MAX));

        let message = "seed: expected a decimal string of an unsigned 64-bit integer";
        for seed in [
            json!(7),
            json!("-1"),
            json!("18446744073709551616"),
            json!("x"),
        ] {
            let mut bad = value.clone();
            bad["seed"] = seed;
            assert_eq!(GameRecord::from_value(&bad), Err(RecordError::BadSeed));
            assert_eq!(parse(&bad), Err(message.to_owned()));
        }
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let mut value = serde_json::to_value(played(1, &[])).expect("serializes");
        value["comment"] = json!("hi");
        assert_eq!(parse(&value), Err("comment: unknown field".to_owned()));
        let text = value.to_string();
        let error = serde_json::from_str::<GameRecord>(&text).expect_err("rejected");
        assert!(
            error.to_string().contains("comment: unknown field"),
            "{error}"
        );
    }

    #[test]
    fn unsupported_format_is_rejected() {
        let mut value = serde_json::to_value(played(1, &[])).expect("serializes");
        value["format"] = json!(2);
        assert_eq!(
            parse(&value),
            Err("format: unsupported record format 2".to_owned())
        );
        value["format"] = json!("1");
        assert_eq!(
            parse(&value),
            Err("format: unsupported record format \"1\"".to_owned())
        );
    }

    #[test]
    fn malformed_records_are_rejected() {
        let valid = serde_json::to_value(played(1, &[0])).expect("serializes");
        assert_eq!(
            parse(&json!([])),
            Err("expected a JSON object at the top level".to_owned())
        );
        let cases = [
            ("scenario", Value::Null, "scenario: expected a string"),
            (
                "actions",
                json!("wait"),
                "actions: expected an array of action ids",
            ),
            (
                "actions",
                json!(["wait", 3]),
                "actions[1]: expected an action id",
            ),
        ];
        for (key, replacement, message) in cases {
            let mut bad = valid.clone();
            bad[key] = replacement;
            assert_eq!(parse(&bad), Err(message.to_owned()), "{key}");
        }
        let mut missing = valid.clone();
        missing.as_object_mut().expect("object").remove("actions");
        assert_eq!(parse(&missing), Err("missing field \"actions\"".to_owned()));
        let mut bad_state = valid;
        bad_state["final_state"] = json!({ "step": "one" });
        let message = parse(&bad_state).expect_err("rejected");
        assert!(message.starts_with("final_state: "), "{message}");
    }

    #[test]
    fn wrong_scenario_is_rejected() {
        let mut record = played(1, &[0]);
        record.scenario = "other".to_owned();
        let error = record.action_indices(&scenario()).expect_err("rejected");
        assert_eq!(
            error.to_string(),
            "recorded for scenario \"other\", not \"fixture\""
        );
    }

    #[test]
    fn unknown_action_is_rejected() {
        let mut record = played(1, &[0, 1]);
        record.actions.push("nap".to_owned());
        let error = record.action_indices(&scenario()).expect_err("rejected");
        assert_eq!(
            error,
            RecordError::UnknownAction {
                position: 2,
                id: "nap".to_owned()
            }
        );
        assert_eq!(error.to_string(), "actions[2]: unknown action \"nap\"");
    }
}
