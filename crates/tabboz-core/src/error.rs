//! Errors returned by the engine.
//!
//! A [`ScenarioError`] is returned when a scenario fails to load. It carries
//! the JSON path of the offending value, so a message reads like
//! `actions[2].effects.hp: unknown stat "hp"` (`docs/scenario-format.md`,
//! *Loader validation rules*). An [`InvalidActionError`] is returned when an
//! action cannot be taken (*Step order*, step 1). A [`StateError`] is
//! returned when a saved state does not fit the scenario it is loaded into.

use std::fmt;

use crate::scenario::{ActionId, EventId, ItemId, StatId, StatusId};

/// One step of a [`JsonPath`]: an object member or an array element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathSegment {
    /// An object member (also a key of an id-keyed map such as `effects`).
    Key(String),
    /// A 0-based array element.
    Index(usize),
}

/// Location of a value inside a scenario document.
///
/// It displays as `.field` for object members and `[i]` for array elements,
/// without a leading dot (`stats[1].initial`). The document root displays as
/// `$`. A key that is not a plain identifier (`[A-Za-z_][A-Za-z0-9_]*`) is
/// shown as a quoted index, e.g. `effects["Bad Key"]`, so paths stay
/// unambiguous.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JsonPath(Vec<PathSegment>);

impl JsonPath {
    /// Returns the path of the document root.
    #[must_use]
    pub fn root() -> Self {
        Self(Vec::new())
    }

    /// Returns the segments of the path, from the root down.
    #[must_use]
    pub fn segments(&self) -> &[PathSegment] {
        &self.0
    }

    /// Returns this path extended with an object member.
    pub(crate) fn key(&self, key: &str) -> Self {
        let mut segments = self.0.clone();
        segments.push(PathSegment::Key(key.to_owned()));
        Self(segments)
    }

    /// Returns this path extended with an array element.
    pub(crate) fn index(&self, index: usize) -> Self {
        let mut segments = self.0.clone();
        segments.push(PathSegment::Index(index));
        Self(segments)
    }
}

impl From<Vec<PathSegment>> for JsonPath {
    fn from(segments: Vec<PathSegment>) -> Self {
        Self(segments)
    }
}

impl fmt::Display for JsonPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str("$");
        }
        for (position, segment) in self.0.iter().enumerate() {
            match segment {
                PathSegment::Key(key) if is_plain_key(key) => {
                    if position > 0 {
                        f.write_str(".")?;
                    }
                    f.write_str(key)?;
                }
                PathSegment::Key(key) => write!(f, "[{key:?}]")?,
                PathSegment::Index(index) => write!(f, "[{index}]")?,
            }
        }
        Ok(())
    }
}

fn is_plain_key(key: &str) -> bool {
    let mut bytes = key.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Error returned when a scenario cannot be loaded.
///
/// It displays as `<path>: <message>`.
#[derive(Debug, Clone, PartialEq)]
pub struct ScenarioError {
    /// Location of the offending value.
    pub path: JsonPath,
    /// What is wrong with it.
    pub kind: ScenarioErrorKind,
}

impl ScenarioError {
    pub(crate) fn new(path: JsonPath, kind: ScenarioErrorKind) -> Self {
        Self { path, kind }
    }
}

impl fmt::Display for ScenarioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.kind)
    }
}

impl std::error::Error for ScenarioError {}

