//! Path-tracking decoder from a [`Json`] tree to the typed model.
//!
//! It enforces every constraint of `schemas/scenario.schema.json`, unique
//! ids (spec rule 2), stat bounds (spec rule 4), the version of each field
//! (spec rules 11 and 18), event content (spec rules 12 and 21), distinct
//! tag and status lists (spec rule 13), statuses never both applied and
//! cleared by one source (spec rule 14), the feed bounds (spec rule 15),
//! the event source and memory (spec rules 19 and 20), non-zero item
//! deltas (spec rule 22), outcome and deck event weights (spec rule 23),
//! the number of deck members (spec rule 24), and unscaled deck events
//! (spec rule 25), and resolves
//! stat, item, tag, status, event, card, and deck references (spec rule 3),
//! reporting the first violation with its JSON path. The known fields of
//! an object are checked in a fixed order, so the reported error does not
//! depend on JSON key order, except for unknown
//! fields (reported first, in the order they appear in the file) and the
//! entries of objects keyed by stat id (checked in file order).
//! The order is informative (`docs/scenario-format.md`, *Loader validation
//! rules*).
//!
//! Cards are decoded after items and statuses, which their conditions may
//! name, and before actions, whose `card` refers to them. Decks are decoded
//! after actions and before events, whose `deck` refers to them; their
//! members are counted once the events are decoded.
//!
//! Statuses are decoded before actions and events, which refer to them, so
//! the events of a status `event_scaling` are resolved after the events are
//! decoded: an unknown or repeated event there is reported after every other
//! problem of the statuses, items, actions, and events.

use std::collections::BTreeMap;

use super::json::{Json, MAX_INT};
use super::model::{
    Action, ActionId, ActionScaling, AppliesTo, Card, CardId, Condition, Deck, DeckId, EventId,
    EventScaling, Feed, Item, ItemEffects, ItemId, ItemIndex, Lookup, Op, RandomEvent, Reward,
    Scenario, ScenarioId, ScenarioStatus, Stat, StatId, StatIndex, StatMap, StatusId, StatusIndex,
    Subject, TagId, Termination, WeightModifier, WeightedOutcome, item_index, stat_index,
    status_index,
};
use crate::error::{JsonPath, ScenarioError, ScenarioErrorKind as Kind};
use crate::rng::Threshold;

type Result<T> = std::result::Result<T, ScenarioError>;

const MAX_ID_LEN: usize = 64;

/// A supported `schema_version` (spec rule 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Version {
    V1,
    V2,
    V3,
}

impl Version {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "1" => Some(Self::V1),
            "2" => Some(Self::V2),
            "3" => Some(Self::V3),
            _ => None,
        }
    }
}

/// The fields of one kind of object: those each version accepts, and the
/// fields the format defines only from version 2 and only from version 3
/// (in the order spec rules 11 and 18 check them).
struct Fields {
    v1: &'static [&'static str],
    v2: &'static [&'static str],
    v3: &'static [&'static str],
    v2_only: &'static [&'static str],
    v3_only: &'static [&'static str],
}

const ROOT_FIELDS: Fields = Fields {
    v1: &[
        "schema_version",
        "id",
        "name",
        "description",
        "locale",
        "max_steps",
        "stats",
        "per_step_effects",
        "actions",
        "items",
        "events",
        "termination",
        "reward",
    ],
    v2: &[
        "schema_version",
        "id",
        "name",
        "description",
        "locale",
        "max_steps",
        "stats",
        "per_step_effects",
        "tags",
        "statuses",
        "feed",
        "cards",
        "actions",
        "items",
        "events",
        "termination",
        "reward",
    ],
    v3: &[
        "schema_version",
        "id",
        "name",
        "description",
        "locale",
        "max_steps",
        "stats",
        "per_step_effects",
        "tags",
        "statuses",
        "feed",
        "cards",
        "actions",
        "items",
        "decks",
        "events",
        "termination",
        "reward",
    ],
    v2_only: &["tags", "statuses", "feed", "cards"],
    v3_only: &["decks"],
};
const STAT_FIELDS: &[&str] = &["id", "label", "min", "max", "initial", "observable"];
const ACTION_FIELDS: Fields = Fields {
    v1: &[
        "id",
        "label",
        "description",
        "requires",
        "acquires",
        "effects",
    ],
    v2: &[
        "id",
        "label",
        "description",
        "requires",
        "acquires",
        "effects",
        "tags",
        "card",
        "apply_statuses",
        "clear_statuses",
    ],
    v3: &[
        "id",
        "label",
        "description",
        "requires",
        "acquires",
        "effects",
        "item_effects",
        "tags",
        "card",
        "apply_statuses",
        "clear_statuses",
        "outcomes",
    ],
    v2_only: &["tags", "card", "apply_statuses", "clear_statuses"],
    v3_only: &["item_effects", "outcomes"],
};
const ITEM_FIELDS: &[&str] = &[
    "id",
    "label",
    "description",
    "price",
    "passive_effects",
    "max_owned",
    "observable",
];
const EVENT_FIELDS: Fields = Fields {
    v1: &[
        "id",
        "label",
        "text",
        "probability",
        "conditions",
        "effects",
    ],
    v2: &[
        "id",
        "label",
        "text",
        "probability",
        "conditions",
        "effects",
        "apply_statuses",
        "clear_statuses",
    ],
    v3: &[
        "id",
        "label",
        "text",
        "probability",
        "deck",
        "weight",
        "conditions",
        "weight_modifiers",
        "once",
        "cooldown",
        "effects",
        "item_effects",
        "apply_statuses",
        "clear_statuses",
        "outcomes",
    ],
    v2_only: &["apply_statuses", "clear_statuses"],
    v3_only: &[
        "deck",
        "weight",
        "weight_modifiers",
        "once",
        "cooldown",
        "item_effects",
        "outcomes",
    ],
};
const STATUS_FIELDS: &[&str] = &[
    "id",
    "label",
    "description",
    "duration",
    "observable",
    "per_step_effects",
    "action_scaling",
    "event_scaling",
];
const ACTION_SCALING_FIELDS: &[&str] = &["tags", "stats", "percent", "applies_to"];
const EVENT_SCALING_FIELDS: &[&str] = &["events", "percent"];
/// Largest *percent* (spec rule 15 and the `percent` schema type).
const MAX_PERCENT: u32 = 10_000;
const FEED_FIELDS: &[&str] = &["size"];
const CARD_FIELDS: &[&str] = &[
    "id",
    "label",
    "text",
    "weight",
    "conditions",
    "weight_modifiers",
];
const WEIGHT_MODIFIER_FIELDS: &[&str] = &["conditions", "add"];
const DECK_FIELDS: &[&str] = &["id", "probability", "conditions"];
/// Largest number of members of a deck (spec rule 24): with weights of at
/// most [`u16::MAX`], the total weight of a deal stays below `2^32`.
const MAX_DECK_MEMBERS: usize = 65_536;
const OUTCOME_FIELDS: &[&str] = &[
    "weight",
    "weight_modifiers",
    "text",
    "effects",
    "item_effects",
    "apply_statuses",
    "clear_statuses",
];
/// The number of entries an `outcomes` list may have (spec rule 23).
const OUTCOME_COUNT: std::ops::RangeInclusive<usize> = 2..=256;
/// Largest number of cards (spec rule 15): with weights of at most
/// [`u16::MAX`], the total weight of a deal stays below `2^32`.
const MAX_CARDS: usize = 65_536;
const CONDITION_FIELDS: &[&str] = &["stat", "item", "status", "op", "value"];
const TERMINATION_FIELDS: &[&str] = &["failure", "victory"];
const REWARD_FIELDS: &[&str] = &["stat_weights", "victory_bonus", "failure_penalty"];

