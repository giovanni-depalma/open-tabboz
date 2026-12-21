//! Typed, validated scenario definitions.
//!
//! The model is index-based: after loading, stats, items, and statuses are
//! referred to by their position in declaration order ([`StatIndex`],
//! [`ItemIndex`], [`StatusIndex`]; events, cards, and decks by a plain
//! `usize`), so
//! the engine never looks up a string at run time. Collections keep the
//! declaration order of the file, and every stat-keyed map is stored in stat
//! declaration order, never in JSON key order.
//!
//! Values are only created by [`Scenario::from_json_str`](crate::Scenario::from_json_str),
//! which validates them: the types derive `Serialize` but not `Deserialize`,
//! and their fields are private.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Serialize;

use crate::error::JsonPath;
use crate::rng::Threshold;

macro_rules! id_newtype {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub(crate) fn new(id: String) -> Self {
                Self(id)
            }

            /// Returns the id as written in the scenario.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

id_newtype!(
    /// Id of a scenario.
    ScenarioId
);
id_newtype!(
    /// Id of a stat.
    StatId
);
id_newtype!(
    /// Id of an action.
    ActionId
);
id_newtype!(
    /// Id of an item.
    ItemId
);
id_newtype!(
    /// Id of a random event.
    EventId
);
id_newtype!(
    /// Id of a tag. Tags label actions and have no effect on their own.
    TagId
);
id_newtype!(
    /// Id of a status.
    StatusId
);
id_newtype!(
    /// Id of a feed card.
    CardId
);
id_newtype!(
    /// Id of an event deck.
    DeckId
);
id_newtype!(
    /// Id of a layer of the [`Portrait`].
    LayerId
);

/// Position of a stat in [`Scenario::stats`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct StatIndex(usize);

impl StatIndex {
    /// Returns the 0-based position of the stat in declaration order.
    #[must_use]
    pub fn get(self) -> usize {
        self.0
    }
}

/// Position of an item in [`Scenario::items`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct ItemIndex(usize);

impl ItemIndex {
    /// Returns the 0-based position of the item in declaration order.
    #[must_use]
    pub fn get(self) -> usize {
        self.0
    }
}

/// Position of a status in [`Scenario::statuses`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct StatusIndex(usize);

impl StatusIndex {
    /// Returns the 0-based position of the status in declaration order.
    #[must_use]
    pub fn get(self) -> usize {
        self.0
    }
}

pub(crate) fn status_index(index: usize) -> StatusIndex {
    StatusIndex(index)
}

pub(crate) fn stat_index(index: usize) -> StatIndex {
    StatIndex(index)
}

pub(crate) fn item_index(index: usize) -> ItemIndex {
    ItemIndex(index)
}

/// A map from stats to values, sorted by stat declaration order.
///
/// Each stat appears at most once.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(transparent)]
pub struct StatMap<T>(Vec<(StatIndex, T)>);

impl<T> StatMap<T> {
    /// Builds a map from entries with distinct stats, sorting them by stat.
    pub(crate) fn from_entries(mut entries: Vec<(StatIndex, T)>) -> Self {
        entries.sort_by_key(|(stat, _)| *stat);
        Self(entries)
    }

    /// Returns the entries in stat declaration order.
    #[must_use]
    pub fn entries(&self) -> &[(StatIndex, T)] {
        &self.0
    }

    /// Returns the value for `stat`, if present.
    #[must_use]
    pub fn get(&self, stat: StatIndex) -> Option<&T> {
        self.0
            .binary_search_by_key(&stat, |(s, _)| *s)
            .ok()
            .map(|position| &self.0[position].1)
    }

    /// Returns the number of entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Returns `true` when the map has no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<T> Default for StatMap<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

/// Integer deltas applied to stats, in stat declaration order.
pub type Effects = StatMap<i64>;

/// Non-zero deltas applied to owned counts (`item_effects`), one entry per
/// item, in item declaration order.
pub type ItemEffects = Vec<(ItemIndex, i64)>;

/// A complete, validated scenario.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scenario {
    pub(crate) id: ScenarioId,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) image: Option<Image>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) portrait: Option<Portrait>,
    pub(crate) locale: String,
    pub(crate) max_steps: u64,
    pub(crate) stats: Vec<Stat>,
    pub(crate) per_step_effects: Effects,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) tags: Vec<TagId>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) statuses: Vec<ScenarioStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) feed: Option<Feed>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) cards: Vec<Card>,
    pub(crate) actions: Vec<Action>,
    pub(crate) items: Vec<Item>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) decks: Vec<Deck>,
    pub(crate) events: Vec<RandomEvent>,
    pub(crate) termination: Termination,
    pub(crate) reward: Reward,
    /// Computed once at load time: whether some action or event declares
    /// `outcomes`.
    #[serde(skip)]
    pub(crate) declares_outcomes: bool,
    /// Computed once at load time: whether some action declares `outcomes`,
    /// which makes step 4 take one draw at every step.
    #[serde(skip)]
    pub(crate) actions_declare_outcomes: bool,
    #[serde(skip)]
    pub(crate) lookup: Lookup,
}

