//! Format version 3 weighted outcomes of events in the engine
//! (docs/scenario-format.md, *Outcomes*, *Step order* step 7, and *Step
//! result*), on small inline fixtures. Expected choices are computed with
//! the public PRNG and `proportional_choice` from a copy of the engine's
//! `Rng`, mirroring the one draw each event takes.

use serde_json::{Value, json};
use tabboz_core::{
    ChangeSource, FiredEvent, Rng, Scenario, SimulationEngine, StepResult, Threshold,
    proportional_choice,
};

fn engine(document: &Value, seed: u64) -> SimulationEngine {
    let scenario = Scenario::from_json_str(&document.to_string()).expect("valid fixture");
    let mut engine = SimulationEngine::new(scenario);
    engine.reset(seed);
    engine
}

fn threshold(p: f64) -> Threshold {
    Threshold::from_probability(p).expect("probability in [0, 1]")
}

/// Stats `alpha` (read by conditions) and `beta` (written by outcomes
/// only), the item `token`, the permanent status `calm` and the status
/// `slow`, which halves the threshold of `coin` and doubles the `beta`
/// effects of actions tagged `work`.
fn fixture() -> Value {
    json!({
        "schema_version": "3",
        "id": "outcomes",
        "name": "Outcomes",
        "locale": "en",
        "max_steps": 200,
        "stats": [
            { "id": "alpha", "label": "Alpha", "min": 0, "max": 1000, "initial": 50 },
            { "id": "beta", "label": "Beta", "min": 0, "max": 100_000, "initial": 0 }
        ],
        "items": [ { "id": "token", "label": "Token", "max_owned": 1000 } ],
        "tags": ["work"],
        "statuses": [
            { "id": "calm", "label": "Calm" },
            {
                "id": "slow",
                "label": "Slow",
                "action_scaling": [
                    { "tags": ["work"], "stats": ["beta"], "percent": 200, "applies_to": "all" }
                ],
                "event_scaling": [ { "events": ["coin"], "percent": 50 } ]
            }
        ],
        "actions": [
            { "id": "wait", "label": "Wait" },
            { "id": "slow_down", "label": "Slow down", "apply_statuses": ["slow"] },
            { "id": "work", "label": "Work", "tags": ["work"], "effects": { "beta": 1 } }
        ],
        "events": [
            {
                "id": "coin",
                "label": "Coin",
                "probability": 0.5,
                "outcomes": [
                    { "weight": 1, "effects": { "beta": 1 } },
                    { "weight": 1, "text": "Two", "effects": { "beta": 10 } },
                    { "weight": 2, "effects": { "beta": 100 }, "item_effects": { "token": 1 } }
                ]
            }
        ]
    })
}

/// The fixture with `events` in place of `coin`, which `slow` no longer
/// scales.
fn with_events(events: Value) -> Value {
    let mut document = fixture();
    document["statuses"][1]
        .as_object_mut()
        .expect("object")
        .remove("event_scaling");
    document["events"] = events;
    document
}

const WAIT: usize = 0;
const SLOW_DOWN: usize = 1;
const WORK: usize = 2;

/// Mirrors the event's draw on `mirror` and returns the outcome the engine
/// must choose, or `None` when the event does not fire. Every weight of
/// `coin` is positive, so a fired `coin` always chooses one.
fn expected_coin(mirror: &mut Rng, bound: Threshold) -> Option<usize> {
    let d = u64::from(mirror.next_u32());
    (d < bound.get())
        .then(|| proportional_choice(d, bound.get(), &[1, 1, 2]).expect("weights are positive"))
}