/// Decodes a parsed scenario document.
pub(crate) fn scenario(root: &Json) -> Result<Scenario> {
    let obj = Obj::new(root, JsonPath::root())?;
    // The version comes first: a newer file may use fields this loader does
    // not know, and "unsupported version" is the useful message then.
    let (value, path) = obj.required("schema_version")?;
    let text = string(value, &path)?;
    let version = Version::parse(text).ok_or_else(|| {
        fail(
            &path,
            Kind::UnsupportedVersion {
                version: text.to_owned(),
            },
        )
    })?;
    obj.check_fields(version, &ROOT_FIELDS)?;

    let id = ScenarioId::new(obj.required_with("id", id_value)?);
    let name = obj.required_with("name", text_value)?;
    let description = obj.optional_with("description", text_value)?;
    let locale = obj.required_with("locale", locale)?;
    let max_steps = obj.required_with("max_steps", positive_int)?;

    let mut lookup = Lookup::default();
    let stats = obj.required_with("stats", |v, p| {
        non_empty_array(v, p, |i, v, p| decode_stat(i, v, p, &mut lookup.stats))
    })?;
    let per_step_effects = obj
        .optional_with("per_step_effects", |v, p| stat_map(v, p, &lookup, int))?
        .unwrap_or_default();
    let tags = obj
        .optional_with("tags", |v, p| {
            array(v, p, |i, v, p| decode_tag(i, v, p, &mut lookup.tags))
        })?
        .unwrap_or_default();
    let mut unresolved_event_scaling = Vec::new();
    let mut statuses = obj
        .optional_with("statuses", |v, p| {
            array(v, p, |i, v, p| {
                let (declared, unresolved) = decode_status(i, v, p, &mut lookup)?;
                unresolved_event_scaling.push(unresolved);
                Ok(declared)
            })
        })?
        .unwrap_or_default();
    let items = obj
        .optional_with("items", |v, p| {
            array(v, p, |i, v, p| decode_item(i, v, p, &mut lookup))
        })?
        .unwrap_or_default();
    let (feed, cards) = decode_feed_and_cards(&obj, &mut lookup)?;
    let actions = obj.required_with("actions", |v, p| {
        non_empty_array(v, p, |i, v, p| decode_action(version, i, v, p, &mut lookup))
    })?;
    let mut decks = obj
        .optional_with("decks", |v, p| {
            array(v, p, |i, v, p| decode_deck(i, v, p, &mut lookup))
        })?
        .unwrap_or_default();
    let events = obj
        .optional_with("events", |v, p| {
            array(v, p, |i, v, p| decode_event(version, i, v, p, &mut lookup))
        })?
        .unwrap_or_default();
    deck_members(&mut decks, &events)?;
    for (status, unresolved) in statuses.iter_mut().zip(unresolved_event_scaling) {
        status.event_scaling = unresolved
            .into_iter()
            .map(|entry| entry.resolve(&lookup, &events))
            .collect::<Result<_>>()?;
    }
    let termination = obj
        .optional_with("termination", |v, p| decode_termination(v, p, &lookup))?
        .unwrap_or_default();
    let reward = obj
        .optional_with("reward", |v, p| decode_reward(v, p, &lookup))?
        .unwrap_or_default();
    let actions_declare_outcomes = actions.iter().any(|action| !action.outcomes.is_empty());
    let declares_outcomes =
        actions_declare_outcomes || events.iter().any(|event| !event.outcomes.is_empty());

    Ok(Scenario {
        id,
        name,
        description,
        locale,
        max_steps,
        stats,
        per_step_effects,
        tags,
        statuses,
        feed,
        cards,
        actions,
        items,
        decks,
        events,
        termination,
        reward,
        declares_outcomes,
        actions_declare_outcomes,
        lookup,
    })
}

/// Decodes `feed`, then `cards`, then checks the rest of spec rule 15:
/// both present or both absent (the absent one is reported missing) and
/// `feed.size` at most the number of cards. Cards come before actions,
/// whose `card` refers to them, and after items and statuses, which their
/// conditions may name.
fn decode_feed_and_cards(obj: &Obj<'_>, lookup: &mut Lookup) -> Result<(Option<Feed>, Vec<Card>)> {
    let size = obj.optional_with("feed", |v, p| {
        let feed = Obj::new(v, p.clone())?;
        feed.deny_unknown(FEED_FIELDS)?;
        feed.required_with("size", positive_int)
    })?;
    let cards = obj.optional_with("cards", |v, p| {
        let cards = non_empty_array(v, p, |i, v, p| decode_card(i, v, p, lookup))?;
        if cards.len() > MAX_CARDS {
            return Err(fail(p, Kind::TooManyElements { max: MAX_CARDS }));
        }
        Ok(cards)
    })?;
    match (size, cards) {
        (None, None) => Ok((None, Vec::new())),
        (Some(_), None) => Err(fail(&obj.path.key("cards"), Kind::MissingField)),
        (None, Some(_)) => Err(fail(&obj.path.key("feed"), Kind::MissingField)),
        (Some(size), Some(cards)) => match usize::try_from(size) {
            Ok(size) if size <= cards.len() => Ok((Some(Feed { size }), cards)),
            _ => Err(fail(
                &obj.path.key("feed").key("size"),
                Kind::FeedLargerThanCards {
                    size,
                    cards: cards.len(),
                },
            )),
        },
    }
}

/// Decodes a declared card (spec rule 2) with its base weight in
/// `0..=65535` and its weight modifiers, each with at least one condition
/// (spec rule 15).
fn decode_card(index: usize, value: &Json, path: &JsonPath, lookup: &mut Lookup) -> Result<Card> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(CARD_FIELDS)?;
    let id = obj.required_with("id", id_value)?;
    let card = Card {
        label: obj.required_with("label", text_value)?,
        text: obj.optional_with("text", text_value)?,
        weight: obj.required_with("weight", |v, p| {
            let i = int(v, p)?;
            u16::try_from(i).map_err(|_| out_of_range(p, i.to_string(), "0", &u16::MAX.to_string()))
        })?,
        conditions: obj
            .optional_with("conditions", |v, p| conditions(v, p, lookup))?
            .unwrap_or_default(),
        weight_modifiers: obj
            .optional_with("weight_modifiers", |v, p| {
                array(v, p, |_, v, p| decode_weight_modifier(v, p, lookup))
            })?
            .unwrap_or_default(),
        id: CardId::new(id.clone()),
    };
    register(&mut lookup.cards, id, index, path, "cards", |i| i)?;
    Ok(card)
}

