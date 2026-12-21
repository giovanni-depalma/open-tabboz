//! The presentation view of a loaded scenario, as returned by
//! `WasmEngine.scenarioView`.
//!
//! The web game shows labels, descriptions, texts, stat bounds, and the
//! locale; it reads them from this view, never from the raw scenario JSON,
//! so their TypeScript types are generated like the other boundary types
//! (ADR-0002, *Boundary contract*). The view holds data only: no condition,
//! effect, price, weight, or probability, which stay inside the engine and
//! reach the UI through step results and blockers.
//!
//! A list that is empty is left out, like the optional fields of the other
//! boundary types, so the generated declaration marks it optional.
//!
//! # Images
//!
//! The cover, the portrait, and the pictures of actions, outcomes, items,
//! statuses, cards, and events cross as data only: the `src` path, the text
//! alternative, and the portrait layer, exactly as the scenario declares
//! them. The view never reads, checks, or resolves the image files; the
//! web game loads them, and no rule depends on them.
//!
//! # A projection, built by a serde round trip
//!
//! Like the mirror types of [`boundary`](crate::boundary), the view is the
//! core's serialized `Scenario` read back through [`mirror`](crate::boundary::mirror),
//! with no hand-written conversion. Unlike them, it deliberately drops most
//! fields, so it does **not** reject unknown fields: a new core field the UI
//! doesn't need must not break the bindings. Drift is caught in two other
//! ways instead:
//!
//! - a key the core always writes is required here, even when its value is
//!   optional (`description`, `text`, `acquires`, `duration`), so a core
//!   rename fails the round trip;
//! - the `scenario_view` tests compare every field of the view with the core
//!   accessors for every golden and shipped scenario, which also covers the
//!   keys the core omits when empty.
//!
//! # 64-bit integers
//!
//! Every integer here crosses as a JavaScript `number`, because the scenario
//! format bounds it to `±(2^53 - 1)`: stat `min`, `max`, and `initial` and
//! the `value` of a value label are format *int*s; `max_steps`, `max_owned`,
//! and `duration` are positive *int*s; the feed `size` is at most 65536;
//! `card`, `answers`, and `acquires` are indices into lists of the
//! scenario. A format change that lifts one of these bounds must revisit
//! this list.

use serde::{Deserialize, Deserializer, Serialize};
use tsify::Tsify;

/// Reads an optional value whose key must be present: `null` is `None`, a
/// missing key is an error (serde would otherwise read it as `None`).
fn required<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

/// The presentation data of a scenario, in declaration order everywhere, so
/// that the indices of step results, blockers, and the state index these
/// lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
pub struct ScenarioView {
    /// The scenario id.
    pub id: String,
    /// The scenario title.
    pub name: String,
    /// The blurb shown before the game starts; `undefined` when none.
    #[serde(deserialize_with = "required")]
    pub description: Option<String>,
    /// The cover picture of the scenario; absent when none. Presentation
    /// only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub image: Option<ImageView>,
    /// The layered portrait of the player character; absent when none.
    /// Presentation only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub portrait: Option<PortraitView>,
    /// The BCP 47 tag of every player-facing string of the scenario.
    pub locale: String,
    /// The number of steps after which a running episode is truncated.
    pub max_steps: u64,
    /// The stats.
    pub stats: Vec<StatView>,
    /// The actions; action `k` is the one `step(k)` takes.
    pub actions: Vec<ActionView>,
    /// The items.
    pub items: Vec<ItemView>,
    /// The statuses; absent when the scenario declares none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub statuses: Vec<StatusView>,
    /// The feed, when the scenario has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub feed: Option<FeedView>,
    /// The feed cards; absent exactly when the scenario has no feed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub cards: Vec<CardView>,
    /// The random events.
    pub events: Vec<EventView>,
}

/// The presentation data of a stat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
pub struct StatView {
    /// The stat id.
    pub id: String,
    /// The player-facing label.
    pub label: String,
    /// The smallest value.
    pub min: i64,
    /// The largest value.
    pub max: i64,
    /// The value at reset.
    pub initial: i64,
    /// Whether the stat is part of the observation; a hidden stat is not
    /// meant to be shown to the player.
    pub observable: bool,
    /// Whether the front end lists the stat with the others. An unlisted
    /// stat is observable and is still named where it explains something,
    /// such as a blocker. Presentation only.
    pub listed: bool,
    /// The player-facing names of some of the stat's values, in declaration
    /// order; absent when the scenario names none. Presentation only: the
    /// UI shows the name of the current value in place of the number.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub value_labels: Vec<ValueLabelView>,
}

