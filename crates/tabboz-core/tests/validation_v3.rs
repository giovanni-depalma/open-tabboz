//! Loader validation of format version 3 (docs/scenario-format.md, *Loader
//! validation rules* 9 and 18 to 25): `item_effects`, `once`, `cooldown`,
//! `outcomes` on actions and events, decks and deck events, and the
//! strictness of versions 1 and 2. The step does not deal decks yet (#130),
//! so a fully valid scenario with a non-empty `decks` is rejected after
//! validation rather than stepped without its deck draws.
//!
//! Fixtures are built by editing a small valid base document, so each case
//! breaks exactly one constraint.

use serde_json::{Value, json};
use tabboz_core::{Scenario, ScenarioErrorKind, Threshold};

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

/// The base document as `version`, without its version 3 content, with
/// `value` inserted at `pointer` when one is given.
fn as_version(version: &str, change: Option<(&str, Value)>) -> String {
    edited(|doc| {
        doc["schema_version"] = json!(version);
        for action in doc["actions"].as_array_mut().expect("array") {
            let action = action.as_object_mut().expect("object");
            action.remove("item_effects");
        }
        for event in doc["events"].as_array_mut().expect("array") {
            let event = event.as_object_mut().expect("object");
            event.remove("once");
            event.remove("cooldown");
            event.remove("item_effects");
            event.insert("effects".into(), json!({ "alpha": 1 }));
        }
        if let Some((pointer, value)) = change {
            let (parent, key) = pointer.rsplit_once('/').expect("pointer has a parent");
            let parent = doc.pointer_mut(parent).and_then(Value::as_object_mut);
            parent
                .expect("parent is an object")
                .insert(key.to_owned(), value);
        }
    })
}

