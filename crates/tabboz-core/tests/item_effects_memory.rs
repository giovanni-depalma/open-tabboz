//! Format version 3 item effects and event memory in the engine
//! (docs/scenario-format.md, *Item effects*, *Event memory*, *Saved game
//! state*, and *Step order* steps 4, 7, and 7a), on small inline fixtures.

use serde_json::{Value, json};
use tabboz_core::{GameState, Scenario, SimulationEngine, StateError};

fn engine(document: &Value) -> SimulationEngine {
    let scenario = Scenario::from_json_str(&document.to_string()).expect("valid fixture");
    let mut engine = SimulationEngine::new(scenario);
    engine.reset(7);
    engine
}

/// Items: `gadget` (passive `+1` alpha per unit, `max_owned` 2, bought for
/// 1 alpha) and `token` (`max_owned` 1).
fn items_fixture() -> Value {
    json!({
        "schema_version": "3",
        "id": "items",
        "name": "Items",
        "locale": "en",
        "max_steps": 20,
        "stats": [ { "id": "alpha", "label": "Alpha", "min": 0, "max": 100, "initial": 50 } ],
        "items": [
            {
                "id": "gadget",
                "label": "Gadget",
                "price": { "alpha": 1 },
                "passive_effects": { "alpha": 1 },
                "max_owned": 2
            },
            { "id": "token", "label": "Token" }
        ],
        "actions": [
            { "id": "wait", "label": "Wait" },
            { "id": "buy", "label": "Buy", "acquires": "gadget" },
            { "id": "find", "label": "Find", "item_effects": { "gadget": 1, "token": 5 } },
            {
                "id": "sell",
                "label": "Sell",
                "requires": [ { "item": "gadget", "op": ">=", "value": 1 } ],
                "effects": { "alpha": 10 },
                "item_effects": { "gadget": -1 }
            },
            { "id": "drop_all", "label": "Drop", "item_effects": { "gadget": -9, "token": -9 } }
        ]
    })
}

const WAIT: usize = 0;
const BUY: usize = 1;
const FIND: usize = 2;
const SELL: usize = 3;
const DROP_ALL: usize = 4;

#[test]
fn action_item_effects_clamp_to_max_owned() {
    let mut engine = engine(&items_fixture());
    engine.step(FIND).expect("legal");
    assert_eq!(engine.state().items(), &[1, 1]);
    engine.step(FIND).expect("legal");
    // gadget reaches max_owned 2; token stays at max_owned 1.
    assert_eq!(engine.state().items(), &[2, 1]);
    engine.step(FIND).expect("legal");
    assert_eq!(engine.state().items(), &[2, 1]);
    engine.step(DROP_ALL).expect("legal");
    assert_eq!(engine.state().items(), &[0, 0]);
}

#[test]
fn item_effects_never_affect_legality() {
    let mut engine = engine(&items_fixture());
    // Taking an item the player does not own is legal and leaves 0.
    assert!(engine.action_mask()[DROP_ALL]);
    engine.step(DROP_ALL).expect("legal");
    assert_eq!(engine.state().items(), &[0, 0]);
    // Giving an item at max_owned is legal too.
    engine.step(FIND).expect("legal");
    engine.step(FIND).expect("legal");
    assert!(engine.action_mask()[FIND]);
    // Only `acquires` is masked at max_owned.
    assert!(!engine.action_mask()[BUY]);
}

#[test]
fn passives_use_the_count_left_by_the_action() {
    let mut engine = engine(&items_fixture());
    // Gained by the action: the passive applies in the same step.
    let result = engine.step(FIND).expect("legal");
    assert_eq!(engine.state().stats(), &[51]);
    assert_eq!(result.changes().len(), 1, "only the gadget passive");
    // Sold by the action: +10, and no passive in the step.
    let result = engine.step(SELL).expect("legal");
    assert_eq!(engine.state().items(), &[0, 1]);
    assert_eq!(engine.state().stats(), &[61]);
    assert_eq!(result.changes().len(), 1, "only the action effect");
    assert!(!engine.action_mask()[SELL]);
    engine.step(WAIT).expect("legal");
    assert_eq!(engine.state().stats(), &[61]);
}

