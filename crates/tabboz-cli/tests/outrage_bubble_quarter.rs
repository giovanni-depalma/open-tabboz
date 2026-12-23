//! The end of the quarter in `scenarios/outrage_bubble.json`: a game that
//! reaches day 90 ends with exactly one of the outcomes of `time_up`, chosen
//! by how the three months went. The final states are built by hand: that
//! real games reach each ending is checked with rollouts, not here.

use std::fs;
use std::num::NonZeroU32;
use std::path::Path;

use serde_json::Value;
use tabboz_core::{GameState, Rng, Scenario, SimulationEngine, Status};

/// The outcomes of `time_up`, in declaration order: how each text starts.
const ENDINGS: [&str; 6] = [
    "Nonno a tempo pieno.",
    "Candidato mancato.",
    "Celebrità di quartiere.",
    "Al verde ma fiero.",
    "L'oracolo del bar.",
    "Tutto come prima.",
];

/// The stats the ending depends on.
#[derive(Debug, Clone, Copy)]
struct Quarter {
    rank: i64,
    family_ties: i64,
    fervor: i64,
    money: i64,
}

impl Quarter {
    /// The ending this quarter deserves: the first that applies.
    fn ending(self) -> &'static str {
        if self.family_ties >= 18 && self.fervor <= 50 {
            ENDINGS[0]
        } else if self.rank == 4 {
            ENDINGS[1]
        } else if self.rank == 3 {
            ENDINGS[2]
        } else if self.money <= 60 {
            ENDINGS[3]
        } else if self.rank >= 1 {
            ENDINGS[4]
        } else {
            ENDINGS[5]
        }
    }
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

/// The state of a random game with one step left to play.
fn last_turn(engine: &mut SimulationEngine, last_step: u64) -> Value {
    for seed in 0..200 {
        engine.reset(seed);
        let mut policy = Rng::with_stream(seed, 7);
        while !engine.state().is_ended() && engine.state().step() < last_step {
            let legal = engine.legal_actions();
            let bound = u32::try_from(legal.len())
                .ok()
                .and_then(NonZeroU32::new)
                .expect("a running game has a legal action");
            let pick = legal[policy.next_below(bound) as usize];
            engine.step(pick).expect("a legal action steps");
        }
        if !engine.state().is_ended() {
            return serde_json::to_value(engine.state()).expect("a state serializes");
        }
    }
    panic!("no random game reaches step {last_step}");
}

#[test]
fn every_quarter_ends_with_the_one_ending_it_deserves() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/outrage_bubble.json");
    let text = fs::read_to_string(path).expect("the scenario is readable");
    let json: Value = serde_json::from_str(&text).expect("the scenario is JSON");
    let stat = |id: &str| index_of(&json, "stats", id);
    let (rank, family, fervor, money) = (
        stat("rank"),
        stat("family_ties"),
        stat("patriotic_fervor"),
        stat("money"),
    );
    let outcomes = &json["events"][index_of(&json, "events", "time_up")]["outcomes"];
    let last_step = json["max_steps"].as_u64().expect("max_steps") - 1;
    let mut engine =
        SimulationEngine::new(Scenario::from_json_str(&text).expect("the scenario loads"));
    let base = last_turn(&mut engine, last_step);

    let mut seen = [false; ENDINGS.len()];
    // The last step still moves the stats, so the grid is wider than the
    // thresholds, and the ending is judged on the final stats.
    for r in 0..=4 {
        for ties in [0, 10, 16, 17, 18, 19, 20] {
            for f in [0, 30, 46, 47, 48, 50, 51, 52, 54, 56, 100] {
                for m in [1, 40, 58, 60, 61, 62, 65, 1000] {
                    let mut saved = base.clone();
                    let stats = &mut saved["stats"];
                    stats[rank] = r.into();
                    stats[family] = ties.into();
                    stats[fervor] = f.into();
                    stats[money] = m.into();
                    // Nothing else ends the game on this step.
                    stats[stat("coronary_resilience")] = 100.into();
                    for id in ["followers", "tax_notice", "ridicule", "debunk_risk"] {
                        stats[stat(id)] = 0.into();
                    }
                    let saved: GameState = serde_json::from_value(saved).expect("a state");
                    engine.load_state(saved).expect("a valid state");
                    let action = engine.legal_actions()[0];
                    let result = engine.step(action).expect("a legal action steps");
                    if engine.state().status() != Status::Truncated {
                        // Family, calm, and rank together leave the bubble.
                        assert_eq!(engine.state().status(), Status::Victory);
                        continue;
                    }
                    let position = result
                        .events()
                        .iter()
                        .position(|event| event.id().as_str() == "time_up")
                        .expect("time_up fires on the last step");
                    let chosen = result
                        .event_outcomes()
                        .and_then(|chosen| chosen[position])
                        .expect("time_up chooses an ending");
                    let stats = engine.state().stats();
                    let quarter = Quarter {
                        rank: stats[rank],
                        family_ties: stats[family],
                        fervor: stats[fervor],
                        money: stats[money],
                    };
                    let told = outcomes[chosen]["text"].as_str().expect("an ending text");
                    assert!(
                        told.starts_with(quarter.ending()),
                        "{quarter:?} should end with \"{}\", not: {told}",
                        quarter.ending(),
                    );
                    seen[chosen] = true;
                }
            }
        }
    }
    assert_eq!(seen, [true; ENDINGS.len()], "endings of the grid");
}