/// Id-to-index tables, built once at load time. Ids are unique within each
/// collection.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Lookup {
    pub(crate) stats: BTreeMap<String, StatIndex>,
    pub(crate) actions: BTreeMap<String, usize>,
    pub(crate) items: BTreeMap<String, ItemIndex>,
    pub(crate) events: BTreeMap<String, usize>,
    pub(crate) tags: BTreeMap<String, usize>,
    pub(crate) statuses: BTreeMap<String, StatusIndex>,
    pub(crate) cards: BTreeMap<String, usize>,
    pub(crate) decks: BTreeMap<String, usize>,
    pub(crate) layers: BTreeSet<String>,
}

impl Scenario {
    /// Returns the scenario id.
    #[must_use]
    pub fn id(&self) -> &ScenarioId {
        &self.id
    }

    /// Returns the scenario title.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the short blurb shown before the game starts, if any.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// Returns the cover picture of the scenario, if any.
    #[must_use]
    pub fn image(&self) -> Option<&Image> {
        self.image.as_ref()
    }

    /// Returns the layered portrait of the player character, if any
    /// (`docs/scenario-format.md`, *Images*).
    #[must_use]
    pub fn portrait(&self) -> Option<&Portrait> {
        self.portrait.as_ref()
    }

    /// Returns every image of the scenario with the JSON path of its
    /// object, in this order: the cover, the portrait base, then the images
    /// of the statuses, items, cards, actions (each followed by its
    /// outcomes), and events (likewise), each in declaration order. A front
    /// end or a validator that reads files uses it to find them all.
    #[must_use]
    pub fn images(&self) -> Vec<(JsonPath, &Image)> {
        fn push<'a>(
            list: &mut Vec<(JsonPath, &'a Image)>,
            path: &JsonPath,
            image: Option<&'a Image>,
        ) {
            if let Some(image) = image {
                list.push((path.key("image"), image));
            }
        }
        fn with_outcomes<'a>(
            list: &mut Vec<(JsonPath, &'a Image)>,
            path: &JsonPath,
            image: Option<&'a Image>,
            outcomes: &'a [WeightedOutcome],
        ) {
            push(list, path, image);
            for (i, outcome) in outcomes.iter().enumerate() {
                push(list, &path.key("outcomes").index(i), outcome.image());
            }
        }
        let root = JsonPath::root();
        let mut list = Vec::new();
        push(&mut list, &root, self.image());
        if let Some(portrait) = &self.portrait {
            list.push((root.key("portrait").key("base"), &portrait.base));
        }
        for (i, status) in self.statuses.iter().enumerate() {
            push(&mut list, &root.key("statuses").index(i), status.image());
        }
        for (i, item) in self.items.iter().enumerate() {
            push(&mut list, &root.key("items").index(i), item.image());
        }
        for (i, card) in self.cards.iter().enumerate() {
            push(&mut list, &root.key("cards").index(i), card.image());
        }
        for (i, action) in self.actions.iter().enumerate() {
            let path = root.key("actions").index(i);
            with_outcomes(&mut list, &path, action.image(), &action.outcomes);
        }
        for (i, event) in self.events.iter().enumerate() {
            let path = root.key("events").index(i);
            with_outcomes(&mut list, &path, event.image(), &event.outcomes);
        }
        list
    }

    /// Returns the BCP 47 tag of the player-facing strings.
    #[must_use]
    pub fn locale(&self) -> &str {
        &self.locale
    }

    /// Returns the truncation limit, at least `1`.
    #[must_use]
    pub fn max_steps(&self) -> u64 {
        self.max_steps
    }

    /// Returns the stats in declaration order.
    #[must_use]
    pub fn stats(&self) -> &[Stat] {
        &self.stats
    }

    /// Returns the effects applied at every step, after the action.
    #[must_use]
    pub fn per_step_effects(&self) -> &Effects {
        &self.per_step_effects
    }

    /// Returns the declared tags in declaration order; empty when the
    /// scenario declares no tags.
    #[must_use]
    pub fn tags(&self) -> &[TagId] {
        &self.tags
    }

    /// Returns the declared statuses in declaration order, which is the order
    /// in which they apply; empty when the scenario declares none.
    #[must_use]
    pub fn statuses(&self) -> &[ScenarioStatus] {
        &self.statuses
    }

    /// Returns the feed, or `None` when the scenario declares none.
    #[must_use]
    pub fn feed(&self) -> Option<&Feed> {
        self.feed.as_ref()
    }

    /// Returns the feed cards in declaration order, which defines card
    /// indices and the walk order of a deal; empty exactly when the
    /// scenario declares no feed.
    #[must_use]
    pub fn cards(&self) -> &[Card] {
        &self.cards
    }

