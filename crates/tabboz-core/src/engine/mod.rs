//! The simulation engine: one episode of one scenario.
//!
//! [`SimulationEngine`] owns a validated [`Scenario`] and the current
//! [`GameState`]. It implements *Game state, observation, and action mask*
//! of `docs/scenario-format.md` and these parts of *Step order*: the check
//! (step 1), the snapshot and the active set of statuses (step 2), the
//! price, action, per-step, and passive effects (steps 3-6), the status
//! passives (step 6a), the random events (step 7), the status tick
//! (step 7a), the step counter (step 8), the deal of a new feed (step 8a),
//! the reward (step 9), termination
//! by failure, victory, or dead end (steps 10-12), and truncation (step 13).
//! Actions and events apply and clear statuses right after their effects.
//! Legality is decided by the same rules the loader uses, including feed
//! membership for reactions. A saved state is
//! checked against the scenario before it replaces the current one.

mod state;
mod step;

pub use state::{GameState, Status};
pub use step::{ChangeSource, FiredEvent, Outcome, StatChange, StepResult};

use crate::error::{InvalidActionError, StateError};
use crate::rng::{Rng, proportional_choice};
use crate::scenario::eval;
use crate::scenario::{
    Action, Blocker, Deck, Effects, RandomEvent, Scenario, StatusId, StatusIndex, WeightedOutcome,
};
use crate::scenario::{item_index, status_index};

/// Runs episodes of a scenario.
///
/// A new engine starts in the state returned by `reset(0)`.
#[derive(Debug, Clone, PartialEq)]
pub struct SimulationEngine {
    scenario: Scenario,
    state: GameState,
}

impl SimulationEngine {
    /// Creates an engine for `scenario`, in the state of `reset(0)`.
    #[must_use]
    pub fn new(scenario: Scenario) -> Self {
        let state = GameState::initial(&scenario, 0);
        Self { scenario, state }
    }

    /// Returns the scenario being played.
    #[must_use]
    pub fn scenario(&self) -> &Scenario {
        &self.scenario
    }

    /// Returns the current state.
    #[must_use]
    pub fn state(&self) -> &GameState {
        &self.state
    }

    /// Starts a new episode: every stat at its `initial` value, no item
    /// owned, every status inactive, step `0`, the PRNG seeded from `seed`,
    /// with a feed a first feed dealt on that state, and a running episode.
    ///
    /// Resetting draws from the PRNG only to deal the feed, so a scenario
    /// without a feed draws nothing, and two resets with the same seed give
    /// equal states.
    pub fn reset(&mut self, seed: u64) -> &GameState {
        self.state = GameState::initial(&self.scenario, seed);
        &self.state
    }

    /// Replaces the current state with `state`, typically a saved state
    /// deserialized from JSON, after checking it against the scenario.
    ///
    /// The checks are, in this order: one value per declared stat, one
    /// owned count per declared item, every stat within its `[min, max]`,
    /// every owned count at most the item's `max_owned`, a step counter at
    /// most `max_steps`, an ended episode when the step counter equals
    /// `max_steps`, status values present exactly when the scenario
    /// declares statuses and one per declared status, every status value
    /// within `0..=duration` (`0..=1` for a permanent status), feed slots
    /// present exactly when the scenario declares a feed and `feed.size` of
    /// them, and every feed value within `0..=len(cards)`, with the
    /// non-zero values strictly increasing and every empty entry (`0`)
    /// after them, cooldown values present exactly when an event has
    /// memory and one per such event, each within `0..=cooldown` (`0..=1`
    /// for `once`). The PRNG form is checked when the state is
    /// deserialized. A rejected state leaves the engine unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`StateError::StatCount`] or [`StateError::ItemCount`] when a
    /// vector has the wrong length, [`StateError::StatOutOfRange`] for the
    /// first stat outside its range, [`StateError::TooManyOwned`] for the
    /// first item owned more than `max_owned` times, and
    /// [`StateError::StepOutOfRange`] when the step counter is past
    /// `max_steps`, [`StateError::RunningAtMaxSteps`] when a running state
    /// has reached `max_steps`, [`StateError::StatusesPresence`] or
    /// [`StateError::StatusCount`] when the status values are present or
    /// absent wrongly or have the wrong length, and
    /// [`StateError::StatusOutOfRange`] for the first status value out of
    /// range, [`StateError::FeedPresence`] or [`StateError::FeedCount`]
    /// when the feed slots are present or absent wrongly or have the wrong
    /// length, [`StateError::FeedValueOutOfRange`] for the first value
    /// naming no card, [`StateError::FeedOrder`] for the first value
    /// out of order, [`StateError::CooldownsPresence`] or
    /// [`StateError::CooldownCount`] when the cooldown values are present
    /// or absent wrongly or have the wrong length, and
    /// [`StateError::CooldownOutOfRange`] for the first cooldown value out
    /// of range.
    pub fn load_state(&mut self, saved: GameState) -> Result<(), StateError> {
        let stats = self.scenario.stats();
        if saved.stats.len() != stats.len() {
            return Err(StateError::StatCount {
                expected: stats.len(),
                found: saved.stats.len(),
            });
        }
        let items = self.scenario.items();
        if saved.items.len() != items.len() {
            return Err(StateError::ItemCount {
                expected: items.len(),
                found: saved.items.len(),
            });
        }
        for (index, (stat, &value)) in stats.iter().zip(&saved.stats).enumerate() {
            if value < stat.min() || value > stat.max() {
                return Err(StateError::StatOutOfRange {
                    index,
                    id: stat.id().clone(),
                    value,
                    min: stat.min(),
                    max: stat.max(),
                });
            }
        }
        for (index, (item, &count)) in items.iter().zip(&saved.items).enumerate() {
            if count > item.max_owned() {
                return Err(StateError::TooManyOwned {
                    index,
                    id: item.id().clone(),
                    count,
                    max_owned: item.max_owned(),
                });
            }
        }
        let max_steps = self.scenario.max_steps();
        if saved.step > max_steps {
            return Err(StateError::StepOutOfRange {
                step: saved.step,
                max_steps,
            });
        }
        // Step 13 truncates when the counter *equals* `max_steps`, so a
        // running state already there would never be truncated.
        if saved.step == max_steps && !saved.status.is_ended() {
            return Err(StateError::RunningAtMaxSteps { max_steps });
        }
        let declared = self.scenario.statuses();
        let values = match (&saved.statuses, declared.is_empty()) {
            (None, true) => &[][..],
            (Some(values), false) => values.as_slice(),
            (_, empty) => return Err(StateError::StatusesPresence { declared: !empty }),
        };
        if values.len() != declared.len() {
            return Err(StateError::StatusCount {
                expected: declared.len(),
                found: values.len(),
            });
        }
        for (index, (status, &value)) in declared.iter().zip(values).enumerate() {
            let max = status.applied_value();
            if value > max {
                return Err(StateError::StatusOutOfRange {
                    index,
                    id: status.id().clone(),
                    value,
                    max,
                });
            }
        }
        check_feed(&self.scenario, saved.feed.as_deref())?;
        check_cooldowns(&self.scenario, saved.cooldowns.as_deref())?;
        self.state = saved;
        Ok(())
    }

    /// Returns the observation: the values of the observable stats in
    /// declaration order, followed by the owned counts of the observable
    /// items in declaration order, the values of the observable statuses in
    /// declaration order, and one value per feed entry in feed order (`0`
    /// for an empty entry, otherwise `1 +` the card index). Normalization
    /// and one-hot encoding are left to adapters.
    #[must_use]
    pub fn observation(&self) -> Vec<i64> {
        let stats = self
            .scenario
            .stats()
            .iter()
            .zip(&self.state.stats)
            .filter(|(stat, _)| stat.observable())
            .map(|(_, value)| *value);
        let items = self
            .scenario
            .items()
            .iter()
            .zip(&self.state.items)
            .filter(|(item, _)| item.observable())
            // Owned counts never exceed `max_owned`, which the loader bounds
            // to 2^53-1, so the conversion is exact; saturating keeps it
            // panic-free.
            .map(|(_, count)| i64::try_from(*count).unwrap_or(i64::MAX));
        let statuses = self
            .scenario
            .statuses()
            .iter()
            .zip(self.state.statuses())
            .filter(|(status, _)| status.observable())
            // Status values never exceed a `duration`, bounded to 2^53-1.
            .map(|(_, value)| i64::try_from(*value).unwrap_or(i64::MAX));
        // Feed values are at most 65536.
        let feed = self
            .state
            .feed()
            .iter()
            .map(|value| i64::try_from(*value).unwrap_or(i64::MAX));
        stats.chain(items).chain(statuses).chain(feed).collect()
    }