/// The reason a scenario was rejected. Its `Display` is the message part of a
/// [`ScenarioError`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ScenarioErrorKind {
    /// The text is not valid JSON. The message ends with `line L column C`.
    Syntax {
        /// Parser message, including the position.
        message: String,
    },
    /// An object has the same key twice (spec rule 1).
    DuplicateKey {
        /// The repeated key.
        key: String,
    },
    /// The value has the wrong JSON type.
    WrongType {
        /// The expected type, e.g. `a string`.
        expected: &'static str,
        /// The type found, e.g. `integer`.
        found: &'static str,
    },
    /// An integer was written with a fraction or an exponent (spec rule 5).
    NotAnInteger {
        /// The number as parsed.
        found: String,
    },
    /// A number is outside its allowed range.
    OutOfRange {
        /// The offending value.
        value: String,
        /// Smallest allowed value.
        min: String,
        /// Largest allowed value.
        max: String,
    },
    /// A required field is absent. The path names the missing field.
    MissingField,
    /// An object has a field the format does not define.
    UnknownField {
        /// The fields allowed in this object.
        expected: &'static [&'static str],
    },
    /// A string is not a valid id (snake case, at most 64 characters).
    InvalidId {
        /// The offending string.
        id: String,
    },
    /// The `locale` is not a BCP 47 tag of the accepted shape.
    InvalidLocale {
        /// The offending string.
        locale: String,
    },
    /// A player-facing text is empty.
    EmptyText,
    /// An array that needs at least one element is empty.
    EmptyArray,
    /// An array has more elements than allowed, such as more than 65536
    /// `cards` (spec rule 15).
    TooManyElements {
        /// The largest number of elements allowed.
        max: usize,
    },
    /// An object that needs at least one entry is empty.
    EmptyObject,
    /// A condition `op` is not one of the six operators.
    UnknownOperator {
        /// The offending string.
        op: String,
    },
    /// A condition names none, or more than one, of `stat`, `item`, and
    /// `status`.
    ConditionSubject,
    /// The `schema_version` is not supported (spec rule 9).
    UnsupportedVersion {
        /// The version found.
        version: String,
    },
    /// The `schema_version` names a retired version, `"1"`, `"2"`, `"3"`, or
    /// `"4"`, which the format no longer supports (spec rule 9). Such a
    /// document plays identically once relabeled `"5"`, and the message says so.
    RetiredVersion {
        /// The version found.
        version: String,
    },
    /// A stat reference does not name a declared stat (spec rule 3).
    UnknownStat {
        /// The unresolved id.
        id: String,
    },
    /// An item reference does not name a declared item (spec rule 3).
    UnknownItem {
        /// The unresolved id.
        id: String,
    },
    /// A tag reference does not name a declared tag (spec rule 3).
    UnknownTag {
        /// The unresolved id.
        id: String,
    },
    /// A tag appears twice in the same list (spec rule 13). The path names
    /// the later entry.
    DuplicateTag {
        /// The repeated id.
        id: String,
        /// Path of the first entry.
        first: JsonPath,
    },
    /// A status reference does not name a declared status (spec rule 3).
    UnknownStatus {
        /// The unresolved id.
        id: String,
    },
    /// A status appears twice in the same `apply_statuses` or
    /// `clear_statuses` list (spec rule 13). The path names the later entry.
    DuplicateStatus {
        /// The repeated id.
        id: String,
        /// Path of the first entry.
        first: JsonPath,
    },
    /// An action `card` does not name a declared card (spec rule 3).
    UnknownCard {
        /// The unresolved id.
        id: String,
    },
    /// An event reference does not name a declared event (spec rule 3).
    UnknownEvent {
        /// The unresolved id.
        id: String,
    },
    /// A stat appears twice in an action scaling `stats` list (spec rule
    /// 13). The path names the later entry.
    DuplicateStat {
        /// The repeated id.
        id: String,
        /// Path of the first entry.
        first: JsonPath,
    },
    /// An event appears twice in an event scaling `events` list (spec rule
    /// 13). The path names the later entry.
    DuplicateEvent {
        /// The repeated id.
        id: String,
        /// Path of the first entry.
        first: JsonPath,
    },
    /// A string field has a value outside its fixed set, such as an
    /// `applies_to` other than `"positive"`, `"negative"`, and `"all"`.
    UnknownChoice {
        /// The offending string.
        found: String,
        /// The accepted values.
        expected: &'static [&'static str],
    },
    /// A status is in both `apply_statuses` and `clear_statuses` of the
    /// same action or event (spec rule 14). The path names the
    /// `clear_statuses` entry.
    AppliedAndCleared {
        /// The status id.
        id: String,
    },
    /// An id is declared twice in the same collection (spec rule 2). The
    /// path names the later declaration.
    DuplicateId {
        /// The repeated id.
        id: String,
        /// Path of the first declaration.
        first: JsonPath,
    },
    /// A stat's `value_labels` names the same value twice. The path names
    /// the later entry's `value`.
    DuplicateValue {
        /// The repeated value.
        value: i64,
        /// Path of the first entry naming it.
        first: JsonPath,
    },
    /// A stat's `max` is not greater than its `min` (spec rule 4). The path
    /// names `max`.
    EmptyRange {
        /// The stat's `min`.
        min: i64,
        /// The stat's `max`.
        max: i64,
    },
    /// A `failure` or `victory` condition holds in the initial state (spec
    /// rule 6).
    AlreadyTrue,
    /// No action is legal in the initial state (spec rule 7).
    NoLegalAction,
    /// `feed.size` is greater than the number of cards (spec rule 15). The
    /// path names `feed.size`.
    FeedLargerThanCards {
        /// The `feed.size`.
        size: u64,
        /// The number of declared cards.
        cards: usize,
    },
    /// A card has no free reaction: no action with that `card`, no
    /// `requires`, and no `acquires` (spec rule 16). The path names the
    /// card.
    NoFreeReaction {
        /// The card id.
        card: String,
    },
    /// No card is always eligible (spec rule 17). The path names `cards`.
    NoAlwaysEligibleCard,
    /// Nothing is observable: no stat, item, or status is observable and no
    /// feed is declared (spec rule 8).
    NothingObservable,
    /// An event has neither a `probability` nor a `deck`, or both
    /// (spec rule 19). The path names the event.
    EventSource,
    /// A field is present together with another field it excludes, such as
    /// an event `cooldown` with `once` (spec rule 20). The path names the
    /// field.
    NotAllowedWith {
        /// The excluded field already present.
        other: &'static str,
    },
    /// An event has no non-empty `effects`, `item_effects`,
    /// `apply_statuses`, or `clear_statuses`, and no `outcomes` (spec rule
    /// 21). The path names the event.
    NoEventContent,
    /// A delta of an `item_effects` object is `0` (spec rule 22). The path
    /// names the entry.
    ZeroItemDelta,
    /// An `outcomes` list does not have 2 to 256 entries (spec rule 23).
    /// The path names the list.
    OutcomeCount {
        /// The number of entries found.
        count: usize,
    },
    /// A field is present without another field it needs, such as an
    /// event `weight` or `weight_modifiers` without `deck` (spec rule 19).
    /// The path names the field.
    NotAllowedWithout {
        /// The missing field.
        other: &'static str,
    },
    /// An event `deck` does not name a declared deck (spec rule 3). The
    /// path names the `deck` field.
    UnknownDeck {
        /// The unresolved id.
        id: String,
    },
    /// No event names a declared deck (spec rule 24). The path names the
    /// deck.
    DeckWithoutMembers {
        /// The deck id.
        id: String,
    },
    /// More than 65536 events name a deck (spec rule 24). The path names
    /// the deck.
    TooManyDeckMembers {
        /// The deck id.
        id: String,
        /// The number of events that name it.
        count: usize,
    },
    /// An event scaling `events` list names a deck event (spec rule 25).
    /// The path names the entry.
    ScaledDeckEvent {
        /// The event id.
        id: String,
    },
    /// A status has `headline: true` and `observable: false` (spec rule
    /// 26). The path names the `headline` field.
    HiddenHeadline,
    /// A stat has `listed: false` and `observable: false` (spec rule 27).
    /// The path names the `listed` field.
    HiddenUnlisted,
    /// An action has both `card` and `answers` (spec rule 28). The path
    /// names the action.
    AnswersAndCard,
    /// An image `src` is not a relative path of well-formed segments ending
    /// in `.svg`, `.png`, or `.webp` (spec rule 29). The path names `src`.
    InvalidImagePath {
        /// The path found.
        src: String,
    },
    /// An image `layer` is not declared by the `portrait` (spec rule 3).
    /// The path names `layer`.
    UnknownLayer {
        /// The unresolved id.
        id: String,
    },
    /// An image that is not the image of an item or a status names a
    /// `layer` (spec rule 30). The path names `layer`.
    LayerNotAllowed,
    /// The portrait `layers` list a layer twice (spec rule 13). The path
    /// names the later entry.
    DuplicateLayer {
        /// The repeated id.
        id: String,
        /// Path of the first entry naming it.
        first: JsonPath,
    },
}