#[test]
fn earlier_versions_reject_version_3_fields() {
    let cases = [
        ("2", "/decks", json!([]), "decks"),
        (
            "2",
            "/actions/0/item_effects",
            json!({ "token": 1 }),
            "actions[0].item_effects",
        ),
        ("2", "/actions/0/outcomes", json!([]), "actions[0].outcomes"),
        ("2", "/events/1/once", json!(true), "events[1].once"),
        ("2", "/events/1/cooldown", json!(2), "events[1].cooldown"),
        (
            "2",
            "/events/0/item_effects",
            json!({ "token": 1 }),
            "events[0].item_effects",
        ),
        ("2", "/events/0/deck", json!("street"), "events[0].deck"),
        ("2", "/events/0/weight", json!(1), "events[0].weight"),
        (
            "2",
            "/events/0/weight_modifiers",
            json!([]),
            "events[0].weight_modifiers",
        ),
        ("2", "/events/0/outcomes", json!([]), "events[0].outcomes"),
        ("1", "/events/1/once", json!(true), "events[1].once"),
        ("1", "/decks", json!([]), "decks"),
    ];
    let mut owned: Vec<(String, String, String)> = vec![
        (
            "v2 base".into(),
            as_version("2", None),
            "loaded successfully".into(),
        ),
        (
            "v1 base".into(),
            as_version("1", None),
            "loaded successfully".into(),
        ),
    ];
    owned.extend(cases.into_iter().map(|(version, pointer, value, path)| {
        (
            format!("v{version} {pointer}"),
            as_version(version, Some((pointer, value))),
            format!(r#"{path}: requires schema_version "3""#),
        )
    }));
    let cases: Vec<(&str, String, &str)> = owned
        .iter()
        .map(|(name, text, expected)| (name.as_str(), text.clone(), expected.as_str()))
        .collect();
    check(&cases);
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
}

/// Two valid outcomes, the second with every optional field but statuses.
fn two_outcomes() -> Value {
    json!([
        { "weight": 3 },
        {
            "weight": 1,
            "weight_modifiers": [
                { "conditions": [ { "stat": "alpha", "op": ">", "value": 4 } ], "add": 2 }
            ],
            "text": "Lucky twice",
            "effects": { "alpha": 2 },
            "item_effects": { "token": 1 }
        }
    ])
}

/// The base document with statuses, so outcomes can apply and clear them.
fn with_statuses(outcomes: Value) -> String {
    edited(|d| {
        d["statuses"] = json!([
            { "id": "calm", "label": "Calm" },
            { "id": "dazed", "label": "Dazed", "duration": 2 }
        ]);
        d["events"][0]["outcomes"] = outcomes;
    })
}

#[test]
fn event_outcomes_load_with_every_field() {
    let text = with_statuses(json!([
        { "weight": 3 },
        {
            "weight": 65535,
            "weight_modifiers": [
                { "conditions": [ { "stat": "alpha", "op": ">", "value": 4 } ], "add": -2 }
            ],
            "text": "Lucky twice",
            "effects": { "alpha": 2 },
            "item_effects": { "token": 1 },
            "apply_statuses": ["dazed"],
            "clear_statuses": ["calm"]
        }
    ]));
    let scenario = Scenario::from_json_str(&text).expect("valid");
    let token = scenario.item_index("token").expect("declared");
    let alpha = scenario.stat_index("alpha").expect("declared");
    let calm = scenario.status_index("calm").expect("declared");
    let dazed = scenario.status_index("dazed").expect("declared");
    let [empty, full] = scenario.events()[0].outcomes() else {
        panic!("two outcomes");
    };
    assert_eq!(empty.weight(), 3);
    assert!(empty.weight_modifiers().is_empty());
    assert_eq!(empty.text(), None);
    assert!(empty.effects().is_empty() && empty.item_effects().is_empty());
    assert!(empty.apply_statuses().is_empty() && empty.clear_statuses().is_empty());
    assert_eq!(full.weight(), 65535);
    assert_eq!(full.weight_modifiers().len(), 1);
    assert_eq!(full.weight_modifiers()[0].add(), -2);
    assert_eq!(full.text(), Some("Lucky twice"));
    assert_eq!(full.effects().get(alpha), Some(&2));
    assert_eq!(full.item_effects(), &[(token, 1)]);
    assert_eq!(full.apply_statuses(), &[dazed]);
    assert_eq!(full.clear_statuses(), &[calm]);
    assert!(scenario.events()[1].outcomes().is_empty());
}

#[test]
fn action_outcomes_load_with_every_field() {
    let text = edited(|d| {
        d["statuses"] = json!([
            { "id": "calm", "label": "Calm" },
            { "id": "dazed", "label": "Dazed", "duration": 2 }
        ]);
        let mut outcomes = two_outcomes();
        outcomes[1]["apply_statuses"] = json!(["dazed"]);
        outcomes[1]["clear_statuses"] = json!(["calm"]);
        d["actions"][1]["outcomes"] = outcomes;
    });
    let scenario = Scenario::from_json_str(&text).expect("valid");
    assert!(scenario.declares_outcomes());
    assert!(scenario.actions()[0].outcomes().is_empty());
    let [empty, full] = scenario.actions()[1].outcomes() else {
        panic!("two outcomes");
    };
    assert_eq!(empty.weight(), 3);
    assert_eq!(full.weight(), 1);
    assert_eq!(full.text(), Some("Lucky twice"));
    assert_eq!(full.weight_modifiers().len(), 1);
    let token = scenario.item_index("token").expect("declared");
    assert_eq!(full.item_effects(), &[(token, 1)]);
    let calm = scenario.status_index("calm").expect("declared");
    let dazed = scenario.status_index("dazed").expect("declared");
    assert_eq!(full.apply_statuses(), &[dazed]);
    assert_eq!(full.clear_statuses(), &[calm]);
}

#[test]
fn declares_outcomes_covers_actions_and_events() {
    let declares = |text: &str| {
        Scenario::from_json_str(text)
            .expect("valid")
            .declares_outcomes()
    };
    assert!(!declares(&base().to_string()));
    assert!(declares(&set("/actions/0/outcomes", two_outcomes())));
    assert!(declares(&set("/events/0/outcomes", two_outcomes())));
}

#[test]
fn action_outcomes_are_checked_like_event_outcomes() {
    let with = |index: usize, key: &str, value: Value| {
        edited(|d| {
            d["actions"][0]["outcomes"] = two_outcomes();
            d["actions"][0]["outcomes"][index][key] = value;
        })
    };
    check(&[
        (
            "one outcome",
            set("/actions/0/outcomes", json!([{ "weight": 1 }])),
            "actions[0].outcomes: 1 outcome (expected 2 to 256)",
        ),
        (
            "257 outcomes",
            set(
                "/actions/0/outcomes",
                Value::Array(vec![json!({ "weight": 1 }); 257]),
            ),
            "actions[0].outcomes: 257 outcomes (expected 2 to 256)",
        ),
        (
            "weight 0",
            with(1, "weight", json!(0)),
            "actions[0].outcomes[1].weight: 0 is outside [1, 65535]",
        ),
        (
            "modifier without conditions",
            with(
                0,
                "weight_modifiers",
                json!([ { "conditions": [], "add": 1 } ]),
            ),
            "actions[0].outcomes[0].weight_modifiers[0].conditions: must contain at least \
             one element",
        ),
        (
            "unknown stat",
            with(1, "effects", json!({ "beta": 1 })),
            "actions[0].outcomes[1].effects.beta: unknown stat \"beta\"",
        ),
        (
            "unknown item",
            with(1, "item_effects", json!({ "widget": 1 })),
            "actions[0].outcomes[1].item_effects.widget: unknown item \"widget\"",
        ),
        (
            "applied and cleared",
            edited(|d| {
                d["statuses"] = json!([{ "id": "calm", "label": "Calm" }]);
                d["actions"][0]["outcomes"] = json!([
                    { "weight": 1 },
                    { "weight": 1, "apply_statuses": ["calm"], "clear_statuses": ["calm"] }
                ]);
            }),
            "actions[0].outcomes[1].clear_statuses[0]: status \"calm\" is also in \
             apply_statuses",
        ),
    ]);
}

#[test]
fn an_event_with_only_outcomes_has_content() {
    let text = edited(|d| {
        let event = d["events"][0].as_object_mut().expect("object");
        event.remove("effects");
        event.insert("outcomes".into(), two_outcomes());
    });
    let scenario = Scenario::from_json_str(&text).expect("outcomes are content (rule 21)");
    assert!(scenario.events()[0].effects().is_empty());
    assert_eq!(scenario.events()[0].outcomes().len(), 2);
}

/// Builds the base document with two valid outcomes on `events[0]`, then
/// sets `key` of outcome `index` to `value`.
fn outcome_with(index: usize, key: &str, value: Value) -> String {
    edited(|d| {
        d["events"][0]["outcomes"] = two_outcomes();
        d["events"][0]["outcomes"][index][key] = value;
    })
}

#[test]
fn outcome_lists_and_weights_are_checked() {
    let outcomes = |count: usize| {
        set(
            "/events/0/outcomes",
            Value::Array(vec![json!({ "weight": 1 }); count]),
        )
    };
    let with = outcome_with;
    check(&[
        ("256 outcomes", outcomes(256), "loaded successfully"),
        (
            "no outcome",
            outcomes(0),
            "events[0].outcomes: 0 outcomes (expected 2 to 256)",
        ),
        (
            "one outcome",
            outcomes(1),
            "events[0].outcomes: 1 outcome (expected 2 to 256)",
        ),
        (
            "257 outcomes",
            outcomes(257),
            "events[0].outcomes: 257 outcomes (expected 2 to 256)",
        ),
        (
            "not an array",
            set("/events/0/outcomes", json!({})),
            "events[0].outcomes: expected an array, found object",
        ),
        (
            "weight 0",
            with(1, "weight", json!(0)),
            "events[0].outcomes[1].weight: 0 is outside [1, 65535]",
        ),
        (
            "weight 65536",
            with(0, "weight", json!(65536)),
            "events[0].outcomes[0].weight: 65536 is outside [1, 65535]",
        ),
        (
            "no weight",
            edited(|d| {
                d["events"][0]["outcomes"] = json!([{ "weight": 1 }, { "text": "Hi" }]);
            }),
            "events[0].outcomes[1].weight: missing required field",
        ),
        (
            "modifier without conditions",
            with(
                1,
                "weight_modifiers",
                json!([ { "conditions": [], "add": 1 } ]),
            ),
            "events[0].outcomes[1].weight_modifiers[0].conditions: must contain at least \
             one element",
        ),
    ]);
}

#[test]
fn outcome_content_is_checked() {
    let with = outcome_with;
    check(&[
        (
            "unknown stat",
            with(1, "effects", json!({ "beta": 1 })),
            "events[0].outcomes[1].effects.beta: unknown stat \"beta\"",
        ),
        (
            "unknown item",
            with(1, "item_effects", json!({ "widget": 1 })),
            "events[0].outcomes[1].item_effects.widget: unknown item \"widget\"",
        ),
        (
            "zero item delta",
            with(1, "item_effects", json!({ "token": 0 })),
            "events[0].outcomes[1].item_effects.token: the delta must not be 0",
        ),
        (
            "empty text",
            with(0, "text", json!("")),
            "events[0].outcomes[0].text: must not be empty",
        ),
        (
            "applied and cleared",
            with_statuses(json!([
                { "weight": 1 },
                { "weight": 1, "apply_statuses": ["calm"], "clear_statuses": ["dazed", "calm"] }
            ])),
            "events[0].outcomes[1].clear_statuses[1]: status \"calm\" is also in \
             apply_statuses",
        ),
        (
            "unknown status",
            with_statuses(json!([{ "weight": 1 }, { "weight": 1, "apply_statuses": ["sad"] }])),
            "events[0].outcomes[1].apply_statuses[0]: unknown status \"sad\"",
        ),
        (
            "unknown field",
            with(0, "id", json!("first")),
            "events[0].outcomes[0].id: unknown field (expected one of: weight, \
             weight_modifiers, text, effects, item_effects, apply_statuses, clear_statuses)",
        ),
        (
            "requires version 3",
            edited(|d| {
                d["schema_version"] = json!("2");
                d["actions"][0]
                    .as_object_mut()
                    .expect("object")
                    .remove("item_effects");
                d["actions"][1]
                    .as_object_mut()
                    .expect("object")
                    .remove("item_effects");
                d["events"] = json!([{
                    "id": "lucky",
                    "label": "Lucky",
                    "probability": 0.5,
                    "effects": { "alpha": 1 },
                    "outcomes": two_outcomes()
                }]);
            }),
            "events[0].outcomes: requires schema_version \"3\"",
        ),
    ]);
}

#[test]
fn outcome_count_error_kind_is_exposed() {
    let text = set("/events/0/outcomes", json!([{ "weight": 1 }]));
    assert_eq!(
        Scenario::from_json_str(&text).expect_err("rejected").kind,
        ScenarioErrorKind::OutcomeCount { count: 1 }
    );
}

/// The message of the interim gate: decks are validated in full, but the
/// step does not deal them yet (#130).
const DECKS_NOT_DEALT: &str = "decks: not supported yet by this engine";

/// A valid version 3 document with two decks: `street` (members 2 and 3)
/// and `wardens` (members 4 and 5), next to the independent events of the
/// base document, and a status that scales an independent event.
fn deck_base() -> Value {
    let mut doc = base();
    doc["statuses"] = json!([
        {
            "id": "rainy",
            "label": "Rainy",
            "event_scaling": [ { "events": [ "lucky" ], "percent": 150 } ]
        }
    ]);
    doc["decks"] = json!([
        {
            "id": "street",
            "probability": 0.3,
            "conditions": [ { "stat": "alpha", "op": ">=", "value": 0 } ]
        },
        { "id": "wardens", "probability": 1 }
    ]);
    let events = doc["events"].as_array_mut().expect("array");
    events.extend([
        json!({
            "id": "pickpocket",
            "label": "Pickpocket",
            "deck": "street",
            "weight": 3,
            "weight_modifiers": [
                { "conditions": [ { "status": "rainy", "op": "==", "value": 0 } ], "add": 2 }
            ],
            "effects": { "alpha": -1 }
        }),
        json!({
            "id": "tow_truck",
            "label": "Tow truck",
            "deck": "street",
            "weight": 1,
            "cooldown": 2,
            "item_effects": { "gadget": -1 }
        }),
        json!({
            "id": "fine",
            "label": "Fine",
            "deck": "wardens",
            "weight": 2,
            "effects": { "alpha": -2 }
        }),
        json!({
            "id": "parking_ticket",
            "label": "Parking ticket",
            "deck": "wardens",
            "weight": 65535,
            "once": true,
            "effects": { "alpha": -1 },
            "outcomes": [ { "weight": 1 }, { "weight": 2, "effects": { "alpha": -1 } } ]
        }),
    ]);
    doc
}

fn deck_edited(edit: impl FnOnce(&mut Value)) -> String {
    let mut doc = deck_base();
    edit(&mut doc);
    doc.to_string()
}

fn deck_set(pointer: &str, value: Value) -> String {
    deck_edited(|doc| {
        let (parent, key) = pointer.rsplit_once('/').expect("pointer has a parent");
        doc.pointer_mut(parent)
            .and_then(Value::as_object_mut)
            .expect("parent is an object")
            .insert(key.to_owned(), value);
    })
}

fn deck_remove(pointer: &str) -> String {
    deck_edited(|doc| {
        let (parent, key) = pointer.rsplit_once('/').expect("pointer has a parent");
        doc.pointer_mut(parent)
            .and_then(Value::as_object_mut)
            .expect("parent is an object")
            .remove(key)
            .expect("member exists");
    })
}

/// A valid document with decks passes every loader rule and is then
/// stopped by the interim gate; an empty `decks` list loads.
#[test]
fn valid_decks_reach_the_interim_gate() {
    check(&[
        ("deck base", deck_base().to_string(), DECKS_NOT_DEALT),
        (
            "empty decks",
            set("/decks", json!([])),
            "loaded successfully",
        ),
        (
            "deck without conditions",
            deck_remove("/decks/0/conditions"),
            DECKS_NOT_DEALT,
        ),
    ]);
    let scenario = Scenario::from_json_str(&set("/decks", json!([]))).expect("empty decks load");
    assert!(scenario.decks().is_empty());
    assert_eq!(scenario.deck_index("street"), None);
    let lucky = &scenario.events()[0];
    assert_eq!(
        lucky.probability().map(f64::to_bits),
        Some(0.5_f64.to_bits())
    );
    assert_eq!(lucky.threshold().map(Threshold::get), Some(2_147_483_648));
    assert_eq!(lucky.deck(), None);
    assert_eq!(lucky.weight(), None);
    assert!(lucky.weight_modifiers().is_empty());
}

/// The interim gate comes after the whole validation, rules 6 to 8
/// included, so every loader error is still reported first.
#[test]
fn interim_gate_runs_after_full_validation() {
    check(&[
        (
            "instant failure",
            deck_set(
                "/termination",
                json!({ "failure": [ { "stat": "alpha", "op": "==", "value": 5 } ] }),
            ),
            "termination.failure[0]: already true in the initial state",
        ),
        (
            "bad reward",
            deck_set("/reward", json!({ "stat_weights": { "beta": 1 } })),
            r#"reward.stat_weights.beta: unknown stat "beta""#,
        ),
        (
            "no legal action",
            deck_edited(|d| {
                d["actions"] = json!([{
                    "id": "wait",
                    "label": "Wait",
                    "requires": [ { "item": "gadget", "op": ">=", "value": 1 } ]
                }]);
            }),
            "actions: no action is legal in the initial state",
        ),
    ]);
}

/// The deck examples of *Validation* in `docs/scenario-format.md`, rules
/// 18, 19, 23, 24, and 25, with their exact paths and messages.
#[test]
fn deck_examples_of_the_spec_are_reproduced() {
    check(&[
        (
            "decks under version 2",
            as_version("2", Some(("/decks", json!([])))),
            r#"decks: requires schema_version "3""#,
        ),
        (
            "probability and deck",
            deck_set("/events/3/probability", json!(0.5)),
            r#"events[3]: exactly one of "probability" and "deck" is required"#,
        ),
        (
            "neither probability nor deck",
            deck_remove("/events/3/deck"),
            r#"events[3]: exactly one of "probability" and "deck" is required"#,
        ),
        (
            "deck without weight",
            deck_remove("/events/3/weight"),
            "events[3].weight: missing required field",
        ),
        (
            "weight without deck",
            deck_set("/events/1/weight", json!(1)),
            r#"events[1].weight: not allowed without "deck""#,
        ),
        (
            "weight modifiers without deck",
            deck_set(
                "/events/1/weight_modifiers",
                json!([{ "conditions": [ { "stat": "alpha", "op": ">", "value": 1 } ], "add": 1 }]),
            ),
            r#"events[1].weight_modifiers: not allowed without "deck""#,
        ),
        (
            "empty weight modifiers without deck",
            deck_set("/events/1/weight_modifiers", json!([])),
            r#"events[1].weight_modifiers: not allowed without "deck""#,
        ),
        (
            "unknown deck",
            deck_edited(|d| {
                d["decks"][0]["id"] = json!("alley");
                d["events"][2]["deck"] = json!("alley");
                d["events"][3]["deck"] = json!("alley");
                d["events"][4]["deck"] = json!("street");
            }),
            r#"events[4].deck: unknown deck "street""#,
        ),
        (
            "weight too large",
            deck_set("/events/5/weight", json!(70_000)),
            "events[5].weight: 70000 is outside [1, 65535]",
        ),
        (
            "deck without members",
            deck_edited(|d| {
                d["events"][4]["deck"] = json!("street");
                d["events"][5]["deck"] = json!("street");
            }),
            r#"decks[1]: no event names deck "wardens""#,
        ),
        (
            "scaled deck event",
            deck_set(
                "/statuses/0/event_scaling/0/events",
                json!(["lucky", "tow_truck"]),
            ),
            r#"statuses[0].event_scaling[0].events[1]: event "tow_truck" is in a deck"#,
        ),
    ]);
}

/// Builds a document whose deck `street` has `members` events.
fn deck_with_members(members: usize) -> String {
    deck_edited(|d| {
        d["decks"] = json!([{ "id": "street", "probability": 0.5 }]);
        let events = d["events"].as_array_mut().expect("array");
        events.truncate(2);
        events.extend((0..members).map(|i| {
            json!({
                "id": format!("e{i}"),
                "label": "E",
                "deck": "street",
                "weight": 1,
                "effects": { "alpha": 1 }
            })
        }));
    })
}

/// Rule 24: at most 65536 members per deck.
#[test]
fn a_deck_has_at_most_65536_members() {
    check(&[
        ("65536 members", deck_with_members(65_536), DECKS_NOT_DEALT),
        (
            "65537 members",
            deck_with_members(65_537),
            "decks[0]: 65537 events name deck \"street\" (at most 65536)",
        ),
    ]);
}

/// The fields of a deck and of a deck event, besides the spec examples.
#[test]
fn deck_fields_are_checked() {
    check(&[
        (
            "deck unknown field",
            deck_set("/decks/0/weight", json!(1)),
            "decks[0].weight: unknown field (expected one of: id, probability, conditions)",
        ),
        (
            "deck without id",
            deck_remove("/decks/1/id"),
            "decks[1].id: missing required field",
        ),
        (
            "deck invalid id",
            deck_set("/decks/1/id", json!("Wardens")),
            "decks[1].id: invalid id \"Wardens\" (expected snake_case matching \
             ^[a-z][a-z0-9]*(_[a-z0-9]+)*$, at most 64 characters)",
        ),
        (
            "duplicate deck",
            deck_set("/decks/1/id", json!("street")),
            r#"decks[1]: duplicate id "street" (first declared at decks[0])"#,
        ),
        (
            "deck without probability",
            deck_remove("/decks/0/probability"),
            "decks[0].probability: missing required field",
        ),
        (
            "deck probability above 1",
            deck_set("/decks/0/probability", json!(1.5)),
            "decks[0].probability: 1.5 is outside [0, 1]",
        ),
        (
            "deck condition on an unknown stat",
            deck_set(
                "/decks/0/conditions",
                json!([{ "stat": "beta", "op": ">", "value": 1 }]),
            ),
            r#"decks[0].conditions[0].stat: unknown stat "beta""#,
        ),
        (
            "decks not an array",
            deck_set("/decks", json!({})),
            "decks: expected an array, found object",
        ),
        (
            "deck event weight 0",
            deck_set("/events/2/weight", json!(0)),
            "events[2].weight: 0 is outside [1, 65535]",
        ),
        (
            "deck event deck not a string",
            deck_set("/events/2/deck", json!(1)),
            "events[2].deck: expected a string, found integer",
        ),
        (
            "deck event weight modifier without conditions",
            deck_set(
                "/events/2/weight_modifiers",
                json!([{ "conditions": [], "add": 1 }]),
            ),
            "events[2].weight_modifiers[0].conditions: must contain at least one element",
        ),
        (
            "deck event weight modifier on an unknown status",
            deck_set(
                "/events/2/weight_modifiers",
                json!([{ "conditions": [ { "status": "sunny", "op": "==", "value": 1 } ], "add": 1 }]),
            ),
            r#"events[2].weight_modifiers[0].conditions[0].status: unknown status "sunny""#,
        ),
        (
            "deck event shares the event namespace",
            deck_set("/events/3/id", json!("tow")),
            r#"events[3]: duplicate id "tow" (first declared at events[1])"#,
        ),
    ]);
}

/// The documented check order: `decks` after `actions` and before
/// `events`, rule 24 right after `events` (in deck order), and rule 25
/// while the event scaling is resolved, after rule 24.
#[test]
fn deck_checks_follow_the_documented_order() {
    check(&[
        (
            "actions before decks",
            deck_edited(|d| {
                d["actions"][0]["label"] = json!("");
                d["decks"][0]["probability"] = json!(2);
            }),
            "actions[0].label: must not be empty",
        ),
        (
            "decks before events",
            deck_edited(|d| {
                d["decks"][0]["probability"] = json!(2);
                d["events"][0]["label"] = json!("");
            }),
            "decks[0].probability: 2.0 is outside [0, 1]",
        ),
        (
            "events before rule 24",
            deck_edited(|d| {
                d["events"][4]["deck"] = json!("street");
                d["events"][5]["deck"] = json!("street");
                d["events"][5]["label"] = json!("");
            }),
            "events[5].label: must not be empty",
        ),
        (
            "rule 24 in deck order",
            deck_edited(|d| {
                d["decks"] = json!([
                    { "id": "street", "probability": 0.3 },
                    { "id": "empty_a", "probability": 0.3 },
                    { "id": "wardens", "probability": 1 },
                    { "id": "empty_b", "probability": 0.3 }
                ]);
            }),
            r#"decks[1]: no event names deck "empty_a""#,
        ),
        (
            "rule 24 before event scaling",
            deck_edited(|d| {
                d["events"][4]["deck"] = json!("street");
                d["events"][5]["deck"] = json!("street");
                d["statuses"][0]["event_scaling"][0]["events"] = json!(["storm"]);
            }),
            r#"decks[1]: no event names deck "wardens""#,
        ),
        (
            "rule 25 before termination",
            deck_edited(|d| {
                d["statuses"][0]["event_scaling"][0]["events"] = json!(["fine"]);
                d["termination"] =
                    json!({ "failure": [ { "stat": "beta", "op": "==", "value": 1 } ] });
            }),
            r#"statuses[0].event_scaling[0].events[0]: event "fine" is in a deck"#,
        ),
        (
            "unknown event before rule 25",
            deck_set(
                "/statuses/0/event_scaling/0/events",
                json!(["storm", "fine"]),
            ),
            r#"statuses[0].event_scaling[0].events[0]: unknown event "storm""#,
        ),
    ]);
}

#[test]
fn deck_error_kinds_are_exposed() {
    let kind = |text: &str| Scenario::from_json_str(text).expect_err("rejected").kind;
    assert_eq!(
        kind(&deck_set("/events/4/deck", json!("market"))),
        ScenarioErrorKind::UnknownDeck {
            id: "market".into()
        }
    );
    assert_eq!(
        kind(&deck_set("/events/1/weight", json!(1))),
        ScenarioErrorKind::NotAllowedWithout { other: "deck" }
    );
    assert_eq!(
        kind(&deck_edited(|d| {
            d["events"][4]["deck"] = json!("street");
            d["events"][5]["deck"] = json!("street");
        })),
        ScenarioErrorKind::DeckWithoutMembers {
            id: "wardens".into()
        }
    );
    assert_eq!(
        kind(&deck_with_members(65_537)),
        ScenarioErrorKind::TooManyDeckMembers {
            id: "street".into(),
            count: 65_537
        }
    );
    assert_eq!(
        kind(&deck_set(
            "/statuses/0/event_scaling/0/events",
            json!(["tow_truck"])
        )),
        ScenarioErrorKind::ScaledDeckEvent {
            id: "tow_truck".into()
        }
    );
    assert_eq!(
        kind(&deck_base().to_string()),
        ScenarioErrorKind::Unsupported
    );
}
