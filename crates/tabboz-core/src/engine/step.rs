//! The result of a step and the helper that applies one effect source.

use serde::Serialize;

use crate::scenario::{EventId, ItemIndex, Stat, StatIndex, StatMap};

/// Where a [`StatChange`] comes from, following *Step order* in
/// `docs/scenario-format.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum ChangeSource {
    /// The price of an item acquired by the action (step 3).
    Price {
        /// The acquired item.
        item: ItemIndex,
    },
    /// The `effects` of the action taken (step 4).
    Action,
    /// The scenario's `per_step_effects` (step 5).
    PerStep,
    /// The `passive_effects` of an owned item, scaled by its owned count
    /// (step 6).
    Passive {
        /// The owned item.
        item: ItemIndex,
    },
    /// The `effects` of a random event that fired (step 7).
    Event {
        /// The position of the event in
        /// [`Scenario::events`](crate::Scenario::events).
        event: usize,
    },
}

/// A random event that fired during a step (*Step order*, step 7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FiredEvent {
    pub(crate) index: usize,
    pub(crate) id: EventId,
    pub(crate) text: Option<String>,
}

impl FiredEvent {
    /// Returns the position of the event in
    /// [`Scenario::events`](crate::Scenario::events).
    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }

    /// Returns the event id.
    #[must_use]
    pub fn id(&self) -> &EventId {
        &self.id
    }

    /// Returns the narrative shown when the event fires, if the scenario
    /// declares one.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }
}

/// One effect entry applied to one stat during a step.
///
/// Every entry of every applied source is recorded, including those that
/// clamping turned into no-ops, so `after - before` can differ from
/// `delta`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct StatChange {
    /// The source of the entry.
    pub source: ChangeSource,
    /// The stat it applies to.
    pub stat: StatIndex,
    /// The requested delta: the declared delta, negated for a price and
    /// multiplied by the owned count for a passive (saturating at the `i64`
    /// bounds).
    pub delta: i64,
    /// The stat value before the entry.
    pub before: i64,
    /// The stat value after the entry, clamped to the stat's `[min, max]`.
    pub after: i64,
}

/// What a successful [`SimulationEngine::step`](crate::SimulationEngine::step)
/// returns. The new state itself is read through
/// [`SimulationEngine::state`](crate::SimulationEngine::state).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StepResult {
    pub(crate) observation: Vec<i64>,
    pub(crate) acquired: Option<ItemIndex>,
    pub(crate) changes: Vec<StatChange>,
    pub(crate) events: Vec<FiredEvent>,
}

impl StepResult {
    /// Returns the observation of the new state, as
    /// [`SimulationEngine::observation`](crate::SimulationEngine::observation)
    /// would.
    #[must_use]
    pub fn observation(&self) -> &[i64] {
        &self.observation
    }

    /// Returns the item bought by the action, if it has `acquires`.
    #[must_use]
    pub fn acquired(&self) -> Option<ItemIndex> {
        self.acquired
    }

    /// Returns every applied effect entry, in pipeline order and, within a
    /// source, in stat declaration order.
    #[must_use]
    pub fn changes(&self) -> &[StatChange] {
        &self.changes
    }

    /// Returns the random events that fired, in declaration order.
    #[must_use]
    pub fn events(&self) -> &[FiredEvent] {
        &self.events
    }
}