    /// Returns one entry per declared action, in declaration order: `true`
    /// when the action is legal in the current state.
    ///
    /// Every entry is `false` when the episode has ended. A running state
    /// with no legal action is never produced by `reset` or `step` (a step
    /// that leads to one ends the episode as a dead end, *Step order* step
    /// 12); if one is restored, the mask is all `false` as well.
    #[must_use]
    pub fn action_mask(&self) -> Vec<bool> {
        self.scenario
            .actions()
            .iter()
            .map(|action| {
                !self.state.is_ended()
                    && eval::is_legal(&self.scenario, action, self.state.values())
            })
            .collect()
    }

    /// Returns the indices of the legal actions, in increasing order: the
    /// positions of the `true` entries of [`action_mask`](Self::action_mask).
    #[must_use]
    pub fn legal_actions(&self) -> Vec<usize> {
        self.action_mask()
            .iter()
            .enumerate()
            .filter_map(|(index, legal)| legal.then_some(index))
            .collect()
    }

    /// Checks that action `index` can be taken now (*Step order* step 1).
    ///
    /// # Errors
    ///
    /// Returns [`InvalidActionError::EpisodeEnded`] when the episode has
    /// ended, [`InvalidActionError::OutOfRange`] when `index` is not a
    /// declared action, and [`InvalidActionError::Illegal`] when the action
    /// is not legal in the current state, checked in that order.
    pub fn check_action(&self, index: usize) -> Result<(), InvalidActionError> {
        if self.state.is_ended() {
            return Err(InvalidActionError::EpisodeEnded);
        }
        let actions = self.scenario.actions();
        let action = actions.get(index).ok_or(InvalidActionError::OutOfRange {
            index,
            count: actions.len(),
        })?;
        if eval::is_legal(&self.scenario, action, self.state.values()) {
            Ok(())
        } else {
            Err(InvalidActionError::Illegal {
                index,
                id: action.id().clone(),
            })
        }
    }

    /// Explains why action `index` is not legal now: every rule of
    /// legality that does not hold, `requires` conditions first (in
    /// declaration order), then the item's `max_owned` and its price (in
    /// price order), then, for a reaction, its card missing from the feed.
    /// An empty list means the action is legal, matching
    /// [`action_mask`](Self::action_mask).
    ///
    /// # Errors
    ///
    /// Returns [`InvalidActionError::EpisodeEnded`] when the episode has
    /// ended and [`InvalidActionError::OutOfRange`] when `index` is not a
    /// declared action, checked in that order.
    pub fn blockers(&self, index: usize) -> Result<Vec<Blocker>, InvalidActionError> {
        if self.state.is_ended() {
            return Err(InvalidActionError::EpisodeEnded);
        }
        let actions = self.scenario.actions();
        let action = actions.get(index).ok_or(InvalidActionError::OutOfRange {
            index,
            count: actions.len(),
        })?;
        Ok(eval::blockers(&self.scenario, action, self.state.values()))
    }

    /// Takes action `index` (*Step order* in `docs/scenario-format.md`):
    /// checks it and records the active set of statuses, pays the price and
    /// acquires the item if it has `acquires`, then applies the action's
    /// `effects`, its `item_effects` (owned counts clamped to
    /// `0..=max_owned`), and its status changes. If some action of the
    /// scenario declares `outcomes`, it then draws once from the PRNG,
    /// whatever the action, and, if the action has `outcomes`, chooses one
    /// by weight from that draw and applies it as a separate source, its
    /// `effects` scaled like the action's. It then applies
    /// `per_step_effects`, the `passive_effects` of every owned item in
    /// declaration order (each multiplied by its owned count), and the
    /// `per_step_effects` of every status of the active set in declaration
    /// order, clamping after each source. It then rolls every random event
    /// in declaration order, drawing exactly once from the PRNG per event,
    /// and applies the effects, item effects, and status changes of each
    /// event whose roll succeeds, whose `conditions` hold on the state at
    /// that moment, and whose cooldown value, if it has memory, is `0`
    /// (clamped, like any source); a fired event with `outcomes` then
    /// chooses one by weight from its own draw, bounded by its scaled
    /// threshold, and applies it unscaled as a separate source, and a fired
    /// event with memory then sets its cooldown value. It ticks the timed
    /// statuses, except those whose last change in the step was an apply,
    /// and the cooldown values of `cooldown` events that were `> 0` before
    /// the events. Finally it advances the step counter, deals a new feed
    /// if the scenario declares one, computes the reward from the change of
    /// each weighted stat since the start of the step, and ends the
    /// episode, checking in this order: any `failure` condition (failure,
    /// adds `failure_penalty`), any `victory` condition (victory, adds
    /// `victory_bonus`), no legal action with the new feed (dead end:
    /// failure, adds `failure_penalty`), and the counter reaching
    /// `max_steps` (truncation).
    ///
    /// # Errors
    ///
    /// Returns the error of [`check_action`](Self::check_action) when the
    /// action cannot be taken; the state is then unchanged.
    pub fn step(&mut self, index: usize) -> Result<StepResult, InvalidActionError> {
        self.check_action(index)?;
        let scenario = &self.scenario;
        let GameState {
            stats: values,
            items: owned,
            statuses: status_values,
            feed,
            cooldowns,
            step: counter,
            status,
            rng,
        } = &mut self.state;
        let status_values: &mut [u64] = status_values.as_deref_mut().unwrap_or(&mut []);
        let cooldowns: &mut [u64] = cooldowns.as_deref_mut().unwrap_or(&mut []);
        let stats = scenario.stats();
        let declared = scenario.statuses();
        let action = &scenario.actions()[index];
        // Step 2: the reward measures every change from here on, and the
        // status effects of this step use the statuses active now.
        let snapshot = values.clone();
        let mut status_changes = step::StatusChanges::new(status_values);
        let mut changes = Vec::new();
        let acquired = action.acquires();
        let action_outcome = take_action(
            scenario,
            action,
            OutcomeState {
                values,
                owned,
                statuses: status_values,
            },
            rng,
            &mut status_changes,
            &mut changes,
        );
        let mut apply = |effects: &Effects, scale: i64, source: ChangeSource| {
            step::apply(stats, values, effects, scale, source, &mut changes);
        };
        passive_effects(scenario, owned, status_changes.active(), &mut apply);
        // Step 7a ticks the timed cooldown values that were `> 0` before the
        // events: an event fires only from `0`, so this skips the events
        // fired in this step.
        let ticking: Vec<bool> = state::memory_events(scenario)
            .zip(cooldowns.iter())
            .map(|((index, _), &value)| value > 0 && scenario.events()[index].cooldown().is_some())
            .collect();
        let (events, event_outcomes, eligible_events) = roll_events(
            scenario,
            EventState {
                values,
                owned,
                statuses: status_values,
                cooldowns,
            },
            rng,
            &mut status_changes,
            &mut changes,
        );
        // Step 7a.
        let expired = status_changes.tick(declared, status_values);
        for (value, ticks) in cooldowns.iter_mut().zip(ticking) {
            if ticks {
                *value -= 1;
            }
        }
        // A running state is below `max_steps`, so this cannot overflow.
        *counter = counter.saturating_add(1);
        let stat_reward = step::stat_reward(&snapshot, values, scenario.reward().stat_weights());
        let current = eval::Values {
            stats: values,
            items: owned,
            statuses: status_values,
            feed: &[],
        };
        // Step 8a: `None` exactly when the scenario declares no feed. The
        // termination checks below see the new feed.
        *feed = state::deal(scenario, current, rng);
        let current = eval::Values {
            feed: feed.as_deref().unwrap_or(&[]),
            ..current
        };
        let (outcome, truncated, reward) = ending(scenario, current, *counter, stat_reward);
        *status = match outcome {
            Some(Outcome::Failure) => Status::Failure,
            Some(Outcome::Victory) => Status::Victory,
            None if truncated => Status::Truncated,
            None => Status::Running,
        };
        let report = |list| status_report(scenario, list);
        Ok(StepResult {
            observation: self.observation(),
            acquired,
            changes,
            events,
            action_outcome,
            event_outcomes: scenario.declares_outcomes().then_some(event_outcomes),
            eligible_events,
            reward,
            terminated: outcome.is_some(),
            truncated,
            outcome,
            applied: report(status_changes.applied()),
            cleared: report(status_changes.cleared()),
            expired: report(expired),
        })
    }
}