impl fmt::Display for ScenarioErrorKind {
    #[expect(
        clippy::too_many_lines,
        reason = "one short match arm per error kind; splitting it would only scatter the messages"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { message } => write!(f, "invalid JSON: {message}"),
            Self::DuplicateKey { key } => write!(f, "duplicate key {key:?}"),
            Self::WrongType { expected, found } => write!(f, "expected {expected}, found {found}"),
            Self::NotAnInteger { found } => write!(
                f,
                "expected an integer without a fraction or exponent, found {found}"
            ),
            Self::OutOfRange { value, min, max } => write!(f, "{value} is outside [{min}, {max}]"),
            Self::MissingField => f.write_str("missing required field"),
            Self::UnknownField { expected } => {
                write!(
                    f,
                    "unknown field (expected one of: {})",
                    expected.join(", ")
                )
            }
            Self::InvalidId { id } => write!(
                f,
                "invalid id {id:?} (expected snake_case matching \
                 ^[a-z][a-z0-9]*(_[a-z0-9]+)*$, at most 64 characters)"
            ),
            Self::InvalidLocale { locale } => write!(
                f,
                "invalid locale {locale:?} (expected a BCP 47 tag such as \"it\" or \"en-GB\")"
            ),
            Self::EmptyText => f.write_str("must not be empty"),
            Self::EmptyArray => f.write_str("must contain at least one element"),
            Self::TooManyElements { max } => write!(f, "must contain at most {max} elements"),
            Self::EmptyObject => f.write_str("must contain at least one entry"),
            Self::UnknownOperator { op } => write!(
                f,
                "unknown operator {op:?} (expected one of: <, <=, ==, !=, >=, >)"
            ),
            Self::ConditionSubject => {
                f.write_str("exactly one of \"stat\", \"item\", and \"status\" is required")
            }
            Self::UnsupportedVersion { version } => {
                write!(f, "unsupported version {version:?} (supported: \"5\")")
            }
            Self::RetiredVersion { version } => write!(
                f,
                "version {version:?} is no longer supported; change it to \"5\" \
                 (every version 1, 2, 3, or 4 document is a valid version 5 document \
                 and plays identically)"
            ),
            Self::UnknownStat { id } => write!(f, "unknown stat {id:?}"),
            Self::UnknownItem { id } => write!(f, "unknown item {id:?}"),
            Self::UnknownTag { id } => write!(f, "unknown tag {id:?}"),
            Self::DuplicateTag { id, first } => {
                write!(f, "duplicate tag {id:?} (first listed at {first})")
            }
            Self::UnknownStatus { id } => write!(f, "unknown status {id:?}"),
            Self::DuplicateStatus { id, first } => {
                write!(f, "duplicate status {id:?} (first listed at {first})")
            }
            Self::UnknownCard { id } => write!(f, "unknown card {id:?}"),
            Self::UnknownEvent { id } => write!(f, "unknown event {id:?}"),
            Self::DuplicateStat { id, first } => {
                write!(f, "duplicate stat {id:?} (first listed at {first})")
            }
            Self::DuplicateEvent { id, first } => {
                write!(f, "duplicate event {id:?} (first listed at {first})")
            }
            Self::UnknownChoice { found, expected } => {
                let names: Vec<String> = expected.iter().map(|name| format!("{name:?}")).collect();
                write!(
                    f,
                    "unknown value {found:?} (expected one of: {})",
                    names.join(", ")
                )
            }
            Self::AppliedAndCleared { id } => {
                write!(f, "status {id:?} is also in apply_statuses")
            }
            Self::DuplicateId { id, first } => {
                write!(f, "duplicate id {id:?} (first declared at {first})")
            }
            Self::DuplicateValue { value, first } => {
                write!(f, "duplicate value {value} (first labeled at {first})")
            }
            Self::EmptyRange { min, max } => {
                write!(f, "{max} is not greater than min ({min})")
            }
            Self::AlreadyTrue => f.write_str("already true in the initial state"),
            Self::NoLegalAction => f.write_str("no action is legal in the initial state"),
            Self::FeedLargerThanCards { size, cards } => {
                write!(f, "{size} is greater than the number of cards ({cards})")
            }
            Self::NoFreeReaction { card } => write!(
                f,
                "no free reaction (an action with card {card:?}, no requires, no acquires)"
            ),
            Self::NoAlwaysEligibleCard => f.write_str("no card is always eligible"),
            Self::NothingObservable => f.write_str(
                "nothing is observable (no observable stat, item, or status, and no feed)",
            ),
            Self::EventSource => {
                f.write_str("exactly one of \"probability\" and \"deck\" is required")
            }
            Self::NotAllowedWith { other } => write!(f, "not allowed with {other:?}"),
            Self::NoEventContent => f.write_str(
                "no content (expected a non-empty effects, item_effects, apply_statuses, or \
                 clear_statuses, or outcomes)",
            ),
            Self::ZeroItemDelta => f.write_str("the delta must not be 0"),
            Self::OutcomeCount { count } => {
                let noun = if *count == 1 { "outcome" } else { "outcomes" };
                write!(f, "{count} {noun} (expected 2 to 256)")
            }
            Self::NotAllowedWithout { other } => write!(f, "not allowed without {other:?}"),
            Self::UnknownDeck { id } => write!(f, "unknown deck {id:?}"),
            Self::DeckWithoutMembers { id } => write!(f, "no event names deck {id:?}"),
            Self::TooManyDeckMembers { id, count } => {
                write!(f, "{count} events name deck {id:?} (at most 65536)")
            }
            Self::ScaledDeckEvent { id } => write!(f, "event {id:?} is in a deck"),
            Self::HiddenHeadline => f.write_str("a headline status must be observable"),
            Self::HiddenUnlisted => f.write_str("only an observable stat can be unlisted"),
            Self::AnswersAndCard => {
                f.write_str("an action answers an event or reacts to a card, not both")
            }
            Self::InvalidImagePath { src } => write!(
                f,
                "invalid image path {src:?} (expected a relative path of segments made of \
                 a-z, 0-9, \"_\", \"-\", and \".\", none starting with \".\", ending in \
                 .svg, .png, or .webp, at most 256 characters)"
            ),
            Self::UnknownLayer { id } => write!(f, "unknown layer {id:?}"),
            Self::LayerNotAllowed => f.write_str("only item and status images can name a layer"),
            Self::DuplicateLayer { id, first } => {
                write!(f, "duplicate layer {id:?} (first listed at {first})")
            }
        }
    }
}