fn decode_weight_modifier(
    value: &Json,
    path: &JsonPath,
    lookup: &Lookup,
) -> Result<WeightModifier> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(WEIGHT_MODIFIER_FIELDS)?;
    let conditions = obj.required_with("conditions", |v, p| {
        let list = conditions(v, p, lookup)?;
        if list.is_empty() {
            return Err(fail(p, Kind::EmptyArray));
        }
        Ok(list)
    })?;
    let add = obj.required_with("add", int)?;
    Ok(WeightModifier { conditions, add })
}

fn decode_stat(
    index: usize,
    value: &Json,
    path: &JsonPath,
    lookup: &mut BTreeMap<String, StatIndex>,
) -> Result<Stat> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(STAT_FIELDS)?;
    let id = obj.required_with("id", id_value)?;
    let stat = Stat {
        label: obj.required_with("label", text_value)?,
        min: obj.required_with("min", int)?,
        max: obj.required_with("max", int)?,
        initial: obj.required_with("initial", int)?,
        observable: obj.optional_with("observable", boolean)?.unwrap_or(true),
        id: StatId::new(id.clone()),
    };
    check_bounds(&stat, path)?;
    register(lookup, id, stat_index(index), path, "stats", StatIndex::get)?;
    Ok(stat)
}

fn decode_item(index: usize, value: &Json, path: &JsonPath, lookup: &mut Lookup) -> Result<Item> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(ITEM_FIELDS)?;
    let id = obj.required_with("id", id_value)?;
    let item = Item {
        label: obj.required_with("label", text_value)?,
        description: obj.optional_with("description", text_value)?,
        price: obj
            .optional_with("price", |v, p| stat_map(v, p, lookup, positive_int_i64))?
            .unwrap_or_default(),
        passive_effects: obj
            .optional_with("passive_effects", |v, p| stat_map(v, p, lookup, int))?
            .unwrap_or_default(),
        max_owned: obj.optional_with("max_owned", positive_int)?.unwrap_or(1),
        observable: obj.optional_with("observable", boolean)?.unwrap_or(true),
        id: ItemId::new(id.clone()),
    };
    register(
        &mut lookup.items,
        id,
        item_index(index),
        path,
        "items",
        ItemIndex::get,
    )?;
    Ok(item)
}

/// Decodes a declared tag (spec rule 2).
fn decode_tag(
    index: usize,
    value: &Json,
    path: &JsonPath,
    lookup: &mut BTreeMap<String, usize>,
) -> Result<TagId> {
    let id = id_value(value, path)?;
    register(lookup, id.clone(), index, path, "tags", |i| i)?;
    Ok(TagId::new(id))
}

/// Decodes an action's `tags`: declared (spec rule 3) and distinct (spec
/// rule 13), in the order listed.
fn tag_list(value: &Json, path: &JsonPath, lookup: &Lookup) -> Result<Vec<TagId>> {
    distinct_ids(
        value,
        path,
        |id, p| {
            if lookup.tags.contains_key(&id) {
                Ok(TagId::new(id))
            } else {
                Err(fail(p, Kind::UnknownTag { id }))
            }
        },
        |id, first| Kind::DuplicateTag { id, first },
    )
}

/// Decodes a list of ids, each resolved by `resolve` (which reports an
/// unknown id), then rejects the first id listed twice with the error
/// built by `duplicate` (spec rule 13). The result is in the order listed.
fn distinct_ids<T>(
    value: &Json,
    path: &JsonPath,
    mut resolve: impl FnMut(String, &JsonPath) -> Result<T>,
    duplicate: impl Fn(String, JsonPath) -> Kind,
) -> Result<Vec<T>> {
    let mut first_listed = BTreeMap::new();
    array(value, path, |i, v, p| {
        let id = id_value(v, p)?;
        let resolved = resolve(id.clone(), p)?;
        if let Some(&first) = first_listed.get(&id) {
            return Err(fail(p, duplicate(id, path.index(first))));
        }
        first_listed.insert(id, i);
        Ok(resolved)
    })
}

/// [`distinct_ids`] for a list that must not be empty (the scaling lists
/// of spec rule 13).
fn non_empty_distinct_ids<T>(
    value: &Json,
    path: &JsonPath,
    resolve: impl FnMut(String, &JsonPath) -> Result<T>,
    duplicate: impl Fn(String, JsonPath) -> Kind,
) -> Result<Vec<T>> {
    let ids = distinct_ids(value, path, resolve, duplicate)?;
    if ids.is_empty() {
        return Err(fail(path, Kind::EmptyArray));
    }
    Ok(ids)
}

/// Decodes an action scaling entry: declared and distinct `tags` and
/// `stats` (spec rules 3 and 13), a *percent*, and `applies_to`.
fn decode_action_scaling(value: &Json, path: &JsonPath, lookup: &Lookup) -> Result<ActionScaling> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(ACTION_SCALING_FIELDS)?;
    let tags = obj.optional_with("tags", |v, p| {
        non_empty_distinct_ids(
            v,
            p,
            |id, p| {
                if lookup.tags.contains_key(&id) {
                    Ok(TagId::new(id))
                } else {
                    Err(fail(p, Kind::UnknownTag { id }))
                }
            },
            |id, first| Kind::DuplicateTag { id, first },
        )
    })?;
    let stats = obj.required_with("stats", |v, p| {
        non_empty_distinct_ids(
            v,
            p,
            |id, p| resolve_stat(&id, p, lookup),
            |id, first| Kind::DuplicateStat { id, first },
        )
    })?;
    let percent = obj.required_with("percent", percent)?;
    let applies_to = obj
        .optional_with("applies_to", |v, p| {
            let text = string(v, p)?;
            AppliesTo::parse(text).ok_or_else(|| {
                fail(
                    p,
                    Kind::UnknownChoice {
                        found: text.to_owned(),
                        expected: AppliesTo::NAMES,
                    },
                )
            })
        })?
        .unwrap_or(AppliesTo::All);
    Ok(ActionScaling {
        tags,
        stats,
        percent,
        applies_to,
    })
}

/// An event scaling entry whose `events` are checked to be a non-empty
/// list of ids but not yet resolved, because events are decoded after the
/// statuses. Resolving checks each id, then its distinctness, as for every
/// other id list.
struct UnresolvedEventScaling {
    /// The `events` list path and each listed id.
    path: JsonPath,
    events: Vec<String>,
    percent: u32,
}

