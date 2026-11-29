//! Checks the boundary types against the core, natively and on `wasm32`
//! (ADR-0002, *Boundary contract*):
//!
//! - every golden trajectory replays through [`Session`] and matches the
//!   golden file, with stat change deltas as decimal strings;
//! - at every golden step, the blockers of every action match the core's;
//! - a saturated passive delta beyond `2^53` arrives exactly, as a string;
//! - errors carry their kind, message, and (for scenarios) JSON path;
//! - a saved game round-trips byte for byte;
//! - a core output with an unknown field or variant is rejected.

#[path = "../../tabboz-core/tests/support/golden.rs"]
#[allow(
    dead_code,
    reason = "shared with the core golden tests; only part of it is used here"
)]
mod golden;

use serde_json::{Value, json};
use tabboz_core::{Scenario, SimulationEngine};
use tabboz_wasm::boundary::{Blocker, ChangeSource, StepResult, mirror};
use tabboz_wasm::{ErrorKind, Session};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// Rewrites every `changes[].delta` of a golden step entry as a decimal
/// string, the form the boundary uses.
fn deltas_as_strings(mut entry: Value) -> Value {
    if let Some(changes) = entry.get_mut("changes").and_then(Value::as_array_mut) {
        for change in changes {
            let delta = change["delta"].as_i64().map(|delta| delta.to_string());
            if let Some(delta) = delta {
                change["delta"] = Value::String(delta);
            }
        }
    }
    entry
}

fn to_json<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).expect("boundary types serialize")
}

/// Compares the blockers of every action through the session and the core.
fn check_blockers(
    session: &Session,
    engine: &SimulationEngine,
    where_: &str,
) -> Result<(), String> {
    for action in 0..engine.scenario().actions().len() {
        match (session.blockers(action), engine.blockers(action)) {
            (Ok(got), Ok(want)) => {
                if let Some(diff) = golden::first_diff("", &to_json(&want), &to_json(&got)) {
                    return Err(format!("{where_}: blockers of action {action}: {diff}"));
                }
            }
            (Err(got), Err(_)) if got.kind == ErrorKind::Action => {}
            (got, want) => {
                return Err(format!(
                    "{where_}: blockers of action {action}: got {got:?}, core {want:?}"
                ));
            }
        }
    }
    Ok(())
}

fn replay(case: &golden::GoldenCase) -> Result<(), String> {
    let name = case.name;
    let doc = golden::parse(case)?;
    let seed = doc["seed"].as_str().ok_or(format!("{name}: no seed"))?;
    let actions: Vec<usize> = doc["actions"]
        .as_array()
        .ok_or(format!("{name}: no actions"))?
        .iter()
        .map(|action| {
            action
                .as_u64()
                .and_then(|action| usize::try_from(action).ok())
        })
        .collect::<Option<_>>()
        .ok_or(format!("{name}: bad action"))?;

    let mut session = Session::new(case.scenario).map_err(|err| format!("{name}: {err}"))?;
    let scenario =
        Scenario::from_json_str(case.scenario).map_err(|err| format!("{name}: {err}"))?;
    let mut engine = SimulationEngine::new(scenario);
    engine.reset(seed.parse().map_err(|_| format!("{name}: bad seed"))?);

    let state = session
        .reset(seed)
        .map_err(|err| format!("{name}: {err}"))?;
    let initial =
        json!({ "state": to_json(&state), "action_mask": to_json(&session.action_mask()) });
    if let Some(diff) = golden::first_diff("", &doc["initial"], &initial) {
        return Err(format!("{name}: initial: {diff}"));
    }
    check_blockers(&session, &engine, &format!("{name}: initial"))?;

    for (step, &action) in actions.iter().enumerate() {
        let where_ = format!("{name}: step {step} (action {action})");
        let result = session
            .step(action)
            .map_err(|err| format!("{where_}: {err}"))?;
        engine
            .step(action)
            .map_err(|err| format!("{where_}: core: {err}"))?;
        let Value::Object(mut got) = to_json(&result) else {
            return Err(format!("{where_}: a step result is not an object"));
        };
        let state = session.state().map_err(|err| format!("{where_}: {err}"))?;
        got.insert("state".to_owned(), to_json(&state));
        got.insert("action_mask".to_owned(), to_json(&session.action_mask()));
        let want = deltas_as_strings(doc["expected"][step].clone());
        if let Some(diff) = golden::first_diff("", &want, &Value::Object(got)) {
            return Err(format!("{where_}: {diff}"));
        }
        check_blockers(&session, &engine, &where_)?;
    }
    Ok(())
}