/// One event of each memory kind, all certain: `streak` with
/// `cooldown: 3`, `jackpot` with `once`, and `tow`, which only takes a
/// gadget away.
fn memory_fixture() -> Value {
    json!({
        "schema_version": "3",
        "id": "memory",
        "name": "Memory",
        "locale": "en",
        "max_steps": 20,
        "stats": [ { "id": "alpha", "label": "Alpha", "min": 0, "max": 1000, "initial": 0 } ],
        "items": [
            { "id": "gadget", "label": "Gadget", "passive_effects": { "alpha": 100 } }
        ],
        "actions": [
            { "id": "wait", "label": "Wait" },
            { "id": "find", "label": "Find", "item_effects": { "gadget": 1 } }
        ],
        "events": [
            {
                "id": "streak",
                "label": "Streak",
                "probability": 1,
                "cooldown": 3,
                "effects": { "alpha": 1 }
            },
            {
                "id": "plain",
                "label": "Plain",
                "probability": 0,
                "effects": { "alpha": 1 }
            },
            {
                "id": "jackpot",
                "label": "Jackpot",
                "probability": 1,
                "once": true,
                "effects": { "alpha": 10 }
            },
            {
                "id": "tow",
                "label": "Tow",
                "probability": 1,
                "conditions": [ { "item": "gadget", "op": ">=", "value": 1 } ],
                "item_effects": { "gadget": -1 }
            }
        ]
    })
}

fn fired(result: &tabboz_core::StepResult) -> Vec<&str> {
    result
        .events()
        .iter()
        .map(|event| event.id().as_str())
        .collect()
}

/// The acceptance criterion of #115: an event with `cooldown: n` that
/// fires in step `k` can't fire in steps `k + 1` to `k + n` and can fire in
/// step `k + n + 1`.
#[test]
fn cooldown_blocks_the_next_n_steps() {
    let mut engine = engine(&memory_fixture());
    let mut streak_steps = Vec::new();
    let mut values = Vec::new();
    for step in 1..=10 {
        let result = engine.step(0).expect("legal");
        if fired(&result).contains(&"streak") {
            streak_steps.push(step);
        }
        values.push(engine.state().cooldowns().to_vec());
    }
    assert_eq!(streak_steps, [1, 5, 9]);
    // streak (cooldown 3) then jackpot (once), in event declaration order.
    assert_eq!(values[0], [3, 1], "set when fired, not ticked in that step");
    assert_eq!(values[1], [2, 1]);
    assert_eq!(values[2], [1, 1]);
    assert_eq!(values[3], [0, 1]);
    assert_eq!(values[4], [3, 1]);
}

#[test]
fn once_event_fires_once_per_episode() {
    let mut engine = engine(&memory_fixture());
    let first = engine.step(0).expect("legal");
    assert_eq!(fired(&first), ["streak", "jackpot"]);
    for _ in 0..8 {
        let result = engine.step(0).expect("legal");
        assert!(!fired(&result).contains(&"jackpot"));
    }
    assert_eq!(engine.state().cooldowns()[1], 1, "a once value never ticks");
    // A reset makes it available again.
    engine.reset(7);
    assert_eq!(engine.state().cooldowns(), &[0, 0]);
    assert!(fired(&engine.step(0).expect("legal")).contains(&"jackpot"));
}

#[test]
fn an_event_on_cooldown_still_draws_and_is_not_eligible() {
    let mut without_memory = memory_fixture();
    for event in without_memory["events"].as_array_mut().expect("array") {
        let event = event.as_object_mut().expect("object");
        event.remove("cooldown");
        event.remove("once");
    }
    let mut remembering = engine(&memory_fixture());
    let mut forgetting = engine(&without_memory);
    for _ in 0..6 {
        let remembered = remembering.step(0).expect("legal");
        forgetting.step(0).expect("legal");
        assert_eq!(remembering.state().rng(), forgetting.state().rng());
        let on_cooldown = !fired(&remembered).contains(&"streak");
        assert_eq!(
            remembered.eligible_events().contains(&0),
            !on_cooldown,
            "an event on cooldown is not eligible"
        );
    }
}

#[test]
fn event_item_effects_apply_after_the_passives() {
    let mut engine = engine(&memory_fixture());
    engine.step(0).expect("legal");
    let before = engine.state().stats()[0];
    let result = engine.step(1).expect("legal");
    // The gadget found by the action gives its passive, then `tow` takes
    // it away in the same step.
    assert_eq!(engine.state().items(), &[0]);
    assert_eq!(engine.state().stats()[0], before + 100);
    assert!(fired(&result).contains(&"tow"));
}