/// Applies `per_step_effects` (*Step order* step 5), the passive effects
/// of every owned item scaled by its owned count (step 6), and the
/// `per_step_effects` of every status of the active set (step 6a), each
/// through `apply`, in declaration order.
fn passive_effects(
    scenario: &Scenario,
    owned: &[u64],
    active: &[bool],
    apply: &mut impl FnMut(&Effects, i64, ChangeSource),
) {
    apply(scenario.per_step_effects(), 1, ChangeSource::PerStep);
    for (position, (item, &count)) in scenario.items().iter().zip(owned).enumerate() {
        if count >= 1 {
            // `max_owned` is bounded to 2^53-1, so the conversion is exact;
            // saturating keeps it panic-free.
            let scale = i64::try_from(count).unwrap_or(i64::MAX);
            apply(
                item.passive_effects(),
                scale,
                ChangeSource::Passive {
                    item: item_index(position),
                },
            );
        }
    }
    // Step 6a: the active set, not the current values, decides.
    for (position, declared) in scenario.statuses().iter().enumerate() {
        if active[position] {
            apply(
                declared.per_step_effects(),
                1,
                ChangeSource::StatusPassive {
                    status: status_index(position),
                },
            );
        }
    }
}

/// Checks the feed slots of a saved state (*Saved game state* checks 9 and
/// 10): present exactly when the scenario declares a feed, `feed.size` of
/// them, each in `0..=len(cards)`, the non-zero values strictly
/// increasing, and every empty entry (`0`) after the non-empty ones.
fn check_feed(scenario: &Scenario, slots: Option<&[u64]>) -> Result<(), StateError> {
    let (size, slots) = match (scenario.feed(), slots) {
        (None, None) => return Ok(()),
        (Some(feed), Some(slots)) => (feed.size(), slots),
        (feed, _) => {
            return Err(StateError::FeedPresence {
                declared: feed.is_some(),
            });
        }
    };
    if slots.len() != size {
        return Err(StateError::FeedCount {
            expected: size,
            found: slots.len(),
        });
    }
    let cards = scenario.cards().len();
    // At most 65536 cards, so the conversion is exact.
    let max = u64::try_from(cards).unwrap_or(u64::MAX);
    if let Some((position, &value)) = slots.iter().enumerate().find(|&(_, &value)| value > max) {
        return Err(StateError::FeedValueOutOfRange {
            position,
            value,
            cards,
        });
    }
    let mut previous = None;
    for (position, &value) in slots.iter().enumerate() {
        match previous {
            // Empty slots (`0`) may only be followed by empty slots.
            Some(0) if value != 0 => return Err(StateError::FeedOrder { position }),
            Some(before) if value != 0 && value <= before => {
                return Err(StateError::FeedOrder { position });
            }
            _ => {}
        }
        previous = Some(value);
    }
    Ok(())
}

/// The parts of the state that the random events of a step read and
/// change: stat values, owned counts, status values, and cooldown values.
struct EventState<'a> {
    values: &'a mut [i64],
    owned: &'a mut [u64],
    statuses: &'a mut [u64],
    cooldowns: &'a mut [u64],
}

/// Checks the cooldown values of a saved state (*Saved game state* checks
/// 11 and 12): present exactly when an event has memory, one per such
/// event, each within `0..=cooldown`, or `0..=1` for `once`.
fn check_cooldowns(scenario: &Scenario, values: Option<&[u64]>) -> Result<(), StateError> {
    let memory: Vec<(usize, u64)> = state::memory_events(scenario).collect();
    let values = match (values, memory.is_empty()) {
        (None, true) => return Ok(()),
        (Some(values), false) => values,
        (_, empty) => return Err(StateError::CooldownsPresence { declared: !empty }),
    };
    if values.len() != memory.len() {
        return Err(StateError::CooldownCount {
            expected: memory.len(),
            found: values.len(),
        });
    }
    for (&(index, max), &value) in memory.iter().zip(values) {
        if value > max {
            return Err(StateError::CooldownOutOfRange {
                index,
                id: scenario.events()[index].id().clone(),
                value,
                max,
            });
        }
    }
    Ok(())
}

/// The position in `cooldowns` of each event: `Some` exactly for the events
/// with memory, in declaration order.
fn memory_positions(scenario: &Scenario) -> Vec<Option<usize>> {
    let mut next = 0;
    scenario
        .events()
        .iter()
        .map(|event| {
            event.memory().map(|_| {
                next += 1;
                next - 1
            })
        })
        .collect()
}

/// Rolls the random events of a step (*Step order* steps 7 and 7′): first
/// every independent event, each with one draw, then every deck, each with
/// two. Returns the fired events (deck events after the independent ones),
/// the outcome each one chose, and the events that were eligible.
fn roll_events(
    scenario: &Scenario,
    state: EventState<'_>,
    rng: &mut Rng,
    status_changes: &mut step::StatusChanges,
    changes: &mut Vec<StatChange>,
) -> (Vec<FiredEvent>, Vec<Option<usize>>, Vec<usize>) {
    let EventState {
        values,
        owned,
        statuses,
        cooldowns,
    } = state;
    let positions = memory_positions(scenario);
    let mut fired = Vec::new();
    let mut outcomes = Vec::new();
    let mut eligible_events = Vec::new();
    for (index, event) in scenario.events().iter().enumerate() {
        // A deck event takes no draw here: its deck draws for it.
        let Some(base) = event.threshold() else {
            continue;
        };
        // One draw per independent event, whatever the scaled threshold.
        let active = status_changes.active();
        let threshold = step::scaled_threshold(scenario.statuses(), active, index, base);
        let draw = rng.roll_draw(threshold);
        let current = eval::Values {
            stats: values,
            items: owned,
            statuses,
            // Events read no feed: conditions never name it.
            feed: &[],
        };
        let eligible = is_eligible(event, positions[index], cooldowns, current);
        if eligible {
            eligible_events.push(index);
        }
        if let Some(draw) = draw.filter(|_| eligible) {
            // The draw lies below the threshold, which is at most 2^32.
            let roll = EventRoll {
                draw: u64::from(draw),
                bound: threshold.get(),
            };
            let state = EventState {
                values,
                owned,
                statuses,
                cooldowns,
            };
            let chosen = fire_event(
                scenario,
                (index, positions[index]),
                roll,
                state,
                status_changes,
                changes,
            );
            outcomes.push(chosen);
            fired.push(fired_event(event, index));
        }
    }
    for deck in scenario.decks() {
        // Two draws, whatever happens next.
        let d1 = rng.roll_draw(deck.threshold());
        let d2 = rng.next_u32();
        let current = eval::Values {
            stats: values,
            items: owned,
            statuses,
            feed: &[],
        };
        if !eval::all_hold(deck.conditions(), current) {
            continue;
        }
        let weights = deck_weights(scenario, deck, &positions, cooldowns, current);
        // The candidates count as eligible whether or not the deck deals.
        eligible_events.extend(
            deck.members()
                .iter()
                .zip(&weights)
                .filter(|&(_, &weight)| weight > 0)
                .map(|(&index, _)| index),
        );
        // `d1` is below the deck threshold, which is at most 2^32, and a
        // deck has at most 65536 members of weight below 2^16 (the loader
        // enforces both, spec rules 23 and 24), so the weights sum below 2^32.
        let member = d1
            .and_then(|d1| proportional_choice(u64::from(d1), deck.threshold().get(), &weights))
            .map(|position| deck.members()[position]);
        if let Some(index) = member {
            let roll = EventRoll {
                draw: u64::from(d2),
                bound: EVENT_OUTCOME_BOUND,
            };
            let state = EventState {
                values,
                owned,
                statuses,
                cooldowns,
            };
            let chosen = fire_event(
                scenario,
                (index, positions[index]),
                roll,
                state,
                status_changes,
                changes,
            );
            outcomes.push(chosen);
            fired.push(fired_event(&scenario.events()[index], index));
        }
    }
    (fired, outcomes, eligible_events)
}

/// The weight of each member of `deck` on `current`: `0` for a member that
/// is not a candidate (*Decks*), in member order.
fn deck_weights(
    scenario: &Scenario,
    deck: &Deck,
    positions: &[Option<usize>],
    cooldowns: &[u64],
    current: eval::Values<'_>,
) -> Vec<u16> {
    deck.members()
        .iter()
        .map(|&index| {
            let event = &scenario.events()[index];
            if is_eligible(event, positions[index], cooldowns, current) {
                let base = event.weight().unwrap_or(0);
                eval::weight(base, event.weight_modifiers(), current)
            } else {
                0
            }
        })
        .collect()
}

/// The bound of the draw that chooses the outcome of a deck event
/// (*Decks*): the second draw of the deck is uniform in `0..2^32`.
const EVENT_OUTCOME_BOUND: u64 = 1 << 32;

/// The draw that chooses the outcome of a fired event, and its bound.
#[derive(Clone, Copy)]
struct EventRoll {
    draw: u64,
    bound: u64,
}

