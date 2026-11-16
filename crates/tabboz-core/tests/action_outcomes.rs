//! Format version 3 weighted outcomes of actions in the engine
//! (docs/scenario-format.md, *Outcomes*, *Step order* step 4, *Randomness*,
//! and *Step result*), on small inline fixtures without events or a feed,
//! so the step-4 draw is the only draw of a step. Expected choices are
//! computed with the public PRNG and `proportional_choice` from a copy of
//! the engine's `Rng`.

use serde_json::{Value, json};
use tabboz_core::{
    ChangeSource, Rng, Scenario, SimulationEngine, StepResult, Threshold, proportional_choice,
};

/// The bound of an action outcome's draw (*Outcomes*).
const BOUND: u64 = 1 << 32;

const WAIT: usize = 0;
const SLOW_DOWN: usize = 1;
const WORK: usize = 2;
const GAMBLE: usize = 3;

/// Stats `alpha` (read by weight modifiers) and `beta` (written by the
/// outcomes), the item `token`, and the status `slow`, which doubles the
/// `beta` effects of actions tagged `work`.
///
/// - `wait` has no outcomes;
/// - `slow_down` (tagged `work`) applies `slow`; its outcomes write `beta`;
/// - `work` (tagged `work`) has three outcomes, one with `item_effects`;
/// - `gamble` lowers `alpha` below the threshold of its weight modifiers,
///   which then bring both of its weights to `0`.
fn fixture() -> Value {
    json!({
        "schema_version": "3",
        "id": "action_outcomes",
        "name": "Action outcomes",
        "locale": "en",
        "max_steps": 200,
        "stats": [
            { "id": "alpha", "label": "Alpha", "min": 0, "max": 1000, "initial": 50 },
            { "id": "beta", "label": "Beta", "min": 0, "max": 1_000_000, "initial": 0 }
        ],
        "items": [ { "id": "token", "label": "Token", "max_owned": 1000 } ],
        "tags": ["work"],
        "statuses": [
            {
                "id": "slow",
                "label": "Slow",
                "action_scaling": [
                    { "tags": ["work"], "stats": ["beta"], "percent": 200, "applies_to": "all" }
                ]
            }
        ],
        "actions": [
            { "id": "wait", "label": "Wait" },
            {
                "id": "slow_down",
                "label": "Slow down",
                "tags": ["work"],
                "apply_statuses": ["slow"],
                "outcomes": [
                    { "weight": 1, "effects": { "beta": 1000 } },
                    { "weight": 1, "effects": { "beta": 2000 } }
                ]
            },
            {
                "id": "work",
                "label": "Work",
                "tags": ["work"],
                "effects": { "beta": 1 },
                "outcomes": [
                    { "weight": 1, "effects": { "beta": 1 } },
                    { "weight": 1, "text": "Bonus", "effects": { "beta": 10 }, "item_effects": { "token": 1 } },
                    { "weight": 2, "effects": { "beta": 100 } }
                ]
            },
            {
                "id": "gamble",
                "label": "Gamble",
                "effects": { "alpha": -10 },
                "outcomes": [
                    {
                        "weight": 1,
                        "weight_modifiers": [
                            { "conditions": [ { "stat": "alpha", "op": "<", "value": 45 } ], "add": -1 }
                        ],
                        "effects": { "beta": 7 }
                    },
                    {
                        "weight": 1,
                        "weight_modifiers": [
                            { "conditions": [ { "stat": "alpha", "op": "<", "value": 45 } ], "add": -1 }
                        ],
                        "effects": { "beta": 9 }
                    }
                ]
            }
        ],
        "events": []
    })
}

fn engine(document: &Value, seed: u64) -> SimulationEngine {
    let scenario = Scenario::from_json_str(&document.to_string()).expect("valid fixture");
    let mut engine = SimulationEngine::new(scenario);
    engine.reset(seed);
    engine
}

/// The `beta` deltas of the action's outcome, as `(outcome, delta)`.
fn outcome_changes(result: &StepResult) -> Vec<(usize, i64)> {
    result
        .changes()
        .iter()
        .filter_map(|change| match change.source {
            ChangeSource::ActionOutcome { outcome } => Some((outcome, change.delta)),
            _ => None,
        })
        .collect()
}

/// Mirrors the step-4 draw on `mirror` and returns the outcome of `work`
/// that it chooses.
fn expected_work(mirror: &mut Rng) -> usize {
    let d = u64::from(mirror.next_u32());
    proportional_choice(d, BOUND, &[1, 1, 2]).expect("weights are positive")
}

#[test]
fn the_outcome_is_chosen_from_one_draw_at_step_4() {
    let mut chosen = [0; 3];
    for seed in 0..20 {
        let mut engine = engine(&fixture(), seed);
        for _ in 0..20 {
            let mut mirror = engine.state().rng().clone();
            let expected = expected_work(&mut mirror);
            let tokens = engine.state().items()[0];
            let result = engine.step(WORK).expect("legal");
            assert_eq!(engine.state().rng(), &mirror, "exactly one draw");
            assert_eq!(result.action_outcome(), Some(expected));
            let delta = [1, 10, 100][expected];
            assert_eq!(outcome_changes(&result), [(expected, delta)]);
            let gained = u64::from(expected == 1);
            assert_eq!(engine.state().items()[0], tokens + gained);
            chosen[expected] += 1;
        }
    }
    assert!(chosen.iter().all(|&count| count > 0), "{chosen:?}");
}

