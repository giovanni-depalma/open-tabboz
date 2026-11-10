//! The card feed of format version 2 (`docs/scenario-format.md`, *Feed and
//! cards*, *Dealing*): dealing at reset and at step 8a, card weights and
//! eligibility, reaction masking, the observation, and the saved state.
//!
//! The fixture has no events, so the only draws are those of the deals, and
//! every deal can be recomputed with [`Rng::deal`] from the expected weights.

use serde_json::{Value, json};
use tabboz_core::{
    Blocker, GameState, InvalidActionError, Rng, Scenario, SimulationEngine, StateError,
};

/// Two stats, a feed of two slots, five cards, and their reactions.
fn fixture() -> Value {
    json!({
        "schema_version": "2", "id": "feed", "name": "Feed", "locale": "en",
        "max_steps": 30,
        "stats": [
            { "id": "mood", "label": "Mood", "min": 0, "max": 10, "initial": 5 },
            { "id": "anger", "label": "Anger", "min": 0, "max": 10, "initial": 0,
              "observable": false }
        ],
        "feed": { "size": 2 },
        "cards": [
            { "id": "calm", "label": "Calm", "weight": 4 },
            { "id": "rage", "label": "Rage", "weight": 1,
              "weight_modifiers": [
                  { "conditions": [ { "stat": "anger", "op": ">=", "value": 3 } ],
                    "add": 70000 } ] },
            { "id": "news", "label": "News", "weight": 2,
              "conditions": [ { "stat": "mood", "op": ">", "value": 3 } ] },
            { "id": "secret", "label": "Secret", "weight": 0,
              "weight_modifiers": [
                  { "conditions": [ { "stat": "anger", "op": ">=", "value": 5 } ],
                    "add": 3 } ] },
            { "id": "fading", "label": "Fading", "weight": 5,
              "weight_modifiers": [
                  { "conditions": [ { "stat": "mood", "op": "<", "value": 5 } ],
                    "add": -9 } ] }
        ],
        "actions": [
            { "id": "wait", "label": "Wait" },
            { "id": "breathe", "label": "Breathe", "card": "calm",
              "effects": { "mood": -1 } },
            { "id": "yell", "label": "Yell", "card": "rage", "effects": { "anger": 3 } },
            { "id": "read", "label": "Read", "card": "news" },
            { "id": "share", "label": "Share", "card": "news",
              "requires": [ { "stat": "mood", "op": ">", "value": 8 } ] },
            { "id": "peek", "label": "Peek", "card": "secret" },
            { "id": "scroll", "label": "Scroll", "card": "fading" }
        ]
    })
}

/// The weights *Feed and cards* gives each card for `mood` and `anger`.
fn weights(mood: i64, anger: i64) -> Vec<u16> {
    vec![
        4,
        if anger >= 3 { 65_535 } else { 1 },
        if mood > 3 { 2 } else { 0 },
        if anger >= 5 { 3 } else { 0 },
        if mood < 5 { 0 } else { 5 },
    ]
}

/// The feed a deal from `rng` gives: sorted `1 +` card indices, then `0`.
fn expected_feed(rng: &mut Rng, weights: &[u16], size: usize) -> Vec<u64> {
    let mut dealt = rng.deal(weights, size).expect("total below 2^32");
    dealt.sort_unstable();
    let mut slots: Vec<u64> = dealt.iter().map(|&card| card as u64 + 1).collect();
    slots.resize(size, 0);
    slots
}

fn load(document: &Value) -> Scenario {
    Scenario::from_json_str(&document.to_string()).expect("fixture loads")
}

fn engine() -> SimulationEngine {
    SimulationEngine::new(load(&fixture()))
}

/// Restores `state` with its JSON edited by `edit`.
fn edited(engine: &SimulationEngine, edit: impl FnOnce(&mut Value)) -> GameState {
    let mut value = serde_json::to_value(engine.state()).expect("serializes");
    edit(&mut value);
    serde_json::from_value(value).expect("deserializes")
}

#[test]
fn reset_deals_the_first_feed() {
    let mut e = engine();
    for seed in 0..200 {
        let state = e.reset(seed).clone();
        let mut rng = Rng::new(seed);
        assert_eq!(
            state.feed(),
            expected_feed(&mut rng, &weights(5, 0), 2),
            "seed {seed}"
        );
        assert_eq!(state.rng(), &rng, "seed {seed}: draws of the deal only");
        assert_eq!(e.reset(seed), &state, "same seed, same state");
    }
}