    /// Returns the actions in declaration order: action `k` is element `k`.
    #[must_use]
    pub fn actions(&self) -> &[Action] {
        &self.actions
    }

    /// Returns the items in declaration order.
    #[must_use]
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Returns the random events in declaration order, which is the roll
    /// order.
    #[must_use]
    pub fn events(&self) -> &[RandomEvent] {
        &self.events
    }

    /// Returns the event decks in declaration order, which is the order in
    /// which they are processed; empty when the scenario declares none.
    #[must_use]
    pub fn decks(&self) -> &[Deck] {
        &self.decks
    }

    /// Returns whether some action or event declares `outcomes`, which makes
    /// every step result report `event_outcomes` (and `action_outcome` when
    /// one is applied). Adapters use it to know whether step results carry
    /// outcome fields.
    #[must_use]
    pub fn declares_outcomes(&self) -> bool {
        self.declares_outcomes
    }

    /// Returns the termination conditions.
    #[must_use]
    pub fn termination(&self) -> &Termination {
        &self.termination
    }

    /// Returns the reward definition.
    #[must_use]
    pub fn reward(&self) -> &Reward {
        &self.reward
    }

    /// Returns the index of the stat with this id.
    #[must_use]
    pub fn stat_index(&self, id: &str) -> Option<StatIndex> {
        self.lookup.stats.get(id).copied()
    }

    /// Returns the index of the action with this id.
    #[must_use]
    pub fn action_index(&self, id: &str) -> Option<usize> {
        self.lookup.actions.get(id).copied()
    }

    /// Returns the index of the item with this id.
    #[must_use]
    pub fn item_index(&self, id: &str) -> Option<ItemIndex> {
        self.lookup.items.get(id).copied()
    }

    /// Returns the index of the random event with this id.
    #[must_use]
    pub fn event_index(&self, id: &str) -> Option<usize> {
        self.lookup.events.get(id).copied()
    }

    /// Returns the index of the status with this id.
    #[must_use]
    pub fn status_index(&self, id: &str) -> Option<StatusIndex> {
        self.lookup.statuses.get(id).copied()
    }

    /// Returns the index of the card with this id.
    #[must_use]
    pub fn card_index(&self, id: &str) -> Option<usize> {
        self.lookup.cards.get(id).copied()
    }

    /// Returns the index of the deck with this id.
    #[must_use]
    pub fn deck_index(&self, id: &str) -> Option<usize> {
        self.lookup.decks.get(id).copied()
    }
}

/// A group of events of which at most one fires per step, chosen by weight
/// (`docs/scenario-format.md`, *Decks*).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Deck {
    pub(crate) id: DeckId,
    pub(crate) probability: f64,
    pub(crate) threshold: Threshold,
    pub(crate) conditions: Vec<Condition>,
    /// Computed once at load time from the events that name the deck.
    #[serde(skip)]
    pub(crate) members: Vec<usize>,
}

impl Deck {
    /// Returns the deck id.
    #[must_use]
    pub fn id(&self) -> &DeckId {
        &self.id
    }

    /// Returns the probability that the deck deals, as written in the
    /// scenario, in `[0, 1]`.
    #[must_use]
    pub fn probability(&self) -> f64 {
        self.probability
    }

    /// Returns the deal threshold derived from the probability at load
    /// time. It is never scaled.
    #[must_use]
    pub fn threshold(&self) -> Threshold {
        self.threshold
    }

    /// Returns the conditions that must all hold for the deck to deal.
    #[must_use]
    pub fn conditions(&self) -> &[Condition] {
        &self.conditions
    }

    /// Returns the indices of the events that name the deck, in event
    /// declaration order: 1 to 65536 of them.
    #[must_use]
    pub fn members(&self) -> &[usize] {
        &self.members
    }
}

/// The feed of a scenario: the slots the engine fills with dealt cards
/// (`docs/scenario-format.md`, *Feed and cards*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Feed {
    pub(crate) size: usize,
}

impl Feed {
    /// Returns the number of slots, in `1..=len(cards)`.
    #[must_use]
    pub fn size(&self) -> usize {
        self.size
    }
}

/// A card that can be dealt into the feed. The actions whose `card` names it
/// are its reactions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Card {
    pub(crate) id: CardId,
    pub(crate) label: String,
    pub(crate) text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) image: Option<Image>,
    pub(crate) weight: u16,
    pub(crate) conditions: Vec<Condition>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) weight_modifiers: Vec<WeightModifier>,
}

impl Card {
    /// Returns the card id.
    #[must_use]
    pub fn id(&self) -> &CardId {
        &self.id
    }

    /// Returns the player-facing label.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Returns the card's content, shown while it is in the feed, if any.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    /// Returns the picture shown with it, if any (presentation only: the
    /// simulation never reads it).
    #[must_use]
    pub fn image(&self) -> Option<&Image> {
        self.image.as_ref()
    }