#[test]
fn the_step_4_draw_comes_before_the_event_draws() {
    let mut document = fixture();
    document["events"] = json!([
        { "id": "tick", "label": "Tick", "probability": 0.5, "effects": { "alpha": 1 } }
    ]);
    let bound = Threshold::from_probability(0.5).expect("probability in [0, 1]");
    let (mut fired, mut quiet) = (0, 0);
    for seed in 0..20 {
        let mut engine = engine(&document, seed);
        for _ in 0..10 {
            let mut mirror = engine.state().rng().clone();
            let expected = expected_work(&mut mirror);
            let event_fires = u64::from(mirror.next_u32()) < bound.get();
            let result = engine.step(WORK).expect("legal");
            assert_eq!(engine.state().rng(), &mirror, "two draws, in this order");
            assert_eq!(result.action_outcome(), Some(expected));
            assert_eq!(result.events().len(), usize::from(event_fires));
            if event_fires {
                fired += 1;
            } else {
                quiet += 1;
            }
        }
    }
    assert!(fired > 0 && quiet > 0);
}

#[test]
fn every_action_takes_the_draw_and_the_rng_does_not_depend_on_it() {
    for seed in 0..20 {
        let mut reference = engine(&fixture(), seed);
        let mut others: Vec<SimulationEngine> = [SLOW_DOWN, WORK, GAMBLE]
            .iter()
            .map(|_| engine(&fixture(), seed))
            .collect();
        for step in 0..10 {
            let mut mirror = reference.state().rng().clone();
            mirror.next_u32();
            let result = reference.step(WAIT).expect("legal");
            assert_eq!(result.action_outcome(), None);
            assert!(outcome_changes(&result).is_empty());
            assert_eq!(reference.state().rng(), &mirror, "wait still draws");
            for (engine, action) in others.iter_mut().zip([SLOW_DOWN, WORK, GAMBLE]) {
                engine.step(action).expect("legal");
                assert_eq!(
                    engine.state().rng(),
                    reference.state().rng(),
                    "seed {seed}, step {step}, action {action}"
                );
            }
        }
    }
}

#[test]
fn outcome_effects_are_scaled_by_the_active_set_of_step_2() {
    for seed in 0..10 {
        let mut engine = engine(&fixture(), seed);
        // `slow_down` applies `slow` itself: its outcome is not scaled.
        let mut mirror = engine.state().rng().clone();
        let d = u64::from(mirror.next_u32());
        let expected = proportional_choice(d, BOUND, &[1, 1]).expect("positive");
        let result = engine.step(SLOW_DOWN).expect("legal");
        assert_eq!(engine.state().statuses(), &[1]);
        assert_eq!(
            outcome_changes(&result),
            [(expected, [1000, 2000][expected])]
        );
        // Now `slow` is active at step 2: both the action's effects and its
        // outcome's effects are doubled, but not its item effects.
        let mut mirror = engine.state().rng().clone();
        let expected = expected_work(&mut mirror);
        let result = engine.step(WORK).expect("legal");
        let action: Vec<i64> = result
            .changes()
            .iter()
            .filter(|change| change.source == ChangeSource::Action)
            .map(|change| change.delta)
            .collect();
        assert_eq!(action, [2]);
        assert_eq!(
            outcome_changes(&result),
            [(expected, 2 * [1, 10, 100][expected])]
        );
        assert_eq!(engine.state().items()[0], u64::from(expected == 1));
    }
}

#[test]
fn weights_read_the_state_after_the_action_and_all_zero_chooses_nothing() {
    for seed in 0..10 {
        let mut engine = engine(&fixture(), seed);
        let mut mirror = engine.state().rng().clone();
        mirror.next_u32();
        // `alpha` drops from 50 to 40 first, so both weights are `0`.
        let result = engine.step(GAMBLE).expect("legal");
        assert_eq!(engine.state().rng(), &mirror, "the draw is still taken");
        assert_eq!(result.action_outcome(), None);
        assert!(outcome_changes(&result).is_empty());
        assert_eq!(engine.state().stats(), &[40, 0]);
    }
}

#[test]
fn step_results_report_action_outcomes_only_when_one_is_applied() {
    // An event without outcomes: `event_outcomes` is present, with `null`.
    let mut document = fixture();
    document["events"] = json!([
        { "id": "tick", "label": "Tick", "probability": 1.0, "effects": { "alpha": 1 } }
    ]);
    let mut engine = engine(&document, 3);
    for (action, applied) in [(WORK, true), (WAIT, false), (GAMBLE, false)] {
        let result = engine.step(action).expect("legal");
        let json = serde_json::to_value(&result).expect("serializes");
        assert_eq!(json["event_outcomes"], json!([null]), "{json}");
        let kinds: Vec<&Value> = json["changes"]
            .as_array()
            .expect("list")
            .iter()
            .filter(|change| change["source"]["kind"] == "action_outcome")
            .collect();
        if applied {
            let index = json["action_outcome"].as_u64().expect("an index");
            assert_eq!(kinds.len(), 1);
            assert_eq!(kinds[0]["source"]["outcome"], json!(index));
        } else {
            assert!(
                json.get("action_outcome").is_none(),
                "absent, not null: {json}"
            );
            assert!(kinds.is_empty());
        }
    }
    // Without outcomes, neither field exists.
    let mut plain = fixture();
    for action in plain["actions"].as_array_mut().expect("list") {
        action.as_object_mut().expect("object").remove("outcomes");
    }
    let mut engine = self::engine(&plain, 3);
    let json = serde_json::to_value(engine.step(WORK).expect("legal")).expect("serializes");
    assert!(json.get("action_outcome").is_none(), "{json}");
    assert!(json.get("event_outcomes").is_none(), "{json}");
}
