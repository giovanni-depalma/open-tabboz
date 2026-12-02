//! Stat value labels (`docs/scenario-format.md`, *Stats*): they load, are
//! exposed on [`Stat`], and never change the game.

use serde_json::{Value, json};
use tabboz_core::{Scenario, SimulationEngine};

/// A weekday counter that wraps, with some of its values labeled.
fn fixture(labels: bool) -> Value {
    let mut doc = json!({
        "schema_version": "4", "id": "labels", "name": "Labels", "locale": "it",
        "max_steps": 20,
        "stats": [
            { "id": "weekday", "label": "Giorno", "min": 0, "max": 6, "initial": 0 },
            { "id": "mood", "label": "Umore", "min": 0, "max": 10, "initial": 5 }
        ],
        "per_step_effects": { "weekday": 1 },
        "actions": [
            { "id": "rest", "label": "Riposa", "effects": { "mood": 1 } },
            { "id": "work", "label": "Lavora", "effects": { "mood": -1 },
              "requires": [ { "stat": "weekday", "op": "<", "value": 5 } ] }
        ],
        "events": [
            { "id": "sunday", "label": "Domenica", "probability": 1,
              "conditions": [ { "stat": "weekday", "op": ">=", "value": 6 } ],
              "effects": { "weekday": -7 } },
            { "id": "storm", "label": "Temporale", "probability": 0.3,
              "effects": { "mood": -2 } }
        ],
        "termination": { "failure": [ { "stat": "mood", "op": "<=", "value": 0 } ] },
        "reward": { "stat_weights": { "mood": 1.0 } }
    });
    if labels {
        doc["stats"][0]["value_labels"] = json!([
            { "value": 1, "label": "martedì" },
            { "value": 0, "label": "lunedì" },
            { "value": 6, "label": "domenica" }
        ]);
    }
    doc
}

#[test]
fn stat_value_labels_load() {
    let scenario = Scenario::from_json_str(&fixture(true).to_string()).expect("valid");
    let weekday = &scenario.stats()[0];
    let listed: Vec<(i64, &str)> = weekday
        .value_labels()
        .iter()
        .map(|l| (l.value(), l.label()))
        .collect();
    assert_eq!(listed, [(1, "martedì"), (0, "lunedì"), (6, "domenica")]);
    assert_eq!(weekday.value_label(0), Some("lunedì"));
    assert_eq!(weekday.value_label(6), Some("domenica"));
    assert_eq!(weekday.value_label(3), None);

    let mood = &scenario.stats()[1];
    assert!(mood.value_labels().is_empty());
    assert_eq!(mood.value_label(5), None);
}

#[test]
fn value_labels_do_not_change_trajectory() {
    let load = |labels| {
        let scenario = Scenario::from_json_str(&fixture(labels).to_string()).expect("valid");
        let mut engine = SimulationEngine::new(scenario);
        engine.reset(7);
        engine
    };
    let mut plain = load(false);
    let mut labeled = load(true);
    assert_eq!(plain.state(), labeled.state());
    for step in 0..20 {
        assert_eq!(plain.observation(), labeled.observation(), "step {step}");
        assert_eq!(plain.action_mask(), labeled.action_mask(), "step {step}");
        let legal = plain.legal_actions();
        let action = legal[step % legal.len()];
        let a = plain.step(action);
        let b = labeled.step(action);
        assert_eq!(a, b, "step {step}");
        assert_eq!(plain.state(), labeled.state(), "step {step}");
        if a.is_ok_and(|r| r.terminated() || r.truncated()) {
            break;
        }
    }
}