#[test]
fn golden_trajectories_replay_through_the_boundary() {
    let failures: Vec<String> = golden::GOLDEN
        .iter()
        .filter_map(|case| replay(case).err())
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

const LIMIT: i64 = 9_007_199_254_740_991;

fn extreme_fixture() -> String {
    json!({
        "schema_version": "3", "id": "extreme", "name": "Extreme", "locale": "en",
        "max_steps": 5,
        "stats": [ { "id": "s", "label": "S", "min": -LIMIT, "max": LIMIT, "initial": 0 } ],
        "actions": [
            { "id": "rest", "label": "Rest" },
            { "id": "buy", "label": "Buy", "acquires": "big" }
        ],
        "items": [ { "id": "big", "label": "Big", "price": { "s": 1 },
                     "passive_effects": { "s": LIMIT }, "max_owned": LIMIT } ]
    })
    .to_string()
}

#[test]
fn saturated_delta_beyond_2_pow_53_is_an_exact_string() {
    let mut session = Session::new(&extreme_fixture()).expect("fixture loads");
    let mut saved: Value =
        serde_json::from_str(&session.save_state().expect("saves")).expect("saved JSON");
    saved["stats"] = json!([-LIMIT]);
    saved["items"] = json!([LIMIT]);
    session
        .load_state(&saved.to_string())
        .expect("state fits the scenario");
    let result = session.step(0).expect("rest is legal");
    assert_eq!(result.changes[0].source, ChangeSource::Passive { item: 0 });
    assert_eq!(result.changes[0].delta, i64::MAX.to_string());
    assert_eq!(result.changes[0].after, LIMIT);
}

#[test]
fn a_failing_scenario_reports_its_json_path() {
    let mut document: Value = serde_json::from_str(&extreme_fixture()).expect("JSON");
    document["actions"][0]["effects"] = json!({ "money": 1 });
    let err = Session::new(&document.to_string()).expect_err("unknown stat");
    assert_eq!(err.kind, ErrorKind::Scenario);
    assert_eq!(err.path.as_deref(), Some("actions[0].effects.money"));
    assert!(err.message.contains("money"), "{}", err.message);

    let err = Session::new("{").expect_err("not JSON");
    assert_eq!(err.kind, ErrorKind::Scenario);
    assert!(err.path.is_some());
}

#[test]
fn bad_arguments_states_and_actions_are_typed_errors() {
    let mut session = Session::new(&extreme_fixture()).expect("fixture loads");
    assert_eq!(
        session.reset("seven").expect_err("bad seed").kind,
        ErrorKind::Argument
    );
    assert_eq!(
        session.load_state("not json").expect_err("bad save").kind,
        ErrorKind::State
    );
    let mut saved: Value =
        serde_json::from_str(&session.save_state().expect("saves")).expect("saved JSON");
    saved["stats"] = json!([0, 0]);
    let err = session
        .load_state(&saved.to_string())
        .expect_err("two stats for one");
    assert_eq!(err.kind, ErrorKind::State);
    assert_eq!(err.path, None);
    assert_eq!(
        session.step(9).expect_err("out of range").kind,
        ErrorKind::Action
    );
    assert_eq!(
        session.blockers(9).expect_err("out of range").kind,
        ErrorKind::Action
    );
    // Play to `max_steps` (5) so that the episode has ended.
    for _ in 0..5 {
        session.step(0).expect("rest is legal until max_steps");
    }
    assert_eq!(session.step(0).expect_err("ended").kind, ErrorKind::Action);
}

#[test]
fn a_saved_game_round_trips_byte_for_byte() {
    let mut session = Session::new(&extreme_fixture()).expect("fixture loads");
    session.reset("42").expect("seed");
    session.step(1).expect("buy is legal");
    let saved = session.save_state().expect("saves");
    session.step(0).expect("rest is legal");
    assert_ne!(session.save_state().expect("saves"), saved);
    session.load_state(&saved).expect("restores");
    assert_eq!(session.save_state().expect("saves"), saved);
}

#[test]
fn unknown_fields_and_variants_are_rejected() {
    let mut entry = json!({
        "observation": [0], "acquired": null, "changes": [], "events": [],
        "reward": 0.0, "terminated": false, "truncated": false, "outcome": "none"
    });
    mirror::<_, StepResult>(&entry).expect("a known shape converts");
    entry["surprise"] = json!(1);
    let err = mirror::<_, StepResult>(&entry).expect_err("unknown field");
    assert_eq!(err.kind, ErrorKind::Internal);

    let err = mirror::<_, ChangeSource>(&json!({ "kind": "gift" })).expect_err("unknown variant");
    assert_eq!(err.kind, ErrorKind::Internal);
    let err = mirror::<_, Blocker>(&json!({ "kind": "max_owned", "item": 0, "extra": 1 }))
        .expect_err("unknown field in a variant");
    assert_eq!(err.kind, ErrorKind::Internal);
}

/// On `wasm32`, the boundary values convert to JavaScript values: a delta
/// beyond `2^53` arrives as its exact decimal string, and errors arrive as
/// plain objects with their kind and message.
#[cfg(target_arch = "wasm32")]
#[test]
fn values_convert_to_javascript() {
    let mut session = Session::new(&extreme_fixture()).expect("fixture loads");
    let mut saved: Value =
        serde_json::from_str(&session.save_state().expect("saves")).expect("saved JSON");
    saved["items"] = json!([LIMIT]);
    saved["stats"] = json!([-LIMIT]);
    session.load_state(&saved.to_string()).expect("fits");
    let result = session.step(0).expect("rest");
    let js = serde_wasm_bindgen::to_value(&result).expect("converts to JS");
    let seen: Value = serde_wasm_bindgen::from_value(js).expect("reads back as JSON");
    assert_eq!(seen["changes"][0]["delta"], json!(i64::MAX.to_string()));
    assert_eq!(seen["changes"][0]["after"], json!(LIMIT));

    let err = session.reset("x").expect_err("bad seed");
    let js = serde_wasm_bindgen::to_value(&err).expect("error converts to JS");
    let seen: Value = serde_wasm_bindgen::from_value(js).expect("reads back as JSON");
    assert_eq!(seen, json!({ "kind": "argument", "message": err.message }));
}