/// Whether `event` may fire on `current`: its cooldown value, if it has
/// memory at `position`, is `0`, and its conditions hold.
fn is_eligible(
    event: &RandomEvent,
    position: Option<usize>,
    cooldowns: &[u64],
    current: eval::Values<'_>,
) -> bool {
    position.is_none_or(|position| cooldowns[position] == 0)
        && eval::all_hold(event.conditions(), current)
}

/// The record of a fired event in the step result.
fn fired_event(event: &RandomEvent, index: usize) -> FiredEvent {
    FiredEvent {
        index,
        id: event.id().clone(),
        text: event.text().map(str::to_owned),
    }
}

/// Fires the event at `index` (*Step order* step 7): its `effects`, clamp,
/// `item_effects`, status changes, then the outcome chosen from `roll` on
/// the current state, and last its cooldown value. `memory` is the event's
/// position in the cooldowns, if it has memory. Returns the position of
/// the applied outcome, if any.
fn fire_event(
    scenario: &Scenario,
    (index, memory): (usize, Option<usize>),
    roll: EventRoll,
    state: EventState<'_>,
    status_changes: &mut step::StatusChanges,
    changes: &mut Vec<StatChange>,
) -> Option<usize> {
    let EventState {
        values,
        owned,
        statuses,
        cooldowns,
    } = state;
    let event = &scenario.events()[index];
    step::apply(
        scenario.stats(),
        values,
        event.effects(),
        1,
        ChangeSource::Event { event: index },
        changes,
    );
    step::apply_item_effects(scenario.items(), owned, event.item_effects());
    status_changes.apply_source(
        scenario.statuses(),
        statuses,
        event.apply_statuses(),
        event.clear_statuses(),
    );
    let state = OutcomeState {
        values,
        owned,
        statuses,
    };
    let list = event.outcomes();
    let chosen = choose_outcome(list, &state, roll.draw, roll.bound);
    if let Some(chosen) = chosen {
        let outcome = &list[chosen];
        // Event outcomes are never scaled.
        apply_outcome(
            scenario,
            outcome,
            outcome.effects(),
            ChangeSource::EventOutcome {
                event: index,
                outcome: chosen,
            },
            state,
            status_changes,
            changes,
        );
    }
    if let (Some(position), Some(max)) = (memory, event.memory()) {
        cooldowns[position] = max;
    }
    chosen
}

/// The parts of the state that an action or an outcome reads and changes:
/// stat values, owned counts, and status values.
struct OutcomeState<'a> {
    values: &'a mut [i64],
    owned: &'a mut [u64],
    statuses: &'a mut [u64],
}

/// Applies the action taken (*Step order* steps 3 and 4): the price of
/// the item it acquires (never scaled) and that item, then its `effects`
/// scaled by the active set of step 2, its `item_effects`, and its status
/// changes. Then, when some action of the scenario declares `outcomes`, it
/// takes one draw whatever the action, so the number of draws never
/// depends on the player's choice; if the action has outcomes, it chooses
/// one from that draw on the current state and applies it as a separate
/// source, its `effects` scaled like the action's. Returns the position
/// of the applied outcome, if any.
fn take_action(
    scenario: &Scenario,
    action: &Action,
    state: OutcomeState<'_>,
    rng: &mut Rng,
    status_changes: &mut step::StatusChanges,
    changes: &mut Vec<StatChange>,
) -> Option<usize> {
    let OutcomeState {
        values,
        owned,
        statuses,
    } = state;
    let (declared_stats, declared) = (scenario.stats(), scenario.statuses());
    if let Some(item) = action.acquires() {
        let price = scenario.items()[item.get()].price();
        step::apply(
            declared_stats,
            values,
            price,
            -1,
            ChangeSource::Price { item },
            changes,
        );
        // Legality keeps the count below `max_owned`, so it cannot
        // overflow; saturating keeps it panic-free.
        owned[item.get()] = owned[item.get()].saturating_add(1);
    }
    // Only these deltas, and those of the action's outcome, are ever scaled
    // by the active set.
    let active = status_changes.active();
    let effects = step::scaled_action_effects(declared, active, action, action.effects());
    step::apply(
        declared_stats,
        values,
        &effects,
        1,
        ChangeSource::Action,
        changes,
    );
    step::apply_item_effects(scenario.items(), owned, action.item_effects());
    status_changes.apply_source(
        declared,
        statuses,
        action.apply_statuses(),
        action.clear_statuses(),
    );
    if !scenario.actions_declare_outcomes {
        return None;
    }
    let d = u64::from(rng.next_u32());
    let state = OutcomeState {
        values,
        owned,
        statuses,
    };
    let chosen = choose_outcome(action.outcomes(), &state, d, ACTION_OUTCOME_BOUND)?;
    let outcome = &action.outcomes()[chosen];
    // `apply_source` above left the active set of step 2 unchanged.
    let effects =
        step::scaled_action_effects(declared, status_changes.active(), action, outcome.effects());
    apply_outcome(
        scenario,
        outcome,
        &effects,
        ChangeSource::ActionOutcome { outcome: chosen },
        state,
        status_changes,
        changes,
    );
    Some(chosen)
}

/// The bound of the draw that chooses an action's outcome (*Outcomes*):
/// the draw is uniform in `0..2^32`.
const ACTION_OUTCOME_BOUND: u64 = 1 << 32;

/// Chooses an outcome of `list` by [proportional
/// choice](crate::proportional_choice) from the draw `d`, uniform in
/// `0..bound`, with the weights computed on the current `state` (*Outcomes*
/// in the format spec). Returns its position, or `None` when `list` is
/// empty or every weight is `0`.
fn choose_outcome(
    list: &[WeightedOutcome],
    state: &OutcomeState<'_>,
    d: u64,
    bound: u64,
) -> Option<usize> {
    if list.is_empty() {
        return None;
    }
    let current = eval::Values {
        stats: state.values,
        items: state.owned,
        statuses: state.statuses,
        feed: &[],
    };
    let weights: Vec<u16> = list
        .iter()
        .map(|outcome| eval::weight(outcome.weight(), outcome.weight_modifiers(), current))
        .collect();
    // Callers pass `d < bound <= 2^32`, and at most 256 weights of at most
    // 65535 sum below 2^32 (*Proportional choice*), so the contract of
    // `proportional_choice` holds.
    proportional_choice(d, bound, &weights)
}

/// Applies a chosen `outcome` as a separate source (*Outcomes* in the
/// format spec): `effects` (its own, scaled for an action's outcome),
/// clamp, its `item_effects`, then its status changes.
fn apply_outcome(
    scenario: &Scenario,
    outcome: &WeightedOutcome,
    effects: &Effects,
    source: ChangeSource,
    state: OutcomeState<'_>,
    status_changes: &mut step::StatusChanges,
    changes: &mut Vec<StatChange>,
) {
    let OutcomeState {
        values,
        owned,
        statuses,
    } = state;
    step::apply(scenario.stats(), values, effects, 1, source, changes);
    step::apply_item_effects(scenario.items(), owned, outcome.item_effects());
    status_changes.apply_source(
        scenario.statuses(),
        statuses,
        outcome.apply_statuses(),
        outcome.clear_statuses(),
    );
}

/// Maps a list of statuses to the ids of a step result list, or to `None`
/// when the scenario declares no status: the lists exist only then.
fn status_report(scenario: &Scenario, list: Vec<StatusIndex>) -> Option<Vec<StatusId>> {
    let declared = scenario.statuses();
    (!declared.is_empty()).then(|| {
        list.into_iter()
            .map(|status| declared[status.get()].id().clone())
            .collect()
    })
}

/// Ends the step (*Step order* steps 10-13) in the state `current` reached
/// after `counter` steps: returns the outcome, whether the episode is
/// truncated, and the reward, `stat_reward` plus the `failure_penalty` or
/// `victory_bonus` of a termination.
fn ending(
    scenario: &Scenario,
    current: eval::Values<'_>,
    counter: u64,
    stat_reward: f64,
) -> (Option<Outcome>, bool, f64) {
    let rewards = scenario.reward();
    let outcome = termination(scenario, current);
    let reward = match outcome {
        Some(Outcome::Failure) => stat_reward + rewards.failure_penalty(),
        Some(Outcome::Victory) => stat_reward + rewards.victory_bonus(),
        None => stat_reward,
    };
    let truncated = outcome.is_none() && counter == scenario.max_steps();
    (outcome, truncated, reward)
}

