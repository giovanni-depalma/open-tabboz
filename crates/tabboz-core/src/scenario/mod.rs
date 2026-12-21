//! Loading scenario files into typed, validated definitions.
//!
//! [`Scenario::from_json_str`] is the only way to build a [`Scenario`]: it
//! reads the JSON strictly, enforces every constraint of
//! `schemas/scenario.schema.json`, resolves stat and item references, and
//! applies the semantic rules of `docs/scenario-format.md` (unique ids,
//! stat bounds, a valid initial state), returning a
//! [`ScenarioError`](crate::ScenarioError) with the JSON path of the first
//! problem found.

mod decode;
pub(crate) mod eval;
mod json;
mod model;
mod validate;

pub use eval::Blocker;
pub(crate) use json::MAX_INT;
pub(crate) use model::item_index;
#[cfg(test)]
pub(crate) use model::stat_index;
pub(crate) use model::status_index;
pub use model::{
    Action, ActionId, ActionScaling, AppliesTo, Card, CardId, Condition, Deck, DeckId, Effects,
    EventId, EventScaling, Feed, Image, Item, ItemEffects, ItemId, ItemIndex, LayerId, Op,
    Portrait, RandomEvent, Reward, Scenario, ScenarioId, ScenarioStatus, Stat, StatId, StatIndex,
    StatMap, StatusId, StatusIndex, Subject, TagId, Termination, ValueLabel, WeightModifier,
    WeightedOutcome,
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
    /// unsupported or retired `schema_version` (anything but `"5"`),
    /// references an undeclared stat, item, tag, status, or event,
    /// declares an id twice in the same collection, lists a tag, a status,
    /// a scaled stat, or a scaled event twice, has an empty scaling list or
    /// a `percent` outside `0..=10000`, breaks a feed bound (`feed` without
    /// `cards` or the reverse, more than 65536 cards, a card `weight`
    /// outside `0..=65535`, a weight modifier without conditions, or a
    /// `feed.size` above the number of cards), references an undeclared
    /// card or deck, or breaks a semantic rule: a stat with `min >= max` or
    /// `initial` outside `[min, max]`, an event with no content, a
    /// status both applied and cleared by one source, an event
    /// without exactly one of `probability` and `deck` or with deck fields
    /// but no `deck`, a deck named by no event or by more than 65536, a
    /// scaled deck event, a `failure` or
    /// `victory` condition already true in the initial state, no legal
    /// action in the initial state (without a feed), a card with no free
    /// reaction or no always-eligible card (with a feed), or nothing
    /// observable.
    pub fn from_json_str(text: &str) -> Result<Self, ScenarioError> {
        let scenario = decode::scenario(&json::parse(text)?)?;
        validate::initial_state(&scenario)?;
        Ok(scenario)
    }
}
