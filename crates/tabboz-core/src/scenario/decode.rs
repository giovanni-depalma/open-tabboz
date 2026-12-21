//! Path-tracking decoder from a [`Json`] tree to the typed model.
//!
//! It enforces every constraint of `schemas/scenario.schema.json`, unique
//! ids (spec rule 2), stat bounds (spec rule 4), the version (spec rule 9),
//! event content (spec rule 21), distinct tag and status lists (spec rule
//! 13), statuses never both applied and
//! cleared by one source (spec rule 14), the feed bounds (spec rule 15),
//! the event source and memory (spec rules 19 and 20), non-zero item
//! deltas (spec rule 22), outcome and deck event weights (spec rule 23),
//! the number of deck members (spec rule 24), unscaled deck events
//! (spec rule 25), and actions with `card` or `answers` but not both (spec
//! rule 28), and resolves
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
//! problem of the statuses, items, actions, and events. The `answers` of
//! the actions are resolved right after them, for the same reason.

use std::collections::BTreeMap;

use super::json::{Json, MAX_INT};
use super::model::{
    Action, ActionId, ActionScaling, AppliesTo, Card, CardId, Condition, Deck, DeckId, EventId,
    EventScaling, Feed, Image, Item, ItemEffects, ItemId, ItemIndex, LayerId, Lookup, Op, Portrait,
    RandomEvent, Reward, Scenario, ScenarioId, ScenarioStatus, Stat, StatId, StatIndex, StatMap,
    StatusId, StatusIndex, Subject, TagId, Termination, ValueLabel, WeightModifier,
    WeightedOutcome, item_index, stat_index, status_index,
};
use crate::error::{JsonPath, ScenarioError, ScenarioErrorKind as Kind};
use crate::rng::Threshold;

type Result<T> = std::result::Result<T, ScenarioError>;

const MAX_ID_LEN: usize = 64;

/// The only supported `schema_version` (spec rule 9).
const VERSION: &str = "5";
/// Versions the format defined before version 5 (spec rule 9): every
/// document declaring one is a valid version 5 document once relabeled.
const RETIRED_VERSIONS: &[&str] = &["1", "2", "3", "4"];

