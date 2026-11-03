//! Loading scenario files into typed, validated definitions.
//!
//! [`Scenario::from_json_str`] is the only way to build a [`Scenario`]: it
//! reads the JSON strictly, enforces every constraint of
//! `schemas/scenario.schema.json`, and resolves stat and item references,
//! returning a [`ScenarioError`](crate::ScenarioError) with the JSON path of
//! the first problem found.

mod decode;
mod json;
mod model;

pub use model::{
    Action, ActionId, Condition, Effects, EventId, Item, ItemId, ItemIndex, Op, RandomEvent,
    Reward, Scenario, ScenarioId, Stat, StatId, StatIndex, StatMap, Subject, Termination,
};

use crate::error::ScenarioError;

impl Scenario {
    /// Loads a scenario from the text of a scenario file.
    ///
    /// # Errors
    ///
    /// Returns a [`ScenarioError`] naming the JSON path of the first problem
    /// found when the text is not valid JSON, has a duplicate key, breaks a
    /// constraint of the scenario JSON Schema (including integers written
    /// with a fraction or exponent, or outside `±(2^53-1)`), declares an
    /// unsupported `schema_version`, or references an undeclared stat or
    /// item.
    pub fn from_json_str(text: &str) -> Result<Self, ScenarioError> {
        decode::scenario(&json::parse(text)?)
    }
}