fn outcome_changes(result: &StepResult) -> Vec<(usize, usize, i64)> {
    result
        .changes()
        .iter()
        .filter_map(|change| match change.source {
            ChangeSource::EventOutcome { event, outcome } => Some((event, outcome, change.delta)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_outcome_is_chosen_from_the_event_draw() {
    let mut chosen = [0; 3];
    for seed in 0..20 {
        let mut engine = engine(&fixture(), seed);
        for _ in 0..30 {
            let mut mirror = engine.state().rng().clone();
            let expected = expected_coin(&mut mirror, threshold(0.5));
            let result = engine.step(WAIT).expect("legal");
            assert_eq!(engine.state().rng(), &mirror, "one draw per event");
            match expected {
                None => {
                    assert!(result.events().is_empty());
                    assert_eq!(result.event_outcomes(), Some(&[][..]));
                    assert!(outcome_changes(&result).is_empty());
                }
                Some(outcome) => {
                    chosen[outcome] += 1;
                    assert_eq!(result.events().len(), 1);
                    assert_eq!(result.event_outcomes(), Some(&[Some(outcome)][..]));
                    let delta = [1, 10, 100][outcome];
                    assert_eq!(outcome_changes(&result), vec![(0, outcome, delta)]);
                }
            }
        }
    }
    assert!(chosen.iter().all(|&count| count > 0), "{chosen:?}");
}

#[test]
fn the_bound_is_the_scaled_threshold_and_outcomes_are_never_scaled() {
    let scaled = threshold(0.5).scaled(50);
    let mut fired = 0;
    for seed in 0..20 {
        let mut engine = engine(&fixture(), seed);
        engine.step(SLOW_DOWN).expect("legal");
        for _ in 0..30 {
            let mut mirror = engine.state().rng().clone();
            let expected = expected_coin(&mut mirror, scaled);
            let result = engine.step(WORK).expect("legal");
            let actual: Vec<(usize, usize, i64)> = outcome_changes(&result);
            match expected {
                None => assert!(actual.is_empty()),
                Some(outcome) => {
                    fired += 1;
                    assert_eq!(result.event_outcomes(), Some(&[Some(outcome)][..]));
                    // `slow` doubles the `beta` effects of `work` actions,
                    // never those of an event outcome.
                    assert_eq!(actual, vec![(0, outcome, [1, 10, 100][outcome])]);
                }
            }
            let action_beta = result
                .changes()
                .iter()
                .find(|change| change.source == ChangeSource::Action)
                .map(|change| change.delta);
            assert_eq!(action_beta, Some(2), "the action itself is scaled");
        }
    }
    assert!(fired > 0);
}

/// `pick` fires every step and applies `calm`, `+10` alpha, and `+1` token;
/// outcome 0 is ruled out once alpha reaches 60, so a choice made on the
/// state before the event's own effects could pick it. Outcome 1 clears
/// `calm`. The event has a cooldown of 1.
fn ordered_fixture() -> Value {
    with_events(json!([
        {
            "id": "pick",
            "label": "Pick",
            "probability": 1.0,
            "cooldown": 1,
            "effects": { "alpha": 10 },
            "item_effects": { "token": 1 },
            "apply_statuses": ["calm"],
            "outcomes": [
                {
                    "weight": 65535,
                    "weight_modifiers": [
                        {
                            "conditions": [ { "stat": "alpha", "op": ">=", "value": 60 } ],
                            "add": -65535
                        }
                    ]
                },
                {
                    "weight": 1,
                    "effects": { "beta": 7 },
                    "item_effects": { "token": 2 },
                    "clear_statuses": ["calm"]
                }
            ]
        }
    ]))
}

#[test]
fn the_outcome_follows_the_event_content_and_precedes_the_cooldown() {
    let mut engine = engine(&ordered_fixture(), 3);
    let result = engine.step(WAIT).expect("legal");
    assert_eq!(result.event_outcomes(), Some(&[Some(1)][..]));
    let sources: Vec<ChangeSource> = result.changes().iter().map(|c| c.source).collect();
    assert_eq!(
        sources,
        vec![
            ChangeSource::Event { event: 0 },
            ChangeSource::EventOutcome {
                event: 0,
                outcome: 1
            },
        ]
    );
    assert_eq!(engine.state().stats(), &[60, 7]);
    assert_eq!(engine.state().items(), &[3]);
    // The outcome clears what its event applied: the last change wins.
    assert_eq!(engine.state().statuses(), &[0, 0]);
    assert_eq!(result.applied(), Some(&[][..]));
    assert_eq!(engine.state().cooldowns(), &[1]);
    // The event is on cooldown for the next step.
    let result = engine.step(WAIT).expect("legal");
    assert!(result.events().is_empty());
    assert_eq!(result.event_outcomes(), Some(&[][..]));
}

#[test]
fn all_zero_weights_choose_nothing_and_draw_nothing_more() {
    let mut document = fixture();
    document["events"][0]["probability"] = json!(1.0);
    document["events"][0]["outcomes"] = json!([
        {
            "weight": 5,
            "weight_modifiers": [
                { "conditions": [ { "stat": "alpha", "op": ">=", "value": 0 } ], "add": -5 }
            ],
            "effects": { "beta": 1 }
        },
        {
            "weight": 1,
            "weight_modifiers": [
                { "conditions": [ { "stat": "alpha", "op": "<=", "value": 1000 } ], "add": -9 }
            ],
            "effects": { "beta": 1 }
        }
    ]);
    let mut engine = engine(&document, 11);
    let mut mirror = engine.state().rng().clone();
    mirror.next_u32();
    let result = engine.step(WAIT).expect("legal");
    assert_eq!(result.events().len(), 1, "the event still fires");
    assert_eq!(result.event_outcomes(), Some(&[None][..]));
    assert!(outcome_changes(&result).is_empty());
    assert_eq!(engine.state().stats(), &[50, 0]);
    assert_eq!(engine.state().rng(), &mirror);
}

/// Three events reading `alpha`; `middle` writes only `alpha` itself.
fn independence_fixture(with_outcomes: bool) -> Value {
    let mut document = with_events(json!([
        { "id": "first", "label": "First", "probability": 0.3, "effects": { "alpha": 3 } },
        {
            "id": "middle",
            "label": "Middle",
            "probability": 0.6,
            "conditions": [ { "stat": "alpha", "op": "<", "value": 500 } ],
            "effects": { "alpha": -1 }
        },
        {
            "id": "last",
            "label": "Last",
            "probability": 0.4,
            "conditions": [ { "stat": "alpha", "op": ">", "value": 60 } ],
            "effects": { "alpha": -2 }
        }
    ]));
    if with_outcomes {
        document["events"][1]["outcomes"] = json!([
            { "weight": 1 },
            { "weight": 3, "effects": { "beta": 5 }, "item_effects": { "token": 1 } },
            { "weight": 2, "text": "Only words" }
        ]);
    }
    document
}

#[test]
fn outcomes_on_an_event_do_not_change_which_events_fire() {
    for seed in 0..20 {
        let mut plain = engine(&independence_fixture(false), seed);
        let mut with = engine(&independence_fixture(true), seed);
        for step in 0..40 {
            let a = plain.step(WAIT).expect("legal");
            let b = with.step(WAIT).expect("legal");
            let ids = |r: &StepResult| r.events().iter().map(FiredEvent::index).collect::<Vec<_>>();
            assert_eq!(ids(&a), ids(&b), "seed {seed}, step {step}");
            assert_eq!(a.event_outcomes(), None);
            let outcomes = b.event_outcomes().expect("the scenario declares outcomes");
            assert_eq!(outcomes.len(), b.events().len());
            for (event, outcome) in b.events().iter().zip(outcomes) {
                assert_eq!(outcome.is_some(), event.index() == 1);
            }
            assert_eq!(plain.state().stats()[0], with.state().stats()[0]);
            assert_eq!(plain.state().rng(), with.state().rng());
        }
    }
}

#[test]
fn step_results_serialize_event_outcomes_only_with_outcomes() {
    let mut with = engine(&independence_fixture(true), 5);
    let mut plain = engine(&independence_fixture(false), 5);
    let mut seen_outcome = false;
    let mut seen_null = false;
    let mut seen_empty = false;
    for _ in 0..40 {
        let result = with.step(WAIT).expect("legal");
        let json = serde_json::to_value(&result).expect("serializes");
        let entries = json["event_outcomes"].as_array().expect("always present");
        assert_eq!(
            entries.len(),
            json["events"].as_array().expect("list").len()
        );
        seen_empty |= entries.is_empty();
        for (event, entry) in result.events().iter().zip(entries) {
            if event.index() == 1 {
                seen_outcome = true;
                assert!(entry.is_u64(), "{entry}");
            } else {
                seen_null = true;
                assert!(entry.is_null(), "{entry}");
            }
        }
        for change in json["changes"].as_array().expect("list") {
            if change["source"]["kind"] == "event_outcome" {
                assert_eq!(change["source"]["event"], 1);
                assert_eq!(change["source"]["outcome"], json!(1));
            }
        }
        let plain = serde_json::to_value(plain.step(WAIT).expect("legal")).expect("serializes");
        assert!(plain.get("event_outcomes").is_none(), "{plain}");
        assert!(plain.get("action_outcome").is_none(), "{plain}");
    }
    assert!(seen_outcome && seen_null && seen_empty);
}

#[test]
fn a_timed_status_applied_by_an_outcome_skips_the_tick_of_its_step() {
    let mut document = with_events(json!([
        {
            "id": "daze",
            "label": "Daze",
            "probability": 1.0,
            "effects": { "alpha": 1 },
            "outcomes": [
                { "weight": 1, "apply_statuses": ["dazed"] },
                { "weight": 1, "apply_statuses": ["dazed"], "effects": { "beta": 1 } }
            ]
        }
    ]));
    document["statuses"]
        .as_array_mut()
        .expect("list")
        .push(json!({ "id": "dazed", "label": "Dazed", "duration": 2 }));
    let mut engine = engine(&document, 1);
    let result = engine.step(WAIT).expect("legal");
    assert!(result.event_outcomes().is_some_and(|o| o[0].is_some()));
    // The outcome's apply is the last change: no tick in this step.
    assert_eq!(engine.state().statuses(), &[0, 0, 2]);
    let applied: Vec<&str> = result
        .applied()
        .expect("statuses declared")
        .iter()
        .map(tabboz_core::StatusId::as_str)
        .collect();
    assert_eq!(applied, ["dazed"]);
    assert!(result.expired().is_some_and(<[_]>::is_empty));
}
