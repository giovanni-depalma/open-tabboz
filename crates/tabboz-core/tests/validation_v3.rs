//! Loader validation of format version 3 (docs/scenario-format.md, *Loader
//! validation rules* 9 and 18 to 23): the v3 fields this engine implements
//! (`item_effects`, `once`, `cooldown`, `outcomes` on actions and events),
//! the strictness of versions 1 and 2, and the v3 fields not implemented yet
//! (decks), which are rejected rather than ignored.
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

/// Decks are part of version 3 but not implemented yet (#117): the loader
/// rejects them instead of ignoring them.
#[test]
fn unimplemented_version_3_fields_are_rejected() {
    let unsupported = |field: &str| format!("{field}: not supported yet by this engine");
    check(&[
        ("decks", set("/decks", json!([])), &unsupported("decks")),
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
