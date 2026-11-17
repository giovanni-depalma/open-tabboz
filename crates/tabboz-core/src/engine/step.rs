//! The result of a step and the helpers that apply one effect source and
//! track the status changes of a step.

use serde::{Serialize, Serializer};

use crate::rng::Threshold;
use crate::scenario::{
    Action, Effects, EventId, Item, ItemIndex, MAX_INT, ScenarioStatus, Stat, StatIndex, StatMap,
    StatusId, StatusIndex,
};

/// How a terminated episode ended (*Step order* steps 10-12 in
/// `docs/scenario-format.md`).
///
/// A failure condition and a dead end share [`Outcome::Failure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// A `victory` condition held (step 11).
    Victory,
    /// A `failure` condition held (step 10), or no action was legal in the
    /// new state (step 12).
    Failure,
}

/// Serializes an optional outcome as the spec's `"none"`, `"victory"`, or
/// `"failure"`.
///
/// The signature, with the field taken by reference, is imposed by serde's
/// `serialize_with`.
#[expect(
    clippy::ref_option,
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's serialize_with passes the field by reference"
)]
fn serialize_outcome<S: Serializer>(
    outcome: &Option<Outcome>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match outcome {
        Some(outcome) => outcome.serialize(serializer),
        None => serializer.serialize_str("none"),
    }
}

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
    /// The `per_step_effects` of a status of the active set (step 6a,
    /// format version 2).
    StatusPassive {
        /// The active status.
        status: StatusIndex,
    },
    /// The `effects` of the outcome chosen for the action taken (step 4,
    /// format version 3), scaled like the action's own `effects`.
    ActionOutcome {
        /// The position of the outcome in
        /// [`Action::outcomes`](crate::Action::outcomes).
        outcome: usize,
    },
    /// The `effects` of a random event that fired (step 7).
    Event {
        /// The position of the event in
        /// [`Scenario::events`](crate::Scenario::events).
        event: usize,
    },
    /// The `effects` of the outcome chosen for a random event that fired
    /// (step 7, format version 3), never scaled.
    EventOutcome {
        /// The position of the event in
        /// [`Scenario::events`](crate::Scenario::events).
        event: usize,
        /// The position of the outcome in
        /// [`RandomEvent::outcomes`](crate::RandomEvent::outcomes).
        outcome: usize,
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
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepResult {
    pub(crate) observation: Vec<i64>,
    pub(crate) acquired: Option<ItemIndex>,
    pub(crate) changes: Vec<StatChange>,
    pub(crate) events: Vec<FiredEvent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) action_outcome: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) event_outcomes: Option<Vec<Option<usize>>>,
    /// Diagnostic for balance tooling; not part of the step result of the
    /// format spec (*Step order* step 14), so it is not serialized and the
    /// golden trajectories don't record it.
    #[serde(skip)]
    pub(crate) eligible_events: Vec<usize>,
    pub(crate) reward: f64,
    pub(crate) terminated: bool,
    pub(crate) truncated: bool,
    #[serde(serialize_with = "serialize_outcome")]
    pub(crate) outcome: Option<Outcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) applied: Option<Vec<StatusId>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) cleared: Option<Vec<StatusId>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) expired: Option<Vec<StatusId>>,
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

    /// Returns the position of the outcome applied for the action taken
    /// (step 4, format version 3) in
    /// [`Action::outcomes`](crate::Action::outcomes), or `None` when the
    /// action has no outcomes or every weight was `0` (*Step result* in
    /// the format spec).
    #[must_use]
    pub fn action_outcome(&self) -> Option<usize> {
        self.action_outcome
    }

    /// Returns, for each fired event in the order of
    /// [`events`](Self::events), the position of the outcome chosen for it
    /// in [`RandomEvent::outcomes`](crate::RandomEvent::outcomes), or
    /// `None` when the event has no outcomes or every weight was `0`
    /// (*Step result* in the format spec). The list itself is `None` when
    /// the scenario declares no outcomes (format versions 1 and 2 always),
    /// and empty when no event fired.
    #[must_use]
    pub fn event_outcomes(&self) -> Option<&[Option<usize>]> {
        self.event_outcomes.as_deref()
    }

    /// Returns the positions in [`Scenario::events`](crate::Scenario::events)
    /// of the events whose `conditions` held when they were rolled and, for
    /// an event with memory (format version 3), whose cooldown value was
    /// `0` (*Step order* step 7), in declaration order, whether or not the
    /// roll succeeded. Every fired event is eligible.
    ///
    /// This is a diagnostic for balance tooling (an event's trigger rate
    /// over the steps where it could fire). It is not part of the
    /// serialized step result. Computing it means every event's conditions
    /// are evaluated on every step, even when the roll fails; that is a few
    /// integer comparisons and draws nothing from the PRNG.
    #[must_use]
    pub fn eligible_events(&self) -> &[usize] {
        &self.eligible_events
    }

    /// Returns the reward of the step (*Reward* in the format spec): the
    /// weighted stat changes plus `victory_bonus` or `failure_penalty` when
    /// the step terminates the episode.
    #[must_use]
    pub fn reward(&self) -> f64 {
        self.reward
    }

    /// Returns `true` when the step ended the episode in victory or failure.
    /// Never `true` together with [`truncated`](Self::truncated).
    #[must_use]
    pub fn terminated(&self) -> bool {
        self.terminated
    }

    /// Returns `true` when the step reached `max_steps` without terminating
    /// the episode.
    #[must_use]
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// Returns how the episode ended, or `None` when it goes on or was
    /// truncated. Serialized as `"none"`, `"victory"`, or `"failure"`.
    #[must_use]
    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    /// Returns the statuses whose last change in the step was an apply,
    /// refreshes included, in status declaration order (*Step result* in
    /// the format spec). `None` when the scenario declares no status.
    #[must_use]
    pub fn applied(&self) -> Option<&[StatusId]> {
        self.applied.as_deref()
    }

    /// Returns the statuses whose last change in the step was a clear and
    /// that some clear in the step took from `> 0` to `0`, in status
    /// declaration order. `None` when the scenario declares no status.
    #[must_use]
    pub fn cleared(&self) -> Option<&[StatusId]> {
        self.cleared.as_deref()
    }

    /// Returns the statuses that reached `0` in the tick (*Step order* step
    /// 7a), in status declaration order. `None` when the scenario declares
    /// no status.
    #[must_use]
    pub fn expired(&self) -> Option<&[StatusId]> {
        self.expired.as_deref()
    }
}

/// The last change made to a status during a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LastChange {
    Apply,
    Clear,
}

