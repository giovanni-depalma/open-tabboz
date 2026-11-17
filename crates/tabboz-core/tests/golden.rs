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
        .filter_map(|case| {
            golden::parse(case)
                .and_then(|doc| golden::check(case, &doc))
                .err()
        })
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
    // A golden file replays either a fixture (`scenarios/...`, relative to
    // `tests/golden/`) or a shipped scenario from the top-level `scenarios/`
    // directory (`../../scenarios/...`). Only the fixtures must each be
    // replayed at least once.
    let misplaced: Vec<&str> = GOLDEN
        .iter()
        .map(|case| case.scenario_path)
        .filter(|path| !path.starts_with("scenarios/") && !path.starts_with("../../scenarios/"))
        .collect();
    assert!(
        misplaced.is_empty(),
        "scenario_path must start with `scenarios/` or `../../scenarios/`: {misplaced:?}"
    );
    let used: BTreeSet<String> = GOLDEN
        .iter()
        .map(|case| case.scenario_path)
        .filter(|path| path.starts_with("scenarios/"))
        .map(str::to_owned)
        .collect();
    assert_eq!(
        scenarios, used,
        "every fixture scenario must be replayed by at least one golden file"
    );
}

/// The spec requires a scenario's `id` to equal its file stem (checked by
/// `tabboz validate`). Fixtures are scenario files too, so they follow it.
#[test]
fn golden_scenarios_id_matches_file_stem() {
    let mismatched: Vec<String> = GOLDEN
        .iter()
        .filter_map(|case| {
            let doc: Value = serde_json::from_str(case.scenario)
                .unwrap_or_else(|err| panic!("{}: invalid JSON: {err}", case.scenario_path));
            let stem = Path::new(case.scenario_path)
                .file_stem()
                .and_then(|stem| stem.to_str());
            (stem.is_none() || doc["id"].as_str() != stem)
                .then(|| format!("{}: id {}", case.scenario_path, doc["id"]))
        })
        .collect();
    assert!(
        mismatched.is_empty(),
        "scenario id must equal the file stem:\n{}",
        mismatched.join("\n")
    );
}