/// Decides whether the state reached by a step terminates the episode
/// (*Step order* steps 10-12): a `failure` condition, then a `victory`
/// condition, then a dead end (no legal action), in that order.
fn termination(scenario: &Scenario, current: eval::Values<'_>) -> Option<Outcome> {
    let rules = scenario.termination();
    if eval::first_holding(rules.failure(), current).is_some() {
        Some(Outcome::Failure)
    } else if eval::first_holding(rules.victory(), current).is_some() {
        Some(Outcome::Victory)
    } else if scenario
        .actions()
        .iter()
        .any(|action| eval::is_legal(scenario, action, current))
    {
        None
    } else {
        Some(Outcome::Failure)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{GameState, SimulationEngine, Status};
    use crate::{
        Blocker, InvalidActionError, ItemId, Rng, Scenario, StatId, StateError, StatusId,
        proportional_choice,
    };

    fn load(document: &Value) -> Scenario {
        Scenario::from_json_str(&document.to_string()).expect("fixture loads")
    }

    /// Two stats (one hidden), an item, and a few actions.
    fn fixture() -> Value {
        json!({
            "schema_version": "3", "id": "fixture", "name": "Fixture", "locale": "en",
            "max_steps": 10,
            "stats": [
                { "id": "alpha", "label": "Alpha", "min": 0, "max": 10, "initial": 5 },
                { "id": "beta", "label": "Beta", "min": -5, "max": 5, "initial": -2,
                  "observable": false },
                { "id": "gamma", "label": "Gamma", "min": 0, "max": 3, "initial": 3 }
            ],
            "actions": [
                { "id": "wait", "label": "Wait" },
                { "id": "buy", "label": "Buy", "acquires": "gadget" },
                { "id": "push", "label": "Push",
                  "requires": [ { "stat": "alpha", "op": ">", "value": 7 } ] }
            ],
            "items": [
                { "id": "gadget", "label": "Gadget", "price": { "alpha": 3 },
                  "max_owned": 2 },
                { "id": "widget", "label": "Widget", "observable": false }
            ]
        })
    }

    fn engine() -> SimulationEngine {
        SimulationEngine::new(load(&fixture()))
    }

    /// Step 7 skips a deck event: it takes no draw there, but it keeps its
    /// position in the cooldowns, so the independent event after it still
    /// uses the second one.
    #[test]
    fn independent_events_skip_deck_events() {
        let text = json!({
            "schema_version": "3", "id": "fixture", "name": "Fixture", "locale": "en",
            "max_steps": 5,
            "stats": [ { "id": "alpha", "label": "Alpha", "min": 0, "max": 10, "initial": 5 } ],
            "actions": [ { "id": "wait", "label": "Wait" } ],
            "decks": [ { "id": "street", "probability": 1 } ],
            "events": [
                { "id": "theft", "label": "Theft", "deck": "street", "weight": 1,
                  "cooldown": 3, "effects": { "alpha": -1 } },
                { "id": "rain", "label": "Rain", "probability": 1, "cooldown": 2,
                  "effects": { "alpha": 1 } }
            ]
        })
        .to_string();
        let scenario = Scenario::from_json_str(&text).expect("fixture loads");
        let mut engine = SimulationEngine::new(scenario);
        engine.reset(7);
        let result = engine.step(0).expect("legal action");
        let fired: Vec<&str> = result.events.iter().map(|e| e.id.as_str()).collect();
        // The independent event fires first, then the deck deals `theft`.
        assert_eq!(fired, ["rain", "theft"]);
        assert_eq!(engine.state().stats(), &[5]);
        assert_eq!(engine.state().cooldowns(), &[3, 2]);
        // One draw for the independent event, none for the deck event, and
        // two for the deck.
        assert_eq!(engine.state().rng(), &reference(7, 3));
    }

    #[test]
    fn new_starts_like_reset_zero() {
        let fresh = engine();
        let mut reset = engine();
        reset.reset(0);
        assert_eq!(fresh.state(), reset.state());
    }

    #[test]
    fn reset_restores_initial_values() {
        let mut e = engine();
        e.state.stats = vec![1, 1, 1];
        e.state.items = vec![2, 1];
        e.state.step = 4;
        e.state.status = Status::Victory;
        let state = e.reset(9).clone();
        assert_eq!(state.stats(), &[5, -2, 3]);
        assert_eq!(state.items(), &[0, 0]);
        assert_eq!(state.step(), 0);
        assert_eq!(state.status(), Status::Running);
        assert!(!state.is_ended());
        assert_eq!(state.rng(), &Rng::new(9));
    }

    #[test]
    fn reset_same_seed_is_identical() {
        let mut a = engine();
        let mut b = engine();
        assert_eq!(a.reset(42), b.reset(42));
        // Resetting the same engine twice gives the same state too.
        let first = a.state().clone();
        assert_eq!(a.reset(42), &first);
    }

    #[test]
    fn reset_seeds_differ_only_in_rng() {
        let mut e = engine();
        let one = e.reset(1).clone();
        let two = e.reset(2).clone();
        assert_ne!(one.rng(), two.rng());
        // Swapping in the other RNG makes the states equal, whatever fields
        // GameState gains later.
        let mut patched = one;
        patched.rng = two.rng().clone();
        assert_eq!(patched, two);
    }

    #[test]
    fn observation_lists_observable_stats_then_items() {
        let mut e = engine();
        assert_eq!(e.observation(), vec![5, 3, 0]);
        e.state.items = vec![2, 1];
        e.state.stats = vec![7, 4, 0];
        assert_eq!(e.observation(), vec![7, 0, 2]);
    }

    /// One action per (subject, operator, value) triple, with stat `s`
    /// initially `5` and item `t` owned `0` times. Action `w` is always legal
    /// so the fixture loads.
    fn operator_fixture() -> (Value, Vec<bool>) {
        let ops = ["<", "<=", "==", "!=", ">=", ">"];
        let compare = |op: &str, current: i64, value: i64| match op {
            "<" => current < value,
            "<=" => current <= value,
            "==" => current == value,
            "!=" => current != value,
            ">=" => current >= value,
            _ => current > value,
        };
        let mut actions = vec![json!({ "id": "w", "label": "W" })];
        let mut expected = vec![true];
        for (subject, current) in [("stat", 5), ("item", 0)] {
            for (o, op) in ops.iter().enumerate() {
                for delta in [-1, 0, 1] {
                    let value = current + delta;
                    let reference = if subject == "stat" { "s" } else { "t" };
                    actions.push(json!({
                        "id": format!("a{}", actions.len()),
                        "label": format!("{subject} {op} {value} ({o})"),
                        "requires": [ { subject: reference, "op": op, "value": value } ]
                    }));
                    expected.push(compare(op, current, value));
                }
            }
        }
        let document = json!({
            "schema_version": "3", "id": "ops", "name": "Ops", "locale": "en",
            "max_steps": 1,
            "stats": [ { "id": "s", "label": "S", "min": 0, "max": 10, "initial": 5 } ],
            "items": [ { "id": "t", "label": "T" } ],
            "actions": actions
        });
        (document, expected)
    }

    #[test]
    fn mask_each_operator() {
        let (document, expected) = operator_fixture();
        assert_eq!(expected.len(), 1 + 2 * 6 * 3);
        // Each (subject, operator) group of three is both true and false.
        for group in expected[1..].chunks(3) {
            assert!(group.contains(&true) && group.contains(&false), "{group:?}");
        }
        let e = SimulationEngine::new(load(&document));
        assert_eq!(e.action_mask(), expected);
    }

    #[test]
    fn mask_item_affordability() {
        let mut e = engine();
        // alpha 5, price 3, min 0: affordable; push needs alpha > 7.
        assert_eq!(e.action_mask(), vec![true, true, false]);
        e.state.stats[0] = 3;
        assert_eq!(e.action_mask(), vec![true, true, false], "exactly to min");
        e.state.stats[0] = 2;
        assert_eq!(e.action_mask(), vec![true, false, false], "below min");
        e.state.stats[0] = 9;
        e.state.items[0] = 2;
        assert_eq!(
            e.action_mask(),
            vec![true, false, true],
            "max_owned reached"
        );
        assert_eq!(e.legal_actions(), vec![0, 2]);
    }

    #[test]
    fn mask_all_illegal_running() {
        let mut document = fixture();
        document["actions"] = json!([
            { "id": "buy", "label": "Buy", "acquires": "gadget" },
            { "id": "push", "label": "Push",
              "requires": [ { "stat": "alpha", "op": ">", "value": 2 } ] }
        ]);
        let mut e = SimulationEngine::new(load(&document));
        assert_eq!(e.action_mask(), vec![true, true]);
        // A running state with no legal action can only be restored, never
        // reached by a step; the mask is then all false.
        e.state.stats[0] = 1;
        assert_eq!(e.state().status(), Status::Running);
        assert_eq!(e.action_mask(), vec![false, false]);
        assert!(e.legal_actions().is_empty());
    }

    #[test]
    fn mask_ended_episode() {
        for status in [Status::Victory, Status::Failure, Status::Truncated] {
            let mut e = engine();
            e.state.status = status;
            assert!(e.state().is_ended());
            assert_eq!(e.action_mask(), vec![false; 3], "{status:?}");
            assert!(e.legal_actions().is_empty());
        }
    }

    #[test]
    fn check_action_errors() {
        let mut e = engine();
        assert_eq!(e.check_action(0), Ok(()));
        assert_eq!(e.check_action(1), Ok(()));
        let out_of_range = e.check_action(3).expect_err("index 3 is not declared");
        assert_eq!(
            out_of_range,
            InvalidActionError::OutOfRange { index: 3, count: 3 }
        );
        assert_eq!(
            out_of_range.to_string(),
            "action index 3 is out of range (the scenario has 3 actions)"
        );
        let illegal = e.check_action(2).expect_err("push needs alpha > 7");
        assert!(matches!(
            &illegal,
            InvalidActionError::Illegal { index: 2, id } if id.as_str() == "push"
        ));
        assert_eq!(
            illegal.to_string(),
            "action 2 (\"push\") is not legal in the current state"
        );
        // An ended episode is reported first, whatever the index.
        e.state.status = Status::Failure;
        for index in [0, 2, 3] {
            assert_eq!(e.check_action(index), Err(InvalidActionError::EpisodeEnded));
        }
        assert_eq!(
            InvalidActionError::EpisodeEnded.to_string(),
            "the episode has ended; reset to start a new one"
        );
    }

    #[test]
    fn blockers_explain_illegal_actions() {
        let mut e = engine();
        assert_eq!(e.blockers(0), Ok(vec![]));
        let push = e.scenario().actions()[2].requires()[0].clone();
        assert_eq!(e.blockers(2), Ok(vec![Blocker::Requirement(push)]));
        e.state.stats[0] = 2;
        let gadget = e.scenario().item_index("gadget").expect("declared");
        let alpha = e.scenario().stat_index("alpha").expect("declared");
        assert_eq!(
            e.blockers(1),
            Ok(vec![Blocker::Price {
                item: gadget,
                stat: alpha,
                price: 3
            }])
        );
        assert_eq!(
            e.blockers(3),
            Err(InvalidActionError::OutOfRange { index: 3, count: 3 })
        );
        e.state.status = Status::Victory;
        assert_eq!(e.blockers(0), Err(InvalidActionError::EpisodeEnded));
    }

    #[test]
    fn state_serializes_to_the_documented_shape() {
        let mut e = engine();
        e.reset(42);
        e.state.items = vec![2, 0];
        let rng = serde_json::to_value(Rng::new(42)).expect("serializes");
        assert_eq!(
            serde_json::to_value(e.state()).expect("serializes"),
            json!({
                "stats": [5, -2, 3],
                "items": [2, 0],
                "step": 0,
                "rng": rng,
                "status": "running"
            })
        );
        assert!(rng["state"].is_string() && rng["inc"].is_string());
    }

    #[test]
    fn status_serializes_as_snake_case() {
        let names: Vec<String> = [
            Status::Running,
            Status::Victory,
            Status::Failure,
            Status::Truncated,
        ]
        .iter()
        .map(|s| serde_json::to_string(s).expect("serializes"))
        .collect();
        assert_eq!(
            names,
            ["\"running\"", "\"victory\"", "\"failure\"", "\"truncated\""]
        );
    }

    /// Serializes the state to JSON text and parses it back.
    fn roundtrip(state: &GameState) -> GameState {
        let text = serde_json::to_string(state).expect("serializes");
        serde_json::from_str(&text).expect("deserializes")
    }

    #[test]
    fn save_load_roundtrip() {
        let mut saved = engine();
        saved.reset(7);
        saved.state.stats = vec![9, 4, 0];
        saved.state.items = vec![1, 1];
        saved.state.step = 6;
        // Advance the PRNG so the restored stream is not a fresh one.
        for _ in 0..5 {
            saved.state.rng.next_u32();
        }
        let restored_state = roundtrip(saved.state());
        assert_eq!(&restored_state, saved.state());

        let mut restored = engine();
        assert_eq!(restored.load_state(restored_state), Ok(()));
        assert_eq!(restored.state(), saved.state());
        assert_eq!(restored.action_mask(), saved.action_mask());
        assert_eq!(restored.observation(), saved.observation());
        let mut a = saved.state.rng.clone();
        let mut b = restored.state.rng.clone();
        let draws_a: Vec<u32> = (0..8).map(|_| a.next_u32()).collect();
        let draws_b: Vec<u32> = (0..8).map(|_| b.next_u32()).collect();
        assert_eq!(draws_a, draws_b);
    }

    #[test]
    fn save_load_roundtrip_every_status() {
        for status in [
            Status::Running,
            Status::Victory,
            Status::Failure,
            Status::Truncated,
        ] {
            let mut saved = engine();
            saved.state.status = status;
            let mut restored = engine();
            restored.reset(3);
            assert_eq!(restored.load_state(roundtrip(saved.state())), Ok(()));
            assert_eq!(restored.state(), saved.state(), "{status:?}");
            assert_eq!(restored.action_mask(), saved.action_mask(), "{status:?}");
        }
    }

    #[test]
    fn load_accepts_the_bounds() {
        let mut e = engine();
        let mut state = e.state().clone();
        state.stats = vec![10, -5, 0];
        state.items = vec![2, 0];
        state.step = 10;
        state.status = Status::Truncated;
        assert_eq!(e.load_state(state.clone()), Ok(()));
        assert_eq!(e.state(), &state);
        state.stats = vec![0, 5, 3];
        state.step = 9;
        state.status = Status::Running;
        assert_eq!(e.load_state(state.clone()), Ok(()));
        assert_eq!(e.state(), &state);
    }

    /// Loads `state` into an engine reset with seed 11 and checks that it
    /// is rejected with `expected` and leaves the engine unchanged.
    fn assert_rejected(state: GameState, expected: &StateError, message: &str) {
        let mut e = engine();
        e.reset(11);
        let before = e.clone();
        let error = e.load_state(state).expect_err("the state is invalid");
        assert_eq!(&error, expected);
        assert_eq!(error.to_string(), message);
        assert_eq!(e, before, "a rejected state leaves the engine unchanged");
    }

    #[test]
    fn load_rejects_wrong_stat_count() {
        let mut state = engine().state().clone();
        state.stats = vec![5, -2];
        assert_rejected(
            state,
            &StateError::StatCount {
                expected: 3,
                found: 2,
            },
            "the state has 2 stat values, but the scenario declares 3 stats",
        );
        let mut state = engine().state().clone();
        state.stats.push(0);
        assert_rejected(
            state,
            &StateError::StatCount {
                expected: 3,
                found: 4,
            },
            "the state has 4 stat values, but the scenario declares 3 stats",
        );
    }

    #[test]
    fn load_rejects_wrong_item_count() {
        let mut state = engine().state().clone();
        state.items = vec![0, 0, 0];
        assert_rejected(
            state,
            &StateError::ItemCount {
                expected: 2,
                found: 3,
            },
            "the state has 3 item counts, but the scenario declares 2 items",
        );
    }

    #[test]
    fn load_rejects_stat_out_of_range() {
        let base = engine().state().clone();
        let mut above = base.clone();
        above.stats[1] = 6;
        assert_rejected(
            above,
            &StateError::StatOutOfRange {
                index: 1,
                id: StatId::new("beta".into()),
                value: 6,
                min: -5,
                max: 5,
            },
            "stat 1 (\"beta\") is 6, outside [-5, 5]",
        );
        let mut below = base;
        below.stats[0] = -1;
        assert_rejected(
            below,
            &StateError::StatOutOfRange {
                index: 0,
                id: StatId::new("alpha".into()),
                value: -1,
                min: 0,
                max: 10,
            },
            "stat 0 (\"alpha\") is -1, outside [0, 10]",
        );
    }

    #[test]
    fn load_rejects_too_many_owned() {
        let mut state = engine().state().clone();
        state.items[0] = 3;
        assert_rejected(
            state,
            &StateError::TooManyOwned {
                index: 0,
                id: ItemId::new("gadget".into()),
                count: 3,
                max_owned: 2,
            },
            "item 0 (\"gadget\") is owned 3 times, more than max_owned (2)",
        );
    }

    #[test]
    fn load_rejects_step_past_max_steps() {
        let mut state = engine().state().clone();
        state.step = 11;
        assert_rejected(
            state,
            &StateError::StepOutOfRange {
                step: 11,
                max_steps: 10,
            },
            "step 11 is past max_steps (10)",
        );
    }

    #[test]
    fn load_rejects_running_at_max_steps() {
        let mut state = engine().state().clone();
        state.step = 10;
        assert_rejected(
            state,
            &StateError::RunningAtMaxSteps { max_steps: 10 },
            "the episode is running at max_steps (10); it should have been truncated",
        );
    }

    #[test]
    fn load_reports_the_first_fault_in_check_order() {
        // Every fault at once. Fixing each reported fault in turn walks the
        // checks in their documented order.
        let mut state = engine().state().clone();
        state.stats = vec![11, -2];
        state.items = vec![3];
        state.step = 11;
        let mut e = engine();
        let mut kinds = Vec::new();
        while let Err(error) = e.load_state(state.clone()) {
            let kind = match error {
                StateError::StatCount { .. } => {
                    state.stats.push(3);
                    "stat_count"
                }
                StateError::ItemCount { .. } => {
                    state.items.push(0);
                    "item_count"
                }
                StateError::StatOutOfRange { .. } => {
                    state.stats[0] = 10;
                    "stat_out_of_range"
                }
                StateError::TooManyOwned { .. } => {
                    state.items[0] = 2;
                    "too_many_owned"
                }
                StateError::StepOutOfRange { .. } => {
                    state.step = 10;
                    "step_out_of_range"
                }
                StateError::RunningAtMaxSteps { .. } => {
                    state.status = Status::Truncated;
                    "running_at_max_steps"
                }
                other => panic!("the fixture declares no status: {other}"),
            };
            assert!(!kinds.contains(&kind), "{kind} reported twice");
            kinds.push(kind);
        }
        assert_eq!(
            kinds,
            [
                "stat_count",
                "item_count",
                "stat_out_of_range",
                "too_many_owned",
                "step_out_of_range",
                "running_at_max_steps"
            ]
        );
        assert_eq!(e.state(), &state);
    }

    #[test]
    fn deserialize_rejects_malformed_documents() {
        let valid = serde_json::to_value(engine().state()).expect("serializes");
        assert!(serde_json::from_value::<GameState>(valid.clone()).is_ok());
        let mut extra = valid.clone();
        extra["seed"] = json!(1);
        assert!(
            serde_json::from_value::<GameState>(extra).is_err(),
            "unknown field"
        );
        let mut status = valid.clone();
        status["status"] = json!("won");
        assert!(
            serde_json::from_value::<GameState>(status).is_err(),
            "unknown status"
        );
        let mut negative = valid.clone();
        negative["items"] = json!([-1, 0]);
        assert!(
            serde_json::from_value::<GameState>(negative).is_err(),
            "negative count"
        );
        let mut rng = valid.clone();
        rng["rng"]["inc"] = json!("0000000000000002");
        assert!(
            serde_json::from_value::<GameState>(rng).is_err(),
            "even increment"
        );
        let mut missing = valid;
        missing.as_object_mut().expect("object").remove("step");
        assert!(
            serde_json::from_value::<GameState>(missing).is_err(),
            "missing field"
        );
    }

    /// A hidden stat, an observable item, a timed observable
    /// status, a permanent observable status, and a timed hidden status.
    fn status_fixture() -> Value {
        json!({
            "schema_version": "3", "id": "statuses", "name": "Statuses", "locale": "en",
            "max_steps": 10,
            "stats": [ { "id": "alpha", "label": "Alpha", "min": 0, "max": 10, "initial": 5,
                         "observable": false } ],
            "items": [ { "id": "gadget", "label": "Gadget" } ],
            "statuses": [
                { "id": "timed", "label": "Timed", "duration": 3 },
                { "id": "forever", "label": "Forever" },
                { "id": "secret", "label": "Secret", "duration": 2, "observable": false }
            ],
            "actions": [ { "id": "wait", "label": "Wait" } ]
        })
    }

    fn status_engine() -> SimulationEngine {
        SimulationEngine::new(load(&status_fixture()))
    }

    #[test]
    fn reset_sets_every_status_inactive() {
        let mut e = status_engine();
        e.state.statuses = Some(vec![2, 1, 1]);
        assert_eq!(e.reset(4).statuses(), &[0, 0, 0]);
        // Without declared statuses there are no values.
        assert!(engine().state().statuses().is_empty());
        assert_eq!(engine().state().statuses, None);
    }

    #[test]
    fn observation_lists_observable_statuses_after_items() {
        let mut e = status_engine();
        assert_eq!(e.observation(), vec![0, 0, 0]);
        e.state.items = vec![1];
        e.state.statuses = Some(vec![3, 1, 2]);
        // Hidden stat and hidden status left out: item, timed, forever.
        assert_eq!(e.observation(), vec![1, 3, 1]);
    }

    #[test]
    fn state_with_statuses_serializes_and_roundtrips() {
        let mut e = status_engine();
        e.state.statuses = Some(vec![2, 1, 0]);
        let value = serde_json::to_value(e.state()).expect("serializes");
        assert_eq!(value["statuses"], json!([2, 1, 0]));
        let restored = roundtrip(e.state());
        assert_eq!(&restored, e.state());
        let mut other = status_engine();
        assert_eq!(other.load_state(restored), Ok(()));
        assert_eq!(other.state(), e.state());
        // Without declared statuses there is no `statuses` field at all.
        let plain = serde_json::to_value(engine().state()).expect("serializes");
        assert!(plain.get("statuses").is_none(), "{plain}");
    }

    #[test]
    fn load_accepts_status_bounds() {
        let mut e = status_engine();
        let mut state = e.state().clone();
        state.statuses = Some(vec![3, 1, 2]);
        assert_eq!(e.load_state(state), Ok(()));
    }

    fn assert_status_rejected(state: GameState, expected: &StateError, message: &str) {
        let mut e = status_engine();
        e.reset(11);
        let before = e.clone();
        let error = e.load_state(state).expect_err("the state is invalid");
        assert_eq!(&error, expected);
        assert_eq!(error.to_string(), message);
        assert_eq!(e, before, "a rejected state leaves the engine unchanged");
    }

    #[test]
    fn load_rejects_statuses_present_or_absent_wrongly() {
        let mut absent = status_engine().state().clone();
        absent.statuses = None;
        assert_status_rejected(
            absent,
            &StateError::StatusesPresence { declared: true },
            "the state has no status values, but the scenario declares statuses",
        );
        // Present without declared statuses, even when empty.
        for values in [vec![], vec![0]] {
            let mut present = engine().state().clone();
            present.statuses = Some(values);
            assert_rejected(
                present,
                &StateError::StatusesPresence { declared: false },
                "the state has status values, but the scenario declares no status",
            );
        }
    }

    #[test]
    fn load_rejects_wrong_status_count() {
        let mut state = status_engine().state().clone();
        state.statuses = Some(vec![0, 0]);
        assert_status_rejected(
            state,
            &StateError::StatusCount {
                expected: 3,
                found: 2,
            },
            "the state has 2 status values, but the scenario declares 3 statuses",
        );
    }

    #[test]
    fn load_rejects_status_out_of_range() {
        let mut timed = status_engine().state().clone();
        timed.statuses = Some(vec![4, 0, 0]);
        assert_status_rejected(
            timed,
            &StateError::StatusOutOfRange {
                index: 0,
                id: StatusId::new("timed".into()),
                value: 4,
                max: 3,
            },
            "status 0 (\"timed\") is 4, outside [0, 3]",
        );
        let mut permanent = status_engine().state().clone();
        permanent.statuses = Some(vec![0, 2, 0]);
        assert_status_rejected(
            permanent,
            &StateError::StatusOutOfRange {
                index: 1,
                id: StatusId::new("forever".into()),
                value: 2,
                max: 1,
            },
            "status 1 (\"forever\") is 2, outside [0, 1]",
        );
    }

    #[test]
    fn load_checks_statuses_after_the_step() {
        // Checks 7 and 8 come after checks 1-6.
        let mut state = status_engine().state().clone();
        state.step = 11;
        state.statuses = Some(vec![9]);
        let mut e = status_engine();
        assert!(matches!(
            e.load_state(state.clone()),
            Err(StateError::StepOutOfRange { .. })
        ));
        state.step = 1;
        assert!(matches!(
            e.load_state(state.clone()),
            Err(StateError::StatusCount { .. })
        ));
        state.statuses = Some(vec![9, 9, 9]);
        assert!(matches!(
            e.load_state(state),
            Err(StateError::StatusOutOfRange { index: 0, .. })
        ));
    }

    #[test]
    fn deserialize_defaults_missing_statuses() {
        let plain = serde_json::to_value(engine().state()).expect("serializes");
        let state: GameState = serde_json::from_value(plain).expect("deserializes");
        assert_eq!(state.statuses, None);
        let mut with_statuses = serde_json::to_value(status_engine().state()).expect("serializes");
        with_statuses["statuses"] = json!([-1, 0, 0]);
        assert!(
            serde_json::from_value::<GameState>(with_statuses).is_err(),
            "negative status value"
        );
    }

    /// A scenario with one stat `alpha` (0..=100, starting at 50), a `wait`
    /// action, the given independent events, decks, and deck events.
    fn deck_engine(decks: &Value, events: &Value) -> SimulationEngine {
        let document = json!({
            "schema_version": "3", "id": "fixture", "name": "Fixture", "locale": "en",
            "max_steps": 20,
            "stats": [ { "id": "alpha", "label": "Alpha", "min": 0, "max": 100, "initial": 50 } ],
            "actions": [ { "id": "wait", "label": "Wait" } ],
            "decks": decks,
            "events": events,
        });
        let mut engine = SimulationEngine::new(load(&document));
        engine.reset(7);
        engine
    }

    fn fired_ids(result: &super::step::StepResult) -> Vec<&str> {
        result.events.iter().map(|e| e.id.as_str()).collect()
    }

    /// A reference generator advanced by `draws` draws.
    fn reference(seed: u64, draws: usize) -> Rng {
        let mut rng = Rng::new(seed);
        for _ in 0..draws {
            rng.next_u32();
        }
        rng
    }

    #[test]
    fn deck_takes_two_draws_whatever_happens() {
        let member = |weight: u64| {
            // A modifier that always holds lowers a weight of 1 to 0.
            let add = i64::try_from(weight).expect("small") - 1;
            json!({ "id": "m", "label": "M", "deck": "d", "weight": 1,
                    "weight_modifiers": [ { "conditions": [
                        { "stat": "alpha", "op": ">=", "value": 0 } ], "add": add } ],
                    "effects": { "alpha": 1 } })
        };
        let cases = [
            // The deck never deals.
            (json!({ "probability": 0 }), member(1), false),
            // The deck deals.
            (json!({ "probability": 1 }), member(1), true),
            // Its conditions fail.
            (
                json!({ "probability": 1,
                        "conditions": [ { "stat": "alpha", "op": ">", "value": 99 } ] }),
                member(1),
                false,
            ),
            // No member is a candidate: its weight is 0.
            (json!({ "probability": 1 }), member(0), false),
        ];
        for (mut deck, member, fires) in cases {
            deck["id"] = json!("d");
            let mut engine = deck_engine(&json!([deck]), &json!([member]));
            let result = engine.step(0).expect("legal action");
            assert_eq!(result.events.len(), usize::from(fires));
            assert_eq!(engine.state().rng(), &reference(7, 2));
            engine.step(0).expect("legal action");
            assert_eq!(engine.state().rng(), &reference(7, 4));
        }
    }

    #[test]
    fn deck_member_choice_follows_the_mapping() {
        for seed in 0..40 {
            let decks = json!([ { "id": "d", "probability": 0.5 } ]);
            let events = json!([
                { "id": "a", "label": "A", "deck": "d", "weight": 1,
                  "effects": { "alpha": 1 } },
                { "id": "b", "label": "B", "deck": "d", "weight": 3,
                  "effects": { "alpha": 1 } }
            ]);
            let mut engine = deck_engine(&decks, &events);
            engine.reset(seed);
            let result = engine.step(0).expect("legal action");
            let mut rng = Rng::new(seed);
            let d1 = rng.next_u32();
            let threshold = 1_u64 << 31;
            let expected = (u64::from(d1) < threshold).then(|| {
                let index = proportional_choice(u64::from(d1), threshold, &[1, 3]);
                ["a", "b"][index.expect("weights are positive")]
            });
            assert_eq!(fired_ids(&result), expected.into_iter().collect::<Vec<_>>());
        }
    }

    #[test]
    fn deck_fires_at_most_one_member() {
        let decks = json!([ { "id": "d", "probability": 1 } ]);
        let events = json!([
            { "id": "a", "label": "A", "deck": "d", "weight": 1, "effects": { "alpha": 1 } },
            { "id": "b", "label": "B", "deck": "d", "weight": 1, "effects": { "alpha": 1 } },
            { "id": "c", "label": "C", "deck": "d", "weight": 1, "effects": { "alpha": 1 } }
        ]);
        let mut engine = deck_engine(&decks, &events);
        for _ in 0..10 {
            let result = engine.step(0).expect("legal action");
            assert_eq!(result.events.len(), 1);
        }
        assert_eq!(engine.state().stats(), &[60]);
    }

    #[test]
    fn once_member_is_never_dealt_twice() {
        let decks = json!([ { "id": "d", "probability": 1 } ]);
        let events = json!([
            { "id": "a", "label": "A", "deck": "d", "weight": 1, "once": true,
              "effects": { "alpha": 1 } },
            { "id": "b", "label": "B", "deck": "d", "weight": 1, "once": true,
              "effects": { "alpha": 1 } }
        ]);
        let mut engine = deck_engine(&decks, &events);
        let mut seen = Vec::new();
        for _ in 0..5 {
            let result = engine.step(0).expect("legal action");
            seen.extend(fired_ids(&result).into_iter().map(str::to_owned));
        }
        seen.sort();
        assert_eq!(seen, ["a", "b"]);
        assert_eq!(engine.state().cooldowns(), &[1, 1]);
        assert_eq!(engine.state().rng(), &reference(7, 10));
    }

    #[test]
    fn deck_member_outcome_comes_from_the_second_draw() {
        for seed in 0..20 {
            let decks = json!([ { "id": "d", "probability": 1 } ]);
            let events = json!([
                { "id": "a", "label": "A", "deck": "d", "weight": 1,
                  "outcomes": [
                      { "weight": 1, "effects": { "alpha": 1 } },
                      { "weight": 1, "effects": { "alpha": 2 } }
                  ] }
            ]);
            let mut engine = deck_engine(&decks, &events);
            engine.reset(seed);
            let result = engine.step(0).expect("legal action");
            let mut rng = Rng::new(seed);
            rng.next_u32();
            let d2 = rng.next_u32();
            let chosen = proportional_choice(u64::from(d2), 1 << 32, &[1, 1]);
            assert_eq!(result.event_outcomes(), Some(&[chosen][..]));
            assert_eq!(
                engine.state().stats(),
                &[50 + 1 + i64::try_from(chosen.expect("positive")).expect("small")]
            );
        }
    }

    #[test]
    fn deck_events_follow_independent_events_and_see_earlier_decks() {
        let decks = json!([
            { "id": "first", "probability": 1,
              "conditions": [ { "stat": "alpha", "op": ">", "value": 55 } ] },
            { "id": "second", "probability": 1,
              "conditions": [ { "stat": "alpha", "op": ">", "value": 65 } ] }
        ]);
        let events = json!([
            { "id": "late", "label": "L", "deck": "second", "weight": 1,
              "effects": { "alpha": 1 } },
            { "id": "mid", "label": "M", "deck": "first", "weight": 1,
              "effects": { "alpha": 10 } },
            { "id": "early", "label": "E", "probability": 1, "effects": { "alpha": 10 } }
        ]);
        let mut engine = deck_engine(&decks, &events);
        let result = engine.step(0).expect("legal action");
        // 50 + 10 (early) makes `first` deal; its +10 makes `second` deal.
        assert_eq!(fired_ids(&result), ["early", "mid", "late"]);
        assert_eq!(engine.state().stats(), &[71]);
        assert_eq!(engine.state().rng(), &reference(7, 5));
    }

    #[test]
    fn eligible_events_include_deck_candidates_whether_or_not_the_deck_deals() {
        let decks = json!([
            { "id": "quiet", "probability": 0 },
            { "id": "closed", "probability": 1,
              "conditions": [ { "stat": "alpha", "op": ">", "value": 99 } ] }
        ]);
        let events = json!([
            { "id": "a", "label": "A", "deck": "quiet", "weight": 1,
              "effects": { "alpha": 1 } },
            { "id": "b", "label": "B", "deck": "quiet", "weight": 1,
              "weight_modifiers": [ { "conditions": [
                  { "stat": "alpha", "op": ">=", "value": 0 } ], "add": -1 } ],
              "effects": { "alpha": 1 } },
            { "id": "c", "label": "C", "deck": "closed", "weight": 1,
              "effects": { "alpha": 1 } },
            { "id": "d", "label": "D", "deck": "quiet", "weight": 1,
              "conditions": [ { "stat": "alpha", "op": "<", "value": 0 } ],
              "effects": { "alpha": 1 } }
        ]);
        let mut engine = deck_engine(&decks, &events);
        let result = engine.step(0).expect("legal action");
        assert!(result.events.is_empty());
        assert_eq!(result.eligible_events(), &[0]);
    }
}
