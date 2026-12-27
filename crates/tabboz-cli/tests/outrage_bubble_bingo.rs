//! The uncle's bingo of `scenarios/outrage_bubble.json`: once the player has
//! found the card, each of five phrases ticks its own box, once, and the
//! family calls the bingo when the fifth box is ticked, never before and
//! never twice. The rollouts play random actions, but say a phrase whenever
//! they can: random play alone seldom fills the card.

use std::fs;
use std::num::NonZeroU32;
use std::path::Path;

use serde_json::Value;
use tabboz_core::{Rng, Scenario, SimulationEngine};

/// Number of seeded rollouts.
const ROLLOUTS: u64 = 150;

/// Each phrase, with the box it ticks.
const PHRASES: [(&str, &str); 5] = [
    ("seasons_phrase", "bingo_seasons"),
    ("street_games_phrase", "bingo_street_games"),
    ("lazy_youth_phrase", "bingo_lazy_youth"),
    ("all_fields_phrase", "bingo_all_fields"),
    ("better_worse_phrase", "bingo_better_worse"),
];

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
fn the_fifth_phrase_calls_the_bingo_once() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/outrage_bubble.json");
    let text = fs::read_to_string(path).expect("the scenario is readable");
    let json: Value = serde_json::from_str(&text).expect("the scenario is JSON");
    let phrases = PHRASES.map(|(action, item)| {
        (
            index_of(&json, "actions", action),
            index_of(&json, "items", item),
        )
    });
    let card = index_of(&json, "statuses", "bingo_card");
    let pending = index_of(&json, "stats", "pending");
    let scenario = Scenario::from_json_str(&text).expect("the scenario loads");

    let mut called = 0_u64;
    let mut called_at_once = 0;
    for seed in 0..ROLLOUTS {
        let mut engine = SimulationEngine::new(scenario.clone());
        engine.reset(seed);
        // The policy has its own stream, so it never touches the game's PRNG.
        let mut policy = Rng::with_stream(seed, 7);
        let mut ticked = [false; PHRASES.len()];
        let mut over = false;
        while !engine.state().is_ended() {
            let legal = engine.legal_actions();
            let bound = u32::try_from(legal.len())
                .ok()
                .and_then(NonZeroU32::new)
                .expect("a running game has a legal action");
            let random = legal[policy.next_below(bound) as usize];
            let said = phrases
                .iter()
                .position(|(action, _)| legal.contains(action));
            if let Some(i) = said {
                assert!(
                    engine.state().statuses()[card] > 0,
                    "seed {seed}: a phrase needs the card"
                );
                assert!(!ticked[i], "seed {seed}: {} twice", PHRASES[i].0);
                ticked[i] = true;
            }
            let full = ticked.iter().all(|t| *t);
            let result = engine
                .step(said.map_or(random, |i| phrases[i].0))
                .expect("a legal action steps");

            let bingo = result
                .events()
                .iter()
                .any(|event| event.id().as_str() == "uncle_bingo_win");
            if bingo {
                assert!(full && !over, "seed {seed}: a bingo out of turn");
                over = true;
                called += 1;
                called_at_once += u32::from(said.is_some());
                assert_eq!(engine.state().statuses()[card], 0, "the card is put away");
                assert!(
                    engine.state().stats()[pending] > 0 && !engine.legal_actions().is_empty(),
                    "seed {seed}: the player answers the bingo"
                );
            } else if full && !over && !engine.state().is_ended() {
                // Only another open encounter delays the bingo.
                assert!(
                    engine.state().stats()[pending] > 0,
                    "seed {seed}: a full card without a bingo"
                );
            }
            // The player's boxes show the phrases said, until the bingo.
            for (i, (_, item)) in phrases.iter().enumerate() {
                assert_eq!(
                    engine.state().items()[*item] > 0,
                    ticked[i] && !over,
                    "seed {seed}: box {}",
                    PHRASES[i].1,
                );
            }
        }
    }
    // The posts of the missing phrases are dealt often enough that most of
    // these games fill the card.
    assert!(
        called > ROLLOUTS / 2 && called_at_once > 0,
        "bingos: {called}, {called_at_once} on the fifth phrase"
    );
}
