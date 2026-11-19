//! The game state: plain data describing one point of an episode.

use serde::{Deserialize, Serialize};

use crate::rng::Rng;
use crate::scenario::eval::{self, Values};
use crate::scenario::{Scenario, Stat};

/// Whether an episode is still going and, if not, how it ended.
///
/// Serialized as `"running"`, `"victory"`, `"failure"`, or `"truncated"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The episode goes on.
    Running,
    /// The episode was terminated by a `victory` condition.
    Victory,
    /// The episode was terminated by a `failure` condition or a dead end.
    Failure,
    /// The episode reached `max_steps` without terminating.
    Truncated,
}

impl Status {
    /// Returns `true` unless the episode is [`Status::Running`].
    #[must_use]
    pub fn is_ended(self) -> bool {
        self != Self::Running
    }
}

/// The complete state of an episode, PRNG included
/// (`docs/scenario-format.md`, *Game state, observation, and action mask*).
///
/// Stats, items, and statuses are indexed by declaration order in the
/// scenario that produced the state. The serialized `statuses` field is
/// present exactly when the scenario declares at least one status, the
/// `feed` field exactly when it declares a feed, and the `cooldowns` field
/// exactly when at least one event has memory (`once` or `cooldown`), so the
/// state of a scenario with none of them has none of these fields.
///
/// A deserialized state is checked only for its shape (field names, types,
/// and the PRNG form); it is checked against a scenario by
/// [`SimulationEngine::load_state`](crate::SimulationEngine::load_state)
/// before the engine reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameState {
    pub(crate) stats: Vec<i64>,
    pub(crate) items: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) statuses: Option<Vec<u64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) feed: Option<Vec<u64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) cooldowns: Option<Vec<u64>>,
    pub(crate) step: u64,
    pub(crate) rng: Rng,
    pub(crate) status: Status,
}

impl GameState {
    /// Builds the state returned by `reset(seed)`: every stat at its
    /// `initial` value, no item owned, every status inactive (`0`), every
    /// cooldown value `0`, step `0`, a freshly seeded PRNG, with a feed a
    /// first feed dealt from it on that state, and a running episode.
    /// Without a feed nothing is drawn.
    pub(crate) fn initial(scenario: &Scenario, seed: u64) -> Self {
        let statuses = scenario.statuses().len();
        let memory = memory_events(scenario).count();
        let mut state = Self {
            stats: scenario.stats().iter().map(Stat::initial).collect(),
            items: vec![0; scenario.items().len()],
            statuses: (statuses > 0).then(|| vec![0; statuses]),
            feed: None,
            cooldowns: (memory > 0).then(|| vec![0; memory]),
            step: 0,
            rng: Rng::new(seed),
            status: Status::Running,
        };
        state.deal(scenario);
        state
    }

    /// Replaces the feed with a new deal on the current state, drawing from
    /// the state's PRNG; see [`deal`].
    fn deal(&mut self, scenario: &Scenario) {
        let values = Values {
            stats: &self.stats,
            items: &self.items,
            statuses: self.statuses.as_deref().unwrap_or(&[]),
            feed: &[],
        };
        self.feed = deal(scenario, values, &mut self.rng);
    }

    /// Returns the value of every stat, in stat declaration order.
    #[must_use]
    pub fn stats(&self) -> &[i64] {
        &self.stats
    }

    /// Returns the owned count of every item, in item declaration order.
    #[must_use]
    pub fn items(&self) -> &[u64] {
        &self.items
    }

    /// Returns the value of every status, in status declaration order:
    /// `0` when inactive, otherwise the remaining steps (`1` for an active
    /// permanent status). Empty when the scenario declares no status.
    #[must_use]
    pub fn statuses(&self) -> &[u64] {
        self.statuses.as_deref().unwrap_or(&[])
    }

    /// Returns the feed, one value per entry in feed order: `0` for an
    /// empty entry, otherwise `1 +` the declaration index of the dealt card. The dealt
    /// cards come first, sorted by card index. Empty when the scenario
    /// declares no feed.
    #[must_use]
    pub fn feed(&self) -> &[u64] {
        self.feed.as_deref().unwrap_or(&[])
    }

    /// Returns the cooldown value of every event with memory (`once` or
    /// `cooldown`), in event declaration order: `0` when the event can
    /// fire, otherwise the remaining steps (`1` for a spent `once` event).
    /// Empty when no event has memory. These values are hidden: they are
    /// not part of the observation.
    #[must_use]
    pub fn cooldowns(&self) -> &[u64] {
        self.cooldowns.as_deref().unwrap_or(&[])
    }

    /// Returns the number of steps taken since the last reset.
    #[must_use]
    pub fn step(&self) -> u64 {
        self.step
    }

    /// Returns the PRNG state.
    #[must_use]
    pub fn rng(&self) -> &Rng {
        &self.rng
    }

    /// Returns the episode status.
    #[must_use]
    pub fn status(&self) -> Status {
        self.status
    }

    /// Returns `true` when the episode has ended (terminated or truncated).
    #[must_use]
    pub fn is_ended(&self) -> bool {
        self.status.is_ended()
    }

    /// Returns the view that conditions read.
    pub(crate) fn values(&self) -> Values<'_> {
        Values {
            stats: &self.stats,
            items: &self.items,
            statuses: self.statuses(),
            feed: self.feed(),
        }
    }
}

/// Returns the events with memory, in declaration order, each with its
/// position in [`Scenario::events`] and its largest cooldown value
/// (*Event memory* in the format spec). The `n`-th item owns the `n`-th
/// cooldown value of the state.
pub(crate) fn memory_events(scenario: &Scenario) -> impl Iterator<Item = (usize, u64)> + '_ {
    scenario
        .events()
        .iter()
        .enumerate()
        .filter_map(|(index, event)| event.memory().map(|max| (index, max)))
}

/// Deals a new feed on `values` (`docs/scenario-format.md`, *Dealing*),
/// drawing from `rng`, and returns its slots: the dealt cards encoded as
/// `1 +` their index, sorted, then `0` for each empty entry. Returns `None`,
/// drawing nothing, when the scenario declares no feed. The feed in
/// `values` is not read: a card's weight depends only on stats, items, and
/// statuses.
pub(crate) fn deal(scenario: &Scenario, values: Values<'_>, rng: &mut Rng) -> Option<Vec<u64>> {
    let feed = scenario.feed()?;
    let weights: Vec<u16> = scenario
        .cards()
        .iter()
        .map(|card| eval::card_weight(card, values))
        .collect();
    // The loader allows at most 65536 cards of weight at most 65535, so the
    // total weight is below 2^32 and `Rng::deal` always returns a list.
    let dealt = rng.deal(&weights, feed.size());
    debug_assert!(dealt.is_some(), "the loader bounds the total weight");
    let mut dealt = dealt.unwrap_or_default();
    dealt.sort_unstable();
    let mut slots: Vec<u64> = dealt.into_iter().map(eval::feed_value).collect();
    slots.resize(feed.size(), 0);
    Some(slots)
}