#[test]
fn cooldowns_are_saved_only_with_event_memory() {
    let remembering = engine(&memory_fixture());
    let saved = serde_json::to_value(remembering.state()).expect("serializable");
    assert_eq!(saved["cooldowns"], json!([0, 0]));
    // The documented field order, as written by the serializer.
    let text = serde_json::to_string(remembering.state()).expect("serializable");
    let positions: Vec<usize> = ["stats", "items", "cooldowns", "step", "rng", "status"]
        .iter()
        .map(|key| text.find(&format!("\"{key}\":")).expect("field present"))
        .collect();
    assert!(positions.is_sorted(), "field order in {text}");

    let plain = engine(&items_fixture());
    let saved = serde_json::to_value(plain.state()).expect("serializable");
    assert!(saved.get("cooldowns").is_none());
    assert!(plain.state().cooldowns().is_empty());
}

#[test]
fn saved_cooldowns_round_trip() {
    let mut engine = engine(&memory_fixture());
    engine.step(0).expect("legal");
    let text = serde_json::to_string(engine.state()).expect("serializable");
    let saved: GameState = serde_json::from_str(&text).expect("deserializable");
    let mut other = self::engine(&memory_fixture());
    other.load_state(saved).expect("valid state");
    assert_eq!(other.state(), engine.state());
    assert_eq!(other.state().cooldowns(), &[3, 1]);
}

/// A restore case: the saved `cooldowns` (absent for `None`), a check of
/// the error variant, and the expected message.
type RestoreCase = (Option<Value>, fn(&StateError) -> bool, &'static str);

#[test]
fn restoring_checks_the_cooldowns() {
    let mut engine = engine(&memory_fixture());
    let state_with = |cooldowns: Option<Value>| {
        let mut saved = serde_json::to_value(engine_state(&memory_fixture())).expect("ser");
        let map = saved.as_object_mut().expect("object");
        match cooldowns {
            Some(value) => map.insert("cooldowns".into(), value),
            None => map.remove("cooldowns"),
        };
        serde_json::from_value::<GameState>(saved).expect("well-formed state")
    };
    let cases: [RestoreCase; 4] = [
        (
            None,
            |e| matches!(e, StateError::CooldownsPresence { declared: true }),
            "the state has no cooldown values, but the scenario declares events with memory",
        ),
        (
            Some(json!([0])),
            |e| {
                matches!(
                    e,
                    StateError::CooldownCount {
                        expected: 2,
                        found: 1
                    }
                )
            },
            "the state has 1 cooldown values, but the scenario declares 2 events with memory",
        ),
        (
            Some(json!([4, 0])),
            |e| {
                matches!(e, StateError::CooldownOutOfRange { index: 0, id, value: 4, max: 3 }
                    if id.as_str() == "streak")
            },
            "event 0 (\"streak\") has cooldown value 4, outside [0, 3]",
        ),
        (
            Some(json!([3, 2])),
            |e| {
                matches!(e, StateError::CooldownOutOfRange { index: 2, id, value: 2, max: 1 }
                    if id.as_str() == "jackpot")
            },
            "event 2 (\"jackpot\") has cooldown value 2, outside [0, 1]",
        ),
    ];
    let before = engine.state().clone();
    for (cooldowns, expected, message) in cases {
        let error = engine
            .load_state(state_with(cooldowns))
            .expect_err("rejected");
        assert!(expected(&error), "unexpected variant: {error:?}");
        assert_eq!(error.to_string(), message);
        assert_eq!(engine.state(), &before, "a rejected state changes nothing");
    }
    engine
        .load_state(state_with(Some(json!([3, 1]))))
        .expect("the bounds are allowed");

    let mut plain = self::engine(&items_fixture());
    let mut saved = serde_json::to_value(plain.state()).expect("ser");
    saved["cooldowns"] = json!([]);
    let saved: GameState = serde_json::from_value(saved).expect("well-formed");
    let error = plain.load_state(saved).expect_err("rejected");
    assert_eq!(error, StateError::CooldownsPresence { declared: false });
    assert_eq!(
        error.to_string(),
        "the state has cooldown values, but no event of the scenario has memory"
    );
}

fn engine_state(document: &Value) -> GameState {
    engine(document).state().clone()
}