/// Every recorded step of every golden file, with whether its scenario
/// declares any `failure` condition.
fn all_steps() -> Vec<(bool, Value)> {
    GOLDEN
        .iter()
        .flat_map(|case| {
            let doc = golden::parse(case).unwrap_or_else(|err| panic!("{err}"));
            let scenario: Value =
                serde_json::from_str(case.scenario).expect("fixture scenario is JSON");
            let has_failure = scenario["termination"]["failure"]
                .as_array()
                .is_some_and(|conditions| !conditions.is_empty());
            doc["expected"]
                .as_array()
                .unwrap_or_else(|| panic!("{}: expected is an array", case.name))
                .iter()
                .map(|step| (has_failure, step.clone()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Whether some recorded step reports in `cleared` a status whose value was
/// `0` in the state before the step: it was applied and then cleared within
/// that step (*Step result* in the format spec).
fn applied_then_cleared() -> bool {
    GOLDEN.iter().any(|case| {
        let doc = golden::parse(case).unwrap_or_else(|err| panic!("{err}"));
        let scenario: Value =
            serde_json::from_str(case.scenario).expect("fixture scenario is JSON");
        let ids: Vec<&Value> = scenario["statuses"]
            .as_array()
            .map(|statuses| statuses.iter().map(|s| &s["id"]).collect())
            .unwrap_or_default();
        let states = std::iter::once(&doc["initial"]["state"]).chain(
            doc["expected"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| &s["state"]),
        );
        states
            .zip(doc["expected"].as_array().into_iter().flatten())
            .any(|(before, step)| {
                step["cleared"].as_array().into_iter().flatten().any(|id| {
                    ids.iter()
                        .position(|declared| *declared == id)
                        .is_some_and(|i| before["statuses"][i] == 0)
                })
            })
    })
}

/// Whether some running state of a golden file masks out a free reaction (a
/// `card` action with no `requires` and no `acquires`): only the feed can
/// make it illegal.
fn free_reaction_masked_out() -> bool {
    GOLDEN.iter().any(|case| {
        let doc = golden::parse(case).unwrap_or_else(|err| panic!("{err}"));
        let scenario: Value =
            serde_json::from_str(case.scenario).expect("fixture scenario is JSON");
        let free: Vec<usize> = scenario["actions"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter(|(_, a)| {
                a.get("card").is_some()
                    && a.get("acquires").is_none()
                    && a.get("requires")
                        .is_none_or(|r| r.as_array().is_some_and(Vec::is_empty))
            })
            .map(|(i, _)| i)
            .collect();
        std::iter::once(&doc["initial"])
            .chain(doc["expected"].as_array().into_iter().flatten())
            .filter(|s| s["state"]["status"] == "running")
            .any(|s| free.iter().any(|&i| s["action_mask"][i] == false))
    })
}

/// Every recorded step of every golden file, with its scenario, the
/// action taken, and the state before the step.
fn steps_in_context() -> Vec<(Value, usize, Value, Value)> {
    GOLDEN
        .iter()
        .flat_map(|case| {
            let doc = golden::parse(case).unwrap_or_else(|err| panic!("{err}"));
            let scenario: Value =
                serde_json::from_str(case.scenario).expect("fixture scenario is JSON");
            let actions = doc["actions"].as_array().cloned().unwrap_or_default();
            let expected = doc["expected"].as_array().cloned().unwrap_or_default();
            let before = std::iter::once(doc["initial"]["state"].clone())
                .chain(expected.iter().map(|step| step["state"].clone()));
            actions
                .iter()
                .zip(expected.iter().zip(before))
                .map(|(action, (step, before))| {
                    let action = action
                        .as_u64()
                        .and_then(|a| usize::try_from(a).ok())
                        .expect("action index");
                    (scenario.clone(), action, before, step.clone())
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The statuses of `scenario` active in `before` (value `> 0`).
fn active_statuses<'a>(scenario: &'a Value, before: &Value) -> Vec<&'a Value> {
    scenario["statuses"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(i, _)| before["statuses"][*i].as_u64() > Some(0))
        .map(|(_, status)| status)
        .collect()
}

/// Whether some action change records a delta other than the one the
/// scenario declares: it was scaled by an active status.
fn scaled_action_delta(stacked: bool) -> bool {
    steps_in_context()
        .iter()
        .any(|(scenario, action, before, step)| {
            let scaling = active_statuses(scenario, before)
                .iter()
                .filter(|status| {
                    status["action_scaling"]
                        .as_array()
                        .is_some_and(|l| !l.is_empty())
                })
                .count();
            (if stacked { scaling >= 2 } else { scaling >= 1 })
                && changes(step).iter().any(|c| {
                    let stat = &scenario["stats"][c["stat"]
                        .as_u64()
                        .map_or(usize::MAX, |i| usize::try_from(i).unwrap_or(usize::MAX))]["id"];
                    let declared = stat
                        .as_str()
                        .map(|id| &scenario["actions"][*action]["effects"][id]);
                    c["source"]["kind"] == "action" && declared != Some(&c["delta"])
                })
        })
}

/// Whether some event fired while an active status scaled its threshold.
fn scaled_event_fired() -> bool {
    steps_in_context()
        .iter()
        .any(|(scenario, _, before, step)| {
            let scaled = scaled_events(scenario, before);
            step["events"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|event| scaled.contains(&&event["id"]))
        })
}

/// The ids of the events whose threshold an active status of `before`
/// scales.
fn scaled_events<'a>(scenario: &'a Value, before: &Value) -> Vec<&'a Value> {
    active_statuses(scenario, before)
        .iter()
        .flat_map(|status| status["event_scaling"].as_array().into_iter().flatten())
        .flat_map(|entry| entry["events"].as_array().into_iter().flatten())
        .collect()
}

/// The fired events of `step` paired with the index of the outcome chosen
/// for them, skipping those without one.
fn chosen_event_outcomes(step: &Value) -> Vec<(&Value, u64)> {
    let events = step["events"].as_array().map_or(&[][..], Vec::as_slice);
    let outcomes = step["event_outcomes"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    events
        .iter()
        .zip(outcomes)
        .filter_map(|(event, outcome)| outcome.as_u64().map(|o| (event, o)))
        .collect()
}

/// Whether some action-outcome change records a delta other than the one
/// its outcome declares: it was scaled by an active status.
fn scaled_action_outcome_delta(steps: &[(Value, usize, Value, Value)]) -> bool {
    steps.iter().any(|(scenario, action, _, step)| {
        changes(step).iter().any(|c| {
            let index = |v: &Value| {
                v.as_u64()
                    .and_then(|i| usize::try_from(i).ok())
                    .unwrap_or(usize::MAX)
            };
            let stat = &scenario["stats"][index(&c["stat"])]["id"];
            let outcome = &scenario["actions"][*action]["outcomes"][index(&c["source"]["outcome"])];
            let declared = stat.as_str().map(|id| &outcome["effects"][id]);
            c["source"]["kind"] == "action_outcome" && declared != Some(&c["delta"])
        })
    })
}

fn changes(step: &Value) -> &[Value] {
    step["changes"].as_array().map_or(&[], Vec::as_slice)
}

#[test]
fn golden_set_covers_engine_features() {
    let steps = all_steps();
    let any = |pred: &dyn Fn(&Value) -> bool| steps.iter().any(|(_, step)| pred(step));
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
    // An ended episode always has an all-false mask, so a dead end is only
    // certain when the scenario has no failure condition that could hold.
    require(
        "a dead end (failure in a scenario without failure conditions)",
        steps
            .iter()
            .any(|(has_failure, s)| !has_failure && s["outcome"] == "failure"),
    );
    require(
        "an item owned more than once (passives scaled by count)",
        any(&|s| {
            s["state"]["items"]
                .as_array()
                .is_some_and(|items| items.iter().any(|n| n.as_u64() > Some(1)))
                && changes(s).iter().any(|c| c["source"]["kind"] == "passive")
        }),
    );
    require("a truncation", any(&|s| s["truncated"] == true));
    // Format version 2 statuses.
    let listed = |step: &Value, key: &str| step[key].as_array().is_some_and(|l| !l.is_empty());
    require(
        "a status passive change",
        any_change(&|c| c["source"]["kind"] == "status_passive"),
    );
    require("an applied status", any(&|s| listed(s, "applied")));
    require("a cleared status", any(&|s| listed(s, "cleared")));
    require("an expired status", any(&|s| listed(s, "expired")));
    require(
        "a status inactive at the start of a step, applied, then cleared in it",
        applied_then_cleared(),
    );
    require(
        "an action delta scaled by an active status",
        scaled_action_delta(false),
    );
    require(
        "an action delta scaled by two active statuses",
        scaled_action_delta(true),
    );
    require(
        "an event fired while an active status scaled it",
        scaled_event_fired(),
    );
    // Format version 2 feed.
    require(
        "a feed with an empty slot",
        any(&|s| {
            s["state"]["feed"]
                .as_array()
                .is_some_and(|feed| feed.contains(&json!(0)))
        }),
    );
    require(
        "a free reaction masked out because its card is not in the feed",
        free_reaction_masked_out(),
    );
    require(
        "a feed dealt on a step that ends the episode",
        any(&|s| s["terminated"] == true && s["state"]["feed"].is_array()),
    );
    assert!(
        missing.is_empty(),
        "golden set does not cover: {}",
        missing.join(", ")
    );
}

/// The format version 3 part of the coverage check, on consecutive states:
/// item effects lower an owned count (no earlier version can), and a
/// cooldown value is set by a fired event and later ticked down.
#[test]
fn golden_set_covers_version_3_features() {
    let mut missing = Vec::new();
    let mut require = |feature: &str, covered: bool| {
        if !covered {
            missing.push(feature.to_owned());
        }
    };
    let transitions = state_transitions();
    let lowered = |field: &str, before: &Value, after: &Value| {
        let (Some(before), Some(after)) = (before[field].as_array(), after[field].as_array())
        else {
            return false;
        };
        before
            .iter()
            .zip(after)
            .any(|(b, a)| a.as_u64() < b.as_u64())
    };
    let raised_from_zero = |before: &Value, after: &Value| {
        let (Some(before), Some(after)) = (
            before["cooldowns"].as_array(),
            after["cooldowns"].as_array(),
        ) else {
            return false;
        };
        before
            .iter()
            .zip(after)
            .any(|(b, a)| b.as_u64() == Some(0) && a.as_u64() > Some(0))
    };
    require(
        "an owned count lowered by item effects",
        transitions.iter().any(|(b, a)| lowered("items", b, a)),
    );
    require(
        "a cooldown value set by an event that fired",
        transitions.iter().any(|(b, a)| raised_from_zero(b, a)),
    );
    require(
        "a cooldown value ticked down",
        transitions.iter().any(|(b, a)| lowered("cooldowns", b, a)),
    );
    let steps = steps_in_context();
    let outcome_of = |step: &Value| step["action_outcome"].as_u64();
    require(
        "an applied action outcome",
        steps
            .iter()
            .any(|(_, _, _, step)| outcome_of(step).is_some()),
    );
    require(
        "an action with outcomes where every weight was 0",
        steps.iter().any(|(scenario, action, _, step)| {
            scenario["actions"][*action]["outcomes"].is_array() && outcome_of(step).is_none()
        }),
    );
    require(
        "an action outcome delta scaled by an active status",
        scaled_action_outcome_delta(&steps),
    );
    require(
        "an applied event outcome",
        steps
            .iter()
            .any(|(_, _, _, step)| !chosen_event_outcomes(step).is_empty()),
    );
    require(
        "an event outcome chosen while an active status scaled the event",
        steps.iter().any(|(scenario, _, before, step)| {
            let scaled = scaled_events(scenario, before);
            chosen_event_outcomes(step)
                .iter()
                .any(|(event, _)| scaled.contains(&&event["id"]))
        }),
    );
    missing.extend(deck_feature_gaps(&steps));
    assert!(
        missing.is_empty(),
        "golden set does not cover: {}",
        missing.join(", ")
    );
}

/// The deck features, among those of format version 3, that no golden step
/// covers.
fn deck_feature_gaps(steps: &[(Value, usize, Value, Value)]) -> Vec<String> {
    let fired_deck_events = |scenario: &Value, step: &Value| {
        let fired = step["events"].as_array().map_or(&[][..], Vec::as_slice);
        fired
            .iter()
            .filter(|event| is_deck_event(scenario, event))
            .count()
    };
    let features = [
        (
            "a deck event that fired",
            steps
                .iter()
                .any(|(scenario, _, _, step)| fired_deck_events(scenario, step) > 0),
        ),
        (
            "a step where no deck event fired although decks are declared",
            steps.iter().any(|(scenario, _, _, step)| {
                !scenario["decks"].as_array().is_none_or(Vec::is_empty)
                    && fired_deck_events(scenario, step) == 0
            }),
        ),
        (
            "a once deck event that fired",
            steps.iter().any(|(scenario, _, _, step)| {
                fired_deck_event_with(scenario, step, |e| e["once"] == true)
            }),
        ),
        (
            "a deck event with a cooldown that fired",
            steps.iter().any(|(scenario, _, _, step)| {
                fired_deck_event_with(scenario, step, |e| e["cooldown"].is_u64())
            }),
        ),
        (
            "a deck event with weight modifiers that fired",
            steps.iter().any(|(scenario, _, _, step)| {
                fired_deck_event_with(scenario, step, |e| e["weight_modifiers"].is_array())
            }),
        ),
        (
            "a deck event that chose an outcome",
            steps.iter().any(|(scenario, _, _, step)| {
                chosen_event_outcomes(step)
                    .iter()
                    .any(|(event, _)| is_deck_event(scenario, event))
            }),
        ),
    ];
    features
        .into_iter()
        .filter(|(_, covered)| !covered)
        .map(|(feature, _)| feature.to_owned())
        .collect()
}

/// Whether `step` fired a deck event of `scenario` whose declaration
/// satisfies `wanted`.
fn fired_deck_event_with(scenario: &Value, step: &Value, wanted: impl Fn(&Value) -> bool) -> bool {
    let fired = step["events"].as_array().map_or(&[][..], Vec::as_slice);
    fired.iter().any(|event| {
        scenario["events"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|e| e["id"] == event["id"] && e["deck"].is_string() && wanted(e))
    })
}

/// Whether `event` (a fired event of a step result) is a deck event of
/// `scenario`.
fn is_deck_event(scenario: &Value, event: &Value) -> bool {
    scenario["events"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|e| e["id"] == event["id"] && e["deck"].is_string())
}

/// The state before and after every recorded step of every golden file.
fn state_transitions() -> Vec<(Value, Value)> {
    GOLDEN
        .iter()
        .flat_map(|case| {
            let doc = golden::parse(case).unwrap_or_else(|err| panic!("{err}"));
            let states: Vec<Value> = std::iter::once(doc["initial"]["state"].clone())
                .chain(
                    doc["expected"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|step| step["state"].clone()),
                )
                .collect();
            states
                .windows(2)
                .map(|pair| (pair[0].clone(), pair[1].clone()))
                .collect::<Vec<_>>()
        })
        .collect()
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
        golden::check(case, &doc),
        Err(format!(
            "{}: step 1 (action {action}): state.stats[0]: expected {}, got {original}",
            case.name,
            original + 100
        ))
    );
}

/// Returns the golden file rewritten with freshly recorded values: the
/// header keys (`format`, `scenario_path`, `seed`, `actions`) are kept as
/// written, and `initial` and `expected` are replaced.
fn blessed(case: &golden::GoldenCase) -> Result<String, String> {
    let doc = golden::parse(case)?;
    let recorded = golden::record(case)?;
    let pretty = |value: &Value| {
        serde_json::to_string_pretty(value)
            .expect("JSON values serialize")
            .replace('\n', "\n  ")
    };
    let fields = [
        ("format", doc["format"].to_string()),
        ("scenario_path", doc["scenario_path"].to_string()),
        ("seed", doc["seed"].to_string()),
        ("actions", doc["actions"].to_string()),
        ("initial", pretty(&recorded["initial"])),
        ("expected", pretty(&recorded["expected"])),
    ];
    let body: Vec<String> = fields
        .iter()
        .map(|(key, value)| format!("  \"{key}\": {value}"))
        .collect();
    Ok(format!("{{\n{}\n}}\n", body.join(",\n")))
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
        let text = blessed(case).unwrap_or_else(|err| panic!("{err}"));
        let path = golden_dir().join(case.name);
        std::fs::write(&path, text)
            .unwrap_or_else(|err| panic!("cannot write {}: {err}", path.display()));
    }
}

/// Relabeling a version 1 document as `"2"` gives a valid version 2 document
/// that plays identically (`docs/scenario-format.md`, *Overview and
/// versioning*): every golden trajectory of a version 1 scenario replays
/// unchanged.
#[test]
fn golden_trajectories_replay_relabeled_as_version_2() {
    let replayed = replay_relabeled(&["1"], "2");
    assert!(replayed >= 6, "the version 1 goldens are still replayed");
}

/// The same holds for a version 1 or 2 document relabeled `"3"`: every
/// golden trajectory of such a scenario replays unchanged.
#[test]
fn golden_trajectories_replay_relabeled_as_version_3() {
    let replayed = replay_relabeled(&["1", "2"], "3");
    assert!(
        replayed >= 9,
        "the version 1 and 2 goldens are still replayed"
    );
}

/// Replays every golden trajectory whose scenario has one of the versions
/// `from`, with the scenario relabeled `to`, and returns how many were
/// replayed. Panics with every difference found.
fn replay_relabeled(from: &[&str], to: &str) -> usize {
    let cases: Vec<(&golden::GoldenCase, Value)> = GOLDEN
        .iter()
        .map(|case| {
            let scenario: Value =
                serde_json::from_str(case.scenario).expect("fixture scenario is JSON");
            (case, scenario)
        })
        .filter(|(_, scenario)| from.iter().any(|v| scenario["schema_version"] == *v))
        .collect();
    let replayed = cases.len();
    let failures: Vec<String> = cases
        .into_iter()
        .filter_map(|(case, mut scenario)| {
            scenario["schema_version"] = json!(to);
            let relabeled = golden::GoldenCase {
                scenario: Box::leak(scenario.to_string().into_boxed_str()),
                ..*case
            };
            golden::parse(&relabeled)
                .and_then(|doc| golden::check(&relabeled, &doc))
                .err()
        })
        .collect();
    assert!(
        failures.is_empty(),
        "golden trajectories relabeled as {to:?} differ:\n{}",
        failures.join("\n")
    );
    replayed
}