impl UnresolvedEventScaling {
    /// Resolves the events against the declared ones (spec rule 3), each
    /// one before rejecting it as a deck event (spec rule 25), then as
    /// repeated (spec rule 13).
    fn resolve(self, lookup: &Lookup, declared: &[RandomEvent]) -> Result<EventScaling> {
        let mut first_listed = BTreeMap::new();
        let mut events = Vec::with_capacity(self.events.len());
        for (i, id) in self.events.into_iter().enumerate() {
            let entry = self.path.index(i);
            let Some(&event) = lookup.events.get(&id) else {
                return Err(fail(&entry, Kind::UnknownEvent { id }));
            };
            if declared[event].deck.is_some() {
                return Err(fail(&entry, Kind::ScaledDeckEvent { id }));
            }
            if let Some(&first) = first_listed.get(&id) {
                return Err(fail(
                    &entry,
                    Kind::DuplicateEvent {
                        id,
                        first: self.path.index(first),
                    },
                ));
            }
            first_listed.insert(id, i);
            events.push(event);
        }
        Ok(EventScaling {
            events,
            percent: self.percent,
        })
    }
}

/// Decodes an event scaling entry, leaving its events to resolve.
fn decode_event_scaling(value: &Json, path: &JsonPath) -> Result<UnresolvedEventScaling> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(EVENT_SCALING_FIELDS)?;
    let (events, events_path) = obj.required("events")?;
    let events = non_empty_array(events, &events_path, |_, v, p| id_value(v, p))?;
    let percent = obj.required_with("percent", percent)?;
    Ok(UnresolvedEventScaling {
        path: events_path,
        events,
        percent,
    })
}

/// Decodes a declared status (spec rule 2). Its `per_step_effects` and
/// `action_scaling` may only name stats and tags, which are decoded first;
/// its `event_scaling` is returned unresolved, and the returned status has
/// none until it is resolved.
fn decode_status(
    index: usize,
    value: &Json,
    path: &JsonPath,
    lookup: &mut Lookup,
) -> Result<(ScenarioStatus, Vec<UnresolvedEventScaling>)> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(STATUS_FIELDS)?;
    let id = obj.required_with("id", id_value)?;
    let status = ScenarioStatus {
        label: obj.required_with("label", text_value)?,
        description: obj.optional_with("description", text_value)?,
        duration: obj.optional_with("duration", positive_int)?,
        observable: obj.optional_with("observable", boolean)?.unwrap_or(true),
        per_step_effects: obj
            .optional_with("per_step_effects", |v, p| stat_map(v, p, lookup, int))?
            .unwrap_or_default(),
        action_scaling: obj
            .optional_with("action_scaling", |v, p| {
                array(v, p, |_, v, p| decode_action_scaling(v, p, lookup))
            })?
            .unwrap_or_default(),
        event_scaling: Vec::new(),
        id: StatusId::new(id.clone()),
    };
    let unresolved = obj
        .optional_with("event_scaling", |v, p| {
            array(v, p, |_, v, p| decode_event_scaling(v, p))
        })?
        .unwrap_or_default();
    register(
        &mut lookup.statuses,
        id,
        status_index(index),
        path,
        "statuses",
        StatusIndex::get,
    )?;
    Ok((status, unresolved))
}

/// Decodes an `apply_statuses` or `clear_statuses` list: declared (spec
/// rule 3) and distinct (spec rule 13), in the order listed, with each id.
fn status_list(
    value: &Json,
    path: &JsonPath,
    lookup: &Lookup,
) -> Result<Vec<(StatusIndex, String)>> {
    distinct_ids(
        value,
        path,
        |id, p| match lookup.statuses.get(&id) {
            Some(&status) => Ok((status, id)),
            None => Err(fail(p, Kind::UnknownStatus { id })),
        },
        |id, first| Kind::DuplicateStatus { id, first },
    )
}

/// Decodes the `apply_statuses` and `clear_statuses` of an action or an
/// event, then rejects the first `clear_statuses` entry that is also in
/// `apply_statuses` (spec rule 14).
fn status_changes(obj: &Obj<'_>, lookup: &Lookup) -> Result<(Vec<StatusIndex>, Vec<StatusIndex>)> {
    let apply = obj
        .optional_with("apply_statuses", |v, p| status_list(v, p, lookup))?
        .unwrap_or_default();
    let clear = obj
        .optional_with("clear_statuses", |v, p| status_list(v, p, lookup))?
        .unwrap_or_default();
    if let Some(position) = clear
        .iter()
        .position(|(status, _)| apply.iter().any(|(applied, _)| applied == status))
    {
        return Err(fail(
            &obj.path.key("clear_statuses").index(position),
            Kind::AppliedAndCleared {
                id: clear[position].1.clone(),
            },
        ));
    }
    let indices = |list: Vec<(StatusIndex, String)>| list.into_iter().map(|(s, _)| s).collect();
    Ok((indices(apply), indices(clear)))
}

fn decode_action(
    version: Version,
    index: usize,
    value: &Json,
    path: &JsonPath,
    lookup: &mut Lookup,
) -> Result<Action> {
    let obj = Obj::new(value, path.clone())?;
    obj.check_fields(version, &ACTION_FIELDS)?;
    let id = obj.required_with("id", id_value)?;
    let label = obj.required_with("label", text_value)?;
    let description = obj.optional_with("description", text_value)?;
    let requires = obj
        .optional_with("requires", |v, p| conditions(v, p, lookup))?
        .unwrap_or_default();
    let acquires = obj.optional_with("acquires", |v, p| item_ref(v, p, lookup))?;
    let effects = obj
        .optional_with("effects", |v, p| stat_map(v, p, lookup, int))?
        .unwrap_or_default();
    let item_effects = obj
        .optional_with("item_effects", |v, p| item_effects(v, p, lookup))?
        .unwrap_or_default();
    let tags = obj
        .optional_with("tags", |v, p| tag_list(v, p, lookup))?
        .unwrap_or_default();
    let card = obj.optional_with("card", |v, p| {
        let id = id_value(v, p)?;
        lookup
            .cards
            .get(&id)
            .copied()
            .ok_or_else(|| fail(p, Kind::UnknownCard { id }))
    })?;
    let (apply_statuses, clear_statuses) = status_changes(&obj, lookup)?;
    let outcomes = obj
        .optional_with("outcomes", |v, p| outcomes(v, p, lookup))?
        .unwrap_or_default();
    let action = Action {
        id: ActionId::new(id.clone()),
        label,
        description,
        requires,
        acquires,
        effects,
        item_effects,
        tags,
        card,
        apply_statuses,
        clear_statuses,
        outcomes,
    };
    register(&mut lookup.actions, id, index, path, "actions", |i| i)?;
    Ok(action)
}