/// Applies `effects`, each delta multiplied by `scale`, to `values`,
/// clamping each touched stat to its range, and records one change per
/// entry.
///
/// Stat values, deltas, and owned counts are bounded by `±(2^53-1)`, so
/// saturating arithmetic clamps to the same value as exact arithmetic
/// (*Effects* in the format spec).
pub(crate) fn apply(
    stats: &[Stat],
    values: &mut [i64],
    effects: &StatMap<i64>,
    scale: i64,
    source: ChangeSource,
    changes: &mut Vec<StatChange>,
) {
    for &(stat, delta) in effects.entries() {
        let index = stat.get();
        let delta = delta.saturating_mul(scale);
        let before = values[index];
        let after = before
            .saturating_add(delta)
            .clamp(stats[index].min(), stats[index].max());
        values[index] = after;
        changes.push(StatChange {
            source,
            stat,
            delta,
            before,
            after,
        });
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{ChangeSource, FiredEvent, StatChange};
    use crate::scenario::{item_index, stat_index};
    use crate::{GameState, InvalidActionError, Scenario, SimulationEngine, Status};

    /// `2^53-1`, the largest integer the format allows.
    const LIMIT: i64 = 9_007_199_254_740_991;

    /// Two stats, a priced item with a passive, and four actions.
    fn fixture() -> Value {
        json!({
            "schema_version": "1", "id": "fixture", "name": "Fixture", "locale": "en",
            "max_steps": 5,
            "stats": [
                { "id": "hp", "label": "Hp", "min": 0, "max": 10, "initial": 5 },
                { "id": "gold", "label": "Gold", "min": -100, "max": 100, "initial": 20 }
            ],
            "actions": [
                { "id": "rest", "label": "Rest" },
                { "id": "buy", "label": "Buy", "acquires": "tool" },
                { "id": "boost", "label": "Boost", "effects": { "hp": 3 } },
                { "id": "gated", "label": "Gated",
                  "requires": [ { "stat": "hp", "op": ">", "value": 8 } ] }
            ],
            "items": [
                { "id": "tool", "label": "Tool", "price": { "gold": 5 },
                  "passive_effects": { "hp": 1 }, "max_owned": 2 }
            ]
        })
    }

    fn engine(document: &Value) -> SimulationEngine {
        SimulationEngine::new(Scenario::from_json_str(&document.to_string()).expect("loads"))
    }

    /// An engine for `document` with its stat values set to `values`.
    fn engine_at(document: &Value, values: &[i64]) -> SimulationEngine {
        let mut e = engine(document);
        let mut state = e.state().clone();
        state.stats = values.to_vec();
        e.load_state(state).expect("valid state");
        e
    }

    fn change(
        source: ChangeSource,
        stat: usize,
        delta: i64,
        before: i64,
        after: i64,
    ) -> StatChange {
        StatChange {
            source,
            stat: stat_index(stat),
            delta,
            before,
            after,
        }
    }

    #[test]
    fn step_errors_leave_state_unchanged() {
        let mut e = engine(&fixture());
        e.reset(3);
        let before = e.clone();
        assert_eq!(
            e.step(9),
            Err(InvalidActionError::OutOfRange { index: 9, count: 4 })
        );
        assert!(matches!(
            e.step(3),
            Err(InvalidActionError::Illegal { index: 3, .. })
        ));
        assert_eq!(e, before);
        e.state.status = Status::Victory;
        let ended = e.clone();
        assert_eq!(e.step(0), Err(InvalidActionError::EpisodeEnded));
        assert_eq!(e, ended);
    }

    #[test]
    fn step_advances_counter() {
        let mut e = engine(&fixture());
        e.reset(3);
        let rng = e.state().rng().clone();
        let result = e.step(0).expect("rest is legal");
        assert_eq!(e.state().step(), 1);
        assert_eq!(e.state().stats(), &[5, 20]);
        assert_eq!(e.state().status(), Status::Running);
        assert_eq!(e.state().rng(), &rng, "no PRNG draw without events");
        assert!(result.changes().is_empty());
        assert_eq!(result.acquired(), None);
        assert_eq!(result.observation(), e.observation().as_slice());
    }

    #[test]
    fn step_applies_price_and_acquires() {
        let mut e = engine(&fixture());
        let result = e.step(1).expect("buy is legal");
        assert_eq!(result.acquired(), Some(item_index(0)));
        assert_eq!(
            result.changes()[0],
            change(
                ChangeSource::Price {
                    item: item_index(0)
                },
                1,
                -5,
                20,
                15
            )
        );
        assert_eq!(e.state().items(), &[1]);
        assert_eq!(e.state().stats()[1], 15);
        assert_eq!(result.observation(), &[6, 15, 1]);
    }

    #[test]
    fn acquired_item_passives_apply_same_step() {
        let mut e = engine(&fixture());
        let result = e.step(1).expect("buy is legal");
        assert_eq!(e.state().stats()[0], 6);
        assert_eq!(
            result.changes().last(),
            Some(&change(
                ChangeSource::Passive {
                    item: item_index(0)
                },
                0,
                1,
                5,
                6
            ))
        );
    }

    #[test]
    fn step_applies_action_effects() {
        let mut e = engine(&fixture());
        let result = e.step(2).expect("boost is legal");
        assert_eq!(e.state().stats(), &[8, 20]);
        assert_eq!(
            result.changes(),
            &[change(ChangeSource::Action, 0, 3, 5, 8)]
        );
    }

    #[test]
    fn step_applies_per_step_effects() {
        let mut document = fixture();
        document["per_step_effects"] = json!({ "hp": -1, "gold": 2 });
        let mut e = engine(&document);
        e.step(0).expect("rest is legal");
        assert_eq!(e.state().stats(), &[4, 22]);
        e.step(0).expect("rest is legal");
        assert_eq!(e.state().stats(), &[3, 24]);
    }

    #[test]
    fn step_applies_passives_times_owned() {
        let mut e = engine(&fixture());
        let mut state = e.state().clone();
        state.items = vec![2];
        e.load_state(state).expect("valid state");
        let result = e.step(0).expect("rest is legal");
        assert_eq!(e.state().stats(), &[7, 20]);
        assert_eq!(
            result.changes(),
            &[change(
                ChangeSource::Passive {
                    item: item_index(0)
                },
                0,
                2,
                5,
                7
            )]
        );
    }

    #[test]
    fn step_order_changes_outcome() {
        // hp 9 of max 10: action +5 clamps to 10, then per-step -5 gives 5.
        // Per-step first would give 4 then 9.
        let mut document = fixture();
        document["actions"][2]["effects"] = json!({ "hp": 5 });
        document["per_step_effects"] = json!({ "hp": -5 });
        let mut e = engine_at(&document, &[9, 20]);
        e.step(2).expect("boost is legal");
        assert_eq!(e.state().stats()[0], 5);
    }

    #[test]
    fn clamp_at_max() {
        let mut e = engine_at(&fixture(), &[9, 20]);
        let result = e.step(2).expect("boost is legal");
        assert_eq!(e.state().stats()[0], 10);
        assert_eq!(
            result.changes(),
            &[change(ChangeSource::Action, 0, 3, 9, 10)]
        );
    }

    #[test]
    fn clamp_at_min() {
        let mut document = fixture();
        document["actions"][2]["effects"] = json!({ "hp": -20, "gold": -500 });
        let mut e = engine(&document);
        e.step(2).expect("boost is legal");
        assert_eq!(e.state().stats(), &[0, -100]);
    }

    #[test]
    fn clamp_per_source_not_at_end() {
        // Action -5 from hp 2 clamps to 0; per-step +3 then gives 3, where
        // a single clamp at the end would give 0.
        let mut document = fixture();
        document["actions"][2]["effects"] = json!({ "hp": -5 });
        document["per_step_effects"] = json!({ "hp": 3 });
        let mut e = engine_at(&document, &[2, 20]);
        e.step(2).expect("boost is legal");
        assert_eq!(e.state().stats()[0], 3);

        // Each item is its own source: +5 clamps 9 to 10, then -5 gives 5.
        let mut document = fixture();
        document["items"] = json!([
            { "id": "up", "label": "Up", "passive_effects": { "hp": 5 } },
            { "id": "down", "label": "Down", "passive_effects": { "hp": -5 } }
        ]);
        document["actions"][1]["acquires"] = json!("up");
        let mut e = engine(&document);
        let mut state = e.state().clone();
        state.stats = vec![9, 20];
        state.items = vec![1, 1];
        e.load_state(state).expect("valid state");
        e.step(0).expect("rest is legal");
        assert_eq!(e.state().stats()[0], 5);
    }

    /// A stat spanning the whole format range and an item with an extreme
    /// passive and `max_owned`.
    fn extreme_fixture(passive: i64) -> Value {
        json!({
            "schema_version": "1", "id": "extreme", "name": "Extreme", "locale": "en",
            "max_steps": 5,
            "stats": [ { "id": "s", "label": "S", "min": -LIMIT, "max": LIMIT, "initial": 0 } ],
            "actions": [
                { "id": "rest", "label": "Rest" },
                { "id": "up", "label": "Up", "effects": { "s": LIMIT } },
                { "id": "down", "label": "Down", "effects": { "s": -LIMIT } },
                { "id": "buy", "label": "Buy", "acquires": "big" }
            ],
            "items": [ { "id": "big", "label": "Big", "price": { "s": LIMIT },
                         "passive_effects": { "s": passive }, "max_owned": LIMIT } ]
        })
    }

    #[test]
    fn passive_product_saturates() {
        for (passive, start, expected) in [(LIMIT, -LIMIT, LIMIT), (-LIMIT, LIMIT, -LIMIT)] {
            let mut e = engine(&extreme_fixture(passive));
            let mut state = e.state().clone();
            state.stats = vec![start];
            state.items = vec![u64::try_from(LIMIT).expect("positive")];
            e.load_state(state).expect("valid state");
            let result = e.step(0).expect("rest is legal");
            assert_eq!(e.state().stats(), &[expected]);
            let delta = if passive > 0 { i64::MAX } else { i64::MIN };
            assert_eq!(result.changes()[0].delta, delta, "saturated product");
        }
    }

    #[test]
    fn delta_extremes_saturate() {
        let document = extreme_fixture(1);
        let mut e = engine_at(&document, &[LIMIT]);
        e.step(1).expect("up is legal");
        assert_eq!(e.state().stats(), &[LIMIT]);
        let mut e = engine_at(&document, &[-LIMIT]);
        e.step(2).expect("down is legal");
        assert_eq!(e.state().stats(), &[-LIMIT]);
        // The largest price from the largest value: LIMIT - LIMIT + passive.
        let mut e = engine_at(&document, &[LIMIT]);
        e.step(3).expect("buy is legal");
        assert_eq!(e.state().stats(), &[1]);
    }

    #[test]
    fn max_owned_blocks_further_purchase() {
        let mut e = engine(&fixture());
        e.step(1).expect("first purchase");
        e.step(1).expect("second purchase");
        assert_eq!(e.state().items(), &[2]);
        assert_eq!(e.state().stats()[1], 10);
        let before = e.clone();
        assert!(matches!(
            e.step(1),
            Err(InvalidActionError::Illegal { index: 1, .. })
        ));
        assert_eq!(e, before);
    }

    #[test]
    fn step_result_lists_changes_in_order() {
        let mut document = fixture();
        document["actions"][1]["effects"] = json!({ "gold": 1, "hp": 9 });
        document["per_step_effects"] = json!({ "hp": -2 });
        let mut e = engine(&document);
        let result = e.step(1).expect("buy is legal");
        let tool = item_index(0);
        assert_eq!(
            result.changes(),
            &[
                change(ChangeSource::Price { item: tool }, 1, -5, 20, 15),
                // Stat declaration order within a source, whatever the key order.
                change(ChangeSource::Action, 0, 9, 5, 10),
                change(ChangeSource::Action, 1, 1, 15, 16),
                change(ChangeSource::PerStep, 0, -2, 10, 8),
                change(ChangeSource::Passive { item: tool }, 0, 1, 8, 9),
            ]
        );
        // A clamped no-op is still recorded.
        let result = e.step(2).expect("boost is legal");
        assert_eq!(
            result.changes()[0],
            change(ChangeSource::Action, 0, 3, 9, 10)
        );
        assert_eq!(
            result.changes()[1],
            change(ChangeSource::PerStep, 0, -2, 10, 8)
        );
    }

    #[test]
    fn truncates_at_max_steps() {
        let mut document = fixture();
        document["max_steps"] = json!(2);
        let mut e = engine(&document);
        e.step(0).expect("first step");
        assert_eq!(e.state().status(), Status::Running);
        e.step(0).expect("second step");
        assert_eq!(e.state().step(), 2);
        assert_eq!(e.state().status(), Status::Truncated);
        assert_eq!(e.action_mask(), vec![false; 4]);
        // The truncated state is loadable.
        let state = e.state().clone();
        assert_eq!(engine(&document).load_state(state), Ok(()));
    }

    #[test]
    fn step_after_truncation_errors() {
        let mut document = fixture();
        document["max_steps"] = json!(1);
        let mut e = engine(&document);
        e.step(0).expect("only step");
        let before = e.clone();
        assert_eq!(e.step(0), Err(InvalidActionError::EpisodeEnded));
        assert_eq!(e, before);
    }

    /// Four counter stats `a`-`d`, the given events, and a single `rest`
    /// action.
    fn event_fixture(max_steps: u64, events: &Value) -> Value {
        json!({
            "schema_version": "1", "id": "events", "name": "Events", "locale": "en",
            "max_steps": max_steps,
            "stats": [
                { "id": "a", "label": "A", "min": 0, "max": 1_000_000, "initial": 0 },
                { "id": "b", "label": "B", "min": 0, "max": 1_000_000, "initial": 0 },
                { "id": "c", "label": "C", "min": 0, "max": 1_000_000, "initial": 0 },
                { "id": "d", "label": "D", "min": 0, "max": 1_000_000, "initial": 0 }
            ],
            "actions": [ { "id": "rest", "label": "Rest" } ],
            "events": events
        })
    }

    #[test]
    fn probability_edges() {
        let document = event_fixture(
            200,
            &json!([
                { "id": "never", "label": "Never", "probability": 0.0, "effects": { "a": 1 } },
                { "id": "always", "label": "Always", "probability": 1.0, "effects": { "b": 1 } },
                { "id": "blocked", "label": "Blocked", "probability": 1.0,
                  "conditions": [ { "stat": "a", "op": ">", "value": 0 } ],
                  "effects": { "c": 1 } }
            ]),
        );
        let mut e = engine(&document);
        e.reset(5);
        for _ in 0..200 {
            let result = e.step(0).expect("rest is legal");
            assert_eq!(result.events().len(), 1);
            assert_eq!(result.events()[0].index(), 1);
            assert_eq!(result.events()[0].text(), None, "no `text` declared");
        }
        assert_eq!(e.state().stats(), &[0, 200, 0, 0]);
    }

    #[test]
    fn every_event_draws_once_per_step() {
        let document = event_fixture(
            10,
            &json!([
                { "id": "zero", "label": "Zero", "probability": 0.0, "effects": { "a": 1 } },
                { "id": "one", "label": "One", "probability": 1.0, "effects": { "a": 1 } },
                { "id": "blocked", "label": "Blocked", "probability": 0.5,
                  "conditions": [ { "item": "none", "op": ">", "value": 0 } ],
                  "effects": { "a": 1 } }
            ]),
        );
        let mut document = document;
        document["items"] = json!([ { "id": "none", "label": "None" } ]);
        let mut e = engine(&document);
        e.reset(11);
        let mut expected = crate::Rng::new(11);
        for _ in 0..4 {
            e.step(0).expect("rest is legal");
            for _ in 0..3 {
                expected.next_u32();
            }
            assert_eq!(e.state().rng(), &expected);
        }
    }

    #[test]
    fn empirical_rate_matches_probability() {
        const ROLLS: u64 = 100_000;
        let probabilities = [0.1, 0.25, 0.5, 0.9];
        let events: Vec<Value> = ["a", "b", "c", "d"]
            .iter()
            .zip(probabilities)
            .map(|(stat, p)| {
                json!({ "id": format!("e_{stat}"), "label": "E", "probability": p,
                        "effects": { *stat: 1 } })
            })
            .collect();
        let mut e = engine(&event_fixture(ROLLS, &Value::from(events)));
        e.reset(2026);
        for _ in 0..ROLLS {
            e.step(0).expect("rest is legal");
        }
        assert_eq!(e.state().status(), Status::Truncated);
        for (&count, p) in e.state().stats().iter().zip(probabilities) {
            let count = f64::from(u32::try_from(count).expect("at most ROLLS"));
            let rate = count / f64::from(u32::try_from(ROLLS).expect("small"));
            // Within 1 % of `p` (relative), which is stricter than ±0.01
            // absolute; deterministic because the seed is fixed.
            assert!(
                (rate - p).abs() <= 0.01 * p,
                "rate {rate} for probability {p}"
            );
        }
    }

    #[test]
    fn conditions_see_state_at_roll_time() {
        // Per-step effects run before events; the first event sets `b`,
        // which the second requires and the third forbids.
        let mut document = event_fixture(
            5,
            &json!([
                { "id": "after_per_step", "label": "P", "probability": 1.0,
                  "conditions": [ { "stat": "a", "op": "==", "value": 1 } ],
                  "effects": { "b": 1 } },
                { "id": "needs_b", "label": "N", "probability": 1.0,
                  "conditions": [ { "stat": "b", "op": "==", "value": 1 } ],
                  "effects": { "c": 1 } },
                { "id": "forbids_b", "label": "F", "probability": 1.0,
                  "conditions": [ { "stat": "b", "op": "==", "value": 0 } ],
                  "effects": { "d": 1 } }
            ]),
        );
        document["per_step_effects"] = json!({ "a": 1 });
        let mut e = engine(&document);
        let result = e.step(0).expect("rest is legal");
        assert_eq!(e.state().stats(), &[1, 1, 1, 0]);
        let fired: Vec<usize> = result.events().iter().map(FiredEvent::index).collect();
        assert_eq!(fired, vec![0, 1]);
    }

    #[test]
    fn event_effects_clamp_and_are_recorded() {
        let mut document = event_fixture(
            5,
            &json!([
                { "id": "jackpot", "label": "Jackpot", "text": "Lucky!", "probability": 1.0,
                  "effects": { "a": 2_000_000, "b": -3 } }
            ]),
        );
        document["stats"][1]["initial"] = json!(1);
        let mut e = engine(&document);
        let result = e.step(0).expect("rest is legal");
        assert_eq!(e.state().stats(), &[1_000_000, 0, 0, 0]);
        let source = ChangeSource::Event { event: 0 };
        assert_eq!(
            result.changes(),
            &[
                change(source, 0, 2_000_000, 0, 1_000_000),
                change(source, 1, -3, 1, 0),
            ]
        );
        let fired = &result.events()[0];
        assert_eq!(fired.index(), 0);
        assert_eq!(fired.id().as_str(), "jackpot");
        assert_eq!(fired.text(), Some("Lucky!"));
    }

    #[test]
    fn same_seed_same_events() {
        let document = event_fixture(
            50,
            &json!([
                { "id": "x", "label": "X", "probability": 0.3, "effects": { "a": 1 } },
                { "id": "y", "label": "Y", "probability": 0.6, "effects": { "b": 1 } }
            ]),
        );
        let run = |seed| {
            let mut e = engine(&document);
            e.reset(seed);
            (0..50)
                .map(|_| e.step(0).expect("rest is legal").events().to_vec())
                .collect::<Vec<_>>()
        };
        assert_eq!(run(99), run(99));
        assert_ne!(run(99), run(100), "different seeds give different events");
    }

    #[test]
    fn save_load_continue_matches_uninterrupted() {
        // The event makes the test cover the PRNG once events draw from it.
        let mut document = fixture();
        document["max_steps"] = json!(8);
        document["per_step_effects"] = json!({ "gold": 1 });
        document["events"] = json!([
            { "id": "luck", "label": "Luck", "probability": 0.5, "effects": { "gold": 3 } }
        ]);
        let actions = [1, 2, 0, 1, 2, 0, 0, 2];
        let mut uninterrupted = engine(&document);
        uninterrupted.reset(17);
        let expected: Vec<_> = actions
            .iter()
            .map(|&a| {
                (
                    uninterrupted.step(a).expect("legal"),
                    uninterrupted.state().clone(),
                )
            })
            .collect();
        assert_eq!(uninterrupted.state().status(), Status::Truncated);

        for split in 0..actions.len() {
            let mut first = engine(&document);
            first.reset(17);
            for &a in &actions[..split] {
                first.step(a).expect("legal");
            }
            let text = serde_json::to_string(first.state()).expect("serializes");
            let saved: GameState = serde_json::from_str(&text).expect("deserializes");
            let mut resumed = engine(&document);
            resumed.load_state(saved).expect("valid state");
            for (offset, &a) in actions[split..].iter().enumerate() {
                let result = resumed.step(a).expect("legal");
                assert_eq!((result, resumed.state().clone()), expected[split + offset]);
            }
        }
    }
}