const ROOT_FIELDS: &[&str] = &[
    "schema_version",
    "id",
    "name",
    "description",
    "image",
    "portrait",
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
];
const STAT_FIELDS: &[&str] = &[
    "id",
    "label",
    "min",
    "max",
    "initial",
    "observable",
    "listed",
    "value_labels",
];
const VALUE_LABEL_FIELDS: &[&str] = &["value", "label"];
const ACTION_FIELDS: &[&str] = &[
    "id",
    "label",
    "description",
    "image",
    "requires",
    "acquires",
    "effects",
    "item_effects",
    "tags",
    "card",
    "answers",
    "apply_statuses",
    "clear_statuses",
    "outcomes",
];
const ITEM_FIELDS: &[&str] = &[
    "id",
    "label",
    "description",
    "image",
    "price",
    "passive_effects",
    "max_owned",
    "observable",
];
const EVENT_FIELDS: &[&str] = &[
    "id",
    "label",
    "text",
    "image",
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
];
const STATUS_FIELDS: &[&str] = &[
    "id",
    "label",
    "description",
    "image",
    "duration",
    "observable",
    "headline",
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
    "image",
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
    "image",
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
const IMAGE_FIELDS: &[&str] = &["src", "alt", "layer"];
const PORTRAIT_FIELDS: &[&str] = &["base", "layers"];
/// Longest image `src`, in bytes (spec rule 29).
const MAX_IMAGE_PATH_LEN: usize = 256;
/// The file extensions an image `src` may end with (spec rule 29).
const IMAGE_EXTENSIONS: &[&str] = &[".svg", ".png", ".webp"];
const CONDITION_FIELDS: &[&str] = &["stat", "item", "status", "op", "value"];
const TERMINATION_FIELDS: &[&str] = &["failure", "victory"];
const REWARD_FIELDS: &[&str] = &["stat_weights", "victory_bonus", "failure_penalty"];

/// Decodes a parsed scenario document.
pub(crate) fn scenario(root: &Json) -> Result<Scenario> {
    let obj = Obj::new(root, JsonPath::root())?;
    // The version comes first: a newer file may use fields this loader does
    // not know, and "unsupported version" is the useful message then.
    check_version(&obj)?;
    obj.deny_unknown(ROOT_FIELDS)?;

    let id = ScenarioId::new(obj.required_with("id", id_value)?);
    let name = obj.required_with("name", text_value)?;
    let description = obj.optional_with("description", text_value)?;
    let mut lookup = Lookup::default();
    let image = obj.optional_with("image", |v, p| image(v, p, &lookup, Layer::Denied))?;
    let portrait = obj.optional_with("portrait", |v, p| decode_portrait(v, p, &mut lookup))?;
    let locale = obj.required_with("locale", locale)?;
    let max_steps = obj.required_with("max_steps", positive_int)?;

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
    let (mut actions, unresolved_answers) = decode_actions(&obj, &mut lookup)?;
    let mut decks = obj
        .optional_with("decks", |v, p| {
            array(v, p, |i, v, p| decode_deck(i, v, p, &mut lookup))
        })?
        .unwrap_or_default();
    let events = obj
        .optional_with("events", |v, p| {
            array(v, p, |i, v, p| decode_event(i, v, p, &mut lookup))
        })?
        .unwrap_or_default();
    deck_members(&mut decks, &events)?;
    for (status, unresolved) in statuses.iter_mut().zip(unresolved_event_scaling) {
        status.event_scaling = unresolved
            .into_iter()
            .map(|entry| entry.resolve(&lookup, &events))
            .collect::<Result<_>>()?;
    }
    resolve_answers(&mut actions, unresolved_answers, &lookup)?;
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
        image,
        portrait,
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

/// Checks that `schema_version` is the supported version (spec rule 9),
/// telling a retired version from an unknown one.
fn check_version(obj: &Obj<'_>) -> Result<()> {
    let (value, path) = obj.required("schema_version")?;
    let text = string(value, &path)?;
    if text == VERSION {
        return Ok(());
    }
    let version = text.to_owned();
    Err(fail(
        &path,
        if RETIRED_VERSIONS.contains(&text) {
            Kind::RetiredVersion { version }
        } else {
            Kind::UnsupportedVersion { version }
        },
    ))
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
        image: obj.optional_with("image", |v, p| image(v, p, lookup, Layer::Denied))?,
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
    let mut stat = Stat {
        label: obj.required_with("label", text_value)?,
        min: obj.required_with("min", int)?,
        max: obj.required_with("max", int)?,
        initial: obj.required_with("initial", int)?,
        observable: obj.optional_with("observable", boolean)?.unwrap_or(true),
        listed: obj.optional_with("listed", boolean)?.unwrap_or(true),
        id: StatId::new(id.clone()),
        value_labels: Vec::new(),
    };
    check_bounds(&stat, path)?;
    // Decoded after `check_bounds`, so each value is checked against a
    // well-formed `[min, max]`.
    stat.value_labels = obj
        .optional_with("value_labels", |v, p| value_labels(v, p, &stat))?
        .unwrap_or_default();
    // Rule 27, checked once the stat is built, like rule 26 for statuses.
    if !stat.listed && !stat.observable {
        return Err(fail(&path.key("listed"), Kind::HiddenUnlisted));
    }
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
        image: obj.optional_with("image", |v, p| image(v, p, lookup, Layer::Allowed))?,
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
        image: obj.optional_with("image", |v, p| image(v, p, lookup, Layer::Allowed))?,
        duration: obj.optional_with("duration", positive_int)?,
        observable: obj.optional_with("observable", boolean)?.unwrap_or(true),
        headline: obj.optional_with("headline", boolean)?.unwrap_or(false),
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
    // Rule 26, once both flags are decoded in field-table order.
    if status.headline && !status.observable {
        return Err(fail(&path.key("headline"), Kind::HiddenHeadline));
    }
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

/// An `answers` id and its path, resolved once the events are decoded.
type UnresolvedAnswers = Option<(String, JsonPath)>;

/// Decodes the root `actions`, returning their `answers` unresolved, in
/// declaration order.
fn decode_actions(
    obj: &Obj<'_>,
    lookup: &mut Lookup,
) -> Result<(Vec<Action>, Vec<UnresolvedAnswers>)> {
    let mut unresolved = Vec::new();
    let actions = obj.required_with("actions", |v, p| {
        non_empty_array(v, p, |i, v, p| {
            let (declared, answers) = decode_action(i, v, p, lookup)?;
            unresolved.push(answers);
            Ok(declared)
        })
    })?;
    Ok((actions, unresolved))
}

/// Resolves the `answers` of every action, in declaration order, against
/// the declared events (spec rule 3).
fn resolve_answers(
    actions: &mut [Action],
    unresolved: Vec<UnresolvedAnswers>,
    lookup: &Lookup,
) -> Result<()> {
    for (action, answers) in actions.iter_mut().zip(unresolved) {
        action.answers = answers
            .map(|(id, path)| {
                lookup
                    .events
                    .get(&id)
                    .copied()
                    .ok_or_else(|| fail(&path, Kind::UnknownEvent { id }))
            })
            .transpose()?;
    }
    Ok(())
}

/// Decodes a declared action (spec rule 2). Its `answers` names an event,
/// which is decoded after the actions, so it is returned unresolved, and
/// the returned action has none until it is resolved. An action with both
/// `card` and `answers` is rejected here, before the event is resolved
/// (spec rule 28).
fn decode_action(
    index: usize,
    value: &Json,
    path: &JsonPath,
    lookup: &mut Lookup,
) -> Result<(Action, UnresolvedAnswers)> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(ACTION_FIELDS)?;
    let id = obj.required_with("id", id_value)?;
    let label = obj.required_with("label", text_value)?;
    let description = obj.optional_with("description", text_value)?;
    let image = obj.optional_with("image", |v, p| image(v, p, lookup, Layer::Denied))?;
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
    let answers = obj.optional_with("answers", |v, p| Ok((id_value(v, p)?, p.clone())))?;
    let (apply_statuses, clear_statuses) = status_changes(&obj, lookup)?;
    let outcomes = obj
        .optional_with("outcomes", |v, p| outcomes(v, p, lookup))?
        .unwrap_or_default();
    if card.is_some() && answers.is_some() {
        return Err(fail(path, Kind::AnswersAndCard));
    }
    let action = Action {
        id: ActionId::new(id.clone()),
        label,
        description,
        image,
        requires,
        acquires,
        effects,
        item_effects,
        tags,
        card,
        answers: None,
        apply_statuses,
        clear_statuses,
        outcomes,
    };
    register(&mut lookup.actions, id, index, path, "actions", |i| i)?;
    Ok((action, answers))
}

fn decode_event(
    index: usize,
    value: &Json,
    path: &JsonPath,
    lookup: &mut Lookup,
) -> Result<RandomEvent> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(EVENT_FIELDS)?;
    let id = obj.required_with("id", id_value)?;
    let label = obj.required_with("label", text_value)?;
    let text = obj.optional_with("text", text_value)?;
    let image = obj.optional_with("image", |v, p| image(v, p, lookup, Layer::Denied))?;
    // Spec rule 19: exactly one source, reported at the event.
    let has_deck = obj.optional("deck").is_some();
    if obj.optional("probability").is_some() == has_deck {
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
    let effects = obj
        .optional_with("effects", |v, p| stat_map(v, p, lookup, int))?
        .unwrap_or_default();
    let item_effects = obj
        .optional_with("item_effects", |v, p| item_effects(v, p, lookup))?
        .unwrap_or_default();
    let (apply_statuses, clear_statuses) = status_changes(&obj, lookup)?;
    let outcomes = obj
        .optional_with("outcomes", |v, p| outcomes(v, p, lookup))?
        .unwrap_or_default();
    // Spec rule 21.
    if effects.is_empty()
        && item_effects.is_empty()
        && apply_statuses.is_empty()
        && clear_statuses.is_empty()
        && outcomes.is_empty()
    {
        return Err(fail(path, Kind::NoEventContent));
    }
    register(&mut lookup.events, id.clone(), index, path, "events", |i| i)?;
    Ok(RandomEvent {
        id: EventId::new(id),
        label,
        text,
        image,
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
    let image = obj.optional_with("image", |v, p| image(v, p, lookup, Layer::Denied))?;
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
        image,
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

/// Whether an image may name a portrait layer (spec rule 30).
#[derive(Clone, Copy)]
enum Layer {
    /// The image of an item or a status.
    Allowed,
    /// Any other image.
    Denied,
}

/// Decodes an image: a well-formed `src` (spec rule 29), a non-empty
/// `alt`, and a `layer` that the portrait declares (spec rule 3), allowed
/// only where `layer` says so (spec rule 30).
fn image(value: &Json, path: &JsonPath, lookup: &Lookup, layer: Layer) -> Result<Image> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(IMAGE_FIELDS)?;
    let src = obj.required_with("src", image_path)?;
    let alt = obj.required_with("alt", text_value)?;
    let layer = obj.optional_with("layer", |v, p| {
        let id = id_value(v, p)?;
        if matches!(layer, Layer::Denied) {
            return Err(fail(p, Kind::LayerNotAllowed));
        }
        if lookup.layers.contains_key(&id) {
            Ok(LayerId::new(id))
        } else {
            Err(fail(p, Kind::UnknownLayer { id }))
        }
    })?;
    Ok(Image { src, alt, layer })
}

/// Checks an image `src` (spec rule 29): at most 256 bytes, `/`-separated
/// segments of `a-z`, `0-9`, `_`, `-`, and `.`, none empty or starting with
/// `.`, ending in one of [`IMAGE_EXTENSIONS`]. Such a path is relative and
/// can never climb out of its directory.
fn image_path(value: &Json, path: &JsonPath) -> Result<String> {
    let src = string(value, path)?;
    let segment = |segment: &str| {
        let starts_well = segment.bytes().next().is_some_and(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-'
        });
        starts_well
            && segment.bytes().all(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.')
            })
    };
    let well_formed = src.len() <= MAX_IMAGE_PATH_LEN
        && IMAGE_EXTENSIONS.iter().any(|ext| src.ends_with(ext))
        && src.split('/').all(segment);
    if well_formed {
        Ok(src.to_owned())
    } else {
        Err(fail(
            path,
            Kind::InvalidImagePath {
                src: src.to_owned(),
            },
        ))
    }
}

/// Decodes the `portrait`: a `base` image, which names no layer, and a
/// non-empty list of distinct `layers` (spec rule 13), which it registers
/// for the `layer` of item and status images.
fn decode_portrait(value: &Json, path: &JsonPath, lookup: &mut Lookup) -> Result<Portrait> {
    let obj = Obj::new(value, path.clone())?;
    obj.deny_unknown(PORTRAIT_FIELDS)?;
    let base = obj.required_with("base", |v, p| image(v, p, lookup, Layer::Denied))?;
    let layers = obj.required_with("layers", |v, p| {
        non_empty_distinct_ids(
            v,
            p,
            |id, _| Ok(LayerId::new(id)),
            |id, first| Kind::DuplicateLayer { id, first },
        )
    })?;
    for (index, layer) in layers.iter().enumerate() {
        lookup.layers.insert(layer.as_str().to_owned(), index);
    }
    Ok(Portrait { base, layers })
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

/// Decodes a stat's `value_labels`: a non-empty array of entries whose
/// values are distinct and within the stat's `[min, max]`.
fn value_labels(value: &Json, path: &JsonPath, stat: &Stat) -> Result<Vec<ValueLabel>> {
    let mut first_labeled = BTreeMap::new();
    non_empty_array(value, path, |i, v, p| {
        let obj = Obj::new(v, p.clone())?;
        obj.deny_unknown(VALUE_LABEL_FIELDS)?;
        // Every field is decoded before the semantic checks, as in
        // `decode_stat`.
        let labeled = obj.required_with("value", int)?;
        let label = obj.required_with("label", text_value)?;
        let value_path = p.key("value");
        if !(stat.min..=stat.max).contains(&labeled) {
            return Err(out_of_range(
                &value_path,
                labeled.to_string(),
                &stat.min.to_string(),
                &stat.max.to_string(),
            ));
        }
        if let Some(&first) = first_labeled.get(&labeled) {
            return Err(fail(
                &value_path,
                Kind::DuplicateValue {
                    value: labeled,
                    first: path.index(first),
                },
            ));
        }
        first_labeled.insert(labeled, i);
        Ok(ValueLabel {
            value: labeled,
            label,
        })
    })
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
    use crate::rng::Threshold;
    use crate::scenario::json;

    /// The decoded model of decks and deck events.
    #[test]
    fn decks_and_deck_events_are_decoded() {
        let text = r#"{
            "schema_version": "5", "id": "fixture", "name": "Fixture", "locale": "en",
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
}
