//! Smoke test of `scenarios/outrage_bubble.json`: the observable status
//! `on_hold` mirrors the hidden stat `pending`, which holds the open
//! encounter. The reactions require `on_hold == 0` instead of
//! `pending == 0`, so legality is unchanged only while the two agree after
//! every step. The reminder event `someone_is_waiting` names the open
//! encounter through one outcome per `pending` value.
//!
//! Random play rarely reaches the rank of some encounters, so a second set
//! of rollouts prefers the radio phone-in, which raises the rank, whenever
//! it is legal.

use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tabboz_core::{Rng, Scenario, SimulationEngine};

/// Number of seeded random rollouts.
const ROLLOUTS: u64 = 200;

/// Number of seeded rollouts that prefer [`PREFERRED`] whenever it is legal.
const PREFERRING_ROLLOUTS: u64 = 100;

/// The action the preferring rollouts take whenever it is legal: it raises
/// the rank that the later encounters need.
const PREFERRED: &str = "radio_call";

fn scenario_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/outrage_bubble.json")
}

/// Index of the entry with `id` in the top-level array `field`.
fn index_of(json: &Value, field: &str, id: &str) -> usize {
    json[field]
        .as_array()
        .unwrap_or_else(|| panic!("{field} is an array"))
        .iter()
        .position(|entry| entry["id"] == id)
        .unwrap_or_else(|| panic!("{field} declares {id:?}"))
}

#[test]
fn outrage_bubble_on_hold_mirrors_pending() {
    let text = fs::read_to_string(scenario_path()).expect("the scenario is readable");
    let json: Value = serde_json::from_str(&text).expect("the scenario is JSON");
    let pending = index_of(&json, "stats", "pending");
    let on_hold = index_of(&json, "statuses", "on_hold");
    let preferred = index_of(&json, "actions", PREFERRED);
    let scenario = Scenario::from_json_str(&text).expect("the scenario loads");

    // Which `pending` values were opened, and which reminder outcomes were
    // chosen, so that a rebalance can't silently drop an encounter.
    let encounters = usize::try_from(json["stats"][pending]["max"].as_u64().expect("an int max"))
        .expect("max fits usize");
    let mut opened = vec![false; encounters];
    let mut reminded = vec![false; encounters];
    let runs = (0..ROLLOUTS)
        .map(|seed| (seed, None))
        .chain((0..PREFERRING_ROLLOUTS).map(|seed| (seed, Some(preferred))));
    for (seed, prefer) in runs {
        let mut engine = SimulationEngine::new(scenario.clone());
        engine.reset(seed);
        // The policy has its own stream, so it never touches the game's PRNG.
        let mut policy = Rng::with_stream(seed, 7);
        while !engine.state().is_ended() {
            let legal = engine.legal_actions();
            let bound = u32::try_from(legal.len())
                .ok()
                .and_then(NonZeroU32::new)
                .expect("a running game has a legal action");
            let random = legal[policy.next_below(bound) as usize];
            let pick = prefer.filter(|a| legal.contains(a)).unwrap_or(random);
            let result = engine.step(pick).expect("a legal action steps");
            let state = engine.state();
            let outcomes = result.event_outcomes().unwrap_or(&[]);
            for (k, event) in result.events().iter().enumerate() {
                if event.id().as_str() == "someone_is_waiting" {
                    // Outcome `n - 1` names the encounter with `pending == n`,
                    // and no encounter opens on a step where one is open.
                    let expected = usize::try_from(state.stats()[pending] - 1).ok();
                    assert_eq!(
                        outcomes.get(k).copied().flatten(),
                        expected,
                        "seed {seed}, step {}: reminder outcome",
                        state.step(),
                    );
                    if let Some(n) = expected {
                        reminded[n] = true;
                    }
                }
            }
            let open = state.stats()[pending] > 0;
            let held = state.statuses()[on_hold] > 0;
            assert_eq!(
                open,
                held,
                "seed {seed}, step {}: pending = {}, on_hold = {}",
                state.step(),
                state.stats()[pending],
                state.statuses()[on_hold],
            );
            if let Ok(n) = usize::try_from(state.stats()[pending] - 1) {
                opened[n] = true;
            }
        }
    }
    let missing = |seen: &[bool]| -> Vec<usize> {
        seen.iter()
            .enumerate()
            .filter(|(_, s)| !**s)
            .map(|(n, _)| n + 1)
            .collect()
    };
    assert_eq!(
        missing(&opened),
        Vec::<usize>::new(),
        "pending values never opened"
    );
    assert_eq!(
        missing(&reminded),
        Vec::<usize>::new(),
        "pending values never reminded"
    );
}
