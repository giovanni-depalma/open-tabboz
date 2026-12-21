//! Loader validation: one failing inline fixture per constraint and per
//! semantic rule, each asserting the exact path and message
//! (docs/scenario-format.md, *Loader validation rules*), plus the
//! spec's example messages verbatim.
//!
//! Fixtures are built by editing a small valid base document, so each case
//! breaks exactly one constraint.

use serde_json::{Value, json};
use tabboz_core::{AppliesTo, Scenario, ScenarioError, ScenarioErrorKind};

const UNIT: &str = "is outside [-9007199254740991, 9007199254740991]";

fn base() -> Value {
    json!({
        "schema_version": "5",
        "id": "fixture",
        "name": "Fixture",
        "description": "A neutral fixture.",
        "locale": "en",
        "max_steps": 10,
        "stats": [
            { "id": "alpha", "label": "Alpha", "min": 0, "max": 10, "initial": 5 },
            { "id": "beta", "label": "Beta", "min": -5, "max": 5, "initial": 0, "observable": false }
        ],
        "per_step_effects": { "alpha": -1 },
        "actions": [
            { "id": "wait", "label": "Wait" },
            {
                "id": "buy_gadget",
                "label": "Buy",
                "description": "Buy a gadget.",
                "requires": [ { "stat": "alpha", "op": ">=", "value": 1 } ],
                "acquires": "gadget",
                "effects": { "beta": 1 }
            }
        ],
        "items": [
            {
                "id": "gadget",
                "label": "Gadget",
                "description": "A gadget.",
                "price": { "alpha": 2 },
                "passive_effects": { "beta": 1 },
                "max_owned": 2,
                "observable": true
            }
        ],
        "events": [
            {
                "id": "surprise",
                "label": "Surprise",
                "text": "Something happens.",
                "probability": 0.25,
                "conditions": [ { "item": "gadget", "op": ">", "value": 0 } ],
                "effects": { "alpha": 1 }
            }
        ],
        "termination": {
            "failure": [ { "stat": "alpha", "op": "<=", "value": 0 } ],
            "victory": [ { "stat": "beta", "op": ">=", "value": 5 } ]
        },
        "reward": {
            "stat_weights": { "beta": 1.0, "alpha": 0.5 },
            "victory_bonus": 10,
            "failure_penalty": -10.0
        }
    })
}

/// The base document with the value at `pointer` replaced (or inserted into
/// its parent object).
fn set(pointer: &str, value: Value) -> String {
    set_all(&[(pointer, value)])
}

/// The base document with several values replaced, as with [`set`].
fn set_all(changes: &[(&str, Value)]) -> String {
    let mut doc = base();
    for (pointer, value) in changes {
        let (parent, key) = pointer.rsplit_once('/').expect("pointer has a parent");
        match doc.pointer_mut(parent).expect("parent exists") {
            Value::Object(map) => {
                map.insert(key.to_owned(), value.clone());
            }
            Value::Array(list) => list[key.parse::<usize>().expect("array index")] = value.clone(),
            other => panic!("cannot set into {other}"),
        }
    }
    doc.to_string()
}

/// The base document with `value` appended to the array at `pointer`.
fn push(pointer: &str, value: Value) -> String {
    let mut doc = base();
    doc.pointer_mut(pointer)
        .and_then(Value::as_array_mut)
        .expect("pointer is an array")
        .push(value);
    doc.to_string()
}

/// The base document without the object member at `pointer`.
fn remove(pointer: &str) -> String {
    let mut doc = base();
    let (parent, key) = pointer.rsplit_once('/').expect("pointer has a parent");
    let map = doc
        .pointer_mut(parent)
        .and_then(Value::as_object_mut)
        .expect("parent is an object");
    assert!(map.remove(key).is_some(), "{pointer} exists in the base");
    doc.to_string()
}

/// The base document with `from` replaced by `to` in its compact text, for
/// cases a `Value` cannot represent (duplicate keys, `2.0`, `1e999`).
fn replace_text(from: &str, to: &str) -> String {
    let text = base().to_string();
    assert_eq!(text.matches(from).count(), 1, "{from:?} occurs once");
    text.replacen(from, to, 1)
}

fn load_error(text: &str) -> Result<ScenarioError, String> {
    match Scenario::from_json_str(text) {
        Ok(_) => Err("loaded successfully".to_owned()),
        Err(error) => Ok(error),
    }
}