    /// Returns the base weight, in `0..=65535`.
    #[must_use]
    pub fn weight(&self) -> u16 {
        self.weight
    }

    /// Returns the conditions that must all hold for the card to be
    /// eligible.
    #[must_use]
    pub fn conditions(&self) -> &[Condition] {
        &self.conditions
    }

    /// Returns the weight modifiers, in the order listed.
    #[must_use]
    pub fn weight_modifiers(&self) -> &[WeightModifier] {
        &self.weight_modifiers
    }
}

/// A conditional change of a card's weight.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WeightModifier {
    pub(crate) conditions: Vec<Condition>,
    pub(crate) add: i64,
}

impl WeightModifier {
    /// Returns the conditions, at least one, that must all hold for the
    /// modifier to count.
    #[must_use]
    pub fn conditions(&self) -> &[Condition] {
        &self.conditions
    }

    /// Returns the amount added to the base weight while the conditions
    /// hold; may be negative.
    #[must_use]
    pub fn add(&self) -> i64 {
        self.add
    }
}

/// A status declared by a scenario: a named, optionally timed modifier
/// (`docs/scenario-format.md`, *Statuses*).
///
/// Named `ScenarioStatus` so that it does not clash with
/// [`Status`](crate::Status), the status of an episode.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScenarioStatus {
    pub(crate) id: StatusId,
    pub(crate) label: String,
    pub(crate) description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) image: Option<Image>,
    pub(crate) duration: Option<u64>,
    pub(crate) observable: bool,
    pub(crate) headline: bool,
    pub(crate) per_step_effects: Effects,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) action_scaling: Vec<ActionScaling>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) event_scaling: Vec<EventScaling>,
}

impl ScenarioStatus {
    /// Returns the status id.
    #[must_use]
    pub fn id(&self) -> &StatusId {
        &self.id
    }

    /// Returns the player-facing label.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Returns the player-facing description, if any.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// Returns the picture shown with it, if any (presentation only: the
    /// simulation never reads it).
    #[must_use]
    pub fn image(&self) -> Option<&Image> {
        self.image.as_ref()
    }

    /// Returns the number of steps the status affects once applied, at
    /// least `1`, or `None` for a permanent status (active until cleared).
    #[must_use]
    pub fn duration(&self) -> Option<u64> {
        self.duration
    }

    /// Returns the value of the status right after it is applied: its
    /// `duration`, or `1` when it is permanent.
    #[must_use]
    pub fn applied_value(&self) -> u64 {
        self.duration.unwrap_or(1)
    }

    /// Returns whether the value of the status is part of the observation
    /// vector.
    #[must_use]
    pub fn observable(&self) -> bool {
        self.observable
    }

    /// Returns whether the status is a headline status, one a front end may
    /// display prominently, such as a level of progress. Presentation only:
    /// no rule, random draw, or trajectory depends on it. A headline status
    /// is always [observable](Self::observable).
    #[must_use]
    pub fn headline(&self) -> bool {
        self.headline
    }

    /// Returns the effects applied once per step while the status is in the
    /// active set (*Step order* step 6a).
    #[must_use]
    pub fn per_step_effects(&self) -> &Effects {
        &self.per_step_effects
    }

    /// Returns the action scaling entries, in list order; empty when the
    /// status scales no action.
    #[must_use]
    pub fn action_scaling(&self) -> &[ActionScaling] {
        &self.action_scaling
    }

    /// Returns the event scaling entries, in list order; empty when the
    /// status scales no event.
    #[must_use]
    pub fn event_scaling(&self) -> &[EventScaling] {
        &self.event_scaling
    }
}

/// The sign of the deltas an [`ActionScaling`] entry scales.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AppliesTo {
    /// Only deltas `> 0`.
    Positive,
    /// Only deltas `< 0`.
    Negative,
    /// Every delta.
    All,
}

impl AppliesTo {
    /// Every value in the order the format lists them, with its JSON name.
    pub(crate) const NAMES: &'static [&'static str] = &["positive", "negative", "all"];

    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "positive" => Some(Self::Positive),
            "negative" => Some(Self::Negative),
            "all" => Some(Self::All),
            _ => None,
        }
    }

    /// Returns whether a delta of this sign is scaled. A delta of `0` is
    /// never positive or negative; scaling it under `All` leaves it `0`.
    #[must_use]
    pub fn selects(self, delta: i64) -> bool {
        match self {
            Self::Positive => delta > 0,
            Self::Negative => delta < 0,
            Self::All => true,
        }
    }
}

/// An entry of a status `action_scaling` list: scales the deltas of matching
/// actions on some stats (`docs/scenario-format.md`, *Action scaling*).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ActionScaling {
    pub(crate) tags: Option<Vec<TagId>>,
    pub(crate) stats: Vec<StatIndex>,
    pub(crate) percent: u32,
    pub(crate) applies_to: AppliesTo,
}