/// The status bookkeeping of one step (*Status values* and *Activation
/// timing* in the format spec): the active set recorded at step 2 and, for
/// each status, its last change in step order and whether some clear took
/// it from `> 0` to `0`. The active set decides every status effect of the
/// step; the changes decide the tick and the `applied` and `cleared` lists.
#[derive(Debug)]
pub(crate) struct StatusChanges {
    active: Vec<bool>,
    last: Vec<Option<LastChange>>,
    emptied_by_clear: Vec<bool>,
}

impl StatusChanges {
    /// Records the active set from the status `values` at the start of the
    /// step (step 2), with no change yet.
    pub(crate) fn new(values: &[u64]) -> Self {
        let count = values.len();
        Self {
            active: values.iter().map(|&value| value > 0).collect(),
            last: vec![None; count],
            emptied_by_clear: vec![false; count],
        }
    }

    /// Returns, for each declared status, whether it is in the active set
    /// of the step.
    pub(crate) fn active(&self) -> &[bool] {
        &self.active
    }

    /// Applies the status changes of one source: every status of `apply`
    /// in list order, then every status of `clear` in list order.
    pub(crate) fn apply_source(
        &mut self,
        declared: &[ScenarioStatus],
        values: &mut [u64],
        apply: &[StatusIndex],
        clear: &[StatusIndex],
    ) {
        for status in apply {
            let index = status.get();
            values[index] = declared[index].applied_value();
            self.last[index] = Some(LastChange::Apply);
        }
        for status in clear {
            let index = status.get();
            if values[index] > 0 {
                self.emptied_by_clear[index] = true;
            }
            values[index] = 0;
            self.last[index] = Some(LastChange::Clear);
        }
    }

    /// The status tick (*Step order* step 7a): decrements every timed
    /// status with a value `> 0` whose last change in the step was not an
    /// apply, and returns those that reached `0`, in declaration order.
    /// Permanent statuses never tick.
    pub(crate) fn tick(&self, declared: &[ScenarioStatus], values: &mut [u64]) -> Vec<StatusIndex> {
        let mut expired = Vec::new();
        for (index, (status, value)) in declared.iter().zip(values.iter_mut()).enumerate() {
            if status.duration().is_some()
                && *value > 0
                && self.last[index] != Some(LastChange::Apply)
            {
                *value -= 1;
                if *value == 0 {
                    expired.push(crate::scenario::status_index(index));
                }
            }
        }
        expired
    }

    /// Returns the statuses whose last change was an apply, in declaration
    /// order.
    pub(crate) fn applied(&self) -> Vec<StatusIndex> {
        self.matching(|index| self.last[index] == Some(LastChange::Apply))
    }

    /// Returns the statuses whose last change was a clear and that some
    /// clear took from `> 0` to `0`, in declaration order.
    pub(crate) fn cleared(&self) -> Vec<StatusIndex> {
        self.matching(|index| {
            self.last[index] == Some(LastChange::Clear) && self.emptied_by_clear[index]
        })
    }

    fn matching(&self, keep: impl Fn(usize) -> bool) -> Vec<StatusIndex> {
        (0..self.last.len())
            .filter(|&index| keep(index))
            .map(crate::scenario::status_index)
            .collect()
    }
}

/// Scales a delta by `percent`: `trunc(delta * percent / 100)`, clamped to
/// `±(2^53-1)` (*Action scaling* in `docs/scenario-format.md`).
///
/// The product is exact in `i128` (`|delta| <= 2^53-1` and
/// `percent < 2^32`) and Rust's integer division truncates toward zero. The
/// result is within `±(2^53-1)`, so it fits in an `i64`.
pub(crate) fn scale_delta(delta: i64, percent: u32) -> i64 {
    let scaled = i128::from(delta) * i128::from(percent) / 100;
    let clamped = scaled.clamp(-i128::from(MAX_INT), i128::from(MAX_INT));
    // The clamp keeps the value within `±(2^53-1)`, so the conversion
    // cannot fail; the fallback keeps it panic-free.
    i64::try_from(clamped).unwrap_or(0)
}

/// Returns the statuses of the active set, in declaration order.
fn active_statuses<'a>(
    declared: &'a [ScenarioStatus],
    active: &'a [bool],
) -> impl Iterator<Item = &'a ScenarioStatus> {
    declared
        .iter()
        .zip(active)
        .filter_map(|(status, &on)| on.then_some(status))
}

/// Returns `effects`, those of `action` or of its chosen outcome, with
/// every delta scaled by the active set (*Step order* step 4): for each
/// active status in declaration order, each of its `action_scaling` entries
/// in list order that matches the action, the stat, and the current sign of
/// the delta scales it.
pub(crate) fn scaled_action_effects(
    declared: &[ScenarioStatus],
    active: &[bool],
    action: &Action,
    effects: &Effects,
) -> Effects {
    let entries = effects
        .entries()
        .iter()
        .map(|&(stat, delta)| {
            let mut delta = delta;
            for status in active_statuses(declared, active) {
                for entry in status.action_scaling() {
                    if entry.matches(action, stat, delta) {
                        delta = scale_delta(delta, entry.percent());
                    }
                }
            }
            (stat, delta)
        })
        .collect();
    StatMap::from_entries(entries)
}