/// The reason an action cannot be taken in the current state
/// (`docs/scenario-format.md`, *Step order*, step 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidActionError {
    /// The episode has ended; only a reset starts a new one.
    EpisodeEnded,
    /// The index does not name a declared action.
    OutOfRange {
        /// The requested index.
        index: usize,
        /// The number of declared actions.
        count: usize,
    },
    /// The action is declared but not legal in the current state (for a
    /// reaction, this includes its card not being in the feed).
    Illegal {
        /// The requested index.
        index: usize,
        /// The id of the action at that index.
        id: ActionId,
    },
}

impl fmt::Display for InvalidActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EpisodeEnded => f.write_str("the episode has ended; reset to start a new one"),
            Self::OutOfRange { index, count } => write!(
                f,
                "action index {index} is out of range (the scenario has {count} actions)"
            ),
            Self::Illegal { index, id } => write!(
                f,
                "action {index} ({:?}) is not legal in the current state",
                id.as_str()
            ),
        }
    }
}

impl std::error::Error for InvalidActionError {}

/// The reason a saved state was rejected by
/// [`SimulationEngine::load_state`](crate::SimulationEngine::load_state)
/// (`docs/scenario-format.md`, *Saved game state*).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum StateError {
    /// The number of stat values differs from the number of declared stats.
    StatCount {
        /// The number of declared stats.
        expected: usize,
        /// The number of values in the state.
        found: usize,
    },
    /// The number of owned counts differs from the number of declared items.
    ItemCount {
        /// The number of declared items.
        expected: usize,
        /// The number of counts in the state.
        found: usize,
    },
    /// A stat value is outside the stat's `[min, max]`.
    StatOutOfRange {
        /// The stat's declaration index.
        index: usize,
        /// The stat's id.
        id: StatId,
        /// The value in the state.
        value: i64,
        /// The stat's `min`.
        min: i64,
        /// The stat's `max`.
        max: i64,
    },
    /// An item is owned more times than its `max_owned`.
    TooManyOwned {
        /// The item's declaration index.
        index: usize,
        /// The item's id.
        id: ItemId,
        /// The owned count in the state.
        count: u64,
        /// The item's `max_owned`.
        max_owned: u64,
    },
    /// The step counter is greater than the scenario's `max_steps`.
    StepOutOfRange {
        /// The step counter in the state.
        step: u64,
        /// The scenario's `max_steps`.
        max_steps: u64,
    },
    /// The episode is running although the step counter equals
    /// `max_steps`: playing on from it would never truncate.
    RunningAtMaxSteps {
        /// The scenario's `max_steps`.
        max_steps: u64,
    },
    /// The `statuses` field is present although the scenario declares no
    /// status, or absent although it declares some.
    StatusesPresence {
        /// Whether the scenario declares at least one status.
        declared: bool,
    },
    /// The number of status values differs from the number of declared
    /// statuses.
    StatusCount {
        /// The number of declared statuses.
        expected: usize,
        /// The number of values in the state.
        found: usize,
    },
    /// A status value is outside `0..=duration`, or outside `0..=1` for a
    /// permanent status.
    StatusOutOfRange {
        /// The status's declaration index.
        index: usize,
        /// The status's id.
        id: StatusId,
        /// The value in the state.
        value: u64,
        /// The largest allowed value: the `duration`, or `1`.
        max: u64,
    },
    /// The `feed` field is present although the scenario declares no feed,
    /// or absent although it declares one.
    FeedPresence {
        /// Whether the scenario declares a feed.
        declared: bool,
    },
    /// The number of feed values differs from the scenario's `feed.size`.
    FeedCount {
        /// The scenario's `feed.size`.
        expected: usize,
        /// The number of values in the state.
        found: usize,
    },
    /// A feed value is greater than the number of declared cards, so it
    /// names no card.
    FeedValueOutOfRange {
        /// The position of the value in the feed.
        position: usize,
        /// The value in the state.
        value: u64,
        /// The number of declared cards: the largest allowed value.
        cards: usize,
    },
    /// A feed value breaks the feed order: a dealt card after an empty
    /// entry, or a card index not greater than the previous one.
    FeedOrder {
        /// The position of the first value out of order.
        position: usize,
    },
    /// The `cooldowns` field is present although no event of the scenario
    /// has memory (`once` or `cooldown`), or absent although some has.
    CooldownsPresence {
        /// Whether at least one event of the scenario has memory.
        declared: bool,
    },
    /// The number of cooldown values differs from the number of events
    /// with memory.
    CooldownCount {
        /// The number of events with memory.
        expected: usize,
        /// The number of values in the state.
        found: usize,
    },
    /// A cooldown value is outside `0..=cooldown`, or outside `0..=1` for
    /// an event with `once`.
    CooldownOutOfRange {
        /// The event's declaration index.
        index: usize,
        /// The event's id.
        id: EventId,
        /// The value in the state.
        value: u64,
        /// The largest allowed value: the `cooldown`, or `1`.
        max: u64,
    },
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StatCount { expected, found } => write!(
                f,
                "the state has {found} stat values, but the scenario declares {expected} stats"
            ),
            Self::ItemCount { expected, found } => write!(
                f,
                "the state has {found} item counts, but the scenario declares {expected} items"
            ),
            Self::StatOutOfRange {
                index,
                id,
                value,
                min,
                max,
            } => write!(
                f,
                "stat {index} ({:?}) is {value}, outside [{min}, {max}]",
                id.as_str()
            ),
            Self::TooManyOwned {
                index,
                id,
                count,
                max_owned,
            } => write!(
                f,
                "item {index} ({:?}) is owned {count} times, more than max_owned ({max_owned})",
                id.as_str()
            ),
            Self::StepOutOfRange { step, max_steps } => {
                write!(f, "step {step} is past max_steps ({max_steps})")
            }
            Self::RunningAtMaxSteps { max_steps } => write!(
                f,
                "the episode is running at max_steps ({max_steps}); it should have been truncated"
            ),
            Self::StatusesPresence { declared: true } => {
                f.write_str("the state has no status values, but the scenario declares statuses")
            }
            Self::StatusesPresence { declared: false } => {
                f.write_str("the state has status values, but the scenario declares no status")
            }
            Self::StatusCount { expected, found } => write!(
                f,
                "the state has {found} status values, but the scenario declares {expected} statuses"
            ),
            Self::StatusOutOfRange {
                index,
                id,
                value,
                max,
            } => write!(
                f,
                "status {index} ({:?}) is {value}, outside [0, {max}]",
                id.as_str()
            ),
            Self::FeedPresence { declared: true } => {
                f.write_str("the state has no feed, but the scenario declares one")
            }
            Self::FeedPresence { declared: false } => {
                f.write_str("the state has a feed, but the scenario declares none")
            }
            Self::FeedCount { expected, found } => write!(
                f,
                "the state has {found} feed values, but the scenario's feed has {expected}"
            ),
            Self::FeedValueOutOfRange {
                position,
                value,
                cards,
            } => write!(f, "feed[{position}] is {value}, outside [0, {cards}]"),
            Self::FeedOrder { position } => write!(
                f,
                "feed[{position}] is out of order (dealt cards must be strictly \
                 increasing, followed by the empty slots)"
            ),
            Self::CooldownsPresence { declared: true } => f.write_str(
                "the state has no cooldown values, but the scenario declares events with memory",
            ),
            Self::CooldownsPresence { declared: false } => f.write_str(
                "the state has cooldown values, but no event of the scenario has memory",
            ),
            Self::CooldownCount { expected, found } => write!(
                f,
                "the state has {found} cooldown values, but the scenario declares \
                 {expected} events with memory"
            ),
            Self::CooldownOutOfRange {
                index,
                id,
                value,
                max,
            } => write!(
                f,
                "event {index} ({:?}) has cooldown value {value}, outside [0, {max}]",
                id.as_str()
            ),
        }
    }
}

