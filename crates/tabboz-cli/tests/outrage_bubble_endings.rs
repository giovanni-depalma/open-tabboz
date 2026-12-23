//! The failure endings of `scenarios/outrage_bubble.json` explain themselves:
//! each text names, by the label the player sees, what ended the game, and
//! closes with a hint for the next one.

use std::fs;
use std::path::Path;

use serde_json::Value;

/// How each hint for the next game starts.
const HINT: &str = "La prossima volta:";

/// Each failure ending, and where the labels its text must name are
/// declared: the list and the id of each.
const ENDINGS: [(&str, &[(&str, &str)]); 5] = [
    ("coronary_collapse", &[("stats", "coronary_resilience")]),
    ("bankruptcy", &[("stats", "money"), ("stats", "tax_notice")]),
    (
        "isolation",
        &[("stats", "family_ties"), ("statuses", "suspended")],
    ),
    // The stat `echo` is hidden: the player sees its last level as an event.
    ("echo_chamber", &[("events", "echo_closes")]),
    ("national_meme", &[("stats", "ridicule")]),
];

fn scenario() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/outrage_bubble.json");
    let text = fs::read_to_string(path).expect("a readable scenario");
    serde_json::from_str(&text).expect("a JSON scenario")
}

fn find<'a>(scenario: &'a Value, list: &str, id: &str) -> &'a Value {
    scenario[list]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["id"] == id))
        .unwrap_or_else(|| panic!("no {id} in {list}"))
}

/// A label without the unit in parentheses, which reads badly in a sentence.
fn without_unit(label: &str) -> &str {
    label.split(" (").next().unwrap_or(label)
}

#[test]
fn every_failure_ending_names_its_cause_and_gives_a_hint() {
    let scenario = scenario();
    for (ending, causes) in ENDINGS {
        let text = find(&scenario, "events", ending)["text"]
            .as_str()
            .expect("an ending text");
        for (list, id) in causes {
            let label = find(&scenario, list, id)["label"].as_str().expect("label");
            assert!(
                text.contains(without_unit(label)),
                "{ending} does not name \"{label}\": {text}"
            );
        }
        assert!(
            text.split_once(HINT)
                .is_some_and(|(_, hint)| !hint.trim().is_empty()),
            "{ending} gives no hint: {text}"
        );
    }
}

/// A new failure ending must be added to `ENDINGS`.
#[test]
fn the_failure_endings_are_all_listed() {
    let scenario = scenario();
    let first_failure = scenario["termination"]["failure"][0]["value"]
        .as_i64()
        .expect("the first failure code");
    let failures: Vec<&str> = scenario["events"]
        .as_array()
        .expect("events")
        .iter()
        .filter(|event| {
            event["effects"]["ending_code"]
                .as_i64()
                .is_some_and(|code| code >= first_failure)
        })
        .map(|event| event["id"].as_str().expect("an id"))
        .collect();
    assert_eq!(failures, ENDINGS.map(|(id, _)| id));
}