#[test]
fn a_scenario_without_a_feed_draws_nothing_at_reset() {
    let mut document = fixture();
    let root = document.as_object_mut().expect("root");
    root.remove("feed");
    root.remove("cards");
    root["schema_version"] = json!("1");
    root["actions"] = json!([{ "id": "wait", "label": "Wait" }]);
    let mut e = SimulationEngine::new(load(&document));
    let state = e.reset(42).clone();
    assert_eq!(state.rng(), &Rng::new(42));
    assert!(state.feed().is_empty());
    let saved = serde_json::to_value(&state).expect("serializes");
    assert!(saved.get("feed").is_none(), "{saved}");
}

#[test]
fn every_step_deals_on_the_state_after_the_action() {
    let mut e = engine();
    e.reset(3);
    // Raise anger past both modifier thresholds as soon as rage is dealt;
    // otherwise take any free reaction. The weights change along the way.
    for step in 0..12 {
        let before = e.state().clone();
        let action = if e.action_mask()[2] {
            2
        } else {
            *e.legal_actions().last().expect("a legal action")
        };
        let result = e.step(action).expect("legal");
        let state = e.state();
        let mut rng = before.rng().clone();
        let feed = expected_feed(&mut rng, &weights(state.stats()[0], state.stats()[1]), 2);
        assert_eq!(state.feed(), feed, "step {step}");
        assert_eq!(state.rng(), &rng, "step {step}: one deal per step");
        let observation = result.observation();
        let observed = &observation[observation.len() - 2..];
        let slots: Vec<i64> = feed
            .iter()
            .map(|&slot| i64::try_from(slot).expect("a small slot"))
            .collect();
        assert_eq!(
            observed, slots,
            "step {step}: feed slots end the observation"
        );
    }
    assert!(e.state().stats()[1] >= 5, "the secret card became eligible");
}

#[test]
fn a_feed_with_fewer_eligible_cards_keeps_empty_slots_and_draws_less() {
    let mut document = fixture();
    document["feed"]["size"] = json!(5);
    let mut e = SimulationEngine::new(load(&document));
    let mut e_mood_low = e.clone();
    // Mood 5, anger 0: calm, rage, news, fading are eligible; secret is not.
    let state = e.reset(11).clone();
    let mut rng = Rng::new(11);
    assert_eq!(state.feed(), [1, 2, 3, 5, 0]);
    assert_eq!(state.feed(), expected_feed(&mut rng, &weights(5, 0), 5));
    assert_eq!(state.rng(), &rng);
    let mut four_draws = Rng::new(11);
    for _ in 0..4 {
        four_draws.next_u32();
    }
    // Each bound here is small, so no draw is rejected: one draw per card.
    assert_eq!(state.rng(), &four_draws, "no draw for the empty slot");

    // Mood 3: news and fading drop out too.
    e_mood_low.reset(11);
    let low = edited(&e_mood_low, |v| v["stats"][0] = json!(4));
    e_mood_low.load_state(low).expect("valid state");
    e_mood_low
        .step(1)
        .expect("calm is always in a feed of five");
    assert_eq!(e_mood_low.state().stats()[0], 3);
    assert_eq!(e_mood_low.state().feed(), [1, 2, 0, 0, 0]);
}

#[test]
fn ineligible_and_zero_weight_cards_are_never_dealt() {
    let mut e = engine();
    for seed in 0..300 {
        let feed = e.reset(seed).feed().to_vec();
        assert!(!feed.contains(&4), "seed {seed}: secret has weight 0");
        assert_eq!(feed.len(), 2);
        assert!(feed[0] < feed[1], "seed {seed}: sorted and distinct");
    }
    // Mood 2: news fails its condition and fading's modifier zeroes it.
    let mut low = engine();
    let state = edited(&low, |v| v["stats"][0] = json!(3));
    low.load_state(state).expect("valid state");
    for _ in 0..20 {
        let action = *low.legal_actions().first().expect("legal");
        low.step(action).expect("legal");
        let mood = low.state().stats()[0];
        if mood <= 3 {
            let feed = low.state().feed();
            assert!(!feed.contains(&3) && !feed.contains(&5), "{feed:?}");
        }
    }
}