impl ActionScaling {
    /// Returns the declared tags selecting the actions, distinct and
    /// non-empty, or `None` when every action matches.
    #[must_use]
    pub fn tags(&self) -> Option<&[TagId]> {
        self.tags.as_deref()
    }

    /// Returns the stats whose deltas are scaled, distinct, non-empty, and
    /// in the order listed.
    #[must_use]
    pub fn stats(&self) -> &[StatIndex] {
        &self.stats
    }

    /// Returns the scale factor in percent, in `0..=10000`.
    #[must_use]
    pub fn percent(&self) -> u32 {
        self.percent
    }

    /// Returns the sign of the deltas the entry scales.
    #[must_use]
    pub fn applies_to(&self) -> AppliesTo {
        self.applies_to
    }

    /// Returns whether the entry scales the delta of `action` on `stat`:
    /// the action carries one of its tags (or it has none), `stat` is
    /// listed, and the delta has the selected sign.
    #[must_use]
    pub fn matches(&self, action: &Action, stat: StatIndex, delta: i64) -> bool {
        self.tags
            .as_ref()
            .is_none_or(|tags| tags.iter().any(|tag| action.tags.contains(tag)))
            && self.stats.contains(&stat)
            && self.applies_to.selects(delta)
    }
}

/// An entry of a status `event_scaling` list: scales the roll threshold of
/// some events (`docs/scenario-format.md`, *Event scaling*).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EventScaling {
    pub(crate) events: Vec<usize>,
    pub(crate) percent: u32,
}

impl EventScaling {
    /// Returns the positions in [`Scenario::events`] of the scaled events,
    /// distinct, non-empty, and in the order listed.
    #[must_use]
    pub fn events(&self) -> &[usize] {
        &self.events
    }

    /// Returns the scale factor of the threshold in percent, in
    /// `0..=10000`.
    #[must_use]
    pub fn percent(&self) -> u32 {
        self.percent
    }
}

/// An integer stat of the game state.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Stat {
    pub(crate) id: StatId,
    pub(crate) label: String,
    pub(crate) min: i64,
    pub(crate) max: i64,
    pub(crate) initial: i64,
    pub(crate) observable: bool,
    pub(crate) listed: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) value_labels: Vec<ValueLabel>,
}

impl Stat {
    /// Returns the stat id.
    #[must_use]
    pub fn id(&self) -> &StatId {
        &self.id
    }

    /// Returns the player-facing label.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Returns the smallest value of the stat.
    #[must_use]
    pub fn min(&self) -> i64 {
        self.min
    }

    /// Returns the largest value of the stat.
    #[must_use]
    pub fn max(&self) -> i64 {
        self.max
    }

    /// Returns the value of the stat at reset.
    #[must_use]
    pub fn initial(&self) -> i64 {
        self.initial
    }

    /// Returns whether the stat is part of the observation vector.
    #[must_use]
    pub fn observable(&self) -> bool {
        self.observable
    }

    /// Returns whether a front end lists the stat with the others. An
    /// unlisted stat is still observable and may still be named where it
    /// explains something, such as a blocker. Presentation only: no rule,
    /// random draw, observation, or trajectory depends on it. An unlisted
    /// stat is always [observable](Self::observable).
    #[must_use]
    pub fn listed(&self) -> bool {
        self.listed
    }

    /// Returns the player-facing names of some of the stat's values, in
    /// declaration order (empty when the scenario names none). They are
    /// presentation only: the simulation never reads them.
    #[must_use]
    pub fn value_labels(&self) -> &[ValueLabel] {
        &self.value_labels
    }

    /// Returns the player-facing name of `value`, if the scenario gives one.
    #[must_use]
    pub fn value_label(&self, value: i64) -> Option<&str> {
        self.value_labels
            .iter()
            .find(|entry| entry.value == value)
            .map(ValueLabel::label)
    }
}

/// A picture of a scenario entity (`docs/scenario-format.md`, *Images*).
/// Presentation only: no rule, random draw, observation, or trajectory
/// depends on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Image {
    pub(crate) src: String,
    pub(crate) alt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) layer: Option<LayerId>,
}

impl Image {
    /// Returns the path of the image file, relative to the directory named
    /// after the scenario id next to the scenario file. The loader checks
    /// its shape only; it never reads the file.
    #[must_use]
    pub fn src(&self) -> &str {
        &self.src
    }

    /// Returns the text alternative, in the scenario locale.
    #[must_use]
    pub fn alt(&self) -> &str {
        &self.alt
    }

    /// Returns the [`Portrait`] layer the image is drawn on, if any. Only
    /// item and status images have one.
    #[must_use]
    pub fn layer(&self) -> Option<&LayerId> {
        self.layer.as_ref()
    }
}

/// The player character drawn from layers (`docs/scenario-format.md`,
/// *Images*): the base, then, layer by layer in declared order, the images
/// of owned items (once each, whatever the owned count) and then of active
/// statuses on that layer, each in declaration order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Portrait {
    pub(crate) base: Image,
    pub(crate) layers: Vec<LayerId>,
}