fn decode_event(
    version: Version,
    index: usize,
    value: &Json,
    path: &JsonPath,
    lookup: &mut Lookup,
) -> Result<RandomEvent> {
    let obj = Obj::new(value, path.clone())?;
    obj.check_fields(version, &EVENT_FIELDS)?;
    let id = obj.required_with("id", id_value)?;
    let label = obj.required_with("label", text_value)?;
    let text = obj.optional_with("text", text_value)?;
    // Spec rule 19: exactly one source, reported at the event. Versions 1
    // and 2 have no `deck` (rejected above), so `probability` is required.
    let has_deck = obj.optional("deck").is_some();
    if version == Version::V3 && obj.optional("probability").is_some() == has_deck {
        return Err(fail(path, Kind::EventSource));
    }
    let (probability, threshold) = if has_deck {
        (None, None)
    } else {
        let (p, t) = obj.required_with("probability", probability)?;
        (Some(p), Some(t))
    };
    let deck = obj.optional_with("deck", |v, p| {
        let id = id_value(v, p)?;
        lookup
            .decks
            .get(&id)
            .copied()
            .ok_or_else(|| fail(p, Kind::UnknownDeck { id }))
    })?;
    let weight = if has_deck {
        Some(obj.required_with("weight", positive_weight)?)
    } else {
        deny_without_deck(&obj, "weight")?;
        None
    };
    let conditions = obj
        .optional_with("conditions", |v, p| conditions(v, p, lookup))?
        .unwrap_or_default();
    if !has_deck {
        deny_without_deck(&obj, "weight_modifiers")?;
    }
    let weight_modifiers = obj
        .optional_with("weight_modifiers", |v, p| {
            array(v, p, |_, v, p| decode_weight_modifier(v, p, lookup))
        })?
        .unwrap_or_default();
    let once = obj.optional_with("once", boolean)?.unwrap_or(false);
    // Spec rule 20: the exclusion is on the presence of both keys.
    if obj.optional("once").is_some() && obj.optional("cooldown").is_some() {
        return Err(fail(
            &path.key("cooldown"),
            Kind::NotAllowedWith { other: "once" },
        ));
    }
    let cooldown = obj.optional_with("cooldown", positive_int)?;
    let effects = match version {
        // Version 1 keeps its rule: `effects` is required and non-empty.
        Version::V1 => obj.required_with("effects", |v, p| {
            if matches!(v, Json::Object(members) if members.is_empty()) {
                return Err(fail(p, Kind::EmptyObject));
            }
            stat_map(v, p, lookup, int)
        })?,
        Version::V2 | Version::V3 => obj
            .optional_with("effects", |v, p| stat_map(v, p, lookup, int))?
            .unwrap_or_default(),
    };
    let item_effects = obj
        .optional_with("item_effects", |v, p| item_effects(v, p, lookup))?
        .unwrap_or_default();
    let (apply_statuses, clear_statuses) = status_changes(&obj, lookup)?;
    let outcomes = obj
        .optional_with("outcomes", |v, p| outcomes(v, p, lookup))?
        .unwrap_or_default();
    // Spec rules 12 (version 2) and 21 (version 3). Under version 1 the
    // status lists are always empty and `effects` is non-empty, so this
    // never fires there; under versions 1 and 2 `item_effects` and
    // `outcomes` are empty.
    if effects.is_empty()
        && item_effects.is_empty()
        && apply_statuses.is_empty()
        && clear_statuses.is_empty()
        && outcomes.is_empty()
    {
        let kind = match version {
            Version::V3 => Kind::NoEventContent,
            Version::V1 | Version::V2 => Kind::NoEventOutcome,
        };
        return Err(fail(path, kind));
    }
    register(&mut lookup.events, id.clone(), index, path, "events", |i| i)?;
    Ok(RandomEvent {
        id: EventId::new(id),
        label,
        text,
        probability,
        threshold,
        deck,
        weight,
        conditions,
        weight_modifiers,
        once,
        cooldown,
        effects,
        item_effects,
        apply_statuses,
        clear_statuses,
        outcomes,
    })
}

/// Spec rule 19: rejects the field `name` of an event without `deck`.
fn deny_without_deck(obj: &Obj<'_>, name: &str) -> Result<()> {
    match obj.optional(name) {
        Some((_, path)) => Err(fail(&path, Kind::NotAllowedWithout { other: "deck" })),
        None => Ok(()),
    }
}

/// Decodes the weight of an outcome or a deck event, in `1..=65535` (spec
/// rule 23).
fn positive_weight(value: &Json, path: &JsonPath) -> Result<u16> {
    let i = int(value, path)?;
    u16::try_from(i)
        .ok()
        .filter(|&w| w >= 1)
        .ok_or_else(|| out_of_range(path, i.to_string(), "1", &u16::MAX.to_string()))
}

/// Decodes a declared deck (spec rule 2) with its probability (spec rule
/// 10) and conditions. Its members are filled in by [`deck_members`].
fn decode_deck(index: usize, value: &Json, path: &JsonPath, lookup: &mut Lookup) -> Result<Deck> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(DECK_FIELDS)?;
    let id = obj.required_with("id", id_value)?;
    let (probability, threshold) = obj.required_with("probability", probability)?;
    let conditions = obj
        .optional_with("conditions", |v, p| conditions(v, p, lookup))?
        .unwrap_or_default();
    register(&mut lookup.decks, id.clone(), index, path, "decks", |i| i)?;
    Ok(Deck {
        id: DeckId::new(id),
        probability,
        threshold,
        conditions,
        members: Vec::new(),
    })
}

/// Fills in the members of every deck, in event declaration order, then
/// checks spec rule 24 in deck declaration order: 1 to 65536 members.
fn deck_members(decks: &mut [Deck], events: &[RandomEvent]) -> Result<()> {
    for (index, event) in events.iter().enumerate() {
        if let Some(deck) = event.deck {
            decks[deck].members.push(index);
        }
    }
    for (index, deck) in decks.iter().enumerate() {
        let count = deck.members.len();
        let id = deck.id.as_str().to_owned();
        let kind = if count == 0 {
            Kind::DeckWithoutMembers { id }
        } else if count > MAX_DECK_MEMBERS {
            Kind::TooManyDeckMembers { id, count }
        } else {
            continue;
        };
        return Err(fail(&JsonPath::root().key("decks").index(index), kind));
    }
    Ok(())
}

/// Decodes an `outcomes` list (spec rule 23): every outcome, then the
/// number of them, 2 to 256.
fn outcomes(value: &Json, path: &JsonPath, lookup: &Lookup) -> Result<Vec<WeightedOutcome>> {
    let list = array(value, path, |_, v, p| decode_outcome(v, p, lookup))?;
    if !OUTCOME_COUNT.contains(&list.len()) {
        return Err(fail(path, Kind::OutcomeCount { count: list.len() }));
    }
    Ok(list)
}

