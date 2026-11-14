//! Loader validation of format version 3 (docs/scenario-format.md, *Loader
//! validation rules* 9 and 18 to 22): the v3 fields this engine implements
//! (`item_effects`, `once`, `cooldown`), the strictness of versions 1 and 2,
//! and the v3 fields not implemented yet (outcomes and decks), which are
//! rejected rather than ignored.
//!
//! Fixtures are built by editing a small valid base document, so each case
//! breaks exactly one constraint.

use serde_json::{Value, json};
use tabboz_core::{Scenario, ScenarioErrorKind};

fn base() -> Value {
    json!({
        "schema_version": "3",
        "id": "fixture",
        "name": "Fixture",
        "locale": "en",
        "max_steps": 10,
        "stats": [
            { "id": "alpha", "label": "Alpha", "min": 0, "max": 10, "initial": 5 }
        ],
        "items": [
            { "id": "gadget", "label": "Gadget", "max_owned": 2 },
            { "id": "token", "label": "Token" }
        ],
        "actions": [
            { "id": "wait", "label": "Wait", "item_effects": { "token": 1 } },
            {
                "id": "sell_gadget",
                "label": "Sell",
                "requires": [ { "item": "gadget", "op": ">=", "value": 1 } ],
                "effects": { "alpha": 2 },
                "item_effects": { "gadget": -1 }
            }
        ],
        "events": [
            {
                "id": "lucky",
                "label": "Lucky",
                "probability": 0.5,
                "once": true,
                "effects": { "alpha": 1 }
            },
            {
                "id": "tow",
                "label": "Tow",
                "probability": 0.25,
                "cooldown": 3,
                "item_effects": { "gadget": -1 }
            }
        ]
    })
}

fn edited(edit: impl FnOnce(&mut Value)) -> String {
    let mut doc = base();
    edit(&mut doc);
    doc.to_string()
}

fn set(pointer: &str, value: Value) -> String {
    edited(|doc| {
        let (parent, key) = pointer.rsplit_once('/').expect("pointer has a parent");
        doc.pointer_mut(parent)
            .and_then(Value::as_object_mut)
            .expect("parent is an object")
            .insert(key.to_owned(), value);
    })
}

fn remove(pointer: &str) -> String {
    edited(|doc| {
        let (parent, key) = pointer.rsplit_once('/').expect("pointer has a parent");
        doc.pointer_mut(parent)
            .and_then(Value::as_object_mut)
            .expect("parent is an object")
            .remove(key)
            .expect("member exists");
    })
}

