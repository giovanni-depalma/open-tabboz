//! `tabboz fmt`: the canonical layout of a scenario file.
//!
//! The canonical form is:
//!
//! - 2-space indentation and a trailing newline;
//! - the keys of every schema object in the order of the schema's
//!   `properties` (the order of the field tables in
//!   `docs/scenario-format.md`);
//! - the keys of stat-keyed maps (`per_step_effects`, `effects`, `price`,
//!   `passive_effects`, `stat_weights`, and a status's `per_step_effects`)
//!   in stat declaration order, and the keys of `item_effects` maps in item
//!   declaration order;
//! - strings in UTF-8, escaping only what JSON requires;
//! - every non-empty object and array expanded, one member per line; empty
//!   ones written as `{}` and `[]`;
//! - numbers as `serde_json` writes them: integers unchanged, floats in their
//!   shortest round-trip form (`0.050` becomes `0.05`, same value).
//!
//! Formatting changes layout, never content: arrays keep their order (it is
//! meaningful for event rolls and action indices), and optional fields are
//! neither added nor removed.
//!
//! `serde_json` is used without `preserve_order` (enabling it would also
//! change `tabboz-core`'s build through feature unification), so its maps are
//! sorted alphabetically. The key orders are therefore listed here; a test
//! checks them against the embedded schema.

use serde_json::{Map, Value};

/// Which kind of value a JSON value is in the scenario schema, so the order
/// of its keys is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// The scenario document.
    Root,
    /// An element of `stats`.
    Stat,
    /// An element of a stat's `value_labels`.
    ValueLabel,
    /// An element of `actions`.
    Action,
    /// An element of `items`.
    Item,
    /// An element of `events`.
    Event,
    /// An element of `statuses`.
    Status,
    /// An element of a status's `action_scaling`.
    ActionScaling,
    /// An element of a status's `event_scaling`.
    EventScaling,
    /// The `feed` object.
    Feed,
    /// An element of `cards`.
    Card,
    /// An element of a card's `weight_modifiers`.
    WeightModifier,
    /// An element of `requires`, `conditions`, `failure`, or `victory`.
    Condition,
    /// The `termination` object.
    Termination,
    /// The `reward` object.
    Reward,
    /// An element of `decks`.
    Deck,
    /// An element of an action's or an event's `outcomes`.
    Outcome,
    /// An `image` that names no layer: the cover, the portrait `base`,
    /// and the image of an action, an event, an outcome, or a card.
    Image,
    /// The `image` of an item or a status, which may name a layer.
    LayeredImage,
    /// The `portrait` object.
    Portrait,
    /// A map keyed by stat id.
    StatMap,
    /// A map keyed by item id (`item_effects`).
    ItemMap,
    /// Anything else: no key order is defined.
    Scalar,
}