/// Checks every case and reports all mismatches at once.
fn check(cases: &[(&str, String, &str)]) {
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|(name, text, expected)| {
            let actual = match load_error(text) {
                Ok(error) => error.to_string(),
                Err(message) => message,
            };
            (actual != *expected)
                .then(|| format!("{name}:\n  expected: {expected}\n    actual: {actual}"))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} case(s) failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn base_fixture_loads() {
    let scenario = Scenario::from_json_str(&base().to_string()).expect("base fixture is valid");
    assert_eq!(scenario.stats().len(), 2);
    assert_eq!(scenario.actions().len(), 2);
}

#[test]
fn boundary_values_load() {
    let ok = [
        set("/stats/0/max", json!(9_007_199_254_740_991_i64)),
        set("/stats/1/min", json!(-9_007_199_254_740_991_i64)),
        set("/id", json!("a".repeat(64))),
        set("/id", json!("a1_b2_c3")),
        set("/locale", json!("en-GB")),
        set("/locale", json!("sgn-BE-fr")),
        set("/events/0/probability", json!(0)),
        set("/events/0/probability", json!(1)),
        set("/events/0/probability", json!(1.0)),
        set("/reward/victory_bonus", json!(9_007_199_254_740_991_i64)),
        set("/reward/failure_penalty", json!(-9.0e15)),
        set("/actions/0/effects", json!({ "alpha": 0 })),
        set("/max_steps", json!(1)),
    ];
    for text in ok {
        if let Err(error) = Scenario::from_json_str(&text) {
            panic!("rejected a valid document: {error}\n{text}");
        }
    }
}

#[test]
fn syntax_errors() {
    // Short literal documents, so the reported columns are easy to check.
    check(&[
        (
            "empty input",
            String::new(),
            "$: invalid JSON: EOF while parsing a value at line 1 column 0",
        ),
        (
            "truncated array",
            r#"{"stats": ["#.to_owned(),
            "stats[0]: invalid JSON: EOF while parsing a list at line 1 column 11",
        ),
        (
            "bad token inside a stat",
            r#"{"stats": [{"initial": five}]}"#.to_owned(),
            "stats[0].initial: invalid JSON: expected ident at line 1 column 25",
        ),
        (
            "missing comma, second line",
            "{\"id\": \"x\"\n \"name\": \"y\"}".to_owned(),
            "$: invalid JSON: expected `,` or `}` at line 2 column 2",
        ),
        (
            "trailing characters",
            "{} {}".to_owned(),
            "$: invalid JSON: trailing characters at line 1 column 4",
        ),
        (
            "overflowing number (rule 10)",
            r#"{"events": [{"probability": 1e999}]}"#.to_owned(),
            "events[0].probability: invalid JSON: number out of range at line 1 column 33",
        ),
    ]);
}

#[test]
fn duplicate_keys_are_rejected() {
    check(&[
        (
            "root",
            replace_text(r#""id":"fixture""#, r#""id":"fixture","id":"fixture""#),
            r#"id: duplicate key "id""#,
        ),
        (
            "effects map",
            replace_text(
                r#""per_step_effects":{"alpha":-1}"#,
                r#""per_step_effects":{"alpha":-1,"alpha":-1}"#,
            ),
            r#"per_step_effects.alpha: duplicate key "alpha""#,
        ),
    ]);
}

#[test]
fn integers_are_exact_and_bounded() {
    check(&[
        (
            "integer literal beyond 64 bits",
            replace_text(r#""max":10"#, r#""max":100000000000000000000"#),
            &format!("stats[0].max: 100000000000000000000 {UNIT}"),
        ),
        (
            "negative integer literal beyond 64 bits",
            replace_text(r#""min":-5"#, r#""min":-100000000000000000000"#),
            &format!("stats[1].min: -100000000000000000000 {UNIT}"),
        ),
        (
            "whole float beyond the bounds",
            replace_text(r#""max":10"#, r#""max":1e20"#),
            &format!("stats[0].max: 100000000000000000000 {UNIT}"),
        ),
        (
            "fraction where an integer is expected",
            replace_text(r#""max_steps":10"#, r#""max_steps":10.0"#),
            "max_steps: expected an integer without a fraction or exponent, found 10.0",
        ),
        (
            "exponent where an integer is expected",
            replace_text(
                r#""per_step_effects":{"alpha":-1}"#,
                r#""per_step_effects":{"alpha":-1e0}"#,
            ),
            "per_step_effects.alpha: expected an integer without a fraction or exponent, found -1.0",
        ),
        (
            "fractional delta",
            set("/actions/0/effects", json!({ "alpha": 1.5 })),
            "actions[0].effects.alpha: expected an integer without a fraction or exponent, found 1.5",
        ),
        (
            "2^53",
            set("/stats/0/max", json!(9_007_199_254_740_992_i64)),
            &format!("stats[0].max: 9007199254740992 {UNIT}"),
        ),
        (
            "-2^53",
            set("/stats/0/min", json!(-9_007_199_254_740_992_i64)),
            &format!("stats[0].min: -9007199254740992 {UNIT}"),
        ),
        (
            "2^53 in a number field",
            set("/reward/victory_bonus", json!(9_007_199_254_740_992_i64)),
            &format!("reward.victory_bonus: 9007199254740992 {UNIT}"),
        ),
    ]);
}

#[test]
fn wrong_types_are_rejected() {
    check(&[
        (
            "root",
            "[]".to_owned(),
            "$: expected an object, found array",
        ),
        (
            "text",
            set("/name", json!(5)),
            "name: expected a string, found integer",
        ),
        (
            "id",
            set("/stats/0/id", json!(null)),
            "stats[0].id: expected a string, found null",
        ),
        (
            "int",
            set("/stats/0/min", json!("0")),
            "stats[0].min: expected an integer, found string",
        ),
        (
            "boolean",
            set("/stats/0/observable", json!(1)),
            "stats[0].observable: expected a boolean, found integer",
        ),
        (
            "array",
            set("/stats", json!({})),
            "stats: expected an array, found object",
        ),
        (
            "array element",
            set("/actions/0", json!("wait")),
            "actions[0]: expected an object, found string",
        ),
        (
            "effects",
            set("/per_step_effects", json!([])),
            "per_step_effects: expected an object, found array",
        ),
        (
            "conditions",
            set("/actions/1/requires", json!({})),
            "actions[1].requires: expected an array, found object",
        ),
        (
            "number",
            set("/events/0/probability", json!("0.5")),
            "events[0].probability: expected a number, found string",
        ),
        (
            "reward number",
            set("/reward/stat_weights/alpha", json!(true)),
            "reward.stat_weights.alpha: expected a number, found boolean",
        ),
        (
            "op",
            set("/actions/1/requires/0/op", json!(1)),
            "actions[1].requires[0].op: expected a string, found integer",
        ),
        (
            "termination",
            set("/termination", json!([])),
            "termination: expected an object, found array",
        ),
        (
            "reward",
            set("/reward", json!(0)),
            "reward: expected an object, found integer",
        ),
    ]);
}

#[test]
fn wrong_types_in_optional_fields_are_rejected() {
    check(&[
        (
            "items",
            set("/items", json!({})),
            "items: expected an array, found object",
        ),
        (
            "events",
            set("/events", json!(null)),
            "events: expected an array, found null",
        ),
        (
            "price",
            set("/items/0/price", json!([])),
            "items[0].price: expected an object, found array",
        ),
        (
            "passive effects",
            set("/items/0/passive_effects", json!(1)),
            "items[0].passive_effects: expected an object, found integer",
        ),
        (
            "stat weights",
            set("/reward/stat_weights", json!([])),
            "reward.stat_weights: expected an object, found array",
        ),
        (
            "acquires",
            set("/actions/1/acquires", json!(0)),
            "actions[1].acquires: expected a string, found integer",
        ),
        (
            "condition element",
            set("/termination/failure/0", json!("alpha")),
            "termination.failure[0]: expected an object, found string",
        ),
        (
            "float max_owned",
            set("/items/0/max_owned", json!(2.5)),
            "items[0].max_owned: expected an integer without a fraction or exponent, found 2.5",
        ),
    ]);
}

#[test]
fn required_fields_are_enforced() {
    let cases: Vec<(&str, String, String)> = [
        "/schema_version",
        "/id",
        "/name",
        "/locale",
        "/max_steps",
        "/stats",
        "/actions",
        "/stats/0/id",
        "/stats/0/label",
        "/stats/0/min",
        "/stats/0/max",
        "/stats/0/initial",
        "/actions/0/id",
        "/actions/0/label",
        "/items/0/id",
        "/items/0/label",
        "/events/0/id",
        "/events/0/label",
        "/actions/1/requires/0/op",
        "/actions/1/requires/0/value",
    ]
    .iter()
    .map(|pointer| {
        let path = pointer_to_path(pointer);
        (
            *pointer,
            remove(pointer),
            format!("{path}: missing required field"),
        )
    })
    .collect();
    let cases: Vec<(&str, String, &str)> = cases
        .iter()
        .map(|(name, text, expected)| (*name, text.clone(), expected.as_str()))
        .collect();
    check(&cases);
}

/// `/stats/0/id` → `stats[0].id`.
fn pointer_to_path(pointer: &str) -> String {
    let mut path = String::new();
    for part in pointer.split('/').skip(1) {
        if part.bytes().all(|b| b.is_ascii_digit()) {
            path.push('[');
            path.push_str(part);
            path.push(']');
        } else {
            if !path.is_empty() {
                path.push('.');
            }
            path.push_str(part);
        }
    }
    path
}

#[test]
fn unknown_fields_are_rejected() {
    let root = "schema_version, id, name, description, image, portrait, locale, max_steps, stats, \
                per_step_effects, tags, statuses, feed, cards, actions, items, decks, events, \
                termination, reward";
    check(&[
        (
            "root",
            set("/extra", json!(1)),
            &format!("extra: unknown field (expected one of: {root})"),
        ),
        (
            "stat",
            set("/stats/0/colour", json!("red")),
            "stats[0].colour: unknown field (expected one of: id, label, min, max, initial, observable, listed, value_labels)",
        ),
        (
            "action",
            set("/actions/0/cost", json!(1)),
            "actions[0].cost: unknown field (expected one of: id, label, description, image, requires, acquires, effects, item_effects, tags, card, answers, apply_statuses, clear_statuses, outcomes)",
        ),
        (
            "item",
            set("/items/0/weight", json!(1)),
            "items[0].weight: unknown field (expected one of: id, label, description, image, price, passive_effects, max_owned, observable)",
        ),
        (
            "event",
            set("/events/0/chance", json!(1)),
            "events[0].chance: unknown field (expected one of: id, label, text, image, probability, deck, weight, conditions, weight_modifiers, once, cooldown, effects, item_effects, apply_statuses, clear_statuses, outcomes)",
        ),
        (
            "condition",
            set("/termination/failure/0/note", json!("x")),
            "termination.failure[0].note: unknown field (expected one of: stat, item, status, op, value)",
        ),
        (
            "termination",
            set("/termination/draw", json!([])),
            "termination.draw: unknown field (expected one of: failure, victory)",
        ),
        (
            "reward",
            set("/reward/draw_bonus", json!(1)),
            "reward.draw_bonus: unknown field (expected one of: stat_weights, victory_bonus, failure_penalty)",
        ),
    ]);
}

#[test]
fn ids_follow_the_pattern() {
    let message = |path: &str, id: &str| {
        format!(
            "{path}: invalid id {id:?} (expected snake_case matching \
             ^[a-z][a-z0-9]*(_[a-z0-9]+)*$, at most 64 characters)"
        )
    };
    let long = "a".repeat(65);
    check(&[
        (
            "uppercase",
            set("/id", json!("Fixture")),
            &message("id", "Fixture"),
        ),
        (
            "leading digit",
            set("/stats/0/id", json!("1st")),
            &message("stats[0].id", "1st"),
        ),
        (
            "double underscore",
            set("/actions/0/id", json!("a__b")),
            &message("actions[0].id", "a__b"),
        ),
        (
            "trailing underscore",
            set("/items/0/id", json!("gadget_")),
            &message("items[0].id", "gadget_"),
        ),
        (
            "leading underscore",
            set("/events/0/id", json!("_x")),
            &message("events[0].id", "_x"),
        ),
        ("hyphen", set("/id", json!("a-b")), &message("id", "a-b")),
        ("empty", set("/id", json!("")), &message("id", "")),
        (
            "65 characters",
            set("/id", json!(long)),
            &message("id", &long),
        ),
        (
            "map key",
            set("/per_step_effects", json!({ "Bad Key": 1 })),
            &message(r#"per_step_effects["Bad Key"]"#, "Bad Key"),
        ),
        (
            "condition stat",
            set("/actions/1/requires/0/stat", json!("Alpha")),
            &message("actions[1].requires[0].stat", "Alpha"),
        ),
        (
            "acquires",
            set("/actions/1/acquires", json!("Gadget")),
            &message("actions[1].acquires", "Gadget"),
        ),
    ]);
}

#[test]
fn locale_and_text_constraints() {
    let locale = |l: &str| {
        format!("locale: invalid locale {l:?} (expected a BCP 47 tag such as \"it\" or \"en-GB\")")
    };
    check(&[
        (
            "uppercase language",
            set("/locale", json!("EN")),
            &locale("EN"),
        ),
        ("one letter", set("/locale", json!("e")), &locale("e")),
        (
            "underscore",
            set("/locale", json!("en_GB")),
            &locale("en_GB"),
        ),
        (
            "short subtag",
            set("/locale", json!("en-G")),
            &locale("en-G"),
        ),
        ("empty subtag", set("/locale", json!("en-")), &locale("en-")),
        (
            "empty name",
            set("/name", json!("")),
            "name: must not be empty",
        ),
        (
            "empty description",
            set("/description", json!("")),
            "description: must not be empty",
        ),
        (
            "empty label",
            set("/stats/1/label", json!("")),
            "stats[1].label: must not be empty",
        ),
        (
            "empty event text",
            set("/events/0/text", json!("")),
            "events[0].text: must not be empty",
        ),
    ]);
}

#[test]
fn numeric_ranges() {
    check(&[
        (
            "max_steps 0",
            set("/max_steps", json!(0)),
            "max_steps: 0 is outside [1, 9007199254740991]",
        ),
        (
            "max_steps -1",
            set("/max_steps", json!(-1)),
            "max_steps: -1 is outside [1, 9007199254740991]",
        ),
        (
            "max_owned 0",
            set("/items/0/max_owned", json!(0)),
            "items[0].max_owned: 0 is outside [1, 9007199254740991]",
        ),
        (
            "price 0",
            set("/items/0/price", json!({ "alpha": 0 })),
            "items[0].price.alpha: 0 is outside [1, 9007199254740991]",
        ),
        (
            "probability -0.1",
            set("/events/0/probability", json!(-0.1)),
            "events[0].probability: -0.1 is outside [0, 1]",
        ),
        (
            "probability 1.5",
            set("/events/0/probability", json!(1.5)),
            "events[0].probability: 1.5 is outside [0, 1]",
        ),
        (
            "probability 2",
            set("/events/0/probability", json!(2)),
            "events[0].probability: 2.0 is outside [0, 1]",
        ),
        (
            "victory bonus",
            set("/reward/victory_bonus", json!(1e16)),
            &format!("reward.victory_bonus: 1e16 {UNIT}"),
        ),
        (
            "failure penalty",
            set("/reward/failure_penalty", json!(-1e300)),
            &format!("reward.failure_penalty: -1e300 {UNIT}"),
        ),
        (
            "weight",
            set("/reward/stat_weights/beta", json!(-1e16)),
            &format!("reward.stat_weights.beta: -1e16 {UNIT}"),
        ),
    ]);
}

#[test]
fn collection_sizes_and_conditions() {
    check(&[
        (
            "no stats",
            set("/stats", json!([])),
            "stats: must contain at least one element",
        ),
        (
            "no actions",
            set("/actions", json!([])),
            "actions: must contain at least one element",
        ),
        (
            "empty event effects",
            set("/events/0/effects", json!({})),
            "events[0]: no content (expected a non-empty effects, item_effects, apply_statuses, or clear_statuses, or outcomes)",
        ),
        (
            "both stat and item",
            set("/events/0/conditions/0/stat", json!("alpha")),
            r#"events[0].conditions[0]: exactly one of "stat", "item", and "status" is required"#,
        ),
        (
            "neither stat nor item",
            remove("/termination/victory/0/stat"),
            r#"termination.victory[0]: exactly one of "stat", "item", and "status" is required"#,
        ),
        (
            "unknown operator",
            set("/actions/1/requires/0/op", json!("=~")),
            r#"actions[1].requires[0].op: unknown operator "=~" (expected one of: <, <=, ==, !=, >=, >)"#,
        ),
    ]);
}

#[test]
fn schema_version_is_checked_first() {
    check(&[
        (
            "version 6",
            set("/schema_version", json!("6")),
            r#"schema_version: unsupported version "6" (supported: "5")"#,
        ),
        (
            "retired version 1",
            set("/schema_version", json!("1")),
            r#"schema_version: version "1" is no longer supported; change it to "5" (every version 1, 2, 3, or 4 document is a valid version 5 document and plays identically)"#,
        ),
        (
            "retired version 2",
            set("/schema_version", json!("2")),
            r#"schema_version: version "2" is no longer supported; change it to "5" (every version 1, 2, 3, or 4 document is a valid version 5 document and plays identically)"#,
        ),
        (
            "retired version 3",
            set("/schema_version", json!("3")),
            r#"schema_version: version "3" is no longer supported; change it to "5" (every version 1, 2, 3, or 4 document is a valid version 5 document and plays identically)"#,
        ),
        (
            "retired version 4",
            set("/schema_version", json!("4")),
            r#"schema_version: version "4" is no longer supported; change it to "5" (every version 1, 2, 3, or 4 document is a valid version 5 document and plays identically)"#,
        ),
        (
            "retired version before its fields",
            {
                let mut doc = base();
                doc["schema_version"] = json!("1");
                doc["new_field"] = json!(true);
                doc.to_string()
            },
            r#"schema_version: version "1" is no longer supported; change it to "5" (every version 1, 2, 3, or 4 document is a valid version 5 document and plays identically)"#,
        ),
        (
            "version as integer",
            set("/schema_version", json!(1)),
            "schema_version: expected a string, found integer",
        ),
        (
            "version 1.0",
            set("/schema_version", json!("1.0")),
            r#"schema_version: unsupported version "1.0" (supported: "5")"#,
        ),
        (
            "unknown field in a newer version",
            {
                let mut doc = base();
                doc["schema_version"] = json!("6");
                doc["new_field"] = json!(true);
                doc.to_string()
            },
            r#"schema_version: unsupported version "6" (supported: "5")"#,
        ),
    ]);
}

#[test]
fn references_resolve() {
    check(&[
        (
            "per-step effect",
            set("/per_step_effects", json!({ "gamma": 1 })),
            r#"per_step_effects.gamma: unknown stat "gamma""#,
        ),
        (
            "action effect",
            set("/actions/1/effects", json!({ "beta": 1, "gamma": 1 })),
            r#"actions[1].effects.gamma: unknown stat "gamma""#,
        ),
        (
            "price",
            set("/items/0/price", json!({ "gamma": 1 })),
            r#"items[0].price.gamma: unknown stat "gamma""#,
        ),
        (
            "passive effect",
            set("/items/0/passive_effects", json!({ "gamma": 1 })),
            r#"items[0].passive_effects.gamma: unknown stat "gamma""#,
        ),
        (
            "event effect",
            set("/events/0/effects", json!({ "gamma": 1 })),
            r#"events[0].effects.gamma: unknown stat "gamma""#,
        ),
        (
            "stat weight",
            set("/reward/stat_weights/gamma", json!(1.0)),
            r#"reward.stat_weights.gamma: unknown stat "gamma""#,
        ),
        (
            "requires stat",
            set("/actions/1/requires/0/stat", json!("gamma")),
            r#"actions[1].requires[0].stat: unknown stat "gamma""#,
        ),
        (
            "failure stat",
            set("/termination/failure/0/stat", json!("gamma")),
            r#"termination.failure[0].stat: unknown stat "gamma""#,
        ),
        (
            "victory stat",
            set("/termination/victory/0/stat", json!("gamma")),
            r#"termination.victory[0].stat: unknown stat "gamma""#,
        ),
        (
            "acquires",
            set("/actions/1/acquires", json!("widget")),
            r#"actions[1].acquires: unknown item "widget""#,
        ),
        (
            "condition item",
            set("/events/0/conditions/0/item", json!("widget")),
            r#"events[0].conditions[0].item: unknown item "widget""#,
        ),
        (
            "stat id used as item",
            set("/events/0/conditions/0/item", json!("alpha")),
            r#"events[0].conditions[0].item: unknown item "alpha""#,
        ),
    ]);
}

/// The invalid variants that PR #42 checked against the JSON Schema are
/// rejected by the loader too, so the two stay in step.
#[test]
fn schema_parity_invalid_variants() {
    check(&[
        (
            "unknown key",
            set("/stats/0/colour", json!("red")),
            "stats[0].colour: unknown field (expected one of: id, label, min, max, initial, observable, listed, value_labels)",
        ),
        (
            "bad op",
            set("/actions/1/requires/0/op", json!("=>")),
            r#"actions[1].requires[0].op: unknown operator "=>" (expected one of: <, <=, ==, !=, >=, >)"#,
        ),
        (
            "probability 1.5",
            set("/events/0/probability", json!(1.5)),
            "events[0].probability: 1.5 is outside [0, 1]",
        ),
        (
            "1.5 as a delta",
            set("/per_step_effects/alpha", json!(1.5)),
            "per_step_effects.alpha: expected an integer without a fraction or exponent, found 1.5",
        ),
        (
            "missing stats",
            remove("/stats"),
            "stats: missing required field",
        ),
        (
            "2^53",
            set("/stats/0/max", json!(9_007_199_254_740_992_i64)),
            &format!("stats[0].max: 9007199254740992 {UNIT}"),
        ),
        (
            "both stat and item",
            set("/events/0/conditions/0/stat", json!("alpha")),
            r#"events[0].conditions[0]: exactly one of "stat", "item", and "status" is required"#,
        ),
        (
            "empty event effects",
            set("/events/0/effects", json!({})),
            "events[0]: no content (expected a non-empty effects, item_effects, apply_statuses, or clear_statuses, or outcomes)",
        ),
        (
            "schema_version \"6\"",
            set("/schema_version", json!("6")),
            r#"schema_version: unsupported version "6" (supported: "5")"#,
        ),
        (
            "1e999",
            replace_text(r#""probability":0.25"#, r#""probability":1e999"#),
            "events[0].probability: invalid JSON: number out of range at line 1 column 371",
        ),
    ]);
}

#[test]
fn error_kind_is_exposed() {
    let error = load_error(&set("/stats", json!([]))).expect("rejected");
    assert_eq!(error.kind, ScenarioErrorKind::EmptyArray);
    assert_eq!(error.path.to_string(), "stats");

    let error = load_error(&set("/schema_version", json!("2"))).expect("rejected");
    assert_eq!(
        error.kind,
        ScenarioErrorKind::RetiredVersion {
            version: "2".to_owned()
        }
    );
    let error = load_error(&set("/schema_version", json!("6"))).expect("rejected");
    assert_eq!(
        error.kind,
        ScenarioErrorKind::UnsupportedVersion {
            version: "6".to_owned()
        }
    );
}

#[test]
fn ids_are_unique_per_collection() {
    check(&[
        (
            "stat",
            set("/stats/1/id", json!("alpha")),
            r#"stats[1]: duplicate id "alpha" (first declared at stats[0])"#,
        ),
        (
            "action",
            set("/actions/1/id", json!("wait")),
            r#"actions[1]: duplicate id "wait" (first declared at actions[0])"#,
        ),
        (
            "item, not adjacent",
            {
                let mut doc = base();
                let gadget = doc["items"][0].clone();
                let items = doc["items"].as_array_mut().expect("items");
                items.push(json!({ "id": "spare", "label": "Spare" }));
                items.push(gadget);
                doc.to_string()
            },
            r#"items[2]: duplicate id "gadget" (first declared at items[0])"#,
        ),
        (
            "event",
            push(
                "/events",
                json!({ "id": "surprise", "label": "Again", "probability": 0, "effects": { "beta": 1 } }),
            ),
            r#"events[1]: duplicate id "surprise" (first declared at events[0])"#,
        ),
    ]);
}

#[test]
fn ids_may_repeat_across_collections() {
    // Each collection has its own namespace.
    let text = push(
        "/events",
        json!({ "id": "alpha", "label": "Alpha", "probability": 0, "effects": { "beta": 1 } }),
    );
    let scenario = Scenario::from_json_str(&text).expect("ids are per collection");
    assert_eq!(scenario.event_index("alpha"), Some(1));
}

#[test]
fn stat_bounds() {
    check(&[
        (
            "min equals max",
            set("/stats/0/min", json!(10)),
            "stats[0].max: 10 is not greater than min (10)",
        ),
        (
            "min above max",
            set("/stats/0/max", json!(-1)),
            "stats[0].max: -1 is not greater than min (0)",
        ),
        (
            "initial above max",
            set("/stats/0/initial", json!(11)),
            "stats[0].initial: 11 is outside [0, 10]",
        ),
        (
            "initial below min",
            set("/stats/1/initial", json!(-6)),
            "stats[1].initial: -6 is outside [-5, 5]",
        ),
    ]);
}

/// The presentation-only `listed` flag of a stat: `true` by default, a
/// boolean, and `false` only on an observable stat (rule 27).
#[test]
fn stat_listed_defaults_to_true_and_needs_an_observable_stat() {
    let scenario = Scenario::from_json_str(&base().to_string())
        .unwrap_or_else(|error| panic!("rejected: {error}"));
    assert!(scenario.stats().iter().all(tabboz_core::Stat::listed));

    let scenario = Scenario::from_json_str(&set("/stats/0/listed", json!(false)))
        .unwrap_or_else(|error| panic!("rejected: {error}"));
    assert!(!scenario.stats()[0].listed());
    assert!(scenario.stats()[1].listed());
    assert!(scenario.stats()[0].observable());

    // `listed: true` is allowed on a hidden stat.
    Scenario::from_json_str(&set("/stats/1/listed", json!(true)))
        .unwrap_or_else(|error| panic!("rejected: {error}"));

    let error = load_error(&set("/stats/1/listed", json!(false))).expect("rejected");
    assert_eq!(error.kind, ScenarioErrorKind::HiddenUnlisted);

    check(&[
        (
            "listed not a boolean",
            set("/stats/0/listed", json!(0)),
            "stats[0].listed: expected a boolean, found integer",
        ),
        (
            "unlisted hidden stat",
            set("/stats/1/listed", json!(false)),
            "stats[1].listed: only an observable stat can be unlisted",
        ),
    ]);
}

#[test]
fn stat_value_labels() {
    let labels = |entries: Value| set("/stats/0/value_labels", entries);
    check(&[
        (
            "value above max",
            labels(json!([
                { "value": 0, "label": "zero" },
                { "value": 11, "label": "eleven" }
            ])),
            "stats[0].value_labels[1].value: 11 is outside [0, 10]",
        ),
        (
            "value below min",
            labels(json!([{ "value": -1, "label": "minus one" }])),
            "stats[0].value_labels[0].value: -1 is outside [0, 10]",
        ),
        (
            "duplicate value",
            labels(json!([
                { "value": 1, "label": "one" },
                { "value": 2, "label": "two" },
                { "value": 1, "label": "uno" }
            ])),
            "stats[0].value_labels[2].value: duplicate value 1 (first labeled at stats[0].value_labels[0])",
        ),
        (
            "empty label",
            labels(json!([{ "value": 1, "label": "" }])),
            "stats[0].value_labels[0].label: must not be empty",
        ),
        (
            "empty array",
            labels(json!([])),
            "stats[0].value_labels: must contain at least one element",
        ),
        (
            "unknown field",
            labels(json!([{ "value": 1, "label": "one", "text": "One" }])),
            "stats[0].value_labels[0].text: unknown field (expected one of: value, label)",
        ),
        (
            "missing label",
            labels(json!([{ "value": 1 }])),
            "stats[0].value_labels[0].label: missing required field",
        ),
        (
            "missing label before out of range value",
            labels(json!([{ "value": 99 }])),
            "stats[0].value_labels[0].label: missing required field",
        ),
        (
            "not an array",
            labels(json!({ "1": "one" })),
            "stats[0].value_labels: expected an array, found object",
        ),
    ]);
}

#[test]
fn stat_bounds_accept_edges() {
    let ok = [
        // initial == max, and a range of width one.
        set_all(&[
            ("/stats/1/min", json!(-1)),
            ("/stats/1/max", json!(0)),
            ("/stats/0/initial", json!(10)),
        ]),
        // initial == min.
        set("/stats/1/initial", json!(-5)),
    ];
    for text in ok {
        if let Err(error) = Scenario::from_json_str(&text) {
            panic!("rejected a valid document: {error}\n{text}");
        }
    }
}

#[test]
fn no_instant_ending() {
    check(&[
        (
            "failure",
            set("/stats/0/initial", json!(0)),
            "termination.failure[0]: already true in the initial state",
        ),
        (
            "victory",
            set("/stats/1/initial", json!(5)),
            "termination.victory[0]: already true in the initial state",
        ),
        (
            "failure is checked before victory",
            set_all(&[
                ("/stats/0/initial", json!(0)),
                ("/stats/1/initial", json!(5)),
            ]),
            "termination.failure[0]: already true in the initial state",
        ),
        (
            "later condition of the list",
            push(
                "/termination/failure",
                json!({ "stat": "beta", "op": "==", "value": 0 }),
            ),
            "termination.failure[1]: already true in the initial state",
        ),
        (
            "item count starts at zero",
            set(
                "/termination/victory/0",
                json!({ "item": "gadget", "op": "<", "value": 1 }),
            ),
            "termination.victory[0]: already true in the initial state",
        ),
    ]);
}

#[test]
fn playable_start() {
    let wait_blocked = json!([{ "stat": "alpha", "op": ">", "value": 5 }]);
    check(&[
        (
            "requires fail and the price is unaffordable",
            set_all(&[
                ("/actions/0/requires", wait_blocked.clone()),
                ("/items/0/price/alpha", json!(6)),
            ]),
            "actions: no action is legal in the initial state",
        ),
        (
            "every requires fails",
            set_all(&[
                ("/actions/0/requires", wait_blocked.clone()),
                ("/actions/1/requires/0/value", json!(6)),
            ]),
            "actions: no action is legal in the initial state",
        ),
    ]);
    // The purchase alone keeps the start playable: 5 - 5 >= min (0).
    let text = set_all(&[
        ("/actions/0/requires", wait_blocked),
        ("/items/0/price/alpha", json!(5)),
    ]);
    if let Err(error) = Scenario::from_json_str(&text) {
        panic!("rejected a playable start: {error}");
    }
}

#[test]
fn something_to_observe() {
    check(&[(
        "every stat and item hidden",
        set_all(&[
            ("/stats/0/observable", json!(false)),
            ("/items/0/observable", json!(false)),
        ]),
        "stats: nothing is observable (no observable stat, item, or status, and no feed)",
    )]);
    let ok = [
        // An observable item is enough.
        set("/stats/0/observable", json!(false)),
        // So is an observable stat.
        set("/items/0/observable", json!(false)),
    ];
    for text in ok {
        if let Err(error) = Scenario::from_json_str(&text) {
            panic!("rejected an observable document: {error}");
        }
    }
}

/// The example messages of docs/scenario-format.md, *Loader validation
/// rules*, reproduced verbatim. Their ids come from the spec, not from a
/// scenario.
#[test]
fn spec_example_messages() {
    let action = |id: &str| json!({ "id": id, "label": "Extra" });
    check(&[
        (
            "version",
            set("/schema_version", json!("6")),
            r#"schema_version: unsupported version "6" (supported: "5")"#,
        ),
        (
            "bounds",
            set_all(&[
                ("/stats/1/min", json!(0)),
                ("/stats/1/max", json!(100)),
                ("/stats/1/initial", json!(120)),
            ]),
            "stats[1].initial: 120 is outside [0, 100]",
        ),
        (
            "unlisted hidden stat",
            set("/stats/1/listed", json!(false)),
            "stats[1].listed: only an observable stat can be unlisted",
        ),
        (
            "unknown stat",
            push(
                "/actions",
                json!({ "id": "earn", "label": "Earn", "effects": { "cash": 1 } }),
            ),
            r#"actions[2].effects.cash: unknown stat "cash""#,
        ),
        (
            "unknown item",
            {
                let mut doc = base();
                let actions = doc["actions"].as_array_mut().expect("actions");
                actions.push(action("extra"));
                actions.push(json!({ "id": "sail", "label": "Sail", "acquires": "boat" }));
                doc.to_string()
            },
            r#"actions[3].acquires: unknown item "boat""#,
        ),
        (
            "stat xor item",
            push("/events/0/conditions", json!({ "op": "==", "value": 1 })),
            r#"events[0].conditions[1]: exactly one of "stat", "item", and "status" is required"#,
        ),
        (
            "duplicate id",
            {
                let mut doc = base();
                let telescope = json!({ "id": "telescope", "label": "Telescope" });
                let items = doc["items"].as_array_mut().expect("items");
                items.insert(0, telescope.clone());
                items.push(telescope);
                doc.to_string()
            },
            r#"items[2]: duplicate id "telescope" (first declared at items[0])"#,
        ),
        (
            "instant ending",
            set("/stats/0/initial", json!(0)),
            "termination.failure[0]: already true in the initial state",
        ),
        (
            "playable start",
            set_all(&[
                (
                    "/actions/0/requires",
                    json!([{ "stat": "beta", "op": ">", "value": 0 }]),
                ),
                ("/actions/1/requires/0/value", json!(6)),
            ]),
            "actions: no action is legal in the initial state",
        ),
        (
            "something to observe",
            set_all(&[
                ("/stats/0/observable", json!(false)),
                ("/items/0/observable", json!(false)),
            ]),
            "stats: nothing is observable (no observable stat, item, or status, and no feed)",
        ),
        (
            "stat weight",
            set("/reward/stat_weights/luck", json!(1.0)),
            r#"reward.stat_weights.luck: unknown stat "luck""#,
        ),
        (
            "number out of range",
            "{\n  \"events\": [\n        { \"probability\": 1e999 }\n  ]\n}".to_owned(),
            "events[0].probability: invalid JSON: number out of range at line 3 column 30",
        ),
    ]);
}

#[test]
fn semantic_error_kinds_are_exposed() {
    let error = load_error(&set("/actions/1/id", json!("wait"))).expect("rejected");
    assert_eq!(
        error.kind,
        ScenarioErrorKind::DuplicateId {
            id: "wait".into(),
            first: tabboz_core::JsonPath::from(vec![
                tabboz_core::PathSegment::Key("actions".into()),
                tabboz_core::PathSegment::Index(0),
            ]),
        }
    );
    let error = load_error(&set("/stats/0/initial", json!(0))).expect("rejected");
    assert_eq!(error.kind, ScenarioErrorKind::AlreadyTrue);
}

/// The base document with `tags` declared and carried by the
/// first action.
fn base_tags() -> Value {
    let mut doc = base();
    doc["tags"] = json!(["quiet", "costly"]);
    doc["actions"][0]["tags"] = json!(["quiet"]);
    doc["actions"][1]["tags"] = json!(["costly", "quiet"]);
    doc
}

/// [`base_tags`] with the value at `pointer` replaced, as with [`set`].
fn set_tags(pointer: &str, value: Value) -> String {
    let mut doc = base_tags();
    *doc.pointer_mut(pointer).expect("pointer exists") = value;
    doc.to_string()
}

#[test]
fn a_document_with_tags_loads() {
    let scenario = Scenario::from_json_str(&base_tags().to_string())
        .unwrap_or_else(|error| panic!("rejected: {error}"));
    let tags: Vec<&str> = scenario
        .tags()
        .iter()
        .map(tabboz_core::TagId::as_str)
        .collect();
    assert_eq!(tags, ["quiet", "costly"]);
    let carried: Vec<&str> = scenario.actions()[1]
        .tags()
        .iter()
        .map(tabboz_core::TagId::as_str)
        .collect();
    assert_eq!(carried, ["costly", "quiet"]);

    // A declared tag that no action carries is allowed, and both fields are
    // optional.
    let mut doc = base_tags();
    doc["actions"][0]
        .as_object_mut()
        .expect("action")
        .remove("tags");
    doc["actions"][1]["tags"] = json!([]);
    let scenario = Scenario::from_json_str(&doc.to_string())
        .unwrap_or_else(|error| panic!("rejected: {error}"));
    assert!(scenario.actions()[0].tags().is_empty());
    assert!(scenario.actions()[1].tags().is_empty());
    assert_eq!(scenario.tags().len(), 2);

    // The base document has no tags.
    let scenario = Scenario::from_json_str(&base().to_string())
        .unwrap_or_else(|error| panic!("rejected: {error}"));
    assert!(scenario.tags().is_empty());
    assert!(scenario.actions().iter().all(|a| a.tags().is_empty()));
}

/// [`base_tags`] with a feed of two slots and three cards, `post_a` (always
/// eligible), `post_b` (conditional), and `post_c` (with weight
/// modifiers), each with a free reaction; `post_b` also has a reaction
/// with `requires`.
fn base_feed() -> Value {
    let mut doc = base_tags();
    doc["feed"] = json!({ "size": 2 });
    doc["cards"] = json!([
        { "id": "post_a", "label": "A", "text": "First post.", "weight": 3 },
        { "id": "post_b", "label": "B", "weight": 0,
          "conditions": [ { "stat": "alpha", "op": ">", "value": 2 } ],
          "weight_modifiers": [
              { "conditions": [ { "item": "gadget", "op": ">", "value": 0 } ], "add": 5 } ] },
        { "id": "post_c", "label": "C", "weight": 65535,
          "weight_modifiers": [
              { "conditions": [ { "stat": "beta", "op": "<", "value": 0 } ], "add": -10 } ] }
    ]);
    let actions = doc["actions"].as_array_mut().expect("actions");
    actions.push(json!({ "id": "like_a", "label": "Like", "card": "post_a" }));
    actions.push(json!({ "id": "like_b", "label": "Like", "card": "post_b",
                         "effects": { "alpha": 1 } }));
    actions.push(json!({ "id": "share_b", "label": "Share", "card": "post_b",
                         "requires": [ { "stat": "alpha", "op": ">", "value": 3 } ] }));
    actions.push(json!({ "id": "like_c", "label": "Like", "card": "post_c" }));
    doc
}

/// [`base_feed`] after `edit`.
fn feed_with(edit: impl FnOnce(&mut Value)) -> String {
    let mut doc = base_feed();
    edit(&mut doc);
    doc.to_string()
}

#[test]
fn a_document_with_a_feed_loads() {
    let scenario =
        Scenario::from_json_str(&base_feed().to_string()).expect("feed fixture is valid");
    assert_eq!(scenario.feed().map(tabboz_core::Feed::size), Some(2));
    let ids: Vec<&str> = scenario.cards().iter().map(|c| c.id().as_str()).collect();
    assert_eq!(ids, ["post_a", "post_b", "post_c"]);
    assert_eq!(scenario.card_index("post_c"), Some(2));
    assert_eq!(scenario.cards()[0].text(), Some("First post."));
    assert_eq!(scenario.cards()[1].weight(), 0);
    assert_eq!(scenario.cards()[1].conditions().len(), 1);
    assert_eq!(scenario.cards()[2].weight_modifiers()[0].add(), -10);
    let reactions: Vec<Option<usize>> = scenario
        .actions()
        .iter()
        .map(tabboz_core::Action::card)
        .collect();
    assert_eq!(reactions, [None, None, Some(0), Some(1), Some(1), Some(2)]);
    assert!(scenario.actions()[3].is_free_reaction());
    assert!(!scenario.actions()[4].is_free_reaction(), "has requires");
    assert!(!scenario.actions()[0].is_free_reaction(), "no card");
}

/// Rule 15 for the feed: present with cards, and `feed.size` in
/// `1..=len(cards)`.
#[test]
fn feed_is_bounded() {
    check(&[
        (
            "feed without cards",
            feed_with(|d| {
                d.as_object_mut().expect("root").remove("cards");
                d["actions"] = json!([{ "id": "wait", "label": "Wait" }]);
            }),
            "cards: missing required field",
        ),
        (
            "cards without feed",
            feed_with(|d| {
                d.as_object_mut().expect("root").remove("feed");
            }),
            "feed: missing required field",
        ),
        (
            "feed larger than cards",
            feed_with(|d| d["feed"]["size"] = json!(4)),
            "feed.size: 4 is greater than the number of cards (3)",
        ),
        (
            "empty feed",
            feed_with(|d| d["feed"]["size"] = json!(0)),
            "feed.size: 0 is outside [1, 9007199254740991]",
        ),
        (
            "feed without size",
            feed_with(|d| d["feed"] = json!({})),
            "feed.size: missing required field",
        ),
        (
            "unknown feed field",
            feed_with(|d| d["feed"]["slots"] = json!(2)),
            "feed.slots: unknown field (expected one of: size)",
        ),
    ]);
}

/// Rule 15 for cards and weight modifiers, rules 2 and 3 for cards, and
/// their shape.
#[test]
fn cards_are_bounded_and_declared() {
    let many_cards: Vec<Value> = (0..=65_536)
        .map(|i| json!({ "id": format!("c{i}"), "label": "C", "weight": 1 }))
        .collect();
    check(&[
        (
            "no cards",
            feed_with(|d| d["cards"] = json!([])),
            "cards: must contain at least one element",
        ),
        (
            "too many cards",
            feed_with(|d| d["cards"] = Value::from(many_cards.clone())),
            "cards: must contain at most 65536 elements",
        ),
        (
            "weight too large",
            feed_with(|d| d["cards"][0]["weight"] = json!(65_536)),
            "cards[0].weight: 65536 is outside [0, 65535]",
        ),
        (
            "negative weight",
            feed_with(|d| d["cards"][0]["weight"] = json!(-1)),
            "cards[0].weight: -1 is outside [0, 65535]",
        ),
        (
            "missing weight",
            feed_with(|d| {
                d["cards"][0]
                    .as_object_mut()
                    .expect("card")
                    .remove("weight");
            }),
            "cards[0].weight: missing required field",
        ),
        (
            "modifier without conditions",
            feed_with(|d| d["cards"][2]["weight_modifiers"][0]["conditions"] = json!([])),
            "cards[2].weight_modifiers[0].conditions: must contain at least one element",
        ),
        (
            "modifier without add",
            feed_with(|d| {
                d["cards"][2]["weight_modifiers"][0]
                    .as_object_mut()
                    .expect("modifier")
                    .remove("add");
            }),
            "cards[2].weight_modifiers[0].add: missing required field",
        ),
        (
            "unknown card field",
            feed_with(|d| d["cards"][1]["odds"] = json!(1)),
            "cards[1].odds: unknown field (expected one of: id, label, text, image, weight, \
             conditions, weight_modifiers)",
        ),
        (
            "duplicate card",
            feed_with(|d| d["cards"][2]["id"] = json!("post_a")),
            r#"cards[2]: duplicate id "post_a" (first declared at cards[0])"#,
        ),
        (
            "unknown card",
            feed_with(|d| d["actions"][5]["card"] = json!("post_x")),
            r#"actions[5].card: unknown card "post_x""#,
        ),
        (
            "card condition on an unknown status",
            feed_with(|d| {
                d["cards"][1]["conditions"][0] =
                    json!({ "status": "muted", "op": ">", "value": 0 });
            }),
            r#"cards[1].conditions[0].status: unknown status "muted""#,
        ),
    ]);
}

/// Rules 16 and 17, which replace rule 7 with a feed, and rule 8 with a
/// feed as the only thing to observe.
#[test]
fn feed_rules_replace_playable_start() {
    check(&[
        (
            "card with only a reaction that requires",
            feed_with(|d| {
                d["actions"].as_array_mut().expect("actions").remove(3);
            }),
            r#"cards[1]: no free reaction (an action with card "post_b", no requires, no acquires)"#,
        ),
        (
            "card with only a reaction that acquires",
            feed_with(|d| {
                d["actions"][5]
                    .as_object_mut()
                    .expect("action")
                    .insert("acquires".to_owned(), json!("gadget"));
            }),
            r#"cards[2]: no free reaction (an action with card "post_c", no requires, no acquires)"#,
        ),
        (
            "card with an empty requires is free",
            feed_with(|d| {
                // Rule 16 passes; rule 17 then fails, as nothing else does.
                d["actions"][5]["requires"] = json!([]);
                d["cards"][0]["weight"] = json!(0);
                d["cards"][2]["weight_modifiers"][0]["add"] = json!(-65_535);
            }),
            "cards: no card is always eligible",
        ),
        (
            "negative add can reach zero",
            feed_with(|d| {
                d["cards"][0]["weight_modifiers"] = json!([
                    { "conditions": [ { "stat": "alpha", "op": ">", "value": 7 } ], "add": -1 },
                    { "conditions": [ { "stat": "alpha", "op": "<", "value": 2 } ], "add": -2 },
                    { "conditions": [ { "stat": "alpha", "op": "<", "value": 2 } ], "add": 9 }
                ]);
                d["cards"][2]["weight"] = json!(10);
            }),
            "cards: no card is always eligible",
        ),
    ]);
    let loads = |text: String, name: &str| {
        if let Err(error) = Scenario::from_json_str(&text) {
            panic!("{name}: {error}");
        }
    };
    // 3 - 2 = 1 is still always eligible.
    loads(
        feed_with(|d| {
            d["cards"][0]["weight_modifiers"] = json!([
                { "conditions": [ { "stat": "alpha", "op": "<", "value": 2 } ], "add": -2 }
            ]);
        }),
        "always eligible at exactly 1",
    );
    // Rule 7 does not apply with a feed: no static action is legal here.
    loads(
        feed_with(|d| {
            d["actions"].as_array_mut().expect("actions").remove(0);
            d["actions"][0]["requires"][0]["value"] = json!(9);
        }),
        "no legal static action",
    );
    // Rule 8: a feed alone is something to observe.
    loads(
        feed_with(|d| {
            d["stats"][0]["observable"] = json!(false);
            d["items"][0]["observable"] = json!(false);
        }),
        "only the feed observable",
    );
}

/// Rules 2, 3 and 13 for tags, with the JSON schema's shape constraints.
#[test]
fn tags_are_unique_declared_and_distinct() {
    check(&[
        (
            "duplicate declared tag",
            set_tags("/tags", json!(["quiet", "costly", "quiet"])),
            r#"tags[2]: duplicate id "quiet" (first declared at tags[0])"#,
        ),
        (
            "unknown tag",
            set_tags("/actions/1/tags/1", json!("onlin")),
            r#"actions[1].tags[1]: unknown tag "onlin""#,
        ),
        (
            "undeclared tags",
            {
                let mut doc = base_tags();
                doc.as_object_mut().expect("root").remove("tags");
                doc.to_string()
            },
            r#"actions[0].tags[0]: unknown tag "quiet""#,
        ),
        (
            "repeated action tag",
            set_tags("/actions/1/tags", json!(["costly", "quiet", "costly"])),
            r#"actions[1].tags[2]: duplicate tag "costly" (first listed at actions[1].tags[0])"#,
        ),
        (
            "invalid tag id",
            set_tags("/tags/1", json!("Costly")),
            r#"tags[1]: invalid id "Costly" (expected snake_case matching ^[a-z][a-z0-9]*(_[a-z0-9]+)*$, at most 64 characters)"#,
        ),
        (
            "invalid action tag id",
            set_tags("/actions/0/tags/0", json!("no way")),
            r#"actions[0].tags[0]: invalid id "no way" (expected snake_case matching ^[a-z][a-z0-9]*(_[a-z0-9]+)*$, at most 64 characters)"#,
        ),
        (
            "tags not an array",
            set_tags("/tags", json!("quiet")),
            "tags: expected an array, found string",
        ),
        (
            "action tags not an array",
            set_tags("/actions/0/tags", json!({})),
            "actions[0].tags: expected an array, found object",
        ),
        (
            "tag not a string",
            set_tags("/actions/0/tags/0", json!(1)),
            "actions[0].tags[0]: expected a string, found integer",
        ),
    ]);
}

/// The tag and feed example messages of docs/scenario-format.md, *Loader
/// validation rules*, verbatim.
#[test]
fn spec_example_messages_feed_and_tags() {
    check(&[
        (
            "unknown tag",
            {
                let mut doc = base_tags();
                doc["tags"] = json!(["online"]);
                doc["actions"][0]["tags"] = json!([]);
                doc["actions"][1]["tags"] = json!([]);
                let actions = doc["actions"].as_array_mut().expect("actions");
                actions.push(json!({ "id": "extra", "label": "Extra" }));
                actions.push(json!({ "id": "post", "label": "Post", "tags": ["onlin"] }));
                doc.to_string()
            },
            r#"actions[3].tags[0]: unknown tag "onlin""#,
        ),
        (
            "unknown card",
            feed_with(|d| d["actions"][5]["card"] = json!("post_x")),
            r#"actions[5].card: unknown card "post_x""#,
        ),
        (
            "feed larger than cards",
            feed_with(|d| d["feed"]["size"] = json!(4)),
            "feed.size: 4 is greater than the number of cards (3)",
        ),
        (
            "no free reaction",
            feed_with(|d| {
                d["actions"].as_array_mut().expect("actions").remove(5);
            }),
            r#"cards[2]: no free reaction (an action with card "post_c", no requires, no acquires)"#,
        ),
        (
            "no always-eligible card",
            feed_with(|d| {
                d["cards"][0]["conditions"] = json!([ { "stat": "alpha", "op": ">", "value": 0 } ]);
                d["cards"][2]["weight"] = json!(5);
            }),
            "cards: no card is always eligible",
        ),
    ]);
}

/// [`base_tags`] with two statuses: `muted` (timed) and `blessed`
/// (permanent).
fn base_statuses() -> Value {
    let mut doc = base_tags();
    doc["statuses"] = json!([
        { "id": "muted", "label": "Muted", "description": "Quiet.", "duration": 3,
          "observable": false, "per_step_effects": { "alpha": -1 } },
        { "id": "blessed", "label": "Blessed" }
    ]);
    doc
}

/// [`base_statuses`] with the value at `pointer` replaced or inserted, as
/// with [`set`].
fn set_s(pointer: &str, value: Value) -> String {
    let mut doc = base_statuses();
    let (parent, key) = pointer.rsplit_once('/').expect("pointer has a parent");
    match doc.pointer_mut(parent).expect("parent exists") {
        Value::Object(map) => {
            map.insert(key.to_owned(), value);
        }
        Value::Array(list) => list[key.parse::<usize>().expect("array index")] = value,
        other => panic!("cannot set into {other}"),
    }
    doc.to_string()
}

#[test]
fn a_document_with_statuses_loads() {
    let mut doc = base_statuses();
    doc["actions"][0]["apply_statuses"] = json!(["muted", "blessed"]);
    doc["actions"][1]["clear_statuses"] = json!(["blessed"]);
    doc["actions"][1]["requires"] = json!([{ "status": "muted", "op": "==", "value": 0 }]);
    // An event may only apply or only clear a status.
    doc["events"] = json!([
        { "id": "hush", "label": "Hush", "probability": 0.5, "apply_statuses": ["muted"] },
        { "id": "lift", "label": "Lift", "probability": 0.5, "effects": {},
          "clear_statuses": ["muted"] }
    ]);
    let scenario = Scenario::from_json_str(&doc.to_string())
        .unwrap_or_else(|error| panic!("rejected: {error}"));
    let statuses = scenario.statuses();
    assert_eq!(statuses.len(), 2);
    assert_eq!(statuses[0].id().as_str(), "muted");
    assert_eq!(statuses[0].label(), "Muted");
    assert_eq!(statuses[0].description(), Some("Quiet."));
    assert_eq!(statuses[0].duration(), Some(3));
    assert_eq!(statuses[0].applied_value(), 3);
    assert!(!statuses[0].observable());
    assert_eq!(statuses[0].per_step_effects().len(), 1);
    assert_eq!(statuses[1].duration(), None);
    assert_eq!(statuses[1].applied_value(), 1);
    assert!(statuses[1].observable());
    assert!(statuses[1].per_step_effects().is_empty());
    let muted = scenario.status_index("muted").expect("declared");
    let blessed = scenario.status_index("blessed").expect("declared");
    assert_eq!(scenario.status_index("nope"), None);
    assert_eq!(scenario.actions()[0].apply_statuses(), [muted, blessed]);
    assert_eq!(scenario.actions()[1].clear_statuses(), [blessed]);
    assert_eq!(
        scenario.actions()[1].requires()[0].subject(),
        tabboz_core::Subject::Status(muted)
    );
    let events = scenario.events();
    assert!(events[0].effects().is_empty());
    assert_eq!(events[0].apply_statuses(), [muted]);
    assert_eq!(events[1].clear_statuses(), [muted]);

    // The base document has none of them.
    let scenario = Scenario::from_json_str(&base().to_string())
        .unwrap_or_else(|error| panic!("rejected: {error}"));
    assert!(scenario.statuses().is_empty());
    assert!(
        scenario
            .actions()
            .iter()
            .all(|a| a.apply_statuses().is_empty())
    );
}

/// The presentation-only `headline` flag of a status: `false` by default,
/// a boolean, and only on an observable status.
#[test]
fn status_headline_defaults_to_false_and_needs_an_observable_status() {
    let scenario = Scenario::from_json_str(&base_statuses().to_string())
        .unwrap_or_else(|error| panic!("rejected: {error}"));
    assert!(scenario.statuses().iter().all(|s| !s.headline()));

    let scenario = Scenario::from_json_str(&set_s("/statuses/1/headline", json!(true)))
        .unwrap_or_else(|error| panic!("rejected: {error}"));
    assert!(!scenario.statuses()[0].headline());
    assert!(scenario.statuses()[1].headline());

    // `headline: false` is allowed on a hidden status.
    Scenario::from_json_str(&set_s("/statuses/0/headline", json!(false)))
        .unwrap_or_else(|error| panic!("rejected: {error}"));

    let error = load_error(&set_s("/statuses/0/headline", json!(true))).expect("rejected");
    assert_eq!(error.kind, ScenarioErrorKind::HiddenHeadline);

    check(&[
        (
            "headline not a boolean",
            set_s("/statuses/1/headline", json!(1)),
            "statuses[1].headline: expected a boolean, found integer",
        ),
        (
            "headline on a hidden status",
            set_s("/statuses/0/headline", json!(true)),
            "statuses[0].headline: a headline status must be observable",
        ),
    ]);
}

/// Rules 2 and 3 for statuses, and the shape of their fields.
#[test]
fn statuses_are_declared_and_referenced() {
    let id_message =
        r"(expected snake_case matching ^[a-z][a-z0-9]*(_[a-z0-9]+)*$, at most 64 characters)";
    let invalid_id = format!(r#"statuses[1].id: invalid id "Blessed" {id_message}"#);
    check(&[
        (
            "duplicate status id",
            set_s("/statuses/1/id", json!("muted")),
            r#"statuses[1]: duplicate id "muted" (first declared at statuses[0])"#,
        ),
        (
            "invalid status id",
            set_s("/statuses/1/id", json!("Blessed")),
            &invalid_id,
        ),
        (
            "missing label",
            set_s("/statuses/1", json!({ "id": "blessed" })),
            "statuses[1].label: missing required field",
        ),
        (
            "zero duration",
            set_s("/statuses/0/duration", json!(0)),
            "statuses[0].duration: 0 is outside [1, 9007199254740991]",
        ),
        (
            "observable not a boolean",
            set_s("/statuses/1/observable", json!("yes")),
            "statuses[1].observable: expected a boolean, found string",
        ),
        (
            "status passive on an unknown stat",
            set_s("/statuses/0/per_step_effects", json!({ "gamma": 1 })),
            r#"statuses[0].per_step_effects.gamma: unknown stat "gamma""#,
        ),
        (
            "statuses not an array",
            set_s("/statuses", json!({})),
            "statuses: expected an array, found object",
        ),
        (
            "unknown applied status",
            set_s("/actions/0/apply_statuses", json!(["mute"])),
            r#"actions[0].apply_statuses[0]: unknown status "mute""#,
        ),
        (
            "unknown cleared status",
            set_s("/events/0/clear_statuses", json!(["muted", "cursed"])),
            r#"events[0].clear_statuses[1]: unknown status "cursed""#,
        ),
        (
            "unknown status condition",
            set_s(
                "/termination/victory/0",
                json!({ "status": "cursed", "op": ">", "value": 0 }),
            ),
            r#"termination.victory[0].status: unknown status "cursed""#,
        ),
        (
            "status condition without statuses",
            set(
                "/events/0/conditions/0",
                json!({ "status": "muted", "op": ">", "value": 0 }),
            ),
            r#"events[0].conditions[0].status: unknown status "muted""#,
        ),
        (
            "stat and status",
            set_s(
                "/events/0/conditions/0",
                json!({ "stat": "alpha", "status": "muted", "op": ">", "value": 0 }),
            ),
            r#"events[0].conditions[0]: exactly one of "stat", "item", and "status" is required"#,
        ),
        (
            "apply_statuses not an array",
            set_s("/actions/0/apply_statuses", json!("muted")),
            "actions[0].apply_statuses: expected an array, found string",
        ),
    ]);
}

/// Rules 13, 14 and 21: event content, distinct status lists, and no
/// status both applied and cleared by one source.
#[test]
fn status_lists_and_event_outcomes_are_checked() {
    let event = |fields: Value| {
        let mut doc = base_statuses();
        let mut event = json!({ "id": "hush", "label": "Hush", "probability": 0.5 });
        for (key, value) in fields.as_object().expect("fields") {
            event[key] = value.clone();
        }
        doc["events"] = json!([event]);
        doc.to_string()
    };
    check(&[
        (
            "repeated applied status",
            set_s(
                "/actions/1/apply_statuses",
                json!(["blessed", "muted", "blessed"]),
            ),
            r#"actions[1].apply_statuses[2]: duplicate status "blessed" (first listed at actions[1].apply_statuses[0])"#,
        ),
        (
            "repeated cleared status",
            event(json!({ "clear_statuses": ["muted", "muted"] })),
            r#"events[0].clear_statuses[1]: duplicate status "muted" (first listed at events[0].clear_statuses[0])"#,
        ),
        (
            "applied and cleared by an action",
            {
                let mut doc = base_statuses();
                doc["actions"][0]["apply_statuses"] = json!(["muted", "blessed"]);
                doc["actions"][0]["clear_statuses"] = json!(["blessed"]);
                doc.to_string()
            },
            r#"actions[0].clear_statuses[0]: status "blessed" is also in apply_statuses"#,
        ),
        (
            "applied and cleared by an event",
            event(json!({ "apply_statuses": ["muted"], "clear_statuses": ["blessed", "muted"] })),
            r#"events[0].clear_statuses[1]: status "muted" is also in apply_statuses"#,
        ),
        (
            "event without any outcome",
            event(json!({})),
            "events[0]: no content (expected a non-empty effects, item_effects, apply_statuses, or clear_statuses, or outcomes)",
        ),
        (
            "event with only empty outcomes",
            event(json!({ "effects": {}, "apply_statuses": [], "clear_statuses": [] })),
            "events[0]: no content (expected a non-empty effects, item_effects, apply_statuses, or clear_statuses, or outcomes)",
        ),
    ]);
}

/// Rule 8: an observable status is enough to observe.
#[test]
fn an_observable_status_is_something_to_observe() {
    let mut doc = base_statuses();
    doc["stats"][0]["observable"] = json!(false);
    doc["items"][0]["observable"] = json!(false);
    if let Err(error) = Scenario::from_json_str(&doc.to_string()) {
        panic!("rejected an observable status: {error}");
    }
    doc["statuses"][1]["observable"] = json!(false);
    check(&[(
        "every stat, item, and status hidden",
        doc.to_string(),
        "stats: nothing is observable (no observable stat, item, or status, and no feed)",
    )]);
}

/// The status example messages of docs/scenario-format.md, *Loader
/// validation rules*, reproduced verbatim.
#[test]
fn spec_example_messages_statuses() {
    let filler = |id: &str| json!({ "id": id, "label": "Extra" });
    check(&[
        (
            "duplicate status",
            {
                let mut doc = base_statuses();
                let actions = doc["actions"].as_array_mut().expect("actions");
                actions.extend(["a", "b"].map(filler));
                actions.push(json!({ "id": "post", "label": "Post",
                                     "apply_statuses": ["muted", "muted"] }));
                doc.to_string()
            },
            r#"actions[4].apply_statuses[1]: duplicate status "muted" (first listed at actions[4].apply_statuses[0])"#,
        ),
        (
            "applied and cleared",
            {
                let mut doc = base_statuses();
                let events = doc["events"].as_array_mut().expect("events");
                let spare = |id: &str| {
                    json!({ "id": id, "label": "E", "probability": 0.1,
                                               "effects": { "alpha": 1 } })
                };
                events.push(spare("other"));
                events.push(json!({ "id": "hush", "label": "Hush", "probability": 0.1,
                                    "apply_statuses": ["muted"], "clear_statuses": ["muted"] }));
                doc.to_string()
            },
            r#"events[2].clear_statuses[0]: status "muted" is also in apply_statuses"#,
        ),
        (
            "no content",
            {
                let mut doc = base_statuses();
                let events = doc["events"].as_array_mut().expect("events");
                events.push(json!({ "id": "quiet", "label": "Quiet", "probability": 0.1 }));
                doc.to_string()
            },
            "events[1]: no content (expected a non-empty effects, item_effects, apply_statuses, or clear_statuses, or outcomes)",
        ),
        (
            "hidden headline",
            {
                let mut doc = base_statuses();
                let statuses = doc["statuses"].as_array_mut().expect("statuses");
                statuses.push(json!({ "id": "rank", "label": "Rank", "headline": true,
                                      "observable": false }));
                doc.to_string()
            },
            "statuses[2].headline: a headline status must be observable",
        ),
    ]);
}

/// [`base_statuses`] where `muted` has the given `action_scaling` and
/// `event_scaling` lists.
fn with_scaling(action_scaling: Value, event_scaling: Value) -> String {
    let mut doc = base_statuses();
    doc["statuses"][0]["action_scaling"] = action_scaling;
    doc["statuses"][0]["event_scaling"] = event_scaling;
    doc.to_string()
}

#[test]
fn a_document_with_scaling_loads() {
    let text = with_scaling(
        json!([
            { "tags": ["costly", "quiet"], "stats": ["beta", "alpha"], "percent": 0,
              "applies_to": "negative" },
            { "stats": ["alpha"], "percent": 10000 }
        ]),
        json!([{ "events": ["surprise"], "percent": 250 }]),
    );
    let scenario = Scenario::from_json_str(&text).expect("scaling loads");
    let muted = &scenario.statuses()[0];
    let [first, second] = muted.action_scaling() else {
        panic!("expected two action scaling entries");
    };
    let tags: Vec<&str> = first
        .tags()
        .expect("tags")
        .iter()
        .map(tabboz_core::TagId::as_str)
        .collect();
    assert_eq!(tags, ["costly", "quiet"]);
    let stats: Vec<usize> = first.stats().iter().map(|s| s.get()).collect();
    assert_eq!(stats, [1, 0], "stats keep the order listed");
    assert_eq!(first.percent(), 0);
    assert_eq!(first.applies_to(), AppliesTo::Negative);
    assert_eq!(second.tags(), None, "absent tags match every action");
    assert_eq!(second.percent(), 10000);
    assert_eq!(second.applies_to(), AppliesTo::All);
    let [event] = muted.event_scaling() else {
        panic!("expected one event scaling entry");
    };
    assert_eq!(event.events(), [0]);
    assert_eq!(event.percent(), 250);
    assert!(scenario.statuses()[1].action_scaling().is_empty());
    assert!(scenario.statuses()[1].event_scaling().is_empty());
}

/// Rules 3 and 13 and the schema constraints for action scaling entries.
#[test]
fn action_scaling_entries_are_validated() {
    let entry = |fields: Value| with_scaling(json!([fields]), json!([]));
    let action_fields = "tags, stats, percent, applies_to";
    let unknown_action_field = format!(
        "statuses[0].action_scaling[0].scale: unknown field (expected one of: {action_fields})"
    );
    check(&[
        (
            "unknown stat",
            entry(json!({ "stats": ["alpha", "gamma"], "percent": 50 })),
            r#"statuses[0].action_scaling[0].stats[1]: unknown stat "gamma""#,
        ),
        (
            "repeated stat",
            entry(json!({ "stats": ["alpha", "beta", "alpha"], "percent": 50 })),
            r#"statuses[0].action_scaling[0].stats[2]: duplicate stat "alpha" (first listed at statuses[0].action_scaling[0].stats[0])"#,
        ),
        (
            "empty stats",
            entry(json!({ "stats": [], "percent": 50 })),
            "statuses[0].action_scaling[0].stats: must contain at least one element",
        ),
        (
            "missing stats",
            entry(json!({ "percent": 50 })),
            "statuses[0].action_scaling[0].stats: missing required field",
        ),
        (
            "unknown tag",
            entry(json!({ "tags": ["loud"], "stats": ["alpha"], "percent": 50 })),
            r#"statuses[0].action_scaling[0].tags[0]: unknown tag "loud""#,
        ),
        (
            "repeated tag",
            entry(json!({ "tags": ["quiet", "quiet"], "stats": ["alpha"], "percent": 50 })),
            r#"statuses[0].action_scaling[0].tags[1]: duplicate tag "quiet" (first listed at statuses[0].action_scaling[0].tags[0])"#,
        ),
        (
            "empty tags",
            entry(json!({ "tags": [], "stats": ["alpha"], "percent": 50 })),
            "statuses[0].action_scaling[0].tags: must contain at least one element",
        ),
        (
            "negative percent",
            entry(json!({ "stats": ["alpha"], "percent": -1 })),
            "statuses[0].action_scaling[0].percent: -1 is outside [0, 10000]",
        ),
        (
            "percent above 10000",
            entry(json!({ "stats": ["alpha"], "percent": 10001 })),
            "statuses[0].action_scaling[0].percent: 10001 is outside [0, 10000]",
        ),
        (
            "fractional percent",
            entry(json!({ "stats": ["alpha"], "percent": 50.5 })),
            "statuses[0].action_scaling[0].percent: expected an integer without a fraction or exponent, found 50.5",
        ),
        (
            "missing percent",
            entry(json!({ "stats": ["alpha"] })),
            "statuses[0].action_scaling[0].percent: missing required field",
        ),
        (
            "unknown applies_to",
            entry(json!({ "stats": ["alpha"], "percent": 50, "applies_to": "both" })),
            r#"statuses[0].action_scaling[0].applies_to: unknown value "both" (expected one of: "positive", "negative", "all")"#,
        ),
        (
            "unknown action scaling field",
            entry(json!({ "stats": ["alpha"], "percent": 50, "scale": 1 })),
            &unknown_action_field,
        ),
        (
            "action scaling not an array",
            with_scaling(json!({}), json!([])),
            "statuses[0].action_scaling: expected an array, found object",
        ),
    ]);
}

/// Rules 3 and 13 and the schema constraints for event scaling entries.
#[test]
fn event_scaling_entries_are_validated() {
    let event_entry = |fields: Value| with_scaling(json!([]), json!([fields]));
    check(&[
        (
            "unknown event",
            event_entry(json!({ "events": ["storm"], "percent": 50 })),
            r#"statuses[0].event_scaling[0].events[0]: unknown event "storm""#,
        ),
        (
            "repeated event",
            event_entry(json!({ "events": ["surprise", "surprise"], "percent": 50 })),
            r#"statuses[0].event_scaling[0].events[1]: duplicate event "surprise" (first listed at statuses[0].event_scaling[0].events[0])"#,
        ),
        (
            "unknown event listed twice",
            event_entry(json!({ "events": ["storm", "storm"], "percent": 50 })),
            r#"statuses[0].event_scaling[0].events[0]: unknown event "storm""#,
        ),
        (
            "unknown event before a repeated one",
            event_entry(json!({ "events": ["surprise", "storm", "surprise"], "percent": 50 })),
            r#"statuses[0].event_scaling[0].events[1]: unknown event "storm""#,
        ),
        (
            "empty events",
            event_entry(json!({ "events": [], "percent": 50 })),
            "statuses[0].event_scaling[0].events: must contain at least one element",
        ),
        (
            "event percent above 10000",
            event_entry(json!({ "events": ["surprise"], "percent": 20000 })),
            "statuses[0].event_scaling[0].percent: 20000 is outside [0, 10000]",
        ),
        (
            "unknown event scaling field",
            event_entry(json!({ "events": ["surprise"], "percent": 50, "stats": [] })),
            "statuses[0].event_scaling[0].stats: unknown field (expected one of: events, percent)",
        ),
        (
            "invalid event id",
            event_entry(json!({ "events": ["Surprise"], "percent": 50 })),
            r#"statuses[0].event_scaling[0].events[0]: invalid id "Surprise" (expected snake_case matching ^[a-z][a-z0-9]*(_[a-z0-9]+)*$, at most 64 characters)"#,
        ),
    ]);
}

/// The event scaling example message of docs/scenario-format.md, *Loader
/// validation rules*, reproduced verbatim.
#[test]
fn spec_example_message_event_scaling() {
    check(&[(
        "unknown event",
        with_scaling(
            json!([]),
            json!([{ "events": ["surprise", "storm"], "percent": 50 }]),
        ),
        r#"statuses[0].event_scaling[0].events[1]: unknown event "storm""#,
    )]);
}

/// The base document with a one-card feed, its free reaction (`actions[2]`),
/// and the `extra` fields added to that reaction.
fn with_reaction(extra: &[(&str, Value)]) -> String {
    let mut doc = base();
    doc["feed"] = json!({ "size": 1 });
    doc["cards"] = json!([{ "id": "post", "label": "Post", "weight": 1 }]);
    let mut reaction = json!({ "id": "like", "label": "Like", "card": "post" });
    for (key, value) in extra {
        reaction[*key] = value.clone();
    }
    doc["actions"]
        .as_array_mut()
        .expect("actions is an array")
        .push(reaction);
    doc.to_string()
}

/// The presentation-only `answers` of an action: absent by default, a
/// declared event resolved to its index, and never together with `card`
/// (rule 28).
#[test]
fn action_answers_names_a_declared_event_and_excludes_card() {
    let scenario = Scenario::from_json_str(&base().to_string())
        .unwrap_or_else(|error| panic!("rejected: {error}"));
    assert!(scenario.actions().iter().all(|a| a.answers().is_none()));

    let scenario = Scenario::from_json_str(&set("/actions/0/answers", json!("surprise")))
        .unwrap_or_else(|error| panic!("rejected: {error}"));
    assert_eq!(scenario.actions()[0].answers(), Some(0));
    assert_eq!(scenario.actions()[1].answers(), None);

    let error = load_error(&with_reaction(&[("answers", json!("surprise"))])).expect("rejected");
    assert_eq!(error.kind, ScenarioErrorKind::AnswersAndCard);

    check(&[
        (
            "unknown event",
            set("/actions/1/answers", json!("storm")),
            "actions[1].answers: unknown event \"storm\"",
        ),
        (
            "answers not a string",
            set("/actions/0/answers", json!(3)),
            "actions[0].answers: expected a string, found integer",
        ),
        (
            "answers not an id",
            set("/actions/0/answers", json!("Bad Id")),
            "actions[0].answers: invalid id \"Bad Id\" (expected snake_case matching ^[a-z][a-z0-9]*(_[a-z0-9]+)*$, at most 64 characters)",
        ),
        (
            "answers and card",
            with_reaction(&[("answers", json!("surprise"))]),
            "actions[2]: an action answers an event or reacts to a card, not both",
        ),
        (
            "answers and card, unknown event",
            with_reaction(&[("answers", json!("storm"))]),
            "actions[2]: an action answers an event or reacts to a card, not both",
        ),
    ]);
}
