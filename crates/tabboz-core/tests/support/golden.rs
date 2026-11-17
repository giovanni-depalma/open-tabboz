//! Replays the golden trajectories in `tests/golden/*.json`.
//!
//! The golden files and their fixture scenarios are embedded at compile time,
//! and this module performs no I/O, so the `wasm32-unknown-unknown` tests can
//! include it with `#[path]` and check the same contract with the same code.
//! The file format is documented in `tests/golden/README.md`.

use serde_json::{Map, Value, json};
use tabboz_core::{Scenario, SimulationEngine};

/// The `format` version this module reads and writes.
pub const FORMAT: u64 = 1;

/// One golden trajectory and the scenario (a fixture or a shipped one) it
/// replays.
pub struct GoldenCase {
    /// File name of the golden file inside `tests/golden/`.
    pub name: &'static str,
    /// The golden file's text.
    pub golden: &'static str,
    /// The scenario path, relative to `tests/golden/`, that the golden file
    /// must declare as `scenario_path`.
    pub scenario_path: &'static str,
    /// The scenario file's text.
    pub scenario: &'static str,
}

macro_rules! case {
    ($name:literal, $scenario:literal) => {
        GoldenCase {
            name: $name,
            golden: include_str!(concat!("../../../../tests/golden/", $name)),
            scenario_path: $scenario,
            scenario: include_str!(concat!("../../../../tests/golden/", $scenario)),
        }
    };
}

/// Every golden trajectory. `golden_list_matches_directory` checks this list
/// against the directory, so a new file cannot be skipped by accident.
pub const GOLDEN: &[GoldenCase] = &[
    case!("dead_end.json", "scenarios/golden_dead_end.json"),
    case!("decks_mixed.json", "scenarios/golden_decks.json"),
    case!("feed_dealing.json", "scenarios/golden_feed.json"),
    case!(
        "long_road_truncation.json",
        "scenarios/golden_long_road.json"
    ),
    case!("market_gamble.json", "scenarios/golden_market.json"),
    case!("memory_item_effects.json", "scenarios/golden_memory.json"),
    case!("outcomes_mixed.json", "scenarios/golden_outcomes.json"),
    case!("market_victory.json", "scenarios/golden_market.json"),
    case!("storm_failure.json", "scenarios/golden_storm.json"),
    case!("scaling_stacked.json", "scenarios/golden_scaling.json"),
    case!("statuses_mixed.json", "scenarios/golden_statuses.json"),
    case!(
        "tabboz_1997_study_failure.json",
        "../../scenarios/tabboz_1997.json"
    ),
];

/// The inputs of a golden file: everything except the recorded values.
struct Inputs {
    seed: u64,
    actions: Vec<usize>,
}

/// Parses the golden file and checks its header against the case.
///
/// # Errors
///
/// Returns a message naming the file when the text is not JSON, the format
/// is unknown, or a header key is missing or malformed.
pub fn parse(case: &GoldenCase) -> Result<Value, String> {
    let doc: Value = serde_json::from_str(case.golden)
        .map_err(|err| format!("{}: invalid JSON: {err}", case.name))?;
    if doc["format"].as_u64() != Some(FORMAT) {
        return Err(format!(
            "{}: format: expected {FORMAT}, got {}",
            case.name, doc["format"]
        ));
    }
    if doc["scenario_path"].as_str() != Some(case.scenario_path) {
        return Err(format!(
            "{}: scenario_path: expected {:?}, got {}",
            case.name, case.scenario_path, doc["scenario_path"]
        ));
    }
    Ok(doc)
}

fn inputs(name: &str, doc: &Value) -> Result<Inputs, String> {
    let seed = doc["seed"]
        .as_str()
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| format!("{name}: seed: expected a decimal u64 string"))?;
    let actions = doc["actions"]
        .as_array()
        .ok_or_else(|| format!("{name}: actions: expected an array"))?
        .iter()
        .map(|action| action.as_u64().and_then(|a| usize::try_from(a).ok()))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| format!("{name}: actions: expected action indices"))?;
    Ok(Inputs { seed, actions })
}