/// Decodes one outcome (spec rule 23): a base weight in `1..=65535`, weight
/// modifiers with at least one condition each, and the content of a source
/// (spec rules 3, 13, 14, and 22).
fn decode_outcome(value: &Json, path: &JsonPath, lookup: &Lookup) -> Result<WeightedOutcome> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(OUTCOME_FIELDS)?;
    let weight = obj.required_with("weight", positive_weight)?;
    let weight_modifiers = obj
        .optional_with("weight_modifiers", |v, p| {
            array(v, p, |_, v, p| decode_weight_modifier(v, p, lookup))
        })?
        .unwrap_or_default();
    let text = obj.optional_with("text", text_value)?;
    let effects = obj
        .optional_with("effects", |v, p| stat_map(v, p, lookup, int))?
        .unwrap_or_default();
    let item_effects = obj
        .optional_with("item_effects", |v, p| item_effects(v, p, lookup))?
        .unwrap_or_default();
    let (apply_statuses, clear_statuses) = status_changes(&obj, lookup)?;
    Ok(WeightedOutcome {
        weight,
        weight_modifiers,
        text,
        effects,
        item_effects,
        apply_statuses,
        clear_statuses,
    })
}

/// Decodes an `item_effects` object (spec rules 3 and 22): every key is a
/// declared item and every delta a non-zero *int*, checked one entry at a
/// time in file order, then sorted into item declaration order.
fn item_effects(value: &Json, path: &JsonPath, lookup: &Lookup) -> Result<ItemEffects> {
    let Json::Object(members) = value else {
        return Err(wrong_type(value, path, "an object"));
    };
    let mut entries = Vec::with_capacity(members.len());
    for (key, member) in members {
        let member_path = path.key(key);
        check_id(key, &member_path)?;
        let delta = int(member, &member_path)?;
        let item = lookup
            .items
            .get(key)
            .copied()
            .ok_or_else(|| fail(&member_path, Kind::UnknownItem { id: key.clone() }))?;
        if delta == 0 {
            return Err(fail(&member_path, Kind::ZeroItemDelta));
        }
        entries.push((item, delta));
    }
    // Keys are unique (the reader rejects duplicates) and item ids are
    // unique, so each item appears at most once.
    entries.sort_by_key(|&(item, _)| item);
    Ok(entries)
}

/// Spec rule 4: `min < max` and `min <= initial <= max`.
fn check_bounds(stat: &Stat, path: &JsonPath) -> Result<()> {
    if stat.min >= stat.max {
        return Err(fail(
            &path.key("max"),
            Kind::EmptyRange {
                min: stat.min,
                max: stat.max,
            },
        ));
    }
    if !(stat.min..=stat.max).contains(&stat.initial) {
        return Err(out_of_range(
            &path.key("initial"),
            stat.initial.to_string(),
            &stat.min.to_string(),
            &stat.max.to_string(),
        ));
    }
    Ok(())
}

/// Adds `id` to a lookup table, rejecting a second declaration (spec rule
/// 2). `path` is the element being declared, `collection` the top-level
/// array holding it, and `position` maps an index back to its array position.
fn register<I: Copy>(
    table: &mut BTreeMap<String, I>,
    id: String,
    index: I,
    path: &JsonPath,
    collection: &str,
    position: impl Fn(I) -> usize,
) -> Result<()> {
    if let Some(&first) = table.get(&id) {
        return Err(fail(
            path,
            Kind::DuplicateId {
                id,
                first: JsonPath::root().key(collection).index(position(first)),
            },
        ));
    }
    table.insert(id, index);
    Ok(())
}

fn decode_termination(value: &Json, path: &JsonPath, lookup: &Lookup) -> Result<Termination> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(TERMINATION_FIELDS)?;
    Ok(Termination {
        failure: obj
            .optional_with("failure", |v, p| conditions(v, p, lookup))?
            .unwrap_or_default(),
        victory: obj
            .optional_with("victory", |v, p| conditions(v, p, lookup))?
            .unwrap_or_default(),
    })
}

fn decode_reward(value: &Json, path: &JsonPath, lookup: &Lookup) -> Result<Reward> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(REWARD_FIELDS)?;
    Ok(Reward {
        stat_weights: obj
            .optional_with("stat_weights", |v, p| {
                stat_map(v, p, lookup, bounded_number)
            })?
            .unwrap_or_default(),
        victory_bonus: obj
            .optional_with("victory_bonus", bounded_number)?
            .unwrap_or(0.0),
        failure_penalty: obj
            .optional_with("failure_penalty", bounded_number)?
            .unwrap_or(0.0),
    })
}

fn conditions(value: &Json, path: &JsonPath, lookup: &Lookup) -> Result<Vec<Condition>> {
    array(value, path, |_, v, p| condition(v, p, lookup))
}

fn condition(value: &Json, path: &JsonPath, lookup: &Lookup) -> Result<Condition> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(CONDITION_FIELDS)?;
    let subject = match (
        obj.optional("stat"),
        obj.optional("item"),
        obj.optional("status"),
    ) {
        (Some((v, p)), None, None) => Subject::Stat(stat_ref(v, &p, lookup)?),
        (None, Some((v, p)), None) => Subject::Item(item_ref(v, &p, lookup)?),
        // Version 1 declares no statuses, so a `status` condition there is
        // an unknown status, as the spec requires.
        (None, None, Some((v, p))) => Subject::Status(status_ref(v, &p, lookup)?),
        _ => return Err(fail(path, Kind::ConditionSubject)),
    };
    let op = obj.required_with("op", |v, p| {
        let text = string(v, p)?;
        Op::parse(text).ok_or_else(|| {
            fail(
                p,
                Kind::UnknownOperator {
                    op: text.to_owned(),
                },
            )
        })
    })?;
    let value = obj.required_with("value", int)?;
    Ok(Condition { subject, op, value })
}

fn stat_ref(value: &Json, path: &JsonPath, lookup: &Lookup) -> Result<StatIndex> {
    let id = id_value(value, path)?;
    resolve_stat(&id, path, lookup)
}

fn item_ref(value: &Json, path: &JsonPath, lookup: &Lookup) -> Result<ItemIndex> {
    let id = id_value(value, path)?;
    lookup
        .items
        .get(&id)
        .copied()
        .ok_or_else(|| fail(path, Kind::UnknownItem { id }))
}

fn status_ref(value: &Json, path: &JsonPath, lookup: &Lookup) -> Result<StatusIndex> {
    let id = id_value(value, path)?;
    lookup
        .statuses
        .get(&id)
        .copied()
        .ok_or_else(|| fail(path, Kind::UnknownStatus { id }))
}

fn resolve_stat(id: &str, path: &JsonPath, lookup: &Lookup) -> Result<StatIndex> {
    lookup
        .stats
        .get(id)
        .copied()
        .ok_or_else(|| fail(path, Kind::UnknownStat { id: id.to_owned() }))
}

/// Decodes an object keyed by stat ids, sorted into stat declaration order.
fn stat_map<T>(
    value: &Json,
    path: &JsonPath,
    lookup: &Lookup,
    decode_value: impl Fn(&Json, &JsonPath) -> Result<T>,
) -> Result<StatMap<T>> {
    let Json::Object(members) = value else {
        return Err(wrong_type(value, path, "an object"));
    };
    let mut entries = Vec::with_capacity(members.len());
    for (key, member) in members {
        let member_path = path.key(key);
        check_id(key, &member_path)?;
        let decoded = decode_value(member, &member_path)?;
        entries.push((resolve_stat(key, &member_path, lookup)?, decoded));
    }
    // Keys are unique (the reader rejects duplicates) and stat ids are
    // unique, so each stat appears at most once.
    Ok(StatMap::from_entries(entries))
}

