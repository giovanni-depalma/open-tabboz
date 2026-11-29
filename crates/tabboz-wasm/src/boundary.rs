//! Mirror types of the values that cross the JavaScript boundary.
//!
//! Each type mirrors the JSON that `tabboz-core` serializes for the
//! corresponding core value, field for field, and derives the TypeScript
//! declaration through `tsify` (ADR-0002, *Boundary contract*). A core value
//! reaches its mirror only by a serde round trip ([`mirror`]): the core value
//! is serialized, then deserialized into the mirror with unknown fields
//! rejected. A field or variant added to the core output without updating the
//! mirror is therefore an error, which the conformance tests turn into a CI
//! failure. Hand-written conversions are avoided on purpose: several core
//! enums are `#[non_exhaustive]`, so matching them from this crate needs a
//! wildcard arm that would silently absorb a new variant.
//!
//! # 64-bit integers
//!
//! No integer that can leave `±(2^53 - 1)` reaches a JavaScript `number`:
//!
//! - [`StatChange::delta`] is a decimal string. It can be the product of a
//!   passive delta and an owned count, which the scenario format bounds only
//!   separately, so it can exceed `2^53` even in a valid scenario.
//! - Seeds and saved games cross as strings (see `WasmEngine`).
//! - Every other integer here (stat values, indices, steps, owned counts,
//!   status, feed, and cooldown values, condition values, prices) is bounded
//!   by the scenario format to `±(2^53 - 1)`, so it crosses as a `number`. A
//!   format change that lifts one of these bounds must revisit this list.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use tsify::Tsify;

use crate::error::EngineError;

/// Converts a core value into its mirror type by a serde round trip.
///
/// # Errors
///
/// Returns an [`EngineError`] of kind `internal` when the core output does
/// not match the mirror (an unknown or missing field or variant). The
/// conformance tests keep this from happening in a release.
pub fn mirror<C: Serialize, M: DeserializeOwned>(core: &C) -> Result<M, EngineError> {
    serde_json::to_value(core)
        .and_then(serde_json::from_value)
        .map_err(|err| EngineError::internal(&format!("boundary type mismatch: {err}")))
}

/// Reads a JSON integer and keeps it as its decimal string.
fn decimal<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    i64::deserialize(deserializer).map(|value| value.to_string())
}

/// The result of one step, as returned by `WasmEngine.step`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Tsify)]
#[serde(deny_unknown_fields)]
pub struct StepResult {
    /// The observation after the step, in the scenario's observation order.
    pub observation: Vec<i64>,
    /// The index of the item acquired by the action; `undefined` in
    /// JavaScript (`null` in the core JSON) when none was.
    pub acquired: Option<usize>,
    /// Every stat change of the step, in the order the engine applied them.
    pub changes: Vec<StatChange>,
    /// The events that fired, in declaration order.
    pub events: Vec<FiredEvent>,
    /// The index of the action outcome chosen, when the action has outcomes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub action_outcome: Option<usize>,
    /// For each fired event, the index of its chosen outcome, when any fired
    /// event has outcomes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub event_outcomes: Option<Vec<Option<usize>>>,
    /// The scenario reward for the step.
    pub reward: f64,
    /// Whether the step ended the episode by victory or failure.
    pub terminated: bool,
    /// Whether the step ended the episode by reaching `max_steps`.
    pub truncated: bool,
    /// How the episode ended on this step, or `none`.
    pub outcome: Outcome,
    /// Statuses applied on this step, when the scenario declares statuses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub applied: Option<Vec<String>>,
    /// Statuses cleared on this step, when the scenario declares statuses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub cleared: Option<Vec<String>>,
    /// Statuses that expired on this step, when the scenario declares
    /// statuses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub expired: Option<Vec<String>>,
}

/// How a step ended the episode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The victory condition holds.
    Victory,
    /// The failure condition holds.
    Failure,
    /// The episode goes on, or was truncated.
    None,
}

/// One change to one stat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(deny_unknown_fields)]
pub struct StatChange {
    /// What caused the change.
    pub source: ChangeSource,
    /// The index of the changed stat.
    pub stat: usize,
    /// The applied delta as a decimal string (it can exceed `2^53`).
    #[serde(deserialize_with = "decimal")]
    pub delta: String,
    /// The stat value before the change.
    pub before: i64,
    /// The stat value after the change.
    pub after: i64,
}

