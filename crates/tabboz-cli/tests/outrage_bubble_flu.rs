//! The flu arc of `scenarios/outrage_bubble.json`: the flu reaches the town,
//! then the family, then it passes, each once and in this order. What the
//! player shared decides how the last two are told: the hidden flag
//! `flu_rumours` is raised by sharing a flu hoax and lowered by reading the
//! article, or by taking the post back.

use std::fs;
use std::num::NonZeroU32;
use std::path::Path;

use serde_json::Value;
use tabboz_core::{Rng, Scenario, SimulationEngine};

/// Number of seeded random rollouts.
const ROLLOUTS: u64 = 200;

/// The events of the arc, in the order they must fire.
const ARC: [&str; 3] = ["flu_arrives", "flu_in_the_family", "flu_passes"];

/// The actions that leave a flu hoax of the player around.
const SPREADS: [&str; 3] = ["flu_share", "video_share", "post_just_a_cold"];

/// The actions that leave none.
const CLEARS: [&str; 3] = ["flu_read", "ask_a_real_question", "take_back_the_flu_post"];

#[test]
fn what_the_player_shares_decides_how_the_flu_is_told() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/outrage_bubble.json");
    let text = fs::read_to_string(path).expect("the scenario is readable");
    let json: Value = serde_json::from_str(&text).expect("the scenario is JSON");
    let rumours = json["stats"]
        .as_array()
        .and_then(|stats| stats.iter().position(|stat| stat["id"] == "flu_rumours"))
        .expect("the scenario declares flu_rumours");
    let scenario = Scenario::from_json_str(&text).expect("the scenario loads");

    // Times each outcome of the last two events of the arc was told, and
    // times each action was taken: the test must not pass by never looking.
    let mut told = [[0_u32; 2]; 2];
    let mut spread = [0_u32; SPREADS.len()];
    let mut cleared = [0_u32; CLEARS.len()];
    for seed in 0..ROLLOUTS {
        let mut engine = SimulationEngine::new(scenario.clone());
        engine.reset(seed);
        // The policy has its own stream, so it never touches the game's PRNG.
        let mut policy = Rng::with_stream(seed, 7);
        let mut stage = 0;
        while !engine.state().is_ended() {
            let legal = engine.legal_actions();
            let bound = u32::try_from(legal.len())
                .ok()
                .and_then(NonZeroU32::new)
                .expect("a running game has a legal action");
            let pick = legal[policy.next_below(bound) as usize];
            let before = engine.state().stats()[rumours];
            let result = engine.step(pick).expect("a legal action steps");
            let after = engine.state().stats()[rumours];

            let action = json["actions"][pick]["id"].as_str().expect("an id");
            let expected = if let Some(i) = SPREADS.iter().position(|id| *id == action) {
                spread[i] += 1;
                1
            } else if let Some(i) = CLEARS.iter().position(|id| *id == action) {
                cleared[i] += 1;
                0
            } else {
                before
            };
            assert_eq!(after, expected, "seed {seed}: flu_rumours after {action}");

            for (k, event) in result.events().iter().enumerate() {
                let Some(position) = ARC.iter().position(|id| *id == event.id().as_str()) else {
                    continue;
                };
                assert_eq!(position, stage, "seed {seed}: {} fires", ARC[position]);
                stage += 1;
                if position > 0 {
                    let outcome = result
                        .event_outcomes()
                        .and_then(|outcomes| outcomes[k])
                        .expect("the event tells one of its outcomes");
                    // The first outcome is for whoever left a hoax around.
                    assert_eq!(outcome == 0, after == 1, "seed {seed}: {}", ARC[position]);
                    told[position - 1][outcome] += 1;
                }
            }
        }
    }
    assert!(told.iter().flatten().all(|n| *n > 0), "told: {told:?}");
    assert!(spread.iter().all(|n| *n > 0), "spread: {spread:?}");
    assert!(cleared.iter().all(|n| *n > 0), "cleared: {cleared:?}");
}