impl Portrait {
    /// Returns the image drawn first, under every layer.
    #[must_use]
    pub fn base(&self) -> &Image {
        &self.base
    }

    /// Returns the declared layers, from the bottom to the top.
    #[must_use]
    pub fn layers(&self) -> &[LayerId] {
        &self.layers
    }
}

/// A player-facing name for one value of a [`Stat`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValueLabel {
    pub(crate) value: i64,
    pub(crate) label: String,
}

impl ValueLabel {
    /// Returns the named value, within the stat's `[min, max]`.
    #[must_use]
    pub fn value(&self) -> i64 {
        self.value
    }

    /// Returns the name of the value, in the scenario locale.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }
}

/// A comparison operator of a [`Condition`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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

impl Op {
    /// Parses an operator from its JSON spelling.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "<" => Self::Lt,
            "<=" => Self::Le,
            "==" => Self::Eq,
            "!=" => Self::Ne,
            ">=" => Self::Ge,
            ">" => Self::Gt,
            _ => return None,
        })
    }
}

/// The value a [`Condition`] compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Subject {
    /// The current value of a stat.
    Stat(StatIndex),
    /// The owned count of an item.
    Item(ItemIndex),
    /// The value of a status: its remaining steps, `0` when inactive, `1` for
    /// an active permanent status.
    Status(StatusIndex),
}

/// Compares one stat value, one item's owned count, or one status value
/// with an integer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Condition {
    pub(crate) subject: Subject,
    pub(crate) op: Op,
    pub(crate) value: i64,
}

impl Condition {
    /// Returns what the condition compares.
    #[must_use]
    pub fn subject(&self) -> Subject {
        self.subject
    }

    /// Returns the comparison operator.
    #[must_use]
    pub fn op(&self) -> Op {
        self.op
    }

    /// Returns the right-hand side of the comparison.
    #[must_use]
    pub fn value(&self) -> i64 {
        self.value
    }
}

/// An action the player can take.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Action {
    pub(crate) id: ActionId,
    pub(crate) label: String,
    pub(crate) description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) image: Option<Image>,
    pub(crate) requires: Vec<Condition>,
    pub(crate) acquires: Option<ItemIndex>,
    pub(crate) effects: Effects,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) item_effects: ItemEffects,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) tags: Vec<TagId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) card: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) answers: Option<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) apply_statuses: Vec<StatusIndex>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) clear_statuses: Vec<StatusIndex>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) outcomes: Vec<WeightedOutcome>,
}

impl Action {
    /// Returns the action id.
    #[must_use]
    pub fn id(&self) -> &ActionId {
        &self.id
    }

    /// Returns the player-facing label.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Returns the player-facing description, if any.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// Returns the picture shown with it, if any (presentation only: the
    /// simulation never reads it).
    #[must_use]
    pub fn image(&self) -> Option<&Image> {
        self.image.as_ref()
    }

    /// Returns the conditions that must all hold for the action to be legal.
    #[must_use]
    pub fn requires(&self) -> &[Condition] {
        &self.requires
    }

    /// Returns the item bought by taking the action, if any.
    #[must_use]
    pub fn acquires(&self) -> Option<ItemIndex> {
        self.acquires
    }

    /// Returns the effects applied when the action is taken.
    #[must_use]
    pub fn effects(&self) -> &Effects {
        &self.effects
    }

    /// Returns the deltas applied to owned counts right after the effects, in
    /// item declaration order; empty when the action declares none. They
    /// never affect legality.
    #[must_use]
    pub fn item_effects(&self) -> &[(ItemIndex, i64)] {
        &self.item_effects
    }

    /// Returns the declared tags the action carries, distinct and in the
    /// order listed; empty when the action carries none.
    #[must_use]
    pub fn tags(&self) -> &[TagId] {
        &self.tags
    }

    /// Returns the position in [`Scenario::cards`] of the card this action
    /// reacts to, or `None` for an action of the static menu.
    #[must_use]
    pub fn card(&self) -> Option<usize> {
        self.card
    }

    /// Returns the position in [`Scenario::events`] of the event this action
    /// answers, or `None` when it declares none. Presentation only: no rule,
    /// draw, observation, mask, or reward reads it.
    #[must_use]
    pub fn answers(&self) -> Option<usize> {
        self.answers
    }

    /// Returns whether the action is a free reaction: it reacts to a card
    /// and has no `requires` and no `acquires`.
    #[must_use]
    pub fn is_free_reaction(&self) -> bool {
        self.card.is_some() && self.requires.is_empty() && self.acquires.is_none()
    }

    /// Returns the statuses applied right after the effects, distinct and in
    /// the order listed; empty when there are none.
    #[must_use]
    pub fn apply_statuses(&self) -> &[StatusIndex] {
        &self.apply_statuses
    }