impl std::error::Error for StateError {}

#[cfg(test)]
mod tests {
    use super::{JsonPath, PathSegment, ScenarioError, ScenarioErrorKind};

    #[test]
    fn root_path_displays_as_dollar() {
        assert_eq!(JsonPath::root().to_string(), "$");
    }

    #[test]
    fn path_display_uses_dots_and_brackets() {
        let path = JsonPath::root()
            .key("actions")
            .index(2)
            .key("effects")
            .key("hp");
        assert_eq!(path.to_string(), "actions[2].effects.hp");
        let nested = JsonPath::root().key("grid").index(0).index(3);
        assert_eq!(nested.to_string(), "grid[0][3]");
    }

    #[test]
    fn non_identifier_keys_are_quoted() {
        let path = JsonPath::root().key("effects").key("Bad Key").key("x\"y");
        assert_eq!(path.to_string(), r#"effects["Bad Key"]["x\"y"]"#);
        assert_eq!(JsonPath::root().key("").to_string(), r#"[""]"#);
        assert_eq!(JsonPath::root().key("9lives").to_string(), r#"["9lives"]"#);
    }

    #[test]
    fn segments_expose_the_structure() {
        let path = JsonPath::root().key("stats").index(1);
        assert_eq!(
            path.segments(),
            &[PathSegment::Key("stats".into()), PathSegment::Index(1)]
        );
    }

    #[test]
    fn error_display_format() {
        let error = ScenarioError::new(
            JsonPath::root().key("stats").index(1).key("initial"),
            ScenarioErrorKind::OutOfRange {
                value: "120".into(),
                min: "0".into(),
                max: "100".into(),
            },
        );
        assert_eq!(
            error.to_string(),
            "stats[1].initial: 120 is outside [0, 100]"
        );
        let boxed: Box<dyn std::error::Error> = Box::new(error.clone());
        assert_eq!(boxed.to_string(), error.to_string());
    }
}