/// The player-facing name of one value of a stat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
pub struct ValueLabelView {
    /// The named value, within the stat's `[min, max]`.
    pub value: i64,
    /// The name, in the scenario locale.
    pub label: String,
}

/// The presentation data of an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
pub struct ActionView {
    /// The action id.
    pub id: String,
    /// The player-facing label.
    pub label: String,
    /// The player-facing description; `undefined` when none.
    #[serde(deserialize_with = "required")]
    pub description: Option<String>,
    /// The tags the action carries; absent when none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub tags: Vec<String>,
    /// The index of the card the action reacts to; `undefined` for an action
    /// of the static menu.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub card: Option<usize>,
    /// The index of the event the action answers; `undefined` when it
    /// declares none. Presentation only: the UI may show a legal answer
    /// together with its event, apart from the static menu.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub answers: Option<usize>,
    /// The index of the item the action acquires; `undefined` when none.
    #[serde(deserialize_with = "required")]
    pub acquires: Option<usize>,
    /// The picture of the action; absent when none. Presentation only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub image: Option<ImageView>,
    /// The alternative results of the action; absent when it has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub outcomes: Vec<OutcomeView>,
}

/// The presentation data of an action or event outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
pub struct OutcomeView {
    /// The narrative shown when the outcome is chosen; `undefined` when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub text: Option<String>,
    /// The picture of the outcome; absent when none. Presentation only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub image: Option<ImageView>,
}

/// The presentation data of an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
pub struct ItemView {
    /// The item id.
    pub id: String,
    /// The player-facing label.
    pub label: String,
    /// The player-facing description; `undefined` when none.
    #[serde(deserialize_with = "required")]
    pub description: Option<String>,
    /// The largest owned count.
    pub max_owned: u64,
    /// Whether the owned count is part of the observation.
    pub observable: bool,
    /// The picture of the item; its `layer`, if any, places it on the
    /// portrait; absent when none. Presentation only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub image: Option<ImageView>,
}

/// The presentation data of a status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
pub struct StatusView {
    /// The status id.
    pub id: String,
    /// The player-facing label.
    pub label: String,
    /// The player-facing description; `undefined` when none.
    #[serde(deserialize_with = "required")]
    pub description: Option<String>,
    /// The number of steps the status lasts once applied; `undefined` for a
    /// permanent status.
    #[serde(deserialize_with = "required")]
    pub duration: Option<u64>,
    /// Whether the status value is part of the observation.
    pub observable: bool,
    /// Whether the front end may show the status prominently, such as the
    /// player's rank. Presentation only; a headline status is observable.
    pub headline: bool,
    /// The picture of the status; its `layer`, if any, places it on the
    /// portrait; absent when none. Presentation only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub image: Option<ImageView>,
}

/// The presentation data of the feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
pub struct FeedView {
    /// The number of slots.
    pub size: usize,
}

/// The presentation data of a feed card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
pub struct CardView {
    /// The card id.
    pub id: String,
    /// The player-facing label.
    pub label: String,
    /// The content shown while the card is in the feed; `undefined` when
    /// none.
    #[serde(deserialize_with = "required")]
    pub text: Option<String>,
    /// The picture of the card; absent when none. Presentation only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub image: Option<ImageView>,
}

/// The presentation data of a random event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
pub struct EventView {
    /// The event id.
    pub id: String,
    /// The player-facing label.
    pub label: String,
    /// The narrative shown when the event fires; `undefined` when none.
    #[serde(deserialize_with = "required")]
    pub text: Option<String>,
    /// The picture of the event; absent when none. Presentation only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub image: Option<ImageView>,
    /// The alternative results of the event; absent when it has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub outcomes: Vec<OutcomeView>,
}

/// A picture of a scenario entity, as the scenario declares it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
pub struct ImageView {
    /// The path of the image file, relative to the directory named after
    /// the scenario id next to the scenario file.
    pub src: String,
    /// The text alternative, in the scenario locale.
    pub alt: String,
    /// The id of the portrait layer the image is drawn on; absent when
    /// none. Only item and status images have one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub layer: Option<String>,
}

/// The player character drawn from layers: the base, then, layer by layer
/// from the bottom, the images of owned items and active statuses on that
/// layer, each in declaration order. The view lists the layers only; the
/// web game composes the picture from the state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
pub struct PortraitView {
    /// The image drawn first, under every layer.
    pub base: ImageView,
    /// The ids of the declared layers, from the bottom to the top.
    pub layers: Vec<String>,
}