/// An object being decoded: unknown-field checks and field access by name.
struct Obj<'a> {
    members: &'a [(String, Json)],
    path: JsonPath,
}

impl<'a> Obj<'a> {
    fn new(value: &'a Json, path: JsonPath) -> Result<Self> {
        match value {
            Json::Object(members) => Ok(Self { members, path }),
            other => Err(wrong_type(other, &path, "an object")),
        }
    }

    /// Under version 1, rejects the first field of `fields.v2_only` present
    /// (spec rule 11, in list order), and under versions 1 and 2 the first
    /// field of `fields.v3_only` (spec rule 18); then rejects the first
    /// member, in document order, not accepted under `version`.
    fn check_fields(&self, version: Version, fields: &Fields) -> Result<()> {
        let first_present = |names: &[&'static str]| {
            names
                .iter()
                .copied()
                .find(|name| self.optional(name).is_some())
        };
        let later = [
            (fields.v2_only, "2", version == Version::V1),
            (fields.v3_only, "3", version != Version::V3),
        ];
        for (names, required, applies) in later {
            if let Some(name) = first_present(names).filter(|_| applies) {
                return Err(fail(
                    &self.path.key(name),
                    Kind::RequiresVersion { version: required },
                ));
            }
        }
        self.deny_unknown(match version {
            Version::V1 => fields.v1,
            Version::V2 => fields.v2,
            Version::V3 => fields.v3,
        })
    }

    /// Rejects the first member, in document order, not in `fields`.
    fn deny_unknown(&self, fields: &'static [&'static str]) -> Result<()> {
        match self
            .members
            .iter()
            .find(|(k, _)| !fields.contains(&k.as_str()))
        {
            Some((key, _)) => Err(fail(
                &self.path.key(key),
                Kind::UnknownField { expected: fields },
            )),
            None => Ok(()),
        }
    }

    fn optional(&self, name: &str) -> Option<(&'a Json, JsonPath)> {
        self.members
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| (v, self.path.key(name)))
    }

    fn required(&self, name: &str) -> Result<(&'a Json, JsonPath)> {
        self.optional(name)
            .ok_or_else(|| fail(&self.path.key(name), Kind::MissingField))
    }

    fn optional_with<T>(
        &self,
        name: &str,
        decode: impl FnOnce(&'a Json, &JsonPath) -> Result<T>,
    ) -> Result<Option<T>> {
        self.optional(name).map(|(v, p)| decode(v, &p)).transpose()
    }

    fn required_with<T>(
        &self,
        name: &str,
        decode: impl FnOnce(&'a Json, &JsonPath) -> Result<T>,
    ) -> Result<T> {
        let (value, path) = self.required(name)?;
        decode(value, &path)
    }
}

fn array<T>(
    value: &Json,
    path: &JsonPath,
    mut decode: impl FnMut(usize, &Json, &JsonPath) -> Result<T>,
) -> Result<Vec<T>> {
    let Json::Array(elements) = value else {
        return Err(wrong_type(value, path, "an array"));
    };
    elements
        .iter()
        .enumerate()
        .map(|(i, element)| decode(i, element, &path.index(i)))
        .collect()
}

fn non_empty_array<T>(
    value: &Json,
    path: &JsonPath,
    decode: impl FnMut(usize, &Json, &JsonPath) -> Result<T>,
) -> Result<Vec<T>> {
    let elements = array(value, path, decode)?;
    if elements.is_empty() {
        return Err(fail(path, Kind::EmptyArray));
    }
    Ok(elements)
}

fn string<'a>(value: &'a Json, path: &JsonPath) -> Result<&'a str> {
    match value {
        Json::String(s) => Ok(s),
        other => Err(wrong_type(other, path, "a string")),
    }
}

fn text_value(value: &Json, path: &JsonPath) -> Result<String> {
    let s = string(value, path)?;
    if s.is_empty() {
        return Err(fail(path, Kind::EmptyText));
    }
    Ok(s.to_owned())
}

fn id_value(value: &Json, path: &JsonPath) -> Result<String> {
    let s = string(value, path)?;
    check_id(s, path)?;
    Ok(s.to_owned())
}

/// Checks `^[a-z][a-z0-9]*(_[a-z0-9]+)*$` and the length limit.
fn check_id(s: &str, path: &JsonPath) -> Result<()> {
    let bytes = s.as_bytes();
    let well_formed = s.len() <= MAX_ID_LEN
        && bytes.first().is_some_and(u8::is_ascii_lowercase)
        && bytes.last() != Some(&b'_')
        && !s.contains("__")
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_');
    if well_formed {
        Ok(())
    } else {
        Err(fail(path, Kind::InvalidId { id: s.to_owned() }))
    }
}

/// Checks `^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$`.
fn locale(value: &Json, path: &JsonPath) -> Result<String> {
    let s = string(value, path)?;
    let mut parts = s.split('-');
    let language = parts.next().unwrap_or_default();
    let well_formed = (2..=3).contains(&language.len())
        && language.bytes().all(|b| b.is_ascii_lowercase())
        && parts.all(|part| {
            (2..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
        });
    if well_formed {
        Ok(s.to_owned())
    } else {
        Err(fail(
            path,
            Kind::InvalidLocale {
                locale: s.to_owned(),
            },
        ))
    }
}

fn boolean(value: &Json, path: &JsonPath) -> Result<bool> {
    match value {
        Json::Bool(b) => Ok(*b),
        other => Err(wrong_type(other, path, "a boolean")),
    }
}

/// A format *int*. The reader has already bounded it to `±(2^53-1)`.
fn int(value: &Json, path: &JsonPath) -> Result<i64> {
    match value {
        Json::Int(i) => Ok(*i),
        // serde_json reads an integer literal too large for 64 bits as a
        // float, so a whole float beyond the bounds is reported as out of
        // range, not as a fraction.
        Json::Float(f) if f.fract() == 0.0 && f.abs() > max_int_f64() => Err(out_of_range(
            path,
            format!("{f:.0}"),
            &(-MAX_INT).to_string(),
            &MAX_INT.to_string(),
        )),
        Json::Float(f) => Err(fail(
            path,
            Kind::NotAnInteger {
                found: format_number(*f),
            },
        )),
        other => Err(wrong_type(other, path, "an integer")),
    }
}

fn positive_int(value: &Json, path: &JsonPath) -> Result<u64> {
    let i = int(value, path)?;
    u64::try_from(i)
        .ok()
        .filter(|&u| u >= 1)
        .ok_or_else(|| out_of_range(path, i.to_string(), "1", &MAX_INT.to_string()))
}

/// A format *percent*: an integer in `0..=10000`.
fn percent(value: &Json, path: &JsonPath) -> Result<u32> {
    let i = int(value, path)?;
    u32::try_from(i)
        .ok()
        .filter(|&p| p <= MAX_PERCENT)
        .ok_or_else(|| out_of_range(path, i.to_string(), "0", &MAX_PERCENT.to_string()))
}

fn positive_int_i64(value: &Json, path: &JsonPath) -> Result<i64> {
    let i = int(value, path)?;
    if i >= 1 {
        Ok(i)
    } else {
        Err(out_of_range(path, i.to_string(), "1", &MAX_INT.to_string()))
    }
}

/// A finite JSON number, integer or not.
#[expect(
    clippy::cast_precision_loss,
    reason = "integers are bounded to ±(2^53-1) by the reader, so the conversion is exact"
)]
fn number(value: &Json, path: &JsonPath) -> Result<f64> {
    match value {
        Json::Int(i) => Ok(*i as f64),
        Json::Float(f) => Ok(*f),
        other => Err(wrong_type(other, path, "a number")),
    }
}