#[test]
fn reactions_are_legal_only_while_their_card_is_in_the_feed() {
    let mut e = engine();
    for seed in 0..50 {
        e.reset(seed);
        let feed = e.state().feed().to_vec();
        let in_feed = |card: u64| feed.contains(&(card + 1));
        let mask = e.action_mask();
        // wait, breathe, yell, read, share (mood > 8 fails), peek, scroll.
        let expected = [
            true,
            in_feed(0),
            in_feed(1),
            in_feed(2),
            false,
            in_feed(3),
            in_feed(4),
        ];
        assert_eq!(mask, expected, "seed {seed}, feed {feed:?}");
        for (index, legal) in mask.iter().enumerate() {
            let card = e.scenario().actions()[index].card();
            let blockers = e.blockers(index).expect("running");
            let not_in_feed = card.map(|card| Blocker::NotInFeed { card });
            assert_eq!(
                not_in_feed.as_ref().is_some_and(|b| blockers.contains(b)),
                card.is_some_and(|card| !in_feed(card as u64)),
                "seed {seed}, action {index}"
            );
            if !legal {
                let before = e.state().clone();
                assert_eq!(
                    e.step(index),
                    Err(InvalidActionError::Illegal {
                        index,
                        id: e.scenario().actions()[index].id().clone(),
                    })
                );
                assert_eq!(e.state(), &before, "a rejected action changes nothing");
            }
        }
    }
}

#[test]
fn observation_ends_with_the_feed_slots() {
    let mut e = engine();
    e.reset(5);
    let mut expected = vec![5]; // mood; anger is hidden
    expected.extend(
        e.state()
            .feed()
            .iter()
            .map(|&slot| i64::try_from(slot).expect("a small slot")),
    );
    assert_eq!(e.observation(), expected);
}

#[test]
fn saved_state_has_the_feed_and_roundtrips() {
    let mut e = engine();
    e.reset(8);
    let saved = serde_json::to_value(e.state()).expect("serializes");
    assert_eq!(saved["feed"], json!(e.state().feed()));
    let restored: GameState = serde_json::from_value(saved).expect("deserializes");
    let mut other = engine();
    other.load_state(restored).expect("valid");
    assert_eq!(other.state(), e.state());
    assert_eq!(other.action_mask(), e.action_mask());
}

#[test]
fn load_checks_the_feed() {
    let e = engine();
    let check = |edit: &dyn Fn(&mut Value), expected: StateError, message: &str| {
        let mut target = engine();
        let before = target.state().clone();
        let state = edited(&e, |v| edit(v));
        let error = target.load_state(state).expect_err("rejected");
        assert_eq!(error, expected);
        assert_eq!(error.to_string(), message);
        assert_eq!(target.state(), &before, "unchanged");
    };
    check(
        &|v| {
            v.as_object_mut().expect("state").remove("feed");
        },
        StateError::FeedPresence { declared: true },
        "the state has no feed, but the scenario declares one",
    );
    check(
        &|v| v["feed"] = json!([1, 2, 3]),
        StateError::FeedCount {
            expected: 2,
            found: 3,
        },
        "the state has 3 feed values, but the scenario's feed has 2",
    );
    check(
        &|v| v["feed"] = json!([1, 6]),
        StateError::FeedValueOutOfRange {
            position: 1,
            value: 6,
            cards: 5,
        },
        "feed[1] is 6, outside [0, 5]",
    );
    for feed in [json!([3, 3]), json!([4, 2]), json!([0, 2])] {
        check(
            &|v| v["feed"] = feed.clone(),
            StateError::FeedOrder { position: 1 },
            "feed[1] is out of order (dealt cards must be strictly increasing, \
             followed by the empty slots)",
        );
    }
    // The bounds and an empty tail are accepted, even for cards that are
    // not eligible: restoring does not replay the episode.
    for feed in [json!([1, 5]), json!([4, 0]), json!([0, 0])] {
        let mut target = engine();
        let state = edited(&e, |v| v["feed"] = feed.clone());
        target.load_state(state).expect("valid");
    }

    let mut document = fixture();
    let root = document.as_object_mut().expect("root");
    root.remove("feed");
    root.remove("cards");
    root["actions"] = json!([{ "id": "wait", "label": "Wait" }]);
    let mut plain = SimulationEngine::new(load(&document));
    let with_feed = edited(&plain, |v| v["feed"] = json!([1, 2]));
    assert_eq!(
        plain.load_state(with_feed),
        Err(StateError::FeedPresence { declared: false })
    );
}

#[test]
fn a_restored_feed_decides_legality() {
    let mut e = engine();
    let state = edited(&e, |v| v["feed"] = json!([4, 0]));
    e.load_state(state).expect("valid");
    assert_eq!(e.legal_actions(), [0, 5], "wait and the secret's reaction");
}