    /// Returns the statuses cleared right after `apply_statuses`, distinct,
    /// in the order listed, and none of them in `apply_statuses`; empty when
    /// there are none.
    #[must_use]
    pub fn clear_statuses(&self) -> &[StatusIndex] {
        &self.clear_statuses
    }

    /// Returns the alternative results of the action (`outcomes`), 2 to 256
    /// of them, or none. When the action is taken, at most one is chosen by
    /// weight and applied after the action's own content, its `effects`
    /// scaled like the action's.
    #[must_use]
    pub fn outcomes(&self) -> &[WeightedOutcome] {
        &self.outcomes
    }
}

/// An item that actions can acquire.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub(crate) id: ItemId,
    pub(crate) label: String,
    pub(crate) description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) image: Option<Image>,
    pub(crate) price: StatMap<i64>,
    pub(crate) passive_effects: Effects,
    pub(crate) max_owned: u64,
    pub(crate) observable: bool,
}

impl Item {
    /// Returns the item id.
    #[must_use]
    pub fn id(&self) -> &ItemId {
        &self.id
    }

    /// Returns the player-facing label.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Returns the player-facing description, if any.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// Returns the picture shown with it, if any (presentation only: the
    /// simulation never reads it).
    #[must_use]
    pub fn image(&self) -> Option<&Image> {
        self.image.as_ref()
    }

    /// Returns the positive amount subtracted from each stat on acquisition.
    #[must_use]
    pub fn price(&self) -> &StatMap<i64> {
        &self.price
    }

    /// Returns the effects applied at every step, per owned unit.
    #[must_use]
    pub fn passive_effects(&self) -> &Effects {
        &self.passive_effects
    }

    /// Returns the largest owned count, at least `1`.
    #[must_use]
    pub fn max_owned(&self) -> u64 {
        self.max_owned
    }

    /// Returns whether the owned count is part of the observation vector.
    #[must_use]
    pub fn observable(&self) -> bool {
        self.observable
    }
}

/// A random event: an **independent event**, rolled at every step with its
/// own probability, or a **deck event**, a member of a [`Deck`] that draws
/// for it. Exactly one of [`probability`](Self::probability) and
/// [`deck`](Self::deck) is `Some`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RandomEvent {
    pub(crate) id: EventId,
    pub(crate) label: String,
    pub(crate) text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) image: Option<Image>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) probability: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) threshold: Option<Threshold>,
    /// The index of the deck, for a deck event.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) deck: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) weight: Option<u16>,
    pub(crate) conditions: Vec<Condition>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) weight_modifiers: Vec<WeightModifier>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) once: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) cooldown: Option<u64>,
    pub(crate) effects: Effects,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) item_effects: ItemEffects,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) apply_statuses: Vec<StatusIndex>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) clear_statuses: Vec<StatusIndex>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) outcomes: Vec<WeightedOutcome>,
}

impl RandomEvent {
    /// Returns the alternative results of the event (`outcomes`), 2 to 256 of
    /// them, or none. When the event fires, at most one is chosen by weight
    /// and applied after the event's own content.
    #[must_use]
    pub fn outcomes(&self) -> &[WeightedOutcome] {
        &self.outcomes
    }

    /// Returns whether the event fires at most once per episode (`once`).
    /// Never `true` together with a [`cooldown`](Self::cooldown).
    #[must_use]
    pub fn once(&self) -> bool {
        self.once
    }

    /// Returns the number of steps during which the event can't fire again
    /// after it fires (`cooldown`), if any.
    #[must_use]
    pub fn cooldown(&self) -> Option<u64> {
        self.cooldown
    }

    /// Returns the largest cooldown value of an event with memory: its
    /// `cooldown`, or `1` for `once`. `None` when the event has no memory,
    /// so it has no cooldown value.
    #[must_use]
    pub fn memory(&self) -> Option<u64> {
        if self.once { Some(1) } else { self.cooldown }
    }

    /// Returns the deltas applied to owned counts right after the effects
    /// when the event fires, in item declaration order; empty when the event
    /// declares none.
    #[must_use]
    pub fn item_effects(&self) -> &[(ItemIndex, i64)] {
        &self.item_effects
    }

    /// Returns the event id.
    #[must_use]
    pub fn id(&self) -> &EventId {
        &self.id
    }

    /// Returns the player-facing label.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Returns the narrative shown when the event fires, if any.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    /// Returns the picture shown with it, if any (presentation only: the
    /// simulation never reads it).
    #[must_use]
    pub fn image(&self) -> Option<&Image> {
        self.image.as_ref()
    }

    /// Returns the probability as written in the scenario, in `[0, 1]`,
    /// for an independent event; `None` for a deck event.
    #[must_use]
    pub fn probability(&self) -> Option<f64> {
        self.probability
    }

    /// Returns the roll threshold derived from the probability at load
    /// time, for an independent event; `None` for a deck event.
    #[must_use]
    pub fn threshold(&self) -> Option<Threshold> {
        self.threshold
    }

