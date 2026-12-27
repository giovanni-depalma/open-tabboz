//! Smoke test of `scenarios/outrage_bubble.json`: every failure ending is
//! announced by a warning event on an earlier step, so that a player who
//! plays fast learns the danger before losing to it (issue #248). The echo
//! chamber has its own warnings (`echo_starts`, `echo_final_warning`), which
//! random play does not reach.
//!
//! Bankruptcy has a stricter rule: a single purchase or fine can empty the
//! account from any balance, so the warning must still be active when the last
//! step begins, and a player whose first warning comes with an empty account
//! has a few turns to react (issue #295).

use std::collections::BTreeMap;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tabboz_core::{Rng, Scenario, SimulationEngine};

/// Number of seeded random rollouts.
const ROLLOUTS: u64 = 300;

/// Each failure ending event, with the warning events that announce it.
const WARNINGS: [(&str, &[&str]); 4] = [
    ("coronary_collapse", &["heart_warning_starts"]),
    ("bankruptcy", &["bankruptcy_warning_starts"]),
    (
        "isolation",
        &["family_warning_starts", "family_blocked_starts"],
    ),
    ("national_meme", &["meme_warning_starts"]),
];

/// The status that must be active when the step of a bankruptcy begins.
const BANKRUPTCY_WARNING: &str = "bankruptcy_warning";

/// The timed status that holds the seizure back when the first warning comes
/// with an empty account.
const EMPTY_ACCOUNT: &str = "empty_account";

fn scenario_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/outrage_bubble.json")
}

#[test]
fn outrage_bubble_warns_before_each_failure_ending() {
    let text = fs::read_to_string(scenario_path()).expect("the scenario is readable");
    let json: Value = serde_json::from_str(&text).expect("the scenario is JSON");
    let status_index = |id: &str| {
        json["statuses"]
            .as_array()
            .expect("statuses is an array")
            .iter()
            .position(|status| status["id"] == id)
            .unwrap_or_else(|| panic!("the scenario declares the status {id}"))
    };
    let bankruptcy_warning = status_index(BANKRUPTCY_WARNING);
    let empty_account = status_index(EMPTY_ACCOUNT);
    let scenario = Scenario::from_json_str(&text).expect("the scenario loads");

    // How many games ended in each failure ending, so that a rebalance
    // can't make the test pass by never reaching one.
    let mut reached: BTreeMap<&str, u32> = BTreeMap::new();
    // How many games were warned with an empty account and got the extra turns.
    let mut held_back = 0;
    for seed in 0..ROLLOUTS {
        let mut engine = SimulationEngine::new(scenario.clone());
        engine.reset(seed);
        // The policy has its own stream, so it never touches the game's PRNG.
        let mut policy = Rng::with_stream(seed, 7);
        // The events of every step, in order.
        let mut steps: Vec<Vec<String>> = Vec::new();
        // Whether the bankruptcy warning was active when the last step began.
        let mut warning_was_active = false;
        // The step of the last warning that came with an empty account.
        let mut grace_step = None;
        while !engine.state().is_ended() {
            warning_was_active = engine.state().statuses()[bankruptcy_warning] > 0;
            let legal = engine.legal_actions();
            let bound = u32::try_from(legal.len())
                .ok()
                .and_then(NonZeroU32::new)
                .expect("a running game has a legal action");
            let pick = legal[policy.next_below(bound) as usize];
            let result = engine.step(pick).expect("a legal action steps");
            steps.push(
                result
                    .events()
                    .iter()
                    .map(|event| event.id().as_str().to_owned())
                    .collect(),
            );
            if steps.last().is_some_and(|events| {
                events
                    .iter()
                    .any(|event| event == "bankruptcy_warning_starts")
            }) && engine.state().statuses()[empty_account] > 0
            {
                grace_step = Some(steps.len());
            }
        }
        held_back += u32::from(grace_step.is_some());
        let Some((last, earlier)) = steps.split_last() else {
            continue;
        };
        for (ending, warnings) in WARNINGS {
            if !last.iter().any(|event| event == ending) {
                continue;
            }
            *reached.entry(ending).or_default() += 1;
            let warned = earlier
                .iter()
                .flatten()
                .any(|event| warnings.contains(&event.as_str()));
            if let (true, Some(step)) = (ending == "bankruptcy", grace_step) {
                assert!(
                    steps.len() > step + 3,
                    "seed {seed}: bankruptcy at step {} after the warning of step {step}",
                    steps.len(),
                );
            }
            assert!(
                warned && (ending != "bankruptcy" || warning_was_active),
                "seed {seed}: {ending} at step {} without an earlier {warnings:?}",
                steps.len(),
            );
        }
    }
    assert!(held_back > 0, "no rollout was warned with an empty account");
    for (ending, _) in WARNINGS {
        assert!(
            reached.get(ending).copied().unwrap_or(0) > 0,
            "no rollout ended in {ending}: the test checks nothing for it",
        );
    }
}