/// Runs the engine on the case's inputs and returns the recorded values, as
/// `{"initial": ..., "expected": [...]}`.
///
/// # Errors
///
/// Returns a message when the golden file or the scenario is malformed, or
/// when the engine rejects one of the actions.
pub fn record(case: &GoldenCase) -> Result<Value, String> {
    let doc = parse(case)?;
    let Inputs { seed, actions } = inputs(case.name, &doc)?;
    let scenario = Scenario::from_json_str(case.scenario)
        .map_err(|err| format!("{}: {}: {err}", case.name, case.scenario_path))?;
    let mut engine = SimulationEngine::new(scenario);
    engine.reset(seed);
    let initial = json!({
        "state": serde_json::to_value(engine.state()).map_err(|err| err.to_string())?,
        "action_mask": engine.action_mask(),
    });
    let mut expected = Vec::with_capacity(actions.len());
    for (step, &action) in actions.iter().enumerate() {
        let result = engine.step(action).map_err(|err| {
            format!(
                "{}: step {step} (action {action}): engine rejected the action: {err}",
                case.name
            )
        })?;
        let Value::Object(mut entry) =
            serde_json::to_value(&result).map_err(|err| err.to_string())?
        else {
            return Err(format!("{}: a step result is not a JSON object", case.name));
        };
        let state = serde_json::to_value(engine.state()).map_err(|err| err.to_string())?;
        entry.insert("state".to_owned(), state);
        entry.insert("action_mask".to_owned(), json!(engine.action_mask()));
        expected.push(Value::Object(entry));
    }
    Ok(json!({ "initial": initial, "expected": expected }))
}

/// Replays the case and compares every recorded value with `doc`, the golden
/// file as returned by [`parse`].
///
/// # Errors
///
/// Returns the first difference, naming the file, the step, the action, the
/// JSON path, and both values.
pub fn check(case: &GoldenCase, doc: &Value) -> Result<(), String> {
    let Inputs { actions, .. } = inputs(case.name, doc)?;
    let actual = record(case)?;
    if let Some(diff) = first_diff("", &doc["initial"], &actual["initial"]) {
        return Err(format!("{}: initial: {diff}", case.name));
    }
    let want = doc["expected"]
        .as_array()
        .ok_or_else(|| format!("{}: expected: not an array", case.name))?;
    let got = actual["expected"]
        .as_array()
        .ok_or_else(|| format!("{}: recorded expected is not an array", case.name))?;
    for (step, (action, (want, got))) in actions.iter().zip(want.iter().zip(got)).enumerate() {
        if let Some(diff) = first_diff("", want, got) {
            return Err(format!(
                "{}: step {step} (action {action}): {diff}",
                case.name
            ));
        }
    }
    if want.len() != got.len() {
        return Err(format!(
            "{}: expected: {} recorded steps for {} actions, got {}",
            case.name,
            want.len(),
            actions.len(),
            got.len()
        ));
    }
    Ok(())
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_owned()
    } else {
        format!("{path}.{key}")
    }
}

fn describe(path: &str) -> &str {
    if path.is_empty() { "(root)" } else { path }
}

/// Returns the first difference between two JSON values, as
/// `"<path>: expected <value>, got <value>"`, or `None` when they are equal.
///
/// Numbers are compared exactly, with no tolerance: the engine's output is
/// bit-identical on every platform, so any difference is a real one.
pub fn first_diff(path: &str, expected: &Value, actual: &Value) -> Option<String> {
    match (expected, actual) {
        (Value::Object(want), Value::Object(got)) => diff_objects(path, want, got),
        (Value::Array(want), Value::Array(got)) => {
            for (i, (want, got)) in want.iter().zip(got).enumerate() {
                if let Some(diff) = first_diff(&format!("{path}[{i}]"), want, got) {
                    return Some(diff);
                }
            }
            (want.len() != got.len()).then(|| {
                format!(
                    "{}: expected an array of length {}, got length {}",
                    describe(path),
                    want.len(),
                    got.len()
                )
            })
        }
        _ => (expected != actual)
            .then(|| format!("{}: expected {expected}, got {actual}", describe(path))),
    }
}

fn diff_objects(path: &str, want: &Map<String, Value>, got: &Map<String, Value>) -> Option<String> {
    for (key, want) in want {
        let path = join(path, key);
        match got.get(key) {
            Some(got) => {
                if let Some(diff) = first_diff(&path, want, got) {
                    return Some(diff);
                }
            }
            None => return Some(format!("{path}: expected {want}, got nothing")),
        }
    }
    got.iter()
        .find(|(key, _)| !want.contains_key(*key))
        .map(|(key, got)| format!("{}: expected nothing, got {got}", join(path, key)))
}