const ROOT_KEYS: &[&str] = &[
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
const STAT_KEYS: &[&str] = &[
    "id",
    "label",
    "min",
    "max",
    "initial",
    "observable",
    "listed",
    "value_labels",
];
const VALUE_LABEL_KEYS: &[&str] = &["value", "label"];
const ACTION_KEYS: &[&str] = &[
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
const ITEM_KEYS: &[&str] = &[
    "id",
    "label",
    "description",
    "image",
    "price",
    "passive_effects",
    "max_owned",
    "observable",
];
const EVENT_KEYS: &[&str] = &[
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
const OUTCOME_KEYS: &[&str] = &[
    "weight",
    "weight_modifiers",
    "text",
    "image",
    "effects",
    "item_effects",
    "apply_statuses",
    "clear_statuses",
];
const DECK_KEYS: &[&str] = &["id", "probability", "conditions"];
const STATUS_KEYS: &[&str] = &[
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
const ACTION_SCALING_KEYS: &[&str] = &["tags", "stats", "percent", "applies_to"];
const EVENT_SCALING_KEYS: &[&str] = &["events", "percent"];
const FEED_KEYS: &[&str] = &["size"];
const CARD_KEYS: &[&str] = &[
    "id",
    "label",
    "text",
    "image",
    "weight",
    "conditions",
    "weight_modifiers",
];
const IMAGE_KEYS: &[&str] = &["src", "alt"];
const LAYERED_IMAGE_KEYS: &[&str] = &["src", "alt", "layer"];
const PORTRAIT_KEYS: &[&str] = &["base", "layers"];
const WEIGHT_MODIFIER_KEYS: &[&str] = &["conditions", "add"];
const CONDITION_KEYS: &[&str] = &["stat", "item", "status", "op", "value"];
const TERMINATION_KEYS: &[&str] = &["failure", "victory"];
const REWARD_KEYS: &[&str] = &["stat_weights", "victory_bonus", "failure_penalty"];

impl Shape {
    /// The key order of an object of this shape. Empty for `StatMap` and
    /// `ItemMap` (whose order comes from the document) and `Scalar`.
    fn keys(self) -> &'static [&'static str] {
        match self {
            Self::Root => ROOT_KEYS,
            Self::Stat => STAT_KEYS,
            Self::ValueLabel => VALUE_LABEL_KEYS,
            Self::Action => ACTION_KEYS,
            Self::Item => ITEM_KEYS,
            Self::Event => EVENT_KEYS,
            Self::Status => STATUS_KEYS,
            Self::ActionScaling => ACTION_SCALING_KEYS,
            Self::EventScaling => EVENT_SCALING_KEYS,
            Self::Feed => FEED_KEYS,
            Self::Card => CARD_KEYS,
            Self::WeightModifier => WEIGHT_MODIFIER_KEYS,
            Self::Condition => CONDITION_KEYS,
            Self::Termination => TERMINATION_KEYS,
            Self::Reward => REWARD_KEYS,
            Self::Deck => DECK_KEYS,
            Self::Outcome => OUTCOME_KEYS,
            Self::Image => IMAGE_KEYS,
            Self::LayeredImage => LAYERED_IMAGE_KEYS,
            Self::Portrait => PORTRAIT_KEYS,
            Self::StatMap | Self::ItemMap | Self::Scalar => &[],
        }
    }

    /// The shape of the value under `key` in an object of this shape. For an
    /// array, it is the shape of its elements.
    fn child(self, key: &str) -> Self {
        match (self, key) {
            (Self::Root, "stats") => Self::Stat,
            (Self::Stat, "value_labels") => Self::ValueLabel,
            (Self::Root, "actions") => Self::Action,
            (Self::Root, "items") => Self::Item,
            (Self::Root, "events") => Self::Event,
            (Self::Root, "statuses") => Self::Status,
            (Self::Root, "feed") => Self::Feed,
            (Self::Root, "cards") => Self::Card,
            (Self::Status, "action_scaling") => Self::ActionScaling,
            (Self::Status, "event_scaling") => Self::EventScaling,
            (Self::Root, "decks") => Self::Deck,
            (Self::Action | Self::Event, "outcomes") => Self::Outcome,
            (Self::Card | Self::Event | Self::Outcome, "weight_modifiers") => Self::WeightModifier,
            (Self::Root, "termination") => Self::Termination,
            (Self::Root, "reward") => Self::Reward,
            (Self::Root | Self::Action | Self::Event | Self::Card | Self::Outcome, "image")
            | (Self::Portrait, "base") => Self::Image,
            (Self::Item | Self::Status, "image") => Self::LayeredImage,
            (Self::Root, "portrait") => Self::Portrait,
            (Self::Root | Self::Status, "per_step_effects")
            | (Self::Action | Self::Event | Self::Outcome, "effects")
            | (Self::Item, "price" | "passive_effects")
            | (Self::Reward, "stat_weights") => Self::StatMap,
            (Self::Action | Self::Event | Self::Outcome, "item_effects") => Self::ItemMap,
            (Self::Action, "requires")
            | (Self::Event | Self::Card | Self::WeightModifier | Self::Deck, "conditions")
            | (Self::Termination, "failure" | "victory") => Self::Condition,
            _ => Self::Scalar,
        }
    }
}

/// Returns the canonical text of a scenario document.
///
/// Meant for documents that passed `validate::load_file`; on any other JSON
/// value it still returns an equivalent document, with unknown keys sorted
/// alphabetically after the known ones.
pub fn canonical(document: &Value) -> String {
    let stat_ids = declared_ids(document, "stats");
    let item_ids = declared_ids(document, "items");
    let mut writer = Writer {
        out: String::new(),
        stat_ids: &stat_ids,
        item_ids: &item_ids,
    };
    writer.value(document, Shape::Root, 0);
    writer.out.push('\n');
    writer.out
}

/// The ids of the elements of the top-level array `key`, in declaration
/// order.
fn declared_ids<'d>(document: &'d Value, key: &str) -> Vec<&'d str> {
    document
        .get(key)
        .and_then(Value::as_array)
        .map(|elements| {
            elements
                .iter()
                .filter_map(|element| element.get("id").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default()
}

struct Writer<'a> {
    out: String,
    /// Stat ids in declaration order: the key order of a `StatMap`.
    stat_ids: &'a [&'a str],
    /// Item ids in declaration order: the key order of an `ItemMap`.
    item_ids: &'a [&'a str],
}

impl Writer<'_> {
    fn value(&mut self, value: &Value, shape: Shape, depth: usize) {
        match value {
            Value::Object(members) if !members.is_empty() => {
                let keys = self.ordered_keys(members, shape);
                self.out.push_str("{\n");
                for (index, key) in keys.iter().enumerate() {
                    self.indent(depth + 1);
                    self.out.push_str(&Value::from(*key).to_string());
                    self.out.push_str(": ");
                    if let Some(member) = members.get(*key) {
                        self.value(member, shape.child(key), depth + 1);
                    }
                    self.separator(index, keys.len());
                }
                self.indent(depth);
                self.out.push('}');
            }
            Value::Array(elements) if !elements.is_empty() => {
                self.out.push_str("[\n");
                for (index, element) in elements.iter().enumerate() {
                    self.indent(depth + 1);
                    self.value(element, shape, depth + 1);
                    self.separator(index, elements.len());
                }
                self.indent(depth);
                self.out.push(']');
            }
            // Scalars and empty containers. `Value`'s `Display` is compact
            // JSON and does not escape non-ASCII characters.
            _ => self.out.push_str(&value.to_string()),
        }
    }

    /// The keys of `members`: the known ones of `shape` first, in order, then
    /// any other key. After validation there are no other keys (the schema
    /// forbids unknown fields, and the keys of stat and item maps must be
    /// declared); they are still written rather than dropped, so formatting
    /// never loses data.
    fn ordered_keys<'m>(&self, members: &'m Map<String, Value>, shape: Shape) -> Vec<&'m str> {
        let known: &[&str] = match shape {
            Shape::StatMap => self.stat_ids,
            Shape::ItemMap => self.item_ids,
            _ => shape.keys(),
        };
        let mut keys: Vec<&str> = known
            .iter()
            .filter_map(|key| members.get_key_value(*key).map(|(key, _)| key.as_str()))
            .collect();
        keys.extend(
            members
                .keys()
                .map(String::as_str)
                .filter(|key| !known.contains(key)),
        );
        keys
    }

    fn separator(&mut self, index: usize, len: usize) {
        if index + 1 < len {
            self.out.push(',');
        }
        self.out.push('\n');
    }

    fn indent(&mut self, depth: usize) {
        for _ in 0..depth {
            self.out.push_str("  ");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fmt;

    use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
    use serde_json::Value;

    use super::{Shape, canonical};
    use crate::validate::SCHEMA;

    /// Every object shape and the JSON pointer of its `properties` in the
    /// schema.
    const OBJECT_SHAPES: &[(Shape, &str)] = &[
        (Shape::Root, "/properties"),
        (Shape::Stat, "/$defs/stat/properties"),
        (Shape::ValueLabel, "/$defs/value_label/properties"),
        (Shape::Action, "/$defs/action/properties"),
        (Shape::Item, "/$defs/item/properties"),
        (Shape::Event, "/$defs/event/properties"),
        (Shape::Status, "/$defs/status/properties"),
        (Shape::ActionScaling, "/$defs/action_scaling/properties"),
        (Shape::EventScaling, "/$defs/event_scaling/properties"),
        (Shape::Feed, "/$defs/feed/properties"),
        (Shape::Card, "/$defs/card/properties"),
        (Shape::WeightModifier, "/$defs/weight_modifier/properties"),
        (Shape::Condition, "/$defs/condition/properties"),
        (Shape::Termination, "/$defs/termination/properties"),
        (Shape::Reward, "/$defs/reward/properties"),
        (Shape::Deck, "/$defs/deck/properties"),
        (Shape::Outcome, "/$defs/outcome/properties"),
        (Shape::Image, "/$defs/image/properties"),
        (Shape::LayeredImage, "/$defs/layered_image/properties"),
        (Shape::Portrait, "/$defs/portrait/properties"),
    ];

    /// The schema definition of the maps keyed by item id. Like a stat map,
    /// it is an object with `additionalProperties`, so only its pointer tells
    /// the two apart.
    const ITEM_MAP: &str = "/$defs/item_effects";

    /// A JSON value that keeps object keys in document order.
    enum Ordered {
        Object(Vec<(String, Ordered)>),
        Array,
        Scalar,
    }

    impl Ordered {
        fn pointer(&self, pointer: &str) -> Option<&Self> {
            pointer
                .split('/')
                .skip(1)
                .try_fold(self, |node, key| match node {
                    Self::Object(members) => members
                        .iter()
                        .find(|(name, _)| name == key)
                        .map(|(_, value)| value),
                    Self::Array | Self::Scalar => None,
                })
        }

        fn keys(&self) -> Vec<&str> {
            match self {
                Self::Object(members) => members.iter().map(|(key, _)| key.as_str()).collect(),
                Self::Array | Self::Scalar => Vec::new(),
            }
        }
    }

    struct OrderedVisitor;

    impl<'de> Visitor<'de> for OrderedVisitor {
        type Value = Ordered;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a JSON value")
        }

        fn visit_bool<E>(self, _: bool) -> Result<Ordered, E> {
            Ok(Ordered::Scalar)
        }

        fn visit_i64<E>(self, _: i64) -> Result<Ordered, E> {
            Ok(Ordered::Scalar)
        }

        fn visit_u64<E>(self, _: u64) -> Result<Ordered, E> {
            Ok(Ordered::Scalar)
        }

        fn visit_f64<E>(self, _: f64) -> Result<Ordered, E> {
            Ok(Ordered::Scalar)
        }

        fn visit_str<E>(self, _: &str) -> Result<Ordered, E> {
            Ok(Ordered::Scalar)
        }

        fn visit_unit<E>(self) -> Result<Ordered, E> {
            Ok(Ordered::Scalar)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Ordered, A::Error> {
            while seq.next_element::<Ordered>()?.is_some() {}
            Ok(Ordered::Array)
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Ordered, A::Error> {
            let mut members = Vec::new();
            while let Some(entry) = map.next_entry::<String, Ordered>()? {
                members.push(entry);
            }
            Ok(Ordered::Object(members))
        }
    }

    impl<'de> Deserialize<'de> for Ordered {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            deserializer.deserialize_any(OrderedVisitor)
        }
    }

    fn schema() -> (Value, Ordered) {
        (
            serde_json::from_str(SCHEMA).expect("the embedded schema is valid JSON"),
            serde_json::from_str(SCHEMA).expect("the embedded schema is valid JSON"),
        )
    }

    /// The shape the schema gives to a value described by `property`.
    fn schema_shape(schema: &Value, property: &Value) -> Shape {
        if let Some(reference) = property.get("$ref").and_then(Value::as_str) {
            let pointer = reference
                .strip_prefix('#')
                .expect("schema references are local");
            if pointer == ITEM_MAP {
                return Shape::ItemMap;
            }
            if let Some((shape, _)) = OBJECT_SHAPES
                .iter()
                .find(|(_, properties)| *properties == format!("{pointer}/properties"))
            {
                return *shape;
            }
            let target = schema.pointer(pointer).expect("schema references resolve");
            return schema_shape(schema, target);
        }
        if let Some(items) = property.get("items") {
            return schema_shape(schema, items);
        }
        if property
            .get("additionalProperties")
            .is_some_and(Value::is_object)
        {
            return Shape::StatMap;
        }
        Shape::Scalar
    }

    #[test]
    fn every_schema_object_has_a_shape() {
        let (schema, _) = schema();
        let mut pointers: Vec<String> = schema["$defs"]
            .as_object()
            .expect("the schema has $defs")
            .iter()
            .filter(|(_, definition)| definition.get("properties").is_some())
            .map(|(name, _)| format!("/$defs/{name}/properties"))
            .collect();
        pointers.push("/properties".to_owned());
        pointers.sort();
        let mut covered: Vec<String> = OBJECT_SHAPES
            .iter()
            .map(|(_, pointer)| (*pointer).to_owned())
            .collect();
        covered.sort();
        assert_eq!(covered, pointers);
    }

    #[test]
    fn key_orders_match_schema() {
        let (_, ordered) = schema();
        for (shape, pointer) in OBJECT_SHAPES {
            let properties = ordered
                .pointer(pointer)
                .unwrap_or_else(|| panic!("{pointer} exists in the schema"));
            assert_eq!(shape.keys(), properties.keys(), "{shape:?} ({pointer})");
        }
    }

    #[test]
    fn child_shapes_match_schema() {
        let (schema, _) = schema();
        for (shape, pointer) in OBJECT_SHAPES {
            let properties = schema
                .pointer(pointer)
                .and_then(Value::as_object)
                .unwrap_or_else(|| panic!("{pointer} is an object in the schema"));
            for (key, property) in properties {
                assert_eq!(
                    shape.child(key),
                    schema_shape(&schema, property),
                    "{shape:?}.{key}"
                );
            }
        }
    }

    /// `item_effects` follows the item declaration order, on
    /// actions, events, and outcomes, and the new objects use the key order
    /// of the schema.
    #[test]
    fn item_effects_and_outcome_and_deck_objects_are_ordered() {
        let document = serde_json::json!({
            "items": [ { "id": "zebra" }, { "id": "apple" } ],
            "decks": [ { "conditions": [], "probability": 0.5, "id": "street" } ],
            "events": [ {
                "outcomes": [
                    { "item_effects": { "apple": 1, "zebra": -1 }, "text": "t", "weight": 1 },
                ],
                "item_effects": { "apple": -1, "zebra": 1 },
                "weight": 2,
                "deck": "street",
            } ],
        });
        let text = canonical(&document);
        let position = |needle: &str| {
            text.find(needle)
                .unwrap_or_else(|| panic!("{needle} is in:\n{text}"))
        };
        // The event's own map, then the outcome's.
        assert!(position("\"zebra\": 1") < position("\"apple\": -1"));
        assert!(position("\"zebra\": -1") < position("\"apple\": 1"));
        // Deck: id, probability, conditions.
        assert!(position("\"id\": \"street\"") < position("\"probability\""));
        assert!(position("\"probability\"") < position("\"conditions\""));
        // Event: deck, weight, item_effects, outcomes; outcome: weight, text.
        assert!(position("\"deck\"") < position("\"weight\": 2"));
        assert!(position("\"weight\": 2") < position("\"item_effects\""));
        assert!(position("\"weight\": 1") < position("\"text\""));
        assert!(position("\"zebra\": 1") < position("\"outcomes\""));
    }

    /// Images and the portrait use the key order of the schema, wherever
    /// they appear.
    #[test]
    fn images_and_portrait_are_ordered() {
        let document = serde_json::json!({
            "portrait": { "layers": ["torso"], "base": { "alt": "b", "src": "base.svg" } },
            "image": { "alt": "c", "src": "cover.svg" },
            "name": "N",
            "items": [ {
                "image": { "layer": "torso", "alt": "i", "src": "item.svg" },
                "label": "L",
            } ],
        });
        let text = canonical(&document);
        let position = |needle: &str| {
            text.find(needle)
                .unwrap_or_else(|| panic!("{needle} is in:\n{text}"))
        };
        // Root: name, image, portrait; portrait: base, layers.
        assert!(position("\"name\"") < position("\"image\""));
        assert!(position("\"src\": \"cover.svg\"") < position("\"alt\": \"c\""));
        assert!(position("\"alt\": \"c\"") < position("\"portrait\""));
        assert!(position("\"src\": \"base.svg\"") < position("\"alt\": \"b\""));
        assert!(position("\"alt\": \"b\"") < position("\"layers\""));
        // Item: label, image; image: src, alt, layer.
        assert!(position("\"label\"") < position("\"src\": \"item.svg\""));
        assert!(position("\"src\": \"item.svg\"") < position("\"alt\": \"i\""));
        assert!(position("\"alt\": \"i\"") < position("\"layer\""));
    }

    #[test]
    fn unknown_keys_are_kept_after_known_ones() {
        let document = serde_json::json!({ "zeta": 1, "id": "x", "alpha": { "b": 2, "a": 1 } });
        assert_eq!(
            canonical(&document),
            "{\n  \"id\": \"x\",\n  \"alpha\": {\n    \"a\": 1,\n    \"b\": 2\n  },\n  \"zeta\": 1\n}\n"
        );
    }
}