/// The cause of a stat change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ChangeSource {
    /// The price of an acquired item.
    Price {
        /// The acquired item.
        item: usize,
    },
    /// The action's own effects. (An empty struct variant, not a unit one,
    /// so that serde rejects unknown fields on it too.)
    Action {},
    /// The scenario's per-step effects.
    PerStep {},
    /// The passive effects of an owned item.
    Passive {
        /// The owned item.
        item: usize,
    },
    /// The per-step effects of an active status.
    StatusPassive {
        /// The active status.
        status: usize,
    },
    /// The chosen outcome of the action.
    ActionOutcome {
        /// The index of the outcome in the action's outcomes.
        outcome: usize,
    },
    /// A fired event's effects.
    Event {
        /// The index of the event.
        event: usize,
    },
    /// The chosen outcome of a fired event.
    EventOutcome {
        /// The index of the event.
        event: usize,
        /// The index of the outcome in the event's outcomes.
        outcome: usize,
    },
}

/// An event that fired during a step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(deny_unknown_fields)]
pub struct FiredEvent {
    /// The index of the event in the scenario's events.
    pub index: usize,
    /// The id of the event.
    pub id: String,
    /// The text to show; `undefined` in JavaScript (`null` in the core JSON)
    /// when the event has none.
    pub text: Option<String>,
}

/// The reasons an action is not legal, as returned by `WasmEngine.blockers`.
/// Empty when the action is legal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(transparent)]
pub struct Blockers(pub Vec<Blocker>);

/// One reason an action is not legal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Blocker {
    /// A `requires` condition of the action does not hold.
    Requirement {
        /// What the condition reads.
        subject: Subject,
        /// The comparison.
        op: Op,
        /// The value compared against.
        value: i64,
    },
    /// The acquired item is already owned `max_owned` times.
    MaxOwned {
        /// The acquired item.
        item: usize,
    },
    /// Paying the price would take a stat below its `min`.
    Price {
        /// The acquired item.
        item: usize,
        /// The priced stat.
        stat: usize,
        /// The price for that stat.
        price: i64,
    },
    /// The action reacts to a card that is not in the feed.
    NotInFeed {
        /// The index of the card in the scenario's cards.
        card: usize,
    },
}

/// What a condition reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(rename_all = "snake_case")]
pub enum Subject {
    /// The value of a stat, by index.
    Stat(usize),
    /// The owned count of an item, by index.
    Item(usize),
    /// The value of a status, by index.
    Status(usize),
}

/// A comparison operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Tsify)]
pub enum Op {
    /// `<`
    #[serde(rename = "<")]
    Lt,
    /// `<=`
    #[serde(rename = "<=")]
    Le,
    /// `==`
    #[serde(rename = "==")]
    Eq,
    /// `!=`
    #[serde(rename = "!=")]
    Ne,
    /// `>=`
    #[serde(rename = ">=")]
    Ge,
    /// `>`
    #[serde(rename = ">")]
    Gt,
}

/// The game state, for display, as returned by `WasmEngine.state`.
///
/// To save and restore a game, use `saveState` / `loadState`, which keep the
/// state as an opaque string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(deny_unknown_fields)]
pub struct GameState {
    /// The value of every stat, in declaration order.
    pub stats: Vec<i64>,
    /// The owned count of every item, in declaration order.
    pub items: Vec<u64>,
    /// The value of every status, when the scenario declares statuses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub statuses: Option<Vec<u64>>,
    /// The feed slots (card index + 1, `0` for an empty slot), when the
    /// scenario has a feed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub feed: Option<Vec<u64>>,
    /// The cooldown values of the events with memory, when any event has
    /// memory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub cooldowns: Option<Vec<u64>>,
    /// The number of steps taken.
    pub step: u64,
    /// The PRNG state, as hexadecimal strings.
    pub rng: RngState,
    /// Whether the episode is running or how it ended.
    pub status: Status,
}

/// The PRNG state, as 16-digit hexadecimal strings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(deny_unknown_fields)]
pub struct RngState {
    /// The generator state.
    pub state: String,
    /// The generator increment.
    pub inc: String,
}

/// Whether the episode is running or how it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The episode goes on.
    Running,
    /// The episode ended in victory.
    Victory,
    /// The episode ended in failure.
    Failure,
    /// The episode reached `max_steps`.
    Truncated,
}

/// Whether each action is legal, in declaration order, as returned by
/// `WasmEngine.actionMask`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(transparent)]
pub struct ActionMask(pub Vec<bool>);
