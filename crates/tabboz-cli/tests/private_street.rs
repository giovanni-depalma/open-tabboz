//! Smoke tests of `scenarios/private_street.json` (issue #302): every failure
//! ending is announced by its warning on an earlier step, and the feed deals
//! to each day of the week only the cards of that day.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tabboz_core::{Rng, Scenario, SimulationEngine};

/// Number of seeded random rollouts.
const ROLLOUTS: u64 = 600;

/// Each failure ending event, with the warning event that announces it.
const WARNINGS: [(&str, &str); 4] = [
    ("unmasked", "suspicion_warning_starts"),
    ("human_meme", "cringe_warning_starts"),
    ("studio_locked", "rent_warning_starts"),
    ("law_firm", "patience_warning_starts"),
];

/// The card that can be dealt on any day, so that the feed is never empty.
const ANY_DAY: &str = "mom_comment";

/// The turns of a week.
const DAYS: usize = 5;

fn load() -> (Value, Scenario) {
    let path: PathBuf =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/private_street.json");
    let text = fs::read_to_string(path).expect("the scenario is readable");
    let json = serde_json::from_str(&text).expect("the scenario is JSON");
    let scenario = Scenario::from_json_str(&text).expect("the scenario loads");
    (json, scenario)
}

/// Plays one random game. `on_turn` sees the engine before every step; the
/// result is the ids of the events of every step, in order.
fn random_game(
    scenario: &Scenario,
    seed: u64,
    mut on_turn: impl FnMut(&SimulationEngine),
) -> Vec<Vec<String>> {
    let mut engine = SimulationEngine::new(scenario.clone());
    engine.reset(seed);
    // The policy has its own stream, so it never touches the game's PRNG.
    let mut policy = Rng::with_stream(seed, 7);
    let mut steps = Vec::new();
    while !engine.state().is_ended() {
        on_turn(&engine);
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
    steps
}

#[test]
fn private_street_warns_before_each_failure_ending() {
    let (_, scenario) = load();
    // How many games ended in each failure ending, so that a rebalance
    // can't make the test pass by never reaching one.
    let mut reached: BTreeMap<&str, u32> = BTreeMap::new();
    for seed in 0..ROLLOUTS {
        let steps = random_game(&scenario, seed, |_| {});
        let (last, earlier) = steps.split_last().expect("a game has a step");
        for (ending, warning) in WARNINGS {
            if !last.iter().any(|event| event == ending) {
                continue;
            }
            *reached.entry(ending).or_default() += 1;
            assert!(
                earlier.iter().flatten().any(|event| event == warning),
                "seed {seed}: {ending} at step {} without an earlier {warning}",
                steps.len(),
            );
        }
    }
    for (ending, _) in WARNINGS {
        assert!(
            reached.contains_key(ending),
            "no rollout ended in {ending}: the test checks nothing for it",
        );
    }
}

#[test]
fn private_street_deals_each_day_its_own_cards() {
    let (json, scenario) = load();
    let cards: Vec<&str> = json["cards"]
        .as_array()
        .expect("cards is an array")
        .iter()
        .map(|card| card["id"].as_str().expect("a card has an id"))
        .collect();
    // The days on which each card was dealt.
    let mut days: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    for seed in 0..ROLLOUTS {
        let mut turn = 0;
        random_game(&scenario, seed, |engine| {
            for slot in engine.state().feed() {
                let card = usize::try_from(*slot)
                    .ok()
                    .and_then(|slot| slot.checked_sub(1))
                    .unwrap_or_else(|| panic!("seed {seed}, turn {turn}: an empty feed slot"));
                days.entry(cards[card]).or_default().insert(turn % DAYS);
            }
            turn += 1;
        });
    }
    let mut covered: BTreeSet<usize> = BTreeSet::new();
    for card in cards {
        let dealt = days
            .get(card)
            .unwrap_or_else(|| panic!("{card} was never dealt"));
        if card != ANY_DAY {
            assert_eq!(dealt.len(), 1, "{card} was dealt on the days {dealt:?}");
            covered.extend(dealt.iter().copied());
        }
    }
    assert_eq!(covered.len(), DAYS, "a day of the week has no card");
}
