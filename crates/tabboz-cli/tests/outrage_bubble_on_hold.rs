//! Smoke test of `scenarios/outrage_bubble.json`: the observable status
//! `on_hold` mirrors the hidden stat `pending`, which holds the open
//! encounter. The reactions require `on_hold == 0` instead of
//! `pending == 0`, so legality is unchanged only while the two agree after
//! every step.

use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tabboz_core::{Rng, Scenario, SimulationEngine};

/// Number of seeded random rollouts.
const ROLLOUTS: u64 = 200;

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
    let scenario = Scenario::from_json_str(&text).expect("the scenario loads");

    let mut open_steps = 0_u64;
    for seed in 0..ROLLOUTS {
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
            let pick = legal[policy.next_below(bound) as usize];
            engine.step(pick).expect("a legal action steps");
            let state = engine.state();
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
            open_steps += u64::from(open);
        }
    }
    assert!(open_steps > 0, "no rollout opened an encounter");
}