/// `2^53-1` as a double.
#[expect(
    clippy::cast_precision_loss,
    reason = "2^53-1 is exactly representable as a double"
)]
fn max_int_f64() -> f64 {
    MAX_INT as f64
}

fn bounded_number(value: &Json, path: &JsonPath) -> Result<f64> {
    let n = number(value, path)?;
    let max = max_int_f64();
    if (-max..=max).contains(&n) {
        Ok(n)
    } else {
        Err(out_of_range(
            path,
            format_number(n),
            &(-MAX_INT).to_string(),
            &MAX_INT.to_string(),
        ))
    }
}

fn probability(value: &Json, path: &JsonPath) -> Result<(f64, Threshold)> {
    let p = number(value, path)?;
    Threshold::from_probability(p)
        .map(|threshold| (p, threshold))
        .ok_or_else(|| out_of_range(path, format_number(p), "0", "1"))
}

/// Formats a parsed float for messages: `2.0`, `1.5`, `1e300`.
fn format_number(n: f64) -> String {
    format!("{n:?}")
}

fn fail(path: &JsonPath, kind: Kind) -> ScenarioError {
    ScenarioError::new(path.clone(), kind)
}

fn wrong_type(value: &Json, path: &JsonPath, expected: &'static str) -> ScenarioError {
    fail(
        path,
        Kind::WrongType {
            expected,
            found: value.type_name(),
        },
    )
}

fn out_of_range(path: &JsonPath, value: String, min: &str, max: &str) -> ScenarioError {
    fail(
        path,
        Kind::OutOfRange {
            value,
            min: min.to_owned(),
            max: max.to_owned(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::{ACTION_FIELDS, EVENT_FIELDS, Fields, ROOT_FIELDS};
    use crate::rng::Threshold;
    use crate::scenario::json;

    /// The decoded model of decks and deck events. `Scenario::from_json_str`
    /// still rejects a non-empty `decks` (#130), so this decodes directly.
    #[test]
    fn decks_and_deck_events_are_decoded() {
        let text = r#"{
            "schema_version": "3", "id": "fixture", "name": "Fixture", "locale": "en",
            "max_steps": 3,
            "stats": [ { "id": "alpha", "label": "Alpha", "min": 0, "max": 9, "initial": 1 } ],
            "actions": [ { "id": "wait", "label": "Wait" } ],
            "decks": [
                { "id": "street", "probability": 0.5,
                  "conditions": [ { "stat": "alpha", "op": ">", "value": 0 } ] },
                { "id": "wardens", "probability": 1 }
            ],
            "events": [
                { "id": "fine", "label": "Fine", "deck": "wardens", "weight": 2,
                  "effects": { "alpha": -1 } },
                { "id": "rain", "label": "Rain", "probability": 0.25, "effects": { "alpha": 1 } },
                { "id": "theft", "label": "Theft", "deck": "street", "weight": 65535,
                  "weight_modifiers": [
                      { "conditions": [ { "stat": "alpha", "op": ">", "value": 3 } ], "add": -7 }
                  ],
                  "effects": { "alpha": -1 } },
                { "id": "toll", "label": "Toll", "deck": "street", "weight": 1,
                  "effects": { "alpha": -1 } }
            ]
        }"#;
        let scenario = super::scenario(&json::parse(text).expect("JSON")).expect("valid");
        let [street, wardens] = &scenario.decks[..] else {
            panic!("two decks");
        };
        assert_eq!(street.id().as_str(), "street");
        assert_eq!(street.probability().to_bits(), 0.5_f64.to_bits());
        assert_eq!(
            street.threshold(),
            Threshold::from_probability(0.5).expect("in range")
        );
        assert_eq!(street.conditions().len(), 1);
        assert_eq!(street.members(), &[2, 3]);
        assert_eq!(wardens.threshold(), Threshold::ALWAYS);
        assert!(wardens.conditions().is_empty());
        assert_eq!(wardens.members(), &[0]);
        assert_eq!(scenario.deck_index("wardens"), Some(1));
        assert_eq!(scenario.deck_index("rain"), None);

        let [fine, rain, theft, _] = &scenario.events[..] else {
            panic!("four events");
        };
        assert_eq!(fine.deck(), Some(1));
        assert_eq!(fine.weight(), Some(2));
        assert_eq!(fine.probability(), None);
        assert_eq!(fine.threshold(), None);
        assert_eq!(theft.deck(), Some(0));
        assert_eq!(theft.weight(), Some(65_535));
        assert_eq!(theft.weight_modifiers().len(), 1);
        assert_eq!(theft.weight_modifiers()[0].add(), -7);
        assert_eq!(rain.deck(), None);
        assert_eq!(rain.weight(), None);
        assert_eq!(
            rain.probability().map(f64::to_bits),
            Some(0.25_f64.to_bits())
        );
    }

    /// Checks that `newer` keeps every field of `older` in the same relative
    /// order (the unknown-field message lists them) and adds exactly the
    /// fields of `only`.
    fn extends(name: &str, older: &[&str], newer: &[&str], only: &[&str]) {
        let common: Vec<&str> = newer
            .iter()
            .copied()
            .filter(|f| older.contains(f))
            .collect();
        assert_eq!(
            common, older,
            "{name}: must keep every older field in order"
        );
        for field in newer.iter().filter(|f| !older.contains(f)) {
            assert!(only.contains(field), "{name}: {field} is not declared new");
        }
        for field in only {
            assert!(
                !older.contains(field),
                "{name}: {field} is also an older field"
            );
            assert!(newer.contains(field), "{name}: {field} is not accepted");
        }
    }

    /// Each version accepts every field of the previous one and adds only
    /// its own fields.
    #[test]
    fn each_version_extends_the_previous_one() {
        for (name, fields) in [
            ("root", &ROOT_FIELDS),
            ("action", &ACTION_FIELDS),
            ("event", &EVENT_FIELDS),
        ] {
            let Fields {
                v1,
                v2,
                v3,
                v2_only,
                v3_only,
            } = fields;
            extends(name, v1, v2, v2_only);
            extends(name, v2, v3, v3_only);
        }
    }
}