/// Checks every case and reports all mismatches at once.
fn check(cases: &[(&str, String, &str)]) {
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|(name, text, expected)| {
            let actual = match Scenario::from_json_str(text) {
                Ok(_) => "loaded successfully".to_owned(),
                Err(error) => error.to_string(),
            };
            (actual != *expected)
                .then(|| format!("{name}:\n  expected: {expected}\n    actual: {actual}"))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn version_3_with_item_effects_and_memory_loads() {
    let scenario = Scenario::from_json_str(&base().to_string()).expect("valid v3 fixture");
    let gadget = scenario.item_index("gadget").expect("declared");
    let token = scenario.item_index("token").expect("declared");
    assert_eq!(scenario.actions()[0].item_effects(), &[(token, 1)]);
    assert_eq!(scenario.actions()[1].item_effects(), &[(gadget, -1)]);
    let [lucky, tow] = scenario.events() else {
        panic!("two events");
    };
    assert!(lucky.once());
    assert_eq!(lucky.cooldown(), None);
    assert!(lucky.effects().len() == 1 && lucky.item_effects().is_empty());
    assert!(!tow.once());
    assert_eq!(tow.cooldown(), Some(3));
    assert!(tow.effects().is_empty());
    assert_eq!(tow.item_effects(), &[(gadget, -1)]);
}

#[test]
fn item_effects_are_sorted_by_item() {
    let text = set(
        "/actions/0/item_effects",
        json!({ "token": 1, "gadget": 2 }),
    );
    let scenario = Scenario::from_json_str(&text).expect("valid");
    let gadget = scenario.item_index("gadget").expect("declared");
    let token = scenario.item_index("token").expect("declared");
    assert_eq!(
        scenario.actions()[0].item_effects(),
        &[(gadget, 2), (token, 1)]
    );
}

#[test]
fn once_false_is_no_memory() {
    let text = set("/events/0/once", json!(false));
    let scenario = Scenario::from_json_str(&text).expect("valid");
    assert!(!scenario.events()[0].once());
    assert_eq!(scenario.events()[0].cooldown(), None);
}

/// A document of version 1 or 2 relabeled `"3"` is a valid version 3
/// document (*Overview and versioning*).
#[test]
fn earlier_documents_relabeled_load() {
    for text in [
        include_str!("../../../schemas/examples/full.json"),
        include_str!("../../../schemas/examples/v2/full.json"),
        include_str!("../../../tests/golden/scenarios/golden_statuses.json"),
        include_str!("../../../tests/golden/scenarios/golden_feed.json"),
    ] {
        let mut doc: Value = serde_json::from_str(text).expect("JSON");
        doc["schema_version"] = json!("3");
        Scenario::from_json_str(&doc.to_string()).expect("relabeled document loads");
    }
}

#[test]
fn earlier_versions_reject_version_3_fields() {
    let as_version = |version: &str, edit: fn(&mut Value)| {
        edited(|doc| {
            doc["schema_version"] = json!(version);
            // Strip the v3 content of the base so only `edit` adds some.
            for action in doc["actions"].as_array_mut().expect("array") {
                action
                    .as_object_mut()
                    .expect("object")
                    .remove("item_effects");
            }
            for event in doc["events"].as_array_mut().expect("array") {
                let event = event.as_object_mut().expect("object");
                event.remove("once");
                event.remove("cooldown");
                event.remove("item_effects");
                event.insert("effects".into(), json!({ "alpha": 1 }));
            }
            edit(doc);
        })
    };
    let requires = |field: &str| format!(r#"{field}: requires schema_version "3""#);
    check(&[
        ("v2 base", as_version("2", |_| {}), "loaded successfully"),
        ("v1 base", as_version("1", |_| {}), "loaded successfully"),
        (
            "v2 decks",
            as_version("2", |d| d["decks"] = json!([])),
            &requires("decks"),
        ),
        (
            "v2 action item_effects",
            as_version("2", |d| {
                d["actions"][0]["item_effects"] = json!({ "token": 1 })
            }),
            &requires("actions[0].item_effects"),
        ),
        (
            "v2 action outcomes",
            as_version("2", |d| d["actions"][0]["outcomes"] = json!([])),
            &requires("actions[0].outcomes"),
        ),
        (
            "v2 event once",
            as_version("2", |d| d["events"][1]["once"] = json!(true)),
            &requires("events[1].once"),
        ),
        (
            "v2 event cooldown",
            as_version("2", |d| d["events"][1]["cooldown"] = json!(2)),
            &requires("events[1].cooldown"),
        ),
        (
            "v2 event item_effects",
            as_version("2", |d| {
                d["events"][0]["item_effects"] = json!({ "token": 1 })
            }),
            &requires("events[0].item_effects"),
        ),
        (
            "v2 event deck",
            as_version("2", |d| d["events"][0]["deck"] = json!("street")),
            &requires("events[0].deck"),
        ),
        (
            "v2 event weight",
            as_version("2", |d| d["events"][0]["weight"] = json!(1)),
            &requires("events[0].weight"),
        ),
        (
            "v2 event weight_modifiers",
            as_version("2", |d| d["events"][0]["weight_modifiers"] = json!([])),
            &requires("events[0].weight_modifiers"),
        ),
        (
            "v2 event outcomes",
            as_version("2", |d| d["events"][0]["outcomes"] = json!([])),
            &requires("events[0].outcomes"),
        ),
        (
            "v1 event once",
            as_version("1", |d| d["events"][1]["once"] = json!(true)),
            &requires("events[1].once"),
        ),
        (
            "v1 decks",
            as_version("1", |d| d["decks"] = json!([])),
            &requires("decks"),
        ),
    ]);
}

#[test]
fn item_effects_are_declared_and_non_zero() {
    check(&[
        (
            "unknown item",
            set("/actions/1/item_effects", json!({ "boat": 1 })),
            r#"actions[1].item_effects.boat: unknown item "boat""#,
        ),
        (
            "zero delta",
            set("/actions/1/item_effects", json!({ "gadget": 0 })),
            "actions[1].item_effects.gadget: the delta must not be 0",
        ),
        (
            // `json!` sorts keys, so the file order is written as text.
            "entries in file order",
            set("/events/1/item_effects", json!({ "gadget": 7 }))
                .replace(r#"{"gadget":7}"#, r#"{"token":0,"boat":1}"#),
            "events[1].item_effects.token: the delta must not be 0",
        ),
        (
            "not an object",
            set("/actions/0/item_effects", json!([])),
            "actions[0].item_effects: expected an object, found array",
        ),
        (
            "not an integer",
            set("/actions/0/item_effects", json!({ "token": 1.5 })),
            "actions[0].item_effects.token: expected an integer without a fraction or \
             exponent, found 1.5",
        ),
        (
            "invalid key",
            set("/actions/0/item_effects", json!({ "Token": 1 })),
            "actions[0].item_effects.Token: invalid id \"Token\" (expected snake_case \
             matching ^[a-z][a-z0-9]*(_[a-z0-9]+)*$, at most 64 characters)",
        ),
        (
            "empty object is no content",
            set("/events/1/item_effects", json!({})),
            "events[1]: no content (expected a non-empty effects, item_effects, \
             apply_statuses, or clear_statuses, or outcomes)",
        ),
    ]);
}

#[test]
fn event_memory_is_checked() {
    check(&[
        (
            "once and cooldown",
            set("/events/0/cooldown", json!(2)),
            r#"events[0].cooldown: not allowed with "once""#,
        ),
        (
            "once false and cooldown",
            edited(|d| {
                d["events"][0]["once"] = json!(false);
                d["events"][0]["cooldown"] = json!(2);
            }),
            r#"events[0].cooldown: not allowed with "once""#,
        ),
        (
            "cooldown 0",
            set("/events/1/cooldown", json!(0)),
            "events[1].cooldown: 0 is outside [1, 9007199254740991]",
        ),
        (
            "once not a boolean",
            set("/events/0/once", json!(1)),
            "events[0].once: expected a boolean, found integer",
        ),
    ]);
}

#[test]
fn version_3_events_need_a_source_and_content() {
    check(&[
        (
            "no probability",
            remove("/events/0/probability"),
            r#"events[0]: exactly one of "probability" and "deck" is required"#,
        ),
        (
            "no content",
            remove("/events/0/effects"),
            "events[0]: no content (expected a non-empty effects, item_effects, \
             apply_statuses, or clear_statuses, or outcomes)",
        ),
        (
            "empty effects only",
            set("/events/0/effects", json!({})),
            "events[0]: no content (expected a non-empty effects, item_effects, \
             apply_statuses, or clear_statuses, or outcomes)",
        ),
    ]);
}

/// Outcomes and decks are part of version 3 but not implemented yet
/// (#116, #117): the loader rejects them instead of ignoring them.
#[test]
fn unimplemented_version_3_fields_are_rejected() {
    let unsupported = |field: &str| format!("{field}: not supported yet by this engine");
    check(&[
        ("decks", set("/decks", json!([])), &unsupported("decks")),
        (
            "action outcomes",
            set("/actions/0/outcomes", json!([])),
            &unsupported("actions[0].outcomes"),
        ),
        (
            "event outcomes",
            set("/events/0/outcomes", json!([])),
            &unsupported("events[0].outcomes"),
        ),
        (
            "event deck",
            set("/events/0/deck", json!("street")),
            &unsupported("events[0].deck"),
        ),
        (
            "event weight",
            set("/events/0/weight", json!(1)),
            &unsupported("events[0].weight"),
        ),
        (
            "event weight_modifiers",
            set("/events/0/weight_modifiers", json!([])),
            &unsupported("events[0].weight_modifiers"),
        ),
    ]);
}

#[test]
fn version_3_error_kinds_are_exposed() {
    let kind = |text: &str| Scenario::from_json_str(text).expect_err("rejected").kind;
    assert_eq!(
        kind(&set("/actions/0/item_effects", json!({ "token": 0 }))),
        ScenarioErrorKind::ZeroItemDelta
    );
    assert_eq!(
        kind(&set("/events/0/cooldown", json!(1))),
        ScenarioErrorKind::NotAllowedWith { other: "once" }
    );
    assert_eq!(
        kind(&remove("/events/0/effects")),
        ScenarioErrorKind::NoEventContent
    );
    assert_eq!(
        kind(&remove("/events/0/probability")),
        ScenarioErrorKind::EventSource
    );
    assert_eq!(
        kind(&set("/decks", json!([]))),
        ScenarioErrorKind::Unsupported
    );
}
