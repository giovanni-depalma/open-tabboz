//! Replays the golden trajectories in `tests/golden/` against the engine.
//!
//! The replay logic lives in `support/golden.rs`, shared with the WASM
//! tests. This file adds the native-only checks that read the directory and
//! the opt-in generator that rewrites the golden files.

mod support {
    pub mod golden;
}

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use support::golden::{self, GOLDEN};

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

#[test]
fn golden_trajectories_replay() {
    let failures: Vec<String> = GOLDEN
        .iter()
        .filter_map(|case| golden::check(case).err())
        .collect();
    assert!(
        failures.is_empty(),
        "golden trajectories differ (regenerate only on purpose, see tests/golden/README.md):\n{}",
        failures.join("\n")
    );
}

fn json_names(dir: &Path, skip: &[&str]) -> BTreeSet<String> {
    std::fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("cannot read {}: {err}", dir.display()))
        .map(|entry| entry.expect("directory entry").file_name())
        .filter_map(|name| name.into_string().ok())
        .filter(|name| {
            Path::new(name).extension().is_some_and(|ext| ext == "json")
                && !skip.contains(&name.as_str())
        })
        .collect()
}

#[test]
fn golden_list_matches_directory() {
    let dir = golden_dir();
    let on_disk = json_names(&dir, &["prng_vectors.json"]);
    let listed: BTreeSet<String> = GOLDEN.iter().map(|case| case.name.to_owned()).collect();
    assert_eq!(
        on_disk, listed,
        "tests/golden/*.json and the GOLDEN list in tests/support/golden.rs differ"
    );
    let scenarios: BTreeSet<String> = json_names(&dir.join("scenarios"), &[])
        .into_iter()
        .map(|name| format!("scenarios/{name}"))
        .collect();
    let used: BTreeSet<String> = GOLDEN
        .iter()
        .map(|case| case.scenario_path.to_owned())
        .collect();
    assert_eq!(
        scenarios, used,
        "every fixture scenario must be replayed by at least one golden file"
    );
}

/// Every recorded step of every golden file.
fn all_steps() -> Vec<Value> {
    GOLDEN
        .iter()
        .flat_map(|case| {
            let doc = golden::parse(case).unwrap_or_else(|err| panic!("{err}"));
            doc["expected"]
                .as_array()
                .unwrap_or_else(|| panic!("{}: expected is an array", case.name))
                .clone()
        })
        .collect()
}

fn changes(step: &Value) -> &[Value] {
    step["changes"].as_array().map_or(&[], Vec::as_slice)
}

#[test]
fn golden_set_covers_engine_features() {
    let steps = all_steps();
    let any = |pred: &dyn Fn(&Value) -> bool| steps.iter().any(pred);
    let any_change = |pred: &dyn Fn(&Value) -> bool| any(&|step| changes(step).iter().any(pred));
    let mut missing = Vec::new();
    let mut require = |feature: &str, covered: bool| {
        if !covered {
            missing.push(feature.to_owned());
        }
    };
    require(
        "a fired event",
        any(&|s| s["events"].as_array().is_some_and(|e| !e.is_empty())),
    );
    require(
        "a clamped change",
        any_change(&|c| {
            let (Some(delta), Some(before), Some(after)) = (
                c["delta"].as_i64(),
                c["before"].as_i64(),
                c["after"].as_i64(),
            ) else {
                return false;
            };
            after.checked_sub(before) != Some(delta)
        }),
    );
    require(
        "a price change",
        any_change(&|c| c["source"]["kind"] == "price"),
    );
    require(
        "a passive change",
        any_change(&|c| c["source"]["kind"] == "passive"),
    );
    require("a victory", any(&|s| s["outcome"] == "victory"));
    require("a failure", any(&|s| s["outcome"] == "failure"));
    require(
        "a dead end (failure with no legal action)",
        any(&|s| {
            s["outcome"] == "failure"
                && s["action_mask"]
                    .as_array()
                    .is_some_and(|mask| mask.iter().all(|legal| legal == false))
        }),
    );
    require("a truncation", any(&|s| s["truncated"] == true));
    assert!(
        missing.is_empty(),
        "golden set does not cover: {}",
        missing.join(", ")
    );
}

#[test]
fn first_diff_equal_values() {
    let value = json!({ "a": [1, 2.5, "x"], "b": { "c": null } });
    assert_eq!(golden::first_diff("", &value, &value.clone()), None);
}

#[test]
fn first_diff_nested_object() {
    let want = json!({ "state": { "stats": [1, 10, 3] } });
    let got = json!({ "state": { "stats": [1, 12, 3] } });
    assert_eq!(
        golden::first_diff("", &want, &got).as_deref(),
        Some("state.stats[1]: expected 10, got 12")
    );
}

#[test]
fn first_diff_missing_and_extra_keys() {
    assert_eq!(
        golden::first_diff("", &json!({ "a": 1 }), &json!({})).as_deref(),
        Some("a: expected 1, got nothing")
    );
    assert_eq!(
        golden::first_diff("", &json!({}), &json!({ "b": true })).as_deref(),
        Some("b: expected nothing, got true")
    );
}

#[test]
fn first_diff_array_length() {
    assert_eq!(
        golden::first_diff("", &json!({ "e": [1, 2] }), &json!({ "e": [1] })).as_deref(),
        Some("e: expected an array of length 2, got length 1")
    );
}

#[test]
fn first_diff_floats_are_exact() {
    let want = json!({ "reward": 0.1 });
    let got = json!({ "reward": 0.1 + f64::EPSILON });
    assert_eq!(
        golden::first_diff("", &want, &got).as_deref(),
        Some("reward: expected 0.1, got 0.10000000000000023")
    );
    assert_eq!(
        golden::first_diff("", &json!(1.0), &json!(2.0)).as_deref(),
        Some("(root): expected 1.0, got 2.0")
    );
}

#[test]
fn check_reports_file_step_and_action() {
    let case = &GOLDEN[0];
    let mut doc = golden::parse(case).expect("golden file parses");
    let stat = &mut doc["expected"][1]["state"]["stats"][0];
    let original = stat.as_i64().expect("an integer stat");
    *stat = json!(original + 100);
    let action = &doc["actions"][1];
    assert_eq!(
        golden::check_against(case, &doc),
        Err(format!(
            "{}: step 1 (action {action}): state.stats[0]: expected {}, got {original}",
            case.name,
            original + 100
        ))
    );
}

/// Rewrites `initial` and `expected` in every golden file from the current
/// engine. Run only on purpose, and commit the result separately with an
/// explanation (`AGENTS.md` §6):
///
/// `TABBOZ_BLESS=1 cargo test -p tabboz-core --test golden -- --ignored bless`
#[test]
#[ignore = "rewrites tests/golden/*.json; run on purpose with TABBOZ_BLESS=1"]
fn bless() {
    assert_eq!(
        std::env::var("TABBOZ_BLESS").as_deref(),
        Ok("1"),
        "set TABBOZ_BLESS=1 to rewrite the golden files"
    );
    for case in GOLDEN {
        let text = golden::bless(case).unwrap_or_else(|err| panic!("{err}"));
        let path = golden_dir().join(case.name);
        std::fs::write(&path, text)
            .unwrap_or_else(|err| panic!("cannot write {}: {err}", path.display()));
    }
}
