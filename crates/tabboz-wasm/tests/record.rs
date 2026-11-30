//! Game records through [`Session`], natively and on `wasm32`:
//!
//! - a golden trajectory played in a session exports a record that replays
//!   to the same final state;
//! - `load_record` restores the game and its history, so `record()` returns
//!   an equal record;
//! - `load_record` rejects records that are malformed, made for another
//!   scenario, name an unknown or illegal action, or carry a tampered final
//!   state, and leaves the current game unchanged;
//! - after `load_state` the history is unknown and `record()` fails.

#[path = "../../tabboz-core/tests/support/golden.rs"]
#[allow(
    dead_code,
    reason = "shared with the core golden tests; only part of it is used here"
)]
mod golden;

use serde_json::{Value, json};
use tabboz_core::{GameRecord, Scenario, SimulationEngine};
use tabboz_wasm::{ErrorKind, Session};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// The golden case played on the shipped `tabboz_1997` scenario.
fn study_failure() -> &'static golden::GoldenCase {
    golden::GOLDEN
        .iter()
        .find(|case| case.name == "tabboz_1997_study_failure.json")
        .expect("the golden list has the tabboz_1997 case")
}

/// Plays the golden case in a fresh session and returns it.
fn played_session() -> Session {
    let case = study_failure();
    let doc = golden::parse(case).expect("golden file parses");
    let mut session = Session::new(case.scenario).expect("scenario loads");
    session
        .reset(doc["seed"].as_str().expect("seed string"))
        .expect("seed");
    for action in doc["actions"].as_array().expect("actions") {
        let action = usize::try_from(action.as_u64().expect("index")).expect("fits");
        session.step(action).expect("golden actions are legal");
    }
    session
}

/// Replays `record` on the core alone, as `tabboz replay` does, and requires
/// a matching final state. This is a proxy that also runs on `wasm32`; the
/// CLI test `tabboz-cli/tests/wasm_record.rs` runs the real `tabboz replay`.
fn replay(scenario_json: &str, record: &str) -> Result<SimulationEngine, String> {
    let scenario = Scenario::from_json_str(scenario_json).map_err(|err| err.to_string())?;
    let value: Value = serde_json::from_str(record).map_err(|err| err.to_string())?;
    let parsed = GameRecord::from_value(&value).map_err(|err| err.to_string())?;
    let actions = parsed
        .action_indices(&scenario)
        .map_err(|err| err.to_string())?;
    let mut engine = SimulationEngine::new(scenario);
    engine.reset(parsed.seed);
    for (position, index) in actions.into_iter().enumerate() {
        engine
            .step(index)
            .map_err(|err| format!("actions[{position}]: {err}"))?;
    }
    match parsed.final_state {
        Some(state) if &state == engine.state() => Ok(engine),
        Some(_) => Err("final state differs from the recording".to_owned()),
        None => Err("no final state recorded".to_owned()),
    }
}

#[test]
fn a_played_golden_game_exports_a_record_that_replays() {
    let session = played_session();
    let record = session.record().expect("a played game has a history");
    let parsed: Value = serde_json::from_str(&record).expect("record is JSON");
    assert_eq!(parsed["format"], json!(1));
    assert_eq!(parsed["scenario"], json!("tabboz_1997"));
    assert_eq!(parsed["seed"], json!("1997"));
    let doc = golden::parse(study_failure()).expect("golden file parses");
    assert_eq!(
        parsed["actions"].as_array().map(Vec::len),
        doc["actions"].as_array().map(Vec::len)
    );
    let engine = replay(study_failure().scenario, &record).expect("record replays");
    assert_eq!(
        serde_json::to_string(engine.state()).expect("state serializes"),
        session.save_state().expect("saves")
    );
}

#[test]
fn a_new_or_reset_game_records_no_actions() {
    let mut session = Session::new(study_failure().scenario).expect("scenario loads");
    let record: Value = serde_json::from_str(&session.record().expect("new game")).expect("JSON");
    assert_eq!(record["seed"], json!("0"));
    assert_eq!(record["actions"], json!([]));

    session.step(0).expect("legal");
    session.reset("18446744073709551615").expect("seed");
    let record: Value = serde_json::from_str(&session.record().expect("reset game")).expect("JSON");
    assert_eq!(record["seed"], json!("18446744073709551615"));
    assert_eq!(record["actions"], json!([]));
}

#[test]
fn load_record_restores_the_game_and_its_history() {
    let record = played_session().record().expect("history");
    let mut session = Session::new(study_failure().scenario).expect("scenario loads");
    session.load_record(&record).expect("record loads");
    assert_eq!(session.record().expect("history restored"), record);
    assert_eq!(
        session.save_state().expect("saves"),
        played_session().save_state().expect("saves")
    );
}