    /// Returns the index of the deck the event belongs to (format version
    /// 3), for a deck event; `None` for an independent event.
    #[must_use]
    pub fn deck(&self) -> Option<usize> {
        self.deck
    }

    /// Returns the base weight in `1..=65535`, for a deck event; `None` for
    /// an independent event.
    #[must_use]
    pub fn weight(&self) -> Option<u16> {
        self.weight
    }

    /// Returns the weight modifiers of a deck event, in the order listed;
    /// always empty for an independent event.
    #[must_use]
    pub fn weight_modifiers(&self) -> &[WeightModifier] {
        &self.weight_modifiers
    }

    /// Returns the conditions that must all hold for the event to fire.
    #[must_use]
    pub fn conditions(&self) -> &[Condition] {
        &self.conditions
    }

    /// Returns the effects applied when the event fires. May be empty only
    /// when the event has other content (item effects, status changes, or
    /// outcomes).
    #[must_use]
    pub fn effects(&self) -> &Effects {
        &self.effects
    }

    /// Returns the statuses applied right after the effects, distinct and in
    /// the order listed; empty when there are none.
    #[must_use]
    pub fn apply_statuses(&self) -> &[StatusIndex] {
        &self.apply_statuses
    }

    /// Returns the statuses cleared right after `apply_statuses`, distinct,
    /// in the order listed, and none of them in `apply_statuses`; empty when
    /// there are none.
    #[must_use]
    pub fn clear_statuses(&self) -> &[StatusIndex] {
        &self.clear_statuses
    }
}

/// One of several alternative results of an action or an event, chosen by
/// weight (`docs/scenario-format.md`, *Outcomes*).
///
/// Named `WeightedOutcome` so that it does not clash with
/// [`Outcome`](crate::Outcome), how an episode ended.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WeightedOutcome {
    pub(crate) weight: u16,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) weight_modifiers: Vec<WeightModifier>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) image: Option<Image>,
    pub(crate) effects: Effects,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) item_effects: ItemEffects,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) apply_statuses: Vec<StatusIndex>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) clear_statuses: Vec<StatusIndex>,
}

impl WeightedOutcome {
    /// Returns the base weight, in `1..=65535`.
    #[must_use]
    pub fn weight(&self) -> u16 {
        self.weight
    }

    /// Returns the modifiers summed onto the base weight while their
    /// conditions hold, as for a card.
    #[must_use]
    pub fn weight_modifiers(&self) -> &[WeightModifier] {
        &self.weight_modifiers
    }

    /// Returns the narrative shown when the outcome is chosen, if any.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    /// Returns the picture shown with it, if any (presentation only: the
    /// simulation never reads it).
    #[must_use]
    pub fn image(&self) -> Option<&Image> {
        self.image.as_ref()
    }

    /// Returns the effects applied when the outcome is chosen; may be
    /// empty.
    #[must_use]
    pub fn effects(&self) -> &Effects {
        &self.effects
    }

    /// Returns the item effects applied right after the effects, in item
    /// declaration order; may be empty.
    #[must_use]
    pub fn item_effects(&self) -> &[(ItemIndex, i64)] {
        &self.item_effects
    }

    /// Returns the statuses applied right after the item effects, distinct
    /// and in the order listed.
    #[must_use]
    pub fn apply_statuses(&self) -> &[StatusIndex] {
        &self.apply_statuses
    }

    /// Returns the statuses cleared right after `apply_statuses`, distinct,
    /// in the order listed, and none of them in `apply_statuses`.
    #[must_use]
    pub fn clear_statuses(&self) -> &[StatusIndex] {
        &self.clear_statuses
    }
}

/// How an episode ends before truncation.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Termination {
    pub(crate) failure: Vec<Condition>,
    pub(crate) victory: Vec<Condition>,
}

impl Termination {
    /// Returns the conditions of which any one loses the episode.
    #[must_use]
    pub fn failure(&self) -> &[Condition] {
        &self.failure
    }

    /// Returns the conditions of which any one wins the episode.
    #[must_use]
    pub fn victory(&self) -> &[Condition] {
        &self.victory
    }
}

/// How each step is rewarded.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Reward {
    pub(crate) stat_weights: StatMap<f64>,
    pub(crate) victory_bonus: f64,
    pub(crate) failure_penalty: f64,
}

impl Reward {
    /// Returns the weight of each stat's change, in stat declaration order
    /// (the order of the reward sum).
    #[must_use]
    pub fn stat_weights(&self) -> &StatMap<f64> {
        &self.stat_weights
    }

    /// Returns the amount added on a step that ends in victory.
    #[must_use]
    pub fn victory_bonus(&self) -> f64 {
        self.victory_bonus
    }

    /// Returns the amount added on a step that ends in failure.
    #[must_use]
    pub fn failure_penalty(&self) -> f64 {
        self.failure_penalty
    }
}