/// Returns the threshold of the event at `event` scaled by the active set
/// (*Step order* step 7): for each active status in declaration order,
/// each of its `event_scaling` entries in list order that lists the event
/// scales it.
pub(crate) fn scaled_threshold(
    declared: &[ScenarioStatus],
    active: &[bool],
    event: usize,
    threshold: Threshold,
) -> Threshold {
    let mut threshold = threshold;
    for status in active_statuses(declared, active) {
        for entry in status.event_scaling() {
            if entry.events().contains(&event) {
                threshold = threshold.scaled(entry.percent());
            }
        }
    }
    threshold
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

/// Applies the `item_effects` of one source to the owned counts (*Item
/// effects* in the format spec): each delta is added exactly and the count
/// clamped to `0..=max_owned`. Item effects are never scaled.
pub(crate) fn apply_item_effects(items: &[Item], owned: &mut [u64], effects: &[(ItemIndex, i64)]) {
    for &(item, delta) in effects {
        let index = item.get();
        let max = items[index].max_owned();
        // Exact in `i128`: counts are at most `max_owned <= 2^53-1` and
        // deltas within `±(2^53-1)`.
        let count = (i128::from(owned[index]) + i128::from(delta)).clamp(0, i128::from(max));
        // The clamp keeps the count within `0..=max_owned`, so the
        // conversion cannot fail; the fallback keeps it panic-free.
        owned[index] = u64::try_from(count).unwrap_or(max);
    }
}

/// Returns the stat part of the reward (*Reward* steps 1-2 in the format
/// spec): starting from `+0.0`, adds `weight * Δs` for each weighted stat in
/// stat declaration order, where `Δs` is its value in `values` minus its
/// value in `snapshot`.
///
/// Each term is a separate multiply and add: Rust never contracts them into
/// a fused multiply-add, so native and WASM results are bit-identical.
pub(crate) fn stat_reward(snapshot: &[i64], values: &[i64], weights: &StatMap<f64>) -> f64 {
    let mut reward = 0.0;
    for &(stat, weight) in weights.entries() {
        let index = stat.get();
        // Stat values are bounded by ±(2^53-1), so the difference cannot
        // overflow; saturating keeps it panic-free.
        let delta = values[index].saturating_sub(snapshot[index]);
        #[expect(
            clippy::cast_precision_loss,
            reason = "the spec converts Δs to the nearest double, ties to even, as `as f64` does"
        )]
        let delta = delta as f64;
        reward += weight * delta;
    }
    reward
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{ChangeSource, FiredEvent, Outcome, StatChange, StepResult};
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
        let first = e.step(0).expect("first step");
        assert_eq!(e.state().status(), Status::Running);
        assert!(!first.truncated());
        let second = e.step(0).expect("second step");
        assert_ending(&second, 0.0, false, true, None);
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

    /// [`fixture`] with termination and reward: failure when `hp <= 0`,
    /// victory when `gold >= 50`, and `boost` changing `hp` by -5 and `gold`
    /// by +5.
    fn ending_fixture() -> Value {
        let mut document = fixture();
        document["max_steps"] = json!(10);
        document["actions"][2]["effects"] = json!({ "hp": -5, "gold": 5 });
        document["termination"] = json!({
            "failure": [ { "stat": "hp", "op": "<=", "value": 0 } ],
            "victory": [ { "stat": "gold", "op": ">=", "value": 50 } ]
        });
        document["reward"] = json!({
            "stat_weights": { "hp": 1.0, "gold": 0.5 },
            "victory_bonus": 10.0,
            "failure_penalty": -20.0
        });
        document
    }

    /// Asserts the end-of-step flags and the reward, bit for bit.
    fn assert_ending(
        result: &StepResult,
        reward: f64,
        terminated: bool,
        truncated: bool,
        outcome: Option<Outcome>,
    ) {
        assert_eq!(result.reward().to_bits(), reward.to_bits(), "{result:?}");
        assert_eq!(result.terminated(), terminated, "terminated");
        assert_eq!(result.truncated(), truncated, "truncated");
        assert_eq!(result.outcome(), outcome, "outcome");
    }

    #[test]
    fn running_step_has_no_ending() {
        let mut e = engine(&ending_fixture());
        let result = e.step(0).expect("rest is legal");
        assert_ending(&result, 0.0, false, false, None);
        assert_eq!(e.state().status(), Status::Running);
    }

    #[test]
    fn failure_wins_over_victory() {
        // hp 1 -> 0 (clamped, Δ -1) and gold 49 -> 54 (Δ +5): both hold.
        let mut e = engine_at(&ending_fixture(), &[1, 49]);
        let result = e.step(2).expect("boost is legal");
        assert_ending(
            &result,
            -1.0 + 2.5 - 20.0,
            true,
            false,
            Some(Outcome::Failure),
        );
        assert_eq!(e.state().status(), Status::Failure);
        assert_eq!(e.action_mask(), vec![false; 4]);
    }

    #[test]
    fn victory_terminates_with_bonus() {
        let mut e = engine_at(&ending_fixture(), &[9, 45]);
        let result = e.step(2).expect("boost is legal");
        assert_ending(
            &result,
            -5.0 + 2.5 + 10.0,
            true,
            false,
            Some(Outcome::Victory),
        );
        assert_eq!(e.state().status(), Status::Victory);
        assert_eq!(e.action_mask(), vec![false; 4]);
    }

    #[test]
    fn victory_wins_over_dead_end() {
        // Every action needs hp >= 6; boost leaves 4 but reaches gold 50.
        let mut document = ending_fixture();
        for action in document["actions"].as_array_mut().expect("array") {
            action["requires"] = json!([ { "stat": "hp", "op": ">=", "value": 6 } ]);
        }
        // Loader rule 7: the initial state must have a legal action.
        document["stats"][0]["initial"] = json!(9);
        document["stats"][1]["initial"] = json!(45);
        let mut e = engine(&document);
        let result = e.step(2).expect("boost is legal");
        // No `failure_penalty` on top of the bonus.
        assert_ending(
            &result,
            -5.0 + 2.5 + 10.0,
            true,
            false,
            Some(Outcome::Victory),
        );
        assert_eq!(e.state().status(), Status::Victory);
    }

    /// A single `rest` action that needs `hp > 0`, with `hp` dropping by
    /// one each step from 2: the second step is a dead end.
    fn dead_end_fixture(max_steps: u64) -> Value {
        json!({
            "schema_version": "1", "id": "dead_end", "name": "Dead end", "locale": "en",
            "max_steps": max_steps,
            "stats": [ { "id": "hp", "label": "Hp", "min": 0, "max": 10, "initial": 2 } ],
            "actions": [ { "id": "rest", "label": "Rest",
                           "requires": [ { "stat": "hp", "op": ">", "value": 0 } ] } ],
            "per_step_effects": { "hp": -1 },
            "reward": { "stat_weights": { "hp": 2.0 }, "victory_bonus": 100.0,
                        "failure_penalty": -7.0 }
        })
    }

    #[test]
    fn dead_end_is_failure() {
        let mut e = engine(&dead_end_fixture(10));
        let first = e.step(0).expect("rest is legal");
        assert_ending(&first, -2.0, false, false, None);
        let second = e.step(0).expect("rest is still legal");
        assert_ending(&second, -2.0 - 7.0, true, false, Some(Outcome::Failure));
        assert_eq!(e.state().status(), Status::Failure);
    }

    #[test]
    fn dead_end_at_max_steps_is_failure_not_truncation() {
        let mut e = engine(&dead_end_fixture(2));
        e.step(0).expect("rest is legal");
        let result = e.step(0).expect("rest is still legal");
        assert_eq!(e.state().step(), 2);
        assert_ending(&result, -2.0 - 7.0, true, false, Some(Outcome::Failure));
        assert_eq!(e.state().status(), Status::Failure);
    }

    #[test]
    fn termination_wins_over_truncation() {
        let mut document = ending_fixture();
        document["max_steps"] = json!(1);
        let mut e = engine_at(&document, &[9, 45]);
        let result = e.step(2).expect("boost is legal");
        assert_eq!(e.state().step(), 1);
        assert_ending(
            &result,
            -5.0 + 2.5 + 10.0,
            true,
            false,
            Some(Outcome::Victory),
        );
        assert_eq!(e.state().status(), Status::Victory);
    }

    #[test]
    fn truncation_adds_stat_reward_only() {
        let mut document = ending_fixture();
        document["max_steps"] = json!(2);
        document["per_step_effects"] = json!({ "gold": 2 });
        let mut e = engine(&document);
        let first = e.step(0).expect("rest is legal");
        assert_ending(&first, 1.0, false, false, None);
        let second = e.step(0).expect("rest is legal");
        assert_ending(&second, 1.0, false, true, None);
        assert_eq!(e.state().status(), Status::Truncated);
    }

    #[test]
    fn reward_uses_clamped_deltas_including_price() {
        // Buy: gold 20 -> 15 (price), hp 10 stays 10 (passive clamped).
        let mut document = ending_fixture();
        document["reward"]["stat_weights"] = json!({ "hp": 3.0, "gold": -0.1 });
        let mut e = engine_at(&document, &[10, 20]);
        let result = e.step(1).expect("buy is legal");
        assert_eq!(e.state().stats(), &[10, 15]);
        assert_ending(&result, 0.0 + 3.0 * 0.0 + -0.1 * -5.0, false, false, None);
    }

    #[test]
    fn reward_sums_in_stat_declaration_order() {
        // (0.1 + 0.2) + 0.3 differs from (0.3 + 0.2) + 0.1 in the last bit,
        // so only declaration order gives this value; `d` has no weight.
        let mut document = event_fixture(5, &json!([]));
        document["per_step_effects"] = json!({ "a": 1, "b": 1, "c": 1, "d": 1 });
        document["reward"] = json!({ "stat_weights": { "c": 0.3, "b": 0.2, "a": 0.1 } });
        let mut e = engine(&document);
        let result = e.step(0).expect("rest is legal");
        let expected = 0.1_f64 + 0.2 + 0.3;
        assert_ne!(expected.to_bits(), (0.3 + 0.2 + 0.1_f64).to_bits());
        assert_ending(&result, expected, false, false, None);
    }

    #[test]
    fn reward_is_positive_zero() {
        // -1.0 * 0.0 is -0.0, but the sum starts at +0.0.
        let mut document = ending_fixture();
        document["reward"]["stat_weights"] = json!({ "hp": -1.0 });
        let mut e = engine(&document);
        let result = e.step(0).expect("rest is legal");
        assert_eq!(result.reward().to_bits(), 0.0_f64.to_bits());
    }

    #[test]
    fn step_after_termination_errors() {
        for (start, status) in [([1, 20], Status::Failure), ([9, 45], Status::Victory)] {
            let mut e = engine_at(&ending_fixture(), &start);
            e.step(2).expect("boost is legal");
            assert_eq!(e.state().status(), status);
            let before = e.clone();
            assert_eq!(e.step(0), Err(InvalidActionError::EpisodeEnded));
            assert_eq!(e, before);
        }
    }

    #[test]
    fn outcome_serializes_as_documented() {
        let mut e = engine_at(&ending_fixture(), &[9, 45]);
        let running = serde_json::to_value(e.clone().step(0).expect("legal")).expect("ok");
        assert_eq!(running["outcome"], json!("none"));
        assert_eq!(running["terminated"], json!(false));
        let won = serde_json::to_value(e.step(2).expect("legal")).expect("ok");
        assert_eq!(won["outcome"], json!("victory"));
        assert_eq!(won["reward"], json!(7.5));
        assert_eq!(won["terminated"], json!(true));
        assert_eq!(won["truncated"], json!(false));
        let mut e = engine_at(&ending_fixture(), &[1, 20]);
        let lost = serde_json::to_value(e.step(2).expect("legal")).expect("ok");
        assert_eq!(lost["outcome"], json!("failure"));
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
    fn eligible_events_ignore_the_roll_and_see_state_at_roll_time() {
        // `never` is eligible but its roll always fails; `needs_b` becomes
        // eligible only after `sets_b` fired earlier in the same step;
        // `forbids_b` is then no longer eligible.
        let document = event_fixture(
            5,
            &json!([
                { "id": "never", "label": "N", "probability": 0.0, "effects": { "a": 1 } },
                { "id": "sets_b", "label": "S", "probability": 1.0,
                  "conditions": [ { "stat": "b", "op": "==", "value": 0 } ],
                  "effects": { "b": 1 } },
                { "id": "needs_b", "label": "B", "probability": 1.0,
                  "conditions": [ { "stat": "b", "op": "==", "value": 1 } ],
                  "effects": { "c": 1 } },
                { "id": "forbids_b", "label": "F", "probability": 1.0,
                  "conditions": [ { "stat": "b", "op": "==", "value": 0 } ],
                  "effects": { "d": 1 } }
            ]),
        );
        let mut e = engine(&document);
        let first = e.step(0).expect("rest is legal");
        assert_eq!(first.eligible_events(), &[0, 1, 2]);
        let fired: Vec<usize> = first.events().iter().map(FiredEvent::index).collect();
        assert_eq!(fired, vec![1, 2]);
        let second = e.step(0).expect("rest is legal");
        assert_eq!(second.eligible_events(), &[0, 2]);
    }

    #[test]
    fn eligible_events_are_not_serialized() {
        let document = event_fixture(
            5,
            &json!([ { "id": "x", "label": "X", "probability": 1.0, "effects": { "a": 1 } } ]),
        );
        let result = engine(&document).step(0).expect("rest is legal");
        assert_eq!(result.eligible_events(), &[0]);
        let value = serde_json::to_value(&result).expect("serializes");
        let keys: Vec<&str> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert!(!keys.contains(&"eligible_events"), "keys: {keys:?}");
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

    /// Version 2: a counter `s`, a timed status `boost` (2 steps, `s` +1),
    /// a permanent status `perm` (`s` +10), and actions that apply and
    /// clear them; `events` are added as given.
    fn status_fixture(events: &Value) -> Value {
        json!({
            "schema_version": "2", "id": "statuses", "name": "Statuses", "locale": "en",
            "max_steps": 50,
            "stats": [ { "id": "s", "label": "S", "min": 0, "max": 1_000_000, "initial": 0 } ],
            "statuses": [
                { "id": "boost", "label": "Boost", "duration": 2,
                  "per_step_effects": { "s": 1 } },
                { "id": "perm", "label": "Perm", "per_step_effects": { "s": 10 } }
            ],
            "actions": [
                { "id": "rest", "label": "Rest" },
                { "id": "apply_boost", "label": "Apply", "apply_statuses": ["boost"] },
                { "id": "clear_boost", "label": "Clear", "clear_statuses": ["boost"] },
                { "id": "apply_perm", "label": "Perm", "apply_statuses": ["perm"] },
                { "id": "clear_perm", "label": "Unperm", "clear_statuses": ["perm"] },
                { "id": "swap", "label": "Swap", "apply_statuses": ["perm"],
                  "clear_statuses": ["boost"] }
            ],
            "events": events
        })
    }

    const REST: usize = 0;
    const APPLY_BOOST: usize = 1;
    const CLEAR_BOOST: usize = 2;
    const APPLY_PERM: usize = 3;
    const CLEAR_PERM: usize = 4;
    const SWAP: usize = 5;

    fn status_engine(events: &Value) -> SimulationEngine {
        engine(&status_fixture(events))
    }

    /// Takes `action` and returns the change of `s`, the status values, and
    /// the `applied`, `cleared`, and `expired` ids.
    fn status_step(e: &mut SimulationEngine, action: usize) -> (i64, Vec<u64>, [Vec<String>; 3]) {
        let before = e.state().stats()[0];
        let result = e.step(action).expect("legal");
        let ids = |list: Option<&[crate::StatusId]>| {
            list.expect("statuses are declared")
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect::<Vec<_>>()
        };
        (
            e.state().stats()[0] - before,
            e.state().statuses().to_vec(),
            [
                ids(result.applied()),
                ids(result.cleared()),
                ids(result.expired()),
            ],
        )
    }

    /// No status in any of the three lists.
    const NONE: [Vec<String>; 3] = [Vec::new(), Vec::new(), Vec::new()];

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|&name| name.to_owned()).collect()
    }

    #[test]
    fn timed_status_acts_in_exactly_the_next_duration_steps() {
        for duration in 1..=4_u64 {
            let mut document = status_fixture(&json!([]));
            document["statuses"][0]["duration"] = json!(duration);
            let mut e = engine(&document);
            for _ in 0..2 {
                e.step(REST).expect("legal");
            }
            // Applied in step k = 3: affects steps 4..=3 + duration.
            let (delta, values, [applied, _, _]) = status_step(&mut e, APPLY_BOOST);
            assert_eq!(delta, 0, "no effect in the step it is applied");
            assert_eq!(values[0], duration, "no tick in the step it is applied");
            assert_eq!(applied, names(&["boost"]));
            for offset in 1..=duration {
                let (delta, values, [_, _, expired]) = status_step(&mut e, REST);
                assert_eq!(delta, 1, "duration {duration}, step k + {offset}");
                assert_eq!(values[0], duration - offset);
                let expected: &[&str] = if offset == duration { &["boost"] } else { &[] };
                assert_eq!(expired, names(expected));
            }
            let (delta, values, _) = status_step(&mut e, REST);
            assert_eq!(delta, 0, "duration {duration}: over after k + n");
            assert_eq!(values[0], 0);
        }
    }

    #[test]
    fn cleared_status_keeps_its_effect_until_the_end_of_the_step() {
        let mut e = status_engine(&json!([]));
        e.step(APPLY_BOOST).expect("legal");
        let (delta, values, [applied, cleared, expired]) = status_step(&mut e, CLEAR_BOOST);
        assert_eq!(delta, 1, "still in the active set of this step");
        assert_eq!(values[0], 0);
        assert_eq!(
            (applied, cleared, expired),
            (vec![], names(&["boost"]), vec![])
        );
        let (delta, _, _) = status_step(&mut e, REST);
        assert_eq!(delta, 0);
    }

    #[test]
    fn clearing_an_inactive_status_changes_nothing() {
        let mut e = status_engine(&json!([]));
        let (delta, values, lists) = status_step(&mut e, CLEAR_BOOST);
        assert_eq!((delta, values), (0, vec![0, 0]));
        assert_eq!(lists, NONE, "not reported as cleared");
    }

    #[test]
    fn reapplying_refreshes_the_duration() {
        let mut e = status_engine(&json!([]));
        e.step(APPLY_BOOST).expect("legal"); // step 1: value 2
        let (_, values, _) = status_step(&mut e, REST); // step 2: acts, 1
        assert_eq!(values[0], 1);
        // Step 3: refresh. It acts (active), resets to 2, and skips the tick.
        let (delta, values, [applied, _, expired]) = status_step(&mut e, APPLY_BOOST);
        assert_eq!((delta, values[0]), (1, 2));
        assert_eq!((applied, expired), (names(&["boost"]), vec![]));
        // So it lasts until step 3 + 2.
        assert_eq!(status_step(&mut e, REST).0, 1);
        let (delta, values, [_, _, expired]) = status_step(&mut e, REST);
        assert_eq!((delta, values[0], expired), (1, 0, names(&["boost"])));
        assert_eq!(status_step(&mut e, REST).0, 0);
    }

    #[test]
    fn permanent_status_reads_one_and_never_ticks() {
        let mut e = status_engine(&json!([]));
        let (delta, values, [applied, _, _]) = status_step(&mut e, APPLY_PERM);
        assert_eq!((delta, values[1], applied), (0, 1, names(&["perm"])));
        for _ in 0..10 {
            let (delta, values, lists) = status_step(&mut e, REST);
            assert_eq!((delta, values[1]), (10, 1));
            assert_eq!(lists, NONE);
        }
        let (delta, values, [_, cleared, _]) = status_step(&mut e, CLEAR_PERM);
        assert_eq!((delta, values[1], cleared), (10, 0, names(&["perm"])));
        assert_eq!(status_step(&mut e, REST).0, 0);
    }

    #[test]
    fn one_source_applies_then_clears() {
        let mut e = status_engine(&json!([]));
        e.step(APPLY_BOOST).expect("legal");
        // Status passives run in declaration order: boost (+1) only, since
        // perm is applied in this step.
        let (delta, values, [applied, cleared, _]) = status_step(&mut e, SWAP);
        assert_eq!((delta, values), (1, vec![0, 1]));
        assert_eq!((applied, cleared), (names(&["perm"]), names(&["boost"])));
        assert_eq!(status_step(&mut e, REST).0, 10);
    }

    #[test]
    fn last_change_wins_across_sources() {
        // The action applies boost, then an event clears it.
        let clearing = json!([
            { "id": "wipe", "label": "Wipe", "probability": 1.0,
              "clear_statuses": ["boost"] }
        ]);
        let mut e = status_engine(&clearing);
        let (delta, values, [applied, cleared, expired]) = status_step(&mut e, APPLY_BOOST);
        assert_eq!((delta, values[0]), (0, 0));
        // Inactive at the start, applied, then cleared: reported as cleared.
        assert_eq!(
            (applied, cleared, expired),
            (vec![], names(&["boost"]), vec![])
        );
        assert_eq!(
            status_step(&mut e, REST).0,
            0,
            "never entered the active set"
        );

        // The action clears boost, then an event applies it: no tick.
        let applying = json!([
            { "id": "spark", "label": "Spark", "probability": 1.0,
              "conditions": [ { "status": "boost", "op": "==", "value": 0 } ],
              "apply_statuses": ["boost"] }
        ]);
        let mut e = status_engine(&applying);
        let (_, values, [applied, _, _]) = status_step(&mut e, REST);
        assert_eq!((values[0], applied), (2, names(&["boost"])));
        let (delta, values, [applied, cleared, expired]) = status_step(&mut e, CLEAR_BOOST);
        assert_eq!((delta, values[0]), (1, 2));
        assert_eq!(
            (applied, cleared, expired),
            (names(&["boost"]), vec![], vec![])
        );
    }

    #[test]
    fn status_conditions_read_the_current_value() {
        // The event sees the value set by the action earlier in the step.
        let events = json!([
            { "id": "seen", "label": "Seen", "probability": 1.0,
              "conditions": [ { "status": "boost", "op": "==", "value": 2 } ],
              "effects": { "s": 1000 } }
        ]);
        let mut e = status_engine(&events);
        let result = e.step(APPLY_BOOST).expect("legal");
        assert_eq!(result.events().len(), 1);
        assert_eq!(e.state().stats(), &[1000]);
        // An action can require a status.
        let mut document = status_fixture(&json!([]));
        document["actions"][CLEAR_BOOST]["requires"] =
            json!([ { "status": "boost", "op": ">", "value": 0 } ]);
        let mut e = engine(&document);
        assert!(!e.action_mask()[CLEAR_BOOST]);
        e.step(APPLY_BOOST).expect("legal");
        assert!(e.action_mask()[CLEAR_BOOST]);
    }

    #[test]
    fn status_passives_are_recorded_after_item_passives() {
        let mut document = status_fixture(&json!([]));
        document["per_step_effects"] = json!({ "s": 2 });
        document["statuses"][0]["duration"] = json!(5);
        document["items"] = json!([
            { "id": "charm", "label": "Charm", "passive_effects": { "s": 100 } }
        ]);
        let mut e = engine(&document);
        // s: 0 + 2, then 2 + 2 + 1 (boost active in step 2).
        e.step(APPLY_BOOST).expect("legal");
        e.step(APPLY_PERM).expect("legal");
        let mut state = e.state().clone();
        state.items = vec![1];
        e.load_state(state).expect("valid state");
        let result = e.step(REST).expect("legal");
        let boost = crate::scenario::status_index(0);
        let perm = crate::scenario::status_index(1);
        assert_eq!(
            result.changes(),
            &[
                change(ChangeSource::PerStep, 0, 2, 5, 7),
                change(
                    ChangeSource::Passive {
                        item: item_index(0)
                    },
                    0,
                    100,
                    7,
                    107
                ),
                change(
                    ChangeSource::StatusPassive { status: boost },
                    0,
                    1,
                    107,
                    108
                ),
                change(
                    ChangeSource::StatusPassive { status: perm },
                    0,
                    10,
                    108,
                    118
                ),
            ]
        );
        let value = serde_json::to_value(result.changes()[2]).expect("serializes");
        assert_eq!(
            value["source"],
            json!({ "kind": "status_passive", "status": 0 })
        );
    }

    #[test]
    fn status_lists_are_serialized_only_with_statuses() {
        let result = engine(&fixture()).step(0).expect("legal");
        assert_eq!(
            (result.applied(), result.cleared(), result.expired()),
            (None, None, None)
        );
        let value = serde_json::to_value(&result).expect("serializes");
        for key in ["applied", "cleared", "expired"] {
            assert!(value.get(key).is_none(), "{key} in {value}");
        }
        let result = status_engine(&json!([])).step(APPLY_BOOST).expect("legal");
        let value = serde_json::to_value(&result).expect("serializes");
        assert_eq!(value["applied"], json!(["boost"]));
        assert_eq!(value["cleared"], json!([]));
        assert_eq!(value["expired"], json!([]));
    }

    #[test]
    fn status_events_draw_once_and_need_no_effects() {
        let events = json!([
            { "id": "spark", "label": "Spark", "probability": 0.5,
              "apply_statuses": ["perm"] }
        ]);
        let mut e = status_engine(&events);
        e.reset(8);
        let mut expected = crate::Rng::new(8);
        for _ in 0..6 {
            e.step(REST).expect("legal");
            expected.next_u32();
            assert_eq!(e.state().rng(), &expected);
        }
    }

    #[test]
    fn save_load_mid_status_continues_identically() {
        let events = json!([
            { "id": "spark", "label": "Spark", "probability": 0.4,
              "apply_statuses": ["boost"] },
            { "id": "fade", "label": "Fade", "probability": 0.3,
              "clear_statuses": ["perm"], "effects": { "s": 5 } }
        ]);
        let document = status_fixture(&events);
        let actions = [
            APPLY_PERM,
            REST,
            APPLY_BOOST,
            REST,
            SWAP,
            REST,
            CLEAR_BOOST,
            REST,
        ];
        let mut uninterrupted = engine(&document);
        uninterrupted.reset(23);
        let expected: Vec<_> = actions
            .iter()
            .map(|&a| {
                (
                    uninterrupted.step(a).expect("legal"),
                    uninterrupted.state().clone(),
                )
            })
            .collect();
        for split in 0..actions.len() {
            let mut first = engine(&document);
            first.reset(23);
            for &a in &actions[..split] {
                first.step(a).expect("legal");
            }
            let text = serde_json::to_string(first.state()).expect("serializes");
            let mut resumed = engine(&document);
            resumed
                .load_state(serde_json::from_str(&text).expect("deserializes"))
                .expect("valid state");
            for (offset, &a) in actions[split..].iter().enumerate() {
                let result = resumed.step(a).expect("legal");
                assert_eq!((result, resumed.state().clone()), expected[split + offset]);
            }
        }
    }

    /// Version 2 scaling: stats `s` and `t`, tags `work` and `play`, and
    /// three statuses.
    ///
    /// - `slow` (2 steps): `u` +1 per step, `work` actions on `s` at 50%,
    ///   and the event `tick` at 0%.
    /// - `double` (permanent): negative deltas on `s` and `t` at 200%.
    /// - `half` (permanent): every action on `s` at 50%.
    ///
    /// `tick` (probability 1) adds 1 to `t`; the scenario adds 1 to `s`
    /// per step, and the item `gadget` (price 4 `t`) adds 3 to `s`.
    fn scaling_fixture() -> Value {
        json!({
            "schema_version": "2", "id": "scaling", "name": "Scaling", "locale": "en",
            "max_steps": 50,
            "stats": [
                { "id": "s", "label": "S", "min": -1_000_000, "max": 1_000_000, "initial": 0 },
                { "id": "t", "label": "T", "min": -1_000_000, "max": 1_000_000, "initial": 0 },
                { "id": "u", "label": "U", "min": -1_000_000, "max": 1_000_000, "initial": 0 }
            ],
            "per_step_effects": { "s": 1 },
            "tags": ["work", "play"],
            "statuses": [
                { "id": "slow", "label": "Slow", "duration": 2,
                  "per_step_effects": { "u": 1 },
                  "action_scaling": [ { "tags": ["work"], "stats": ["s"], "percent": 50 } ],
                  "event_scaling": [ { "events": ["tick"], "percent": 0 } ] },
                { "id": "double", "label": "Double",
                  "action_scaling": [ { "stats": ["s", "t"], "percent": 200,
                                        "applies_to": "negative" } ] },
                { "id": "half", "label": "Half",
                  "action_scaling": [ { "stats": ["s"], "percent": 50 } ] }
            ],
            "actions": [
                { "id": "rest", "label": "Rest" },
                { "id": "work", "label": "Work", "tags": ["work"],
                  "effects": { "s": 10, "t": -10 } },
                { "id": "play", "label": "Play", "tags": ["play"], "effects": { "s": 10 } },
                { "id": "both", "label": "Both", "tags": ["play", "work"],
                  "effects": { "s": 10 } },
                { "id": "lose", "label": "Lose", "effects": { "s": -5, "t": 5 } },
                { "id": "start_slow", "label": "Slow", "tags": ["work"],
                  "effects": { "s": 10 }, "apply_statuses": ["slow"] },
                { "id": "start_double", "label": "Double", "apply_statuses": ["double"] },
                { "id": "start_half", "label": "Half", "apply_statuses": ["half"] },
                { "id": "buy", "label": "Buy", "acquires": "gadget" }
            ],
            "items": [
                { "id": "gadget", "label": "Gadget", "price": { "t": 4 },
                  "passive_effects": { "s": 3 } }
            ],
            "events": [
                { "id": "tick", "label": "Tick", "probability": 1.0, "effects": { "t": 1 } }
            ]
        })
    }

    const WORK: usize = 1;
    const PLAY: usize = 2;
    const BOTH: usize = 3;
    const LOSE: usize = 4;
    const START_SLOW: usize = 5;
    const START_DOUBLE: usize = 6;
    const START_HALF: usize = 7;
    const BUY: usize = 8;

    /// Takes `action` and returns its recorded deltas as `(stat, delta)`
    /// for each source kind: action (with its outcome), price, per-step,
    /// item passive, status passive, event (with its outcome).
    fn deltas_by_source(e: &mut SimulationEngine, action: usize) -> [Vec<(usize, i64)>; 6] {
        let result = e.step(action).expect("legal");
        let mut by_source: [Vec<(usize, i64)>; 6] = Default::default();
        for change in result.changes() {
            let kind = match change.source {
                ChangeSource::Action | ChangeSource::ActionOutcome { .. } => 0,
                ChangeSource::Price { .. } => 1,
                ChangeSource::PerStep => 2,
                ChangeSource::Passive { .. } => 3,
                ChangeSource::StatusPassive { .. } => 4,
                ChangeSource::Event { .. } | ChangeSource::EventOutcome { .. } => 5,
            };
            by_source[kind].push((change.stat.get(), change.delta));
        }
        by_source
    }

    /// Takes `action` and returns only the deltas of its own effects.
    fn action_deltas(e: &mut SimulationEngine, action: usize) -> Vec<(usize, i64)> {
        let [action_deltas, ..] = deltas_by_source(e, action);
        action_deltas
    }

    #[test]
    fn scale_delta_follows_the_spec_examples() {
        use super::scale_delta;
        // -5 at 200% then 50% (both negative-only in the spec example).
        assert_eq!(scale_delta(-5, 200), -10);
        assert_eq!(scale_delta(-10, 50), -5);
        // Truncation toward zero.
        assert_eq!(scale_delta(5, 50), 2);
        assert_eq!(scale_delta(-5, 50), -2);
        // 10^14 at 10000% clamps to 2^53-1, then 1% truncates.
        let big = scale_delta(100_000_000_000_000, 10_000);
        assert_eq!(big, LIMIT);
        assert_eq!(scale_delta(big, 1), 90_071_992_547_409);
        assert_eq!(scale_delta(-LIMIT, 10_000), -LIMIT);
        // 0% and 10000%.
        assert_eq!(scale_delta(7, 0), 0);
        assert_eq!(scale_delta(-7, 0), 0);
        assert_eq!(scale_delta(7, 10_000), 700);
        assert_eq!(scale_delta(0, 10_000), 0);
    }

    #[test]
    fn threshold_scaling_follows_the_spec_example_in_both_orders() {
        use crate::Threshold;
        // Two permanent statuses scaling the same event, active together;
        // swapping their declaration order swaps the links.
        let document = |first: u32, second: u32| {
            json!({
                "schema_version": "2", "id": "events", "name": "Events", "locale": "en",
                "max_steps": 5,
                "stats": [ { "id": "s", "label": "S", "min": 0, "max": 10, "initial": 0 } ],
                "statuses": [
                    { "id": "first", "label": "First",
                      "event_scaling": [ { "events": ["roll"], "percent": first } ] },
                    { "id": "second", "label": "Second",
                      "event_scaling": [ { "events": ["roll"], "percent": second } ] }
                ],
                "actions": [ { "id": "rest", "label": "Rest" } ],
                "events": [
                    { "id": "roll", "label": "Roll", "probability": 0.75, "effects": { "s": 1 } }
                ]
            })
        };
        let scaled = |first, second, active: [bool; 2]| {
            let scenario =
                Scenario::from_json_str(&document(first, second).to_string()).expect("valid");
            let threshold = scenario.events()[0].threshold().expect("independent event");
            assert_eq!(threshold.get(), 3_221_225_472);
            super::scaled_threshold(scenario.statuses(), &active, 0, threshold).get()
        };
        // 200% then 50%: capped at 2^32 first, so the result is 0.5.
        assert_eq!(scaled(200, 50, [true, true]), 2_147_483_648);
        // 50% then 200%: back to 0.75.
        assert_eq!(scaled(50, 200, [true, true]), 3_221_225_472);
        // A single link is capped too; inactive statuses do nothing.
        assert_eq!(scaled(200, 50, [true, false]), 4_294_967_296);
        assert_eq!(scaled(200, 50, [false, false]), 3_221_225_472);
        assert_eq!(scaled(0, 50, [true, true]), 0);
        assert_eq!(Threshold::ALWAYS.scaled(10_000), Threshold::ALWAYS);
        assert_eq!(Threshold::NEVER.scaled(10_000), Threshold::NEVER);
    }

    #[test]
    fn status_scales_every_effect_kind_in_exactly_the_next_duration_steps() {
        for duration in 1..=3_u64 {
            let mut document = scaling_fixture();
            document["statuses"][0]["duration"] = json!(duration);
            let mut e = engine(&document);
            e.step(0).expect("legal");
            // Step k: applied, so no effect yet. Its own `work` effects are
            // unscaled, it has no status passive, and the event fires.
            let [action, _, _, _, status, event] = deltas_by_source(&mut e, START_SLOW);
            assert_eq!(action, [(0, 10)], "duration {duration}: step k");
            assert!(status.is_empty());
            assert_eq!(event, [(1, 1)]);
            for offset in 1..=duration {
                let [action, _, _, _, status, event] = deltas_by_source(&mut e, WORK);
                let step = format!("duration {duration}, step k + {offset}");
                assert_eq!(action, [(0, 5), (1, -10)], "{step}: action scaled");
                assert_eq!(status, [(2, 1)], "{step}: status passive");
                assert!(event.is_empty(), "{step}: event scaled to 0%");
            }
            let [action, _, _, _, status, event] = deltas_by_source(&mut e, WORK);
            assert_eq!(action, [(0, 10), (1, -10)], "duration {duration}: over");
            assert!(status.is_empty());
            assert_eq!(event, [(1, 1)]);
        }
    }

    #[test]
    fn action_scaling_matches_any_tag_and_absent_tags_match_every_action() {
        let mut e = engine(&scaling_fixture());
        e.step(START_SLOW).expect("legal");
        // `slow` selects `work`: any of the action's tags is enough, and an
        // action without tags never matches a tag list.
        assert_eq!(action_deltas(&mut e, WORK), [(0, 5), (1, -10)]);
        assert_eq!(action_deltas(&mut e, BOTH), [(0, 5)]);
        e.step(START_SLOW).expect("legal");
        assert_eq!(action_deltas(&mut e, PLAY), [(0, 10)]);
        assert_eq!(action_deltas(&mut e, LOSE), [(0, -5), (1, 5)]);

        // `half` has no tags: every action matches, tagged or not.
        let mut e = engine(&scaling_fixture());
        e.step(START_HALF).expect("legal");
        assert_eq!(action_deltas(&mut e, WORK), [(0, 5), (1, -10)]);
        assert_eq!(action_deltas(&mut e, PLAY), [(0, 5)]);
        assert_eq!(action_deltas(&mut e, BOTH), [(0, 5)]);
        assert_eq!(action_deltas(&mut e, LOSE), [(0, -2), (1, 5)]);
    }

    #[test]
    fn applies_to_selects_the_sign_of_the_delta() {
        let mut e = engine(&scaling_fixture());
        e.step(START_DOUBLE).expect("legal");
        // `double` scales only negative deltas, on `s` and `t`.
        assert_eq!(action_deltas(&mut e, WORK), [(0, 10), (1, -20)]);
        assert_eq!(action_deltas(&mut e, LOSE), [(0, -10), (1, 5)]);
        assert_eq!(action_deltas(&mut e, PLAY), [(0, 10)]);
    }

    #[test]
    fn scaling_stacks_across_statuses_in_declaration_order() {
        // Applied in the opposite order of declaration: the declaration
        // order decides, so `double` (200%) comes before `half` (50%).
        let mut e = engine(&scaling_fixture());
        e.step(START_HALF).expect("legal");
        e.step(START_DOUBLE).expect("legal");
        // -5 at 200% then 50%, the spec example: -10 then -5.
        assert_eq!(action_deltas(&mut e, LOSE), [(0, -5), (1, 5)]);
        // 10 is positive: only `half` applies.
        assert_eq!(action_deltas(&mut e, PLAY), [(0, 5)]);
        e.step(START_SLOW).expect("legal");
        // `double` skips 10 (positive), then `slow` and `half` both halve.
        assert_eq!(action_deltas(&mut e, WORK), [(0, 2), (1, -20)]);

        // Two entries of one status stack too, in list order: 5 at 50% is
        // 2, then 300% gives 6 (not 7, from 7.5 truncated).
        let mut document = scaling_fixture();
        document["actions"][2]["effects"] = json!({ "s": 5 });
        document["statuses"][2]["action_scaling"] = json!([
            { "stats": ["s"], "percent": 50 },
            { "stats": ["s"], "percent": 300 }
        ]);
        let mut e = engine(&document);
        e.step(START_HALF).expect("legal");
        assert_eq!(action_deltas(&mut e, PLAY), [(0, 6)]);
    }

    #[test]
    fn scaling_never_touches_price_passives_or_event_effects() {
        let mut document = scaling_fixture();
        // `half` scales every source's stat `t` too, if it could.
        document["statuses"][2]["action_scaling"] = json!([
            { "stats": ["s", "t", "u"], "percent": 50 }
        ]);
        document["statuses"][2]["per_step_effects"] = json!({ "u": 4 });
        let mut e = engine(&document);
        e.step(START_HALF).expect("legal");
        let [action, price, per_step, passive, status, event] = deltas_by_source(&mut e, BUY);
        assert!(action.is_empty());
        assert_eq!(price, [(1, -4)], "price is never scaled");
        assert_eq!(per_step, [(0, 1)], "per_step_effects are never scaled");
        assert_eq!(passive, [(0, 3)], "item passives are never scaled");
        assert_eq!(status, [(2, 4)], "status passives are never scaled");
        assert_eq!(event, [(1, 1)], "event effects are never scaled");
    }

    #[test]
    fn scaled_delta_is_recorded_and_clamped_like_any_other() {
        let mut document = scaling_fixture();
        document["stats"][0]["max"] = json!(12);
        document["actions"][2]["effects"] = json!({ "s": 3 });
        document["statuses"][2]["action_scaling"] = json!([ { "stats": ["s"], "percent": 10000 } ]);
        let mut e = engine(&document);
        e.step(START_HALF).expect("legal");
        let result = e.step(PLAY).expect("legal");
        let change = &result.changes()[0];
        assert_eq!(change.source, ChangeSource::Action);
        assert_eq!((change.delta, change.after), (300, 12));
    }

    #[test]
    fn event_scaling_keeps_one_draw_per_event() {
        let mut document = scaling_fixture();
        document["statuses"][0]["duration"] = json!(5);
        document["statuses"][1]["event_scaling"] =
            json!([ { "events": ["tick"], "percent": 10000 } ]);
        document["events"] = json!([
            { "id": "tick", "label": "Tick", "probability": 0.5, "effects": { "t": 1 } },
            { "id": "other", "label": "Other", "probability": 0.0, "effects": { "t": 1 } }
        ]);
        let mut e = engine(&document);
        e.reset(5);
        let mut expected = crate::Rng::new(5);
        for action in [START_SLOW, 0, START_DOUBLE, 0, 0, 0, 0, 0] {
            e.step(action).expect("legal");
            expected.next_u32();
            expected.next_u32();
            assert_eq!(e.state().rng(), &expected);
        }
    }
}
