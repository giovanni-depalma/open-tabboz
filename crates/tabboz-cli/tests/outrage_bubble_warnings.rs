//! Smoke test of `scenarios/outrage_bubble.json`: every failure ending is
//! announced by a warning event on an earlier step, so that a player who
//! plays fast learns the danger before losing to it (issue #248). The echo
//! chamber has its own warnings (`echo_starts`, `echo_final_warning`), which
//! random play does not reach.
//!
//! One case is exempt: a tax notice is a deck card, and decks resolve after
//! the independent events, so a notice that arrives on the step before a
//! bankruptcy cannot be warned about earlier than the bankruptcy itself.

use std::collections::BTreeMap;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use tabboz_core::{Rng, Scenario, SimulationEngine};

/// Number of seeded random rollouts.
const ROLLOUTS: u64 = 300;

/// Each failure ending event, with the warning events that announce it.
const WARNINGS: [(&str, &[&str]); 4] = [
    ("coronary_collapse", &["heart_warning_starts"]),
    (
        "bankruptcy",
        &["bankruptcy_warning_starts", "broke_warning_starts"],
    ),
    (
        "isolation",
        &["family_warning_starts", "family_blocked_starts"],
    ),
    ("national_meme", &["meme_warning_starts"]),
];

/// The deck card that brings the tax notice the bankruptcy needs.
const TAX_NOTICE: &str = "car_tax_notice";

fn scenario_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/outrage_bubble.json")
}

#[test]
fn outrage_bubble_warns_before_each_failure_ending() {
    let text = fs::read_to_string(scenario_path()).expect("the scenario is readable");
    let scenario = Scenario::from_json_str(&text).expect("the scenario loads");

    // How many games ended in each failure ending, so that a rebalance
    // can't make the test pass by never reaching one.
    let mut reached: BTreeMap<&str, u32> = BTreeMap::new();
    for seed in 0..ROLLOUTS {
        let mut engine = SimulationEngine::new(scenario.clone());
        engine.reset(seed);
        // The policy has its own stream, so it never touches the game's PRNG.
        let mut policy = Rng::with_stream(seed, 7);
        // The events of every step, in order.
        let mut steps: Vec<Vec<String>> = Vec::new();
        while !engine.state().is_ended() {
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
        }
        let Some((last, earlier)) = steps.split_last() else {
            continue;
        };
        for (ending, warnings) in WARNINGS {
            if !last.iter().any(|event| event == ending) {
                continue;
            }
            *reached.entry(ending).or_default() += 1;
            let notice_just_arrived = ending == "bankruptcy"
                && earlier
                    .last()
                    .is_some_and(|events| events.iter().any(|event| event == TAX_NOTICE));
            let warned = earlier
                .iter()
                .flatten()
                .any(|event| warnings.contains(&event.as_str()));
            assert!(
                warned || notice_just_arrived,
                "seed {seed}: {ending} at step {} without an earlier {warnings:?}",
                steps.len(),
            );
        }
    }
    for (ending, _) in WARNINGS {
        assert!(
            reached.get(ending).copied().unwrap_or(0) > 0,
            "no rollout ended in {ending}: the test checks nothing for it",
        );
    }
}