#[test]
fn load_record_accepts_a_record_without_a_final_state() {
    let mut session = Session::new(study_failure().scenario).expect("scenario loads");
    session.reset("5").expect("seed");
    session.step(0).expect("legal");
    let mut record: Value =
        serde_json::from_str(&session.record().expect("history")).expect("JSON");
    record
        .as_object_mut()
        .expect("object")
        .remove("final_state");
    let expected = session.save_state().expect("saves");

    let mut other = Session::new(study_failure().scenario).expect("scenario loads");
    other.load_record(&record.to_string()).expect("loads");
    assert_eq!(other.save_state().expect("saves"), expected);
}

#[test]
fn load_record_rejects_bad_records_and_keeps_the_game() {
    let good: Value =
        serde_json::from_str(&played_session().record().expect("history")).expect("JSON");
    let mut session = Session::new(study_failure().scenario).expect("scenario loads");
    session.reset("3").expect("seed");
    session.step(1).expect("legal");
    let saved = session.save_state().expect("saves");
    let recorded = session.record().expect("history");

    let mut tampered = good.clone();
    tampered["final_state"]["step"] = json!(0);
    let mut other_scenario = good.clone();
    other_scenario["scenario"] = json!("other");
    let mut unknown_action = good.clone();
    unknown_action["actions"][2] = json!("fly");
    let mut ended = good.clone();
    ended["actions"]
        .as_array_mut()
        .expect("actions")
        .push(json!("study"));
    let mut bad_seed = good.clone();
    bad_seed["seed"] = json!(7);

    let cases = [
        (
            tampered.to_string(),
            ErrorKind::State,
            "final state differs from the recording",
        ),
        (
            other_scenario.to_string(),
            ErrorKind::State,
            "recorded for scenario \"other\", not \"tabboz_1997\"",
        ),
        (
            unknown_action.to_string(),
            ErrorKind::State,
            "actions[2]: unknown action \"fly\"",
        ),
        (
            ended.to_string(),
            ErrorKind::State,
            "actions[25]: the episode has ended",
        ),
        (
            bad_seed.to_string(),
            ErrorKind::Argument,
            "seed: expected a decimal string",
        ),
        (
            "not json".to_owned(),
            ErrorKind::Argument,
            "not a game record",
        ),
    ];
    for (record, kind, message) in cases {
        let err = session.load_record(&record).expect_err(message);
        assert_eq!(err.kind, kind, "{message}: {err}");
        assert!(err.message.starts_with(message), "{message}: {err}");
        assert_eq!(err.path, None);
        assert_eq!(session.save_state().expect("saves"), saved, "{message}");
        assert_eq!(session.record().expect("history"), recorded, "{message}");
    }
}

#[test]
fn load_state_drops_the_history() {
    let mut session = played_session();
    let saved = session.save_state().expect("saves");
    session.load_state(&saved).expect("restores");
    let err = session.record().expect_err("history unknown");
    assert_eq!(err.kind, ErrorKind::State);

    // A failed load_state keeps the history; reset starts a new one.
    let mut session = played_session();
    session.load_state("not json").expect_err("bad save");
    session.record().expect("history kept");
    let mut session = played_session();
    session.load_state(&saved).expect("restores");
    session.reset("1").expect("seed");
    session.record().expect("new history");
}

#[test]
fn load_record_rejects_an_action_blocked_mid_game() {
    let scenario = json!({
        "schema_version": "3", "id": "tiny", "name": "Tiny", "locale": "en",
        "max_steps": 5,
        "stats": [ { "id": "s", "label": "S", "min": 0, "max": 9, "initial": 0 } ],
        "actions": [
            { "id": "rest", "label": "Rest", "effects": { "s": 1 } },
            { "id": "party", "label": "Party",
              "requires": [ { "stat": "s", "op": ">=", "value": 2 } ] }
        ]
    })
    .to_string();
    let mut session = Session::new(&scenario).expect("fixture loads");
    session.step(0).expect("rest is legal");
    let saved = session.save_state().expect("saves");
    let record = json!({
        "format": 1, "scenario": "tiny", "seed": "0", "actions": ["rest", "party"]
    })
    .to_string();
    let err = session
        .load_record(&record)
        .expect_err("party needs s >= 2");
    assert_eq!(err.kind, ErrorKind::State);
    assert!(
        err.message.starts_with("actions[1]: ") && err.message.contains("not legal"),
        "{err}"
    );
    assert_eq!(session.save_state().expect("saves"), saved);
}
