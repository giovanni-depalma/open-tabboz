//! `tabboz balance`: seeded rollouts and the balance checks of the
//! scenario-validator skill (`.agents/skills/scenario-validator/SKILL.md`,
//! Phase 3).
//!
//! Each policy plays the same `episodes` episodes: episode `e` resets the
//! engine with seed `seed + e` (wrapping). A policy's own choices draw from a
//! separate PRNG, [`Rng::with_stream`] with the same seed and
//! [`POLICY_STREAM`], so they never consume the engine's draws.
//!
//! The policies are `random` (uniform over the legal actions) and, for each
//! action `k`, `greedy:<id of k>` (action `k` when legal, otherwise uniform
//! over the legal actions). This module only chooses actions and counts what
//! the engine reports; every rule is applied by `tabboz-core`.
//!
//! In a scenario with a feed or statuses, each policy also reports, per card,
//! the steps it was in the feed; per status, the steps it was active; and,
//! with a feed, the constrained steps, where every legal action is a free
//! reaction (ADR-0003). These are sampled on the state the policy acts on,
//! before each step, so the deal after the last step is never counted. They
//! are measurements only: no check judges them.
//!
//! Each policy also reports, for every action and event that declares
//! outcomes, how often each outcome was chosen (and how often none was,
//! when every weight was `0`), and, per deck, its deal rate: the steps
//! where a member fired over the steps where at least one member was a
//! candidate. A deal on a step with no candidate is not observable. The
//! deck, not its members, is the unit of the event-rate check; the
//! members' trigger rates stay informational.
//!
//! Witnesses (`--witness`) are recorded games, verified beforehand by
//! [`crate::play::verify`]. One that ends in victory proves the game can be
//! won, so it passes `winnable` even when no policy wins; the others are
//! listed and don't count. Witnesses judge nothing else.
//!
//! Rollout policies (`--policy rollout:<samples>x<depth>`) are opt-in and
//! informational: they play their own number of episodes (seeds `seed`,
//! `seed + 1`, ...) and no check judges them. Before each step, a rollout
//! policy tries every legal action on a copy of the engine: it steps the
//! action, then up to `depth` uniformly random legal actions, `samples`
//! times, and sums the rewards the engine reports. It takes the action with
//! the largest sum, breaking ties uniformly. Every choice, in the
//! continuations too, draws from the policy PRNG. The copy carries the
//! engine's PRNG, so the lookahead sees the engine's future draws for that
//! seed: a win it finds is a real game, but its rates are optimistic.
//!
//! Stat-targeting policies (`--policy max:<stat id>` or `min:<stat id>`)
//! are opt-in and informational too: they play `episodes` episodes like
//! `random`, and no check judges them. Before each step, such a policy
//! scores every legal action by what it declares for the stat: its
//! `effects`, minus the `price` of the item it acquires. It takes the
//! action with the largest score (`max`) or the smallest (`min`), breaking
//! ties uniformly from the policy PRNG. It only reads declared numbers, so
//! it ignores what depends on the state: outcomes, which are drawn, and the
//! `action_scaling` of the active statuses.

use std::cmp::Ordering;
use std::fmt::Write as _;
use std::num::{NonZeroU32, NonZeroU64};
use std::str::FromStr;

use serde_json::{Value, json};
use tabboz_core::{Rng, Scenario, SimulationEngine, StatIndex, Status, StepResult, Threshold};

/// Stream selector of the policy PRNG; the engine uses
/// [`tabboz_core::DEFAULT_STREAM`].
pub const POLICY_STREAM: u64 = 1;

/// Random policy: a win rate at or above this fails `random_not_trivial`.
const RANDOM_WIN_LIMIT: f64 = 0.5;
/// A greedy win rate above this fails `no_dominant_action`.
const GREEDY_WIN_LIMIT: f64 = 0.9;
/// The random median length must be at least this share of `max_steps`.
const MIN_MEDIAN_SHARE: f64 = 0.1;
/// Allowed range of an event's trigger rate under the random policy.
const EVENT_RATE_RANGE: (f64, f64) = (0.01, 0.4);
/// A stat at its `min` or `max` on more than this share of the random
/// policy's steps fails `stat_not_pinned`.
const PINNED_LIMIT: f64 = 0.8;

/// How a policy picks an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Policy {
    /// Uniform over the legal actions.
    Random,
    /// The given action when legal, otherwise uniform over the legal ones.
    Greedy(usize),
    /// The legal action whose random continuations sum the most reward.
    Rollout(Rollout),
    /// The legal action that declares the largest (or smallest) change of
    /// the stat.
    Target(StatIndex, Direction),
}

impl Policy {
    /// Whether the checks judge the policy: rollout and stat-targeting
    /// policies are informational.
    fn is_judged(self) -> bool {
        matches!(self, Self::Random | Self::Greedy(_))
    }

    /// Whether the policy was given with `--policy`.
    fn is_extra(self) -> bool {
        !self.is_judged()
    }
}

/// Which way a stat-targeting policy pushes its stat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// The largest declared change.
    Max,
    /// The smallest (most negative) declared change.
    Min,
}

impl Direction {
    /// The prefix of the policy spec, and the `direction` of the JSON
    /// report.
    fn name(self) -> &'static str {
        match self {
            Self::Max => "max",
            Self::Min => "min",
        }
    }
}

/// A stat-targeting policy as given on the command line: `max:<stat id>` or
/// `min:<stat id>`. The stat is resolved against the scenario by [`run`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Which way to push the stat.
    pub direction: Direction,
    /// The stat id, not empty.
    pub stat: String,
}

impl Target {
    /// The policy name in the reports.
    fn name(&self) -> String {
        format!("{}:{}", self.direction.name(), self.stat)
    }

    /// The index of the stat in `scenario`.
    fn resolve(&self, scenario: &Scenario) -> Result<StatIndex, RunError> {
        scenario.stat_index(&self.stat).ok_or_else(|| {
            RunError::InvalidPolicy(format!(
                "invalid policy \"{}\": unknown stat \"{}\"",
                self.name(),
                self.stat
            ))
        })
    }
}

/// A policy given with `--policy`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicySpec {
    /// `rollout:<samples>x<depth>`.
    Rollout(Rollout),
    /// `max:<stat id>` or `min:<stat id>`.
    Target(Target),
}

impl FromStr for PolicySpec {
    type Err = String;

    fn from_str(spec: &str) -> Result<Self, String> {
        let target = |direction, stat: &str| {
            if stat.is_empty() {
                Err(format!(
                    "invalid policy \"{spec}\": expected {}:<stat id>",
                    Direction::name(direction)
                ))
            } else {
                Ok(Self::Target(Target {
                    direction,
                    stat: stat.to_owned(),
                }))
            }
        };
        if let Some(stat) = spec.strip_prefix("max:") {
            target(Direction::Max, stat)
        } else if let Some(stat) = spec.strip_prefix("min:") {
            target(Direction::Min, stat)
        } else if spec.starts_with("rollout:") {
            spec.parse().map(Self::Rollout)
        } else {
            Err(format!(
                "invalid policy \"{spec}\": expected rollout:<samples>x<depth>, \
                 max:<stat id>, or min:<stat id>"
            ))
        }
    }
}

/// A rollout policy: per legal action, `samples` random continuations of up
/// to `depth` steps after the action.
///
/// Parsed from `rollout:<samples>x<depth>`, with `samples >= 1` and
/// `depth >= 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rollout {
    /// Continuations played per legal action.
    pub samples: NonZeroU32,
    /// Random steps played after the action, at most.
    pub depth: u32,
}

impl Rollout {
    /// The policy name in the reports.
    fn name(self) -> String {
        format!("rollout:{}x{}", self.samples, self.depth)
    }
}

impl FromStr for Rollout {
    type Err = String;

    fn from_str(spec: &str) -> Result<Self, String> {
        let invalid = || {
            format!(
                "invalid policy \"{spec}\": expected rollout:<samples>x<depth>, \
                 with samples >= 1 and depth >= 0"
            )
        };
        let (samples, depth) = spec
            .strip_prefix("rollout:")
            .and_then(|sizes| sizes.split_once('x'))
            .ok_or_else(invalid)?;
        let parse = |n: &str| {
            // `u32::from_str` accepts a leading `+`; the spec doesn't.
            n.bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| n.parse::<u32>().ok())
                .flatten()
        };
        Ok(Self {
            samples: parse(samples)
                .and_then(NonZeroU32::new)
                .ok_or_else(invalid)?,
            depth: parse(depth).ok_or_else(invalid)?,
        })
    }
}

/// The opt-in policies given with `--policy`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtraPolicies {
    /// In command-line order, without repeats; empty when none was given.
    pub policies: Vec<PolicySpec>,
    /// Episodes per rollout policy; stat-targeting policies play the
    /// `episodes` of [`run`].
    pub rollout_episodes: NonZeroU64,
}

impl ExtraPolicies {
    /// Checks that every stat-targeting policy names a stat of `scenario`,
    /// as [`run`] does before playing.
    ///
    /// # Errors
    ///
    /// Returns [`RunError::InvalidPolicy`] naming the first unknown stat.
    pub fn check(&self, scenario: &Scenario) -> Result<(), RunError> {
        self.policies.iter().try_for_each(|spec| match spec {
            PolicySpec::Rollout(_) => Ok(()),
            PolicySpec::Target(t) => t.resolve(scenario).map(|_| ()),
        })
    }
}

/// Why [`run`] failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// A policy names a stat the scenario doesn't declare: a usage error.
    InvalidPolicy(String),
    /// The engine rejected a step; this doesn't happen with a scenario the
    /// core loaded.
    Engine(String),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidPolicy(message) | Self::Engine(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for RunError {}

/// Counts for one stat over all the episodes of a policy.
#[derive(Debug, Clone, Default, PartialEq)]
struct StatTotals {
    /// Sum of the final values.
    final_sum: i128,
    /// Steps after which the stat was at its `min`.
    pinned_min: u64,
    /// Steps after which the stat was at its `max`.
    pinned_max: u64,
}

/// Counts for one event over all the episodes of a policy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct EventTotals {
    /// Steps where the event's conditions held when it was rolled.
    eligible: u64,
    /// Steps where it fired.
    fired: u64,
}

/// How often each outcome of one action or event was chosen, over all the
/// episodes of a policy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct OutcomeTotals {
    /// Per outcome, in declaration order: the times it was chosen.
    chosen: Vec<u64>,
    /// The times the action was taken or the event fired and no outcome
    /// was chosen (every weight was `0`).
    none: u64,
}

impl OutcomeTotals {
    /// The times the action was taken or the event fired.
    fn occurrences(&self) -> u64 {
        self.chosen.iter().sum::<u64>() + self.none
    }
}

/// Counts for one deck over all the episodes of a policy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct DeckTotals {
    /// Steps where at least one member was a candidate.
    candidate: u64,
    /// Steps where a member fired.
    dealt: u64,
}

/// What declares a set of outcomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceKind {
    Action,
    Event,
}

impl SourceKind {
    fn name(self) -> &'static str {
        match self {
            Self::Action => "action",
            Self::Event => "event",
        }
    }
}

/// An action or event that declares outcomes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OutcomeSource {
    kind: SourceKind,
    id: String,
}

/// The results of one policy.
#[derive(Debug, Clone, PartialEq)]
struct PolicyReport {
    name: String,
    policy: Policy,
    wins: u64,
    losses: u64,
    truncations: u64,
    /// Episode lengths, sorted.
    lengths: Vec<u64>,
    stats: Vec<StatTotals>,
    events: Vec<EventTotals>,
    /// Per card: steps that started with the card in the feed.
    dealt: Vec<u64>,
    /// Per status: steps that started with the status active.
    active: Vec<u64>,
    /// Steps where every legal action was a free reaction.
    constrained: u64,
    /// Per entry of [`Report::outcome_sources`].
    outcomes: Vec<OutcomeTotals>,
    /// Per deck.
    decks: Vec<DeckTotals>,
}

impl PolicyReport {
    fn episodes(&self) -> u64 {
        self.wins + self.losses + self.truncations
    }

    fn steps(&self) -> u64 {
        self.lengths.iter().sum()
    }

    fn mean_length(&self) -> f64 {
        ratio(self.steps(), self.episodes())
    }

    /// The middle length, or the mean of the two middle ones.
    ///
    /// [`run`] plays at least one episode per policy, so `lengths` is never
    /// empty and the indices are in bounds.
    fn median_length(&self) -> f64 {
        let n = self.lengths.len();
        let upper = self.lengths[n / 2];
        if n % 2 == 1 {
            to_f64(upper)
        } else {
            f64::midpoint(to_f64(self.lengths[n / 2 - 1]), to_f64(upper))
        }
    }

    fn mean_final(&self, stat: usize) -> f64 {
        // Sums of `episodes` values within ±(2^53-1) fit in an i128; the
        // mean is a report figure, so rounding to a double is fine.
        #[expect(
            clippy::cast_precision_loss,
            reason = "report figure; rounding to the nearest double is intended"
        )]
        let sum = self.stats[stat].final_sum as f64;
        sum / to_f64(self.episodes())
    }
}

/// A recorded game, verified against the scenario, given as evidence that
/// the game can be won.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Witness {
    /// Path of the record, as given on the command line.
    pub path: String,
    /// Seed of the recorded game.
    pub seed: u64,
    /// Steps the recorded game took.
    pub steps: u64,
    /// Status of the recorded game after its last action.
    pub status: Status,
}

impl Witness {
    fn is_victory(&self) -> bool {
        self.status == Status::Victory
    }

    fn summary(&self) -> String {
        format!(
            "witness {} (seed {}, {} steps)",
            self.path, self.seed, self.steps
        )
    }
}

/// The name of a status in the reports, as in the serialized game state.
fn status_name(status: Status) -> &'static str {
    match status {
        Status::Running => "running",
        Status::Victory => "victory",
        Status::Failure => "failure",
        Status::Truncated => "truncated",
    }
}

/// The balance report of a scenario.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    scenario: String,
    max_steps: u64,
    stat_ids: Vec<String>,
    event_ids: Vec<String>,
    /// Card ids; empty exactly when the scenario declares no feed.
    card_ids: Vec<String>,
    status_ids: Vec<String>,
    /// Per stat: whether it has exactly two values (`max - min == 1`), so
    /// it is always at a bound and `stat_not_pinned` doesn't apply.
    stat_two_valued: Vec<bool>,
    /// Per event: `Some(p)` when it fires with probability exactly `p`, `0`
    /// or `1` (its threshold never or always succeeds), so `event_rate`
    /// doesn't apply.
    event_certain: Vec<Option<u8>>,
    /// Per event: whether it belongs to a deck, so its rate is judged
    /// through the deck's `deck_rate` check instead of `event_rate`.
    event_in_deck: Vec<bool>,
    /// The actions, then the events, that declare outcomes, each in
    /// declaration order; empty when the scenario declares none.
    outcome_sources: Vec<OutcomeSource>,
    /// Deck ids; empty when the scenario declares no deck.
    deck_ids: Vec<String>,
    /// Per deck: `Some(p)` when it deals with probability exactly `p`, `0`
    /// or `1`, so `deck_rate` doesn't apply.
    deck_certain: Vec<Option<u8>>,
    episodes: u64,
    /// Episodes per rollout policy, when one was given.
    rollout_episodes: Option<u64>,
    seed: u64,
    /// `random`, the greedy policies, then the policies given with
    /// `--policy`, in command-line order.
    policies: Vec<PolicyReport>,
    /// In command-line order; empty when none was given.
    witnesses: Vec<Witness>,
    checks: Vec<Check>,
}

/// One threshold of the skill, evaluated.
#[derive(Debug, Clone, PartialEq)]
struct Check {
    id: String,
    name: String,
    threshold: String,
    outcome: Outcome,
    detail: String,
}

/// The result of a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Pass,
    Fail,
    /// The threshold can't hold by construction (pattern bookkeeping, see
    /// `docs/scenario-patterns.md`), so the check is skipped.
    NotApplicable,
}

impl Outcome {
    fn judged(passed: bool) -> Self {
        if passed { Self::Pass } else { Self::Fail }
    }

    /// The `result` value of the JSON report.
    fn json(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::NotApplicable => "not_applicable",
        }
    }

    /// The `Result` cell of the Markdown report.
    fn markdown(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
            Self::NotApplicable => "N/A",
        }
    }
}

/// `numerator / denominator` as a double; `0` when the denominator is `0`.
fn ratio(numerator: u64, denominator: u64) -> f64 {
    if denominator == 0 {
        0.0
    } else {
        to_f64(numerator) / to_f64(denominator)
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "step and episode counts stay far below 2^53"
)]
fn to_f64(value: u64) -> f64 {
    value as f64
}

fn percent(rate: f64) -> String {
    format!("{:.1}", rate * 100.0)
}

/// Runs every policy on `scenario` and evaluates the checks, counting the
/// already verified `witnesses` for `winnable`. The `extra` policies are
/// reported only: rollout policies play `extra.rollout_episodes` episodes
/// each, stat-targeting policies `episodes`.
///
/// # Errors
///
/// Returns [`RunError::InvalidPolicy`], before playing, if a
/// stat-targeting policy names a stat the scenario doesn't declare.
/// Returns [`RunError::Engine`] if the engine rejects an action the policy
/// took from its legal actions, or if a running state has no legal action;
/// neither happens with a scenario the core loaded.
pub fn run(
    scenario: Scenario,
    episodes: NonZeroU64,
    seed: u64,
    witnesses: Vec<Witness>,
    extra: &ExtraPolicies,
) -> Result<Report, RunError> {
    let episodes = episodes.get();
    let rollout_episodes = extra.rollout_episodes.get();
    let extra_policies = extra_policies(&scenario, extra, episodes)?;
    let has_rollout = extra_policies
        .iter()
        .any(|(_, p, _)| matches!(p, Policy::Rollout(_)));
    let policies: Vec<(String, Policy, u64)> =
        std::iter::once(("random".to_owned(), Policy::Random, episodes))
            .chain(scenario.actions().iter().enumerate().map(|(k, a)| {
                (
                    format!("greedy:{}", a.id().as_str()),
                    Policy::Greedy(k),
                    episodes,
                )
            }))
            .chain(extra_policies)
            .collect();
    let stat_ids = scenario
        .stats()
        .iter()
        .map(|s| s.id().as_str().to_owned())
        .collect();
    let event_ids = scenario
        .events()
        .iter()
        .map(|e| e.id().as_str().to_owned())
        .collect();
    let card_ids = scenario
        .cards()
        .iter()
        .map(|c| c.id().as_str().to_owned())
        .collect();
    let status_ids = scenario
        .statuses()
        .iter()
        .map(|s| s.id().as_str().to_owned())
        .collect();
    let stat_two_valued = scenario
        .stats()
        .iter()
        .map(|s| s.min().checked_add(1) == Some(s.max()))
        .collect();
    let event_certain = scenario
        .events()
        .iter()
        // `None` for a deck event, which has no probability of its own.
        .map(|e| e.threshold().and_then(certainty))
        .collect();
    let event_in_deck = scenario
        .events()
        .iter()
        .map(|e| e.deck().is_some())
        .collect();
    let outcome_sources = outcome_sources(&scenario);
    let deck_ids = scenario
        .decks()
        .iter()
        .map(|d| d.id().as_str().to_owned())
        .collect();
    let deck_certain = scenario
        .decks()
        .iter()
        .map(|d| certainty(d.threshold()))
        .collect();
    let id = scenario.id().as_str().to_owned();
    let max_steps = scenario.max_steps();
    let mut engine = SimulationEngine::new(scenario);
    let policies = policies
        .into_iter()
        .map(|(name, policy, n)| play(&mut engine, name, policy, n, seed))
        .collect::<Result<Vec<_>, _>>()
        .map_err(RunError::Engine)?;
    let mut report = Report {
        scenario: id,
        max_steps,
        stat_ids,
        event_ids,
        card_ids,
        status_ids,
        stat_two_valued,
        event_certain,
        event_in_deck,
        outcome_sources,
        deck_ids,
        deck_certain,
        episodes,
        rollout_episodes: has_rollout.then_some(rollout_episodes),
        seed,
        policies,
        witnesses,
        checks: Vec::new(),
    };
    report.checks = checks(&report);
    Ok(report)
}

/// The policies given with `--policy`, named, with their episodes.
fn extra_policies(
    scenario: &Scenario,
    extra: &ExtraPolicies,
    episodes: u64,
) -> Result<Vec<(String, Policy, u64)>, RunError> {
    extra
        .policies
        .iter()
        .map(|spec| match spec {
            PolicySpec::Rollout(r) => {
                Ok((r.name(), Policy::Rollout(*r), extra.rollout_episodes.get()))
            }
            PolicySpec::Target(t) => Ok((
                t.name(),
                Policy::Target(t.resolve(scenario)?, t.direction),
                episodes,
            )),
        })
        .collect()
}

/// `Some(0)` or `Some(1)` for a threshold that never or always succeeds.
fn certainty(threshold: Threshold) -> Option<u8> {
    match threshold {
        Threshold::NEVER => Some(0),
        Threshold::ALWAYS => Some(1),
        _ => None,
    }
}

/// One action or event that declares outcomes: its kind, its index in
/// [`Scenario::actions`] or [`Scenario::events`], and its number of
/// outcomes.
type OutcomeEntry = (SourceKind, usize, usize);

/// The actions, then the events, that declare outcomes, each in
/// declaration order. This is the single definition of the order of
/// [`Report::outcome_sources`] and [`PolicyReport::outcomes`].
fn outcome_entries(scenario: &Scenario) -> Vec<OutcomeEntry> {
    let actions = scenario
        .actions()
        .iter()
        .enumerate()
        .map(|(i, a)| (SourceKind::Action, i, a.outcomes().len()));
    let events = scenario
        .events()
        .iter()
        .enumerate()
        .map(|(i, e)| (SourceKind::Event, i, e.outcomes().len()));
    actions.chain(events).filter(|&(_, _, n)| n > 0).collect()
}

/// The ids of the actions and events that declare outcomes.
fn outcome_sources(scenario: &Scenario) -> Vec<OutcomeSource> {
    outcome_entries(scenario)
        .into_iter()
        .map(|(kind, i, _)| OutcomeSource {
            kind,
            id: match kind {
                SourceKind::Action => scenario.actions()[i].id().as_str().to_owned(),
                SourceKind::Event => scenario.events()[i].id().as_str().to_owned(),
            },
        })
        .collect()
}

/// Records the outcome chosen (`Some(position)`) or not chosen (`None`)
/// for one occurrence of a source. The core only reports positions in
/// range, so an out-of-range one can't happen; it would count as `none`.
fn record_outcome(totals: &mut OutcomeTotals, chosen: Option<usize>) {
    match chosen.and_then(|i| totals.chosen.get_mut(i)) {
        Some(count) => *count += 1,
        None => totals.none += 1,
    }
}

/// Counts the outcome and deck metrics of each step: outcome choices and
/// deck deals.
struct OutcomeDeckCounter {
    /// Per action: its entry in [`PolicyReport::outcomes`], if it declares
    /// outcomes.
    action_slots: Vec<Option<usize>>,
    /// Per event: its entry in [`PolicyReport::outcomes`], if it declares
    /// outcomes.
    event_slots: Vec<Option<usize>>,
    /// Per deck, scratch for one step: whether it had a candidate.
    candidate: Vec<bool>,
    /// Per deck, scratch for one step: whether a member fired.
    dealt: Vec<bool>,
}

impl OutcomeDeckCounter {
    fn new(scenario: &Scenario) -> Self {
        let mut action_slots = vec![None; scenario.actions().len()];
        let mut event_slots = vec![None; scenario.events().len()];
        for (slot, (kind, i, _)) in outcome_entries(scenario).into_iter().enumerate() {
            match kind {
                SourceKind::Action => action_slots[i] = Some(slot),
                SourceKind::Event => event_slots[i] = Some(slot),
            }
        }
        Self {
            action_slots,
            event_slots,
            candidate: vec![false; scenario.decks().len()],
            dealt: vec![false; scenario.decks().len()],
        }
    }

    /// Empty totals for every action, then every event, that declares
    /// outcomes: the entries of [`PolicyReport::outcomes`].
    fn empty_totals(scenario: &Scenario) -> Vec<OutcomeTotals> {
        outcome_entries(scenario)
            .into_iter()
            .map(|(_, _, n)| OutcomeTotals {
                chosen: vec![0; n],
                none: 0,
            })
            .collect()
    }

    /// Adds the outcomes chosen and the decks that had a candidate or dealt
    /// in the step that took `action` and returned `result`.
    fn count(
        &mut self,
        report: &mut PolicyReport,
        scenario: &Scenario,
        action: usize,
        result: &StepResult,
    ) {
        self.candidate.fill(false);
        self.dealt.fill(false);
        // The step result only holds indices of `scenario`'s events and
        // decks, and `action` was accepted by the engine: the indexing below
        // stays in bounds.
        let events = scenario.events();
        for deck in result
            .eligible_events()
            .iter()
            .filter_map(|&e| events[e].deck())
        {
            self.candidate[deck] = true;
        }
        for deck in result
            .events()
            .iter()
            .filter_map(|f| events[f.index()].deck())
        {
            self.dealt[deck] = true;
        }
        for ((totals, &candidate), &dealt) in report
            .decks
            .iter_mut()
            .zip(&self.candidate)
            .zip(&self.dealt)
        {
            totals.candidate += u64::from(candidate);
            totals.dealt += u64::from(dealt);
        }
        if let Some(slot) = self.action_slots[action] {
            record_outcome(&mut report.outcomes[slot], result.action_outcome());
        }
        if let Some(chosen) = result.event_outcomes() {
            for (fired, &chosen) in result.events().iter().zip(chosen) {
                if let Some(slot) = self.event_slots[fired.index()] {
                    record_outcome(&mut report.outcomes[slot], chosen);
                }
            }
        }
    }
}

/// Plays `episodes` episodes with one policy.
fn play(
    engine: &mut SimulationEngine,
    name: String,
    policy: Policy,
    episodes: u64,
    seed: u64,
) -> Result<PolicyReport, String> {
    let scenario = engine.scenario().clone();
    // Where a rollout policy plays its continuations.
    let mut scratch = SimulationEngine::new(scenario.clone());
    let mut outcome_counter = OutcomeDeckCounter::new(&scenario);
    let mut report = PolicyReport {
        name,
        policy,
        wins: 0,
        losses: 0,
        truncations: 0,
        lengths: Vec::new(),
        stats: vec![StatTotals::default(); scenario.stats().len()],
        events: vec![EventTotals::default(); scenario.events().len()],
        dealt: vec![0; scenario.cards().len()],
        active: vec![0; scenario.statuses().len()],
        constrained: 0,
        outcomes: OutcomeDeckCounter::empty_totals(&scenario),
        decks: vec![DeckTotals::default(); scenario.decks().len()],
    };
    for episode in 0..episodes {
        let episode_seed = seed.wrapping_add(episode);
        engine.reset(episode_seed);
        let mut rng = Rng::with_stream(episode_seed, POLICY_STREAM);
        while !engine.state().is_ended() {
            let legal = engine.legal_actions();
            sample(&mut report, engine, &legal);
            let action = choose(engine, policy, &legal, &mut rng, &mut scratch)?;
            let result = engine.step(action).map_err(|e| e.to_string())?;
            for &event in result.eligible_events() {
                report.events[event].eligible += 1;
            }
            for fired in result.events() {
                report.events[fired.index()].fired += 1;
            }
            outcome_counter.count(&mut report, &scenario, action, &result);
            for ((totals, stat), &value) in report
                .stats
                .iter_mut()
                .zip(scenario.stats())
                .zip(engine.state().stats())
            {
                totals.pinned_min += u64::from(value == stat.min());
                totals.pinned_max += u64::from(value == stat.max());
            }
        }
        let state = engine.state();
        match state.status() {
            Status::Victory => report.wins += 1,
            Status::Failure => report.losses += 1,
            Status::Truncated => report.truncations += 1,
            Status::Running => return Err("an ended episode reports Running".to_owned()),
        }
        report.lengths.push(state.step());
        for (totals, &value) in report.stats.iter_mut().zip(state.stats()) {
            totals.final_sum += i128::from(value);
        }
    }
    report.lengths.sort_unstable();
    Ok(report)
}

/// Counts the feed, the active statuses, and whether the step is constrained,
/// on the state the policy is about to act on; `legal` are its legal actions.
fn sample(report: &mut PolicyReport, engine: &SimulationEngine, legal: &[usize]) {
    let state = engine.state();
    for &slot in state.feed() {
        // `0` is an empty slot, otherwise `1 +` the card index.
        if let Some(count) = usize::try_from(slot)
            .ok()
            .and_then(|v| v.checked_sub(1))
            .and_then(|card| report.dealt.get_mut(card))
        {
            *count += 1;
        }
    }
    for (count, &value) in report.active.iter_mut().zip(state.statuses()) {
        *count += u64::from(value > 0);
    }
    let free_only = !legal.is_empty()
        && legal.iter().all(|&k| {
            engine
                .scenario()
                .actions()
                .get(k)
                .is_some_and(tabboz_core::Action::is_free_reaction)
        });
    report.constrained += u64::from(free_only);
}

/// Picks the next action of `policy`; `legal` are the legal actions.
/// `scratch` is an engine on the same scenario, overwritten by a rollout
/// policy.
fn choose(
    engine: &SimulationEngine,
    policy: Policy,
    legal: &[usize],
    rng: &mut Rng,
    scratch: &mut SimulationEngine,
) -> Result<usize, String> {
    match policy {
        Policy::Greedy(k) if engine.check_action(k).is_ok() => Ok(k),
        Policy::Rollout(rollout) => best_rollout(engine, rollout, legal, rng, scratch),
        Policy::Target(stat, direction) => {
            best_target(engine.scenario(), stat, direction, legal, rng)
        }
        Policy::Random | Policy::Greedy(_) => uniform(legal, rng),
    }
}

/// The legal action that declares the largest (`Max`) or smallest (`Min`)
/// change of `stat`, see [`declared_change`]; ties are broken uniformly.
fn best_target(
    scenario: &Scenario,
    stat: StatIndex,
    direction: Direction,
    legal: &[usize],
    rng: &mut Rng,
) -> Result<usize, String> {
    let score = |action: usize| {
        let change = declared_change(scenario, action, stat);
        match direction {
            Direction::Max => change,
            Direction::Min => -change,
        }
    };
    let Some(best_score) = legal.iter().map(|&k| score(k)).max() else {
        return Err("a running state has no legal action".to_owned());
    };
    let best: Vec<usize> = legal
        .iter()
        .copied()
        .filter(|&k| score(k) == best_score)
        .collect();
    uniform(&best, rng)
}

/// The change of `stat` that action `action` declares: its `effects`, minus
/// the `price` of the item it acquires; `0` when it declares neither.
/// Outcomes and status `action_scaling` depend on the state and are not
/// counted. Computed in `i128`, so it can't overflow.
fn declared_change(scenario: &Scenario, action: usize, stat: StatIndex) -> i128 {
    let Some(action) = scenario.actions().get(action) else {
        return 0;
    };
    let effect = action.effects().get(stat).copied().unwrap_or(0);
    let price = action
        .acquires()
        .and_then(|item| scenario.items().get(item.get()))
        .and_then(|item| item.price().get(stat).copied())
        .unwrap_or(0);
    i128::from(effect) - i128::from(price)
}

/// One of `choices`, uniformly, from the policy PRNG.
fn uniform(choices: &[usize], rng: &mut Rng) -> Result<usize, String> {
    let count = u32::try_from(choices.len())
        .ok()
        .and_then(NonZeroU32::new)
        .ok_or("a running state has no legal action")?;
    let pick = usize::try_from(rng.next_below(count)).map_err(|e| e.to_string())?;
    Ok(choices[pick])
}

/// The legal action whose `rollout.samples` continuations, played on
/// `scratch` from the current state, sum the most reward; ties are broken
/// uniformly. The actions are tried in `legal` order, each sample in turn,
/// so the policy PRNG is drawn in a fixed order.
fn best_rollout(
    engine: &SimulationEngine,
    rollout: Rollout,
    legal: &[usize],
    rng: &mut Rng,
    scratch: &mut SimulationEngine,
) -> Result<usize, String> {
    let mut best = Vec::new();
    let mut best_score = f64::NEG_INFINITY;
    for &action in legal {
        let mut score = 0.0;
        for _ in 0..rollout.samples.get() {
            // The state comes from the engine itself, so it always loads.
            scratch
                .load_state(engine.state().clone())
                .map_err(|e| e.to_string())?;
            score += scratch.step(action).map_err(|e| e.to_string())?.reward();
            for _ in 0..rollout.depth {
                if scratch.state().is_ended() {
                    break;
                }
                let next = uniform(&scratch.legal_actions(), rng)?;
                score += scratch.step(next).map_err(|e| e.to_string())?.reward();
            }
        }
        match score.total_cmp(&best_score) {
            Ordering::Greater => {
                best_score = score;
                best.clear();
                best.push(action);
            }
            Ordering::Equal => best.push(action),
            Ordering::Less => {}
        }
    }
    uniform(&best, rng)
}

/// Evaluates the thresholds of the skill.
///
/// Rollout policies are informational: no check reads them.
fn checks(report: &Report) -> Vec<Check> {
    let random = &report.policies[0];
    let greedy: Vec<&PolicyReport> = report.policies[1..]
        .iter()
        .filter(|p| p.policy.is_judged())
        .collect();
    let win_rate = |p: &PolicyReport| ratio(p.wins, p.episodes());
    let mut checks = Vec::new();
    let mut push = |id: String, name: &str, threshold: String, passed, detail| {
        checks.push(Check {
            id,
            name: name.to_owned(),
            threshold,
            outcome: Outcome::judged(passed),
            detail,
        });
    };

    let rate = win_rate(random);
    push(
        "random_not_trivial".to_owned(),
        "Random policy does not trivially win",
        format!("win rate < {} %", percent(RANDOM_WIN_LIMIT)),
        rate < RANDOM_WIN_LIMIT,
        format!("random: {} %", percent(rate)),
    );

    let best = report
        .policies
        .iter()
        .filter(|p| p.policy.is_judged())
        .max_by(|a, b| win_rate(a).total_cmp(&win_rate(b)))
        .unwrap_or(random);
    let mut threshold = "some policy has win rate > 0 %".to_owned();
    let mut detail = format!("best: {} {} %", best.name, percent(win_rate(best)));
    let victory = report.witnesses.iter().find(|w| w.is_victory());
    if !report.witnesses.is_empty() {
        threshold.push_str(", or a witness ends in victory");
        let evidence =
            victory.map_or_else(|| "no witness ends in victory".to_owned(), Witness::summary);
        detail = format!("{detail}; {evidence}");
    }
    push(
        "winnable".to_owned(),
        "Game is winnable",
        threshold,
        best.wins > 0 || victory.is_some(),
        detail,
    );

    let dominant: Vec<String> = greedy
        .iter()
        .filter(|p| win_rate(p) > GREEDY_WIN_LIMIT)
        .map(|p| format!("{} {} %", p.name, percent(win_rate(p))))
        .collect();
    push(
        "no_dominant_action".to_owned(),
        "No single dominant action",
        format!("no greedy win rate > {} %", percent(GREEDY_WIN_LIMIT)),
        dominant.is_empty(),
        if dominant.is_empty() {
            "none".to_owned()
        } else {
            dominant.join(", ")
        },
    );

    let median = random.median_length();
    let minimum = to_f64(report.max_steps) * MIN_MEDIAN_SHARE;
    push(
        "not_instant".to_owned(),
        "Episodes aren't instant",
        format!(
            "random median length >= {} % of max_steps ({minimum:.1})",
            percent(MIN_MEDIAN_SHARE)
        ),
        median >= minimum,
        format!("random: {median:.1}"),
    );

    checks.extend(event_checks(report));
    checks.extend(stat_checks(report));
    checks
}

/// One check per event: its trigger rate under the random policy.
fn event_checks(report: &Report) -> Vec<Check> {
    let random = &report.policies[0];
    let mut checks = Vec::new();
    let (low, high) = EVENT_RATE_RANGE;
    for (((id, totals), certain), _) in report
        .event_ids
        .iter()
        .zip(&random.events)
        .zip(&report.event_certain)
        .zip(&report.event_in_deck)
        .filter(|(_, in_deck)| !**in_deck)
    {
        let (outcome, detail) = if let Some(p) = certain {
            (
                Outcome::NotApplicable,
                format!(
                    "{} fires when its conditions hold ({}/{})",
                    if *p == 1 { "always" } else { "never" },
                    totals.fired,
                    totals.eligible
                ),
            )
        } else if totals.eligible == 0 {
            (
                Outcome::Fail,
                "conditions never held under random".to_owned(),
            )
        } else {
            let rate = ratio(totals.fired, totals.eligible);
            (
                Outcome::judged((low..=high).contains(&rate)),
                format!(
                    "random: {} % ({}/{})",
                    percent(rate),
                    totals.fired,
                    totals.eligible
                ),
            )
        };
        checks.push(Check {
            id: format!("event_rate:{id}"),
            name: "Events matter but don't dominate".to_owned(),
            threshold: format!(
                "{}-{} % of steps where its conditions hold",
                percent(low),
                percent(high)
            ),
            outcome,
            detail,
        });
    }

    for ((id, totals), certain) in report
        .deck_ids
        .iter()
        .zip(&random.decks)
        .zip(&report.deck_certain)
    {
        let (outcome, detail) = if let Some(p) = certain {
            (
                Outcome::NotApplicable,
                format!(
                    "deck {} deals when it has a candidate ({}/{})",
                    if *p == 1 { "always" } else { "never" },
                    totals.dealt,
                    totals.candidate
                ),
            )
        } else if totals.candidate == 0 {
            (
                Outcome::Fail,
                "no member was a candidate under random".to_owned(),
            )
        } else {
            let rate = ratio(totals.dealt, totals.candidate);
            (
                Outcome::judged((low..=high).contains(&rate)),
                format!(
                    "random: {} % ({}/{})",
                    percent(rate),
                    totals.dealt,
                    totals.candidate
                ),
            )
        };
        checks.push(Check {
            id: format!("deck_rate:{id}"),
            name: "Events matter but don't dominate".to_owned(),
            threshold: format!(
                "{}-{} % of steps where the deck has a candidate",
                percent(low),
                percent(high)
            ),
            outcome,
            detail,
        });
    }

    checks
}

/// One check per stat: the share of random steps it spends at a bound.
fn stat_checks(report: &Report) -> Vec<Check> {
    let random = &report.policies[0];
    let mut checks = Vec::new();
    let steps = random.steps();
    for ((id, totals), &two_valued) in report
        .stat_ids
        .iter()
        .zip(&random.stats)
        .zip(&report.stat_two_valued)
    {
        let share = ratio(totals.pinned_min + totals.pinned_max, steps);
        let (outcome, detail) = if two_valued {
            (
                Outcome::NotApplicable,
                "two-value stat: always at min or max".to_owned(),
            )
        } else {
            (
                Outcome::judged(share <= PINNED_LIMIT),
                format!(
                    "random: min {} % / max {} %",
                    percent(ratio(totals.pinned_min, steps)),
                    percent(ratio(totals.pinned_max, steps))
                ),
            )
        };
        checks.push(Check {
            id: format!("stat_not_pinned:{id}"),
            name: "Stats aren't pinned".to_owned(),
            threshold: format!(
                "at min or max on <= {} % of random steps",
                percent(PINNED_LIMIT)
            ),
            outcome,
            detail,
        });
    }
    checks
}

impl Report {
    /// The report as a JSON document. Seeds are decimal strings, as in the
    /// golden files, because a `u64` doesn't fit in a JavaScript number.
    /// Counts stay plain numbers: they are far below 2^53 in any run that
    /// finishes.
    ///
    /// Each check has a `result`: `"pass"`, `"fail"`, or `"not_applicable"`
    /// (skipped by construction). The top-level `passed` is `true` when no
    /// check has `"fail"`. `witnesses` (path, seed as a decimal string,
    /// steps, status) is present only when witnesses were given.
    /// `rollout_episodes` is present only when a rollout policy was given.
    /// Each policy given with `--policy` adds `episodes` to its entry, and
    /// `rollout` (`samples`, `depth`) or `target` (`stat`, `direction`).
    #[must_use]
    pub fn to_json(&self) -> Value {
        let policies: Vec<Value> = self
            .policies
            .iter()
            .map(|p| {
                let stats: Vec<Value> = self
                    .stat_ids
                    .iter()
                    .zip(&p.stats)
                    .enumerate()
                    .map(|(i, (id, totals))| {
                        json!({
                            "id": id,
                            "mean_final": p.mean_final(i),
                            "pinned_min_steps": totals.pinned_min,
                            "pinned_max_steps": totals.pinned_max,
                        })
                    })
                    .collect();
                let events: Vec<Value> = self
                    .event_ids
                    .iter()
                    .zip(&p.events)
                    .map(|(id, totals)| {
                        let rate =
                            (totals.eligible > 0).then(|| ratio(totals.fired, totals.eligible));
                        json!({
                            "id": id,
                            "eligible_steps": totals.eligible,
                            "fired": totals.fired,
                            "trigger_rate": rate,
                        })
                    })
                    .collect();
                let action = match p.policy {
                    Policy::Random | Policy::Rollout(_) | Policy::Target(..) => None,
                    Policy::Greedy(k) => Some(k),
                };
                let mut policy = json!({
                    "name": p.name,
                    "greedy_action": action,
                    "wins": p.wins,
                    "losses": p.losses,
                    "truncations": p.truncations,
                    "win_rate": ratio(p.wins, p.episodes()),
                    "loss_rate": ratio(p.losses, p.episodes()),
                    "truncation_rate": ratio(p.truncations, p.episodes()),
                    "steps": p.steps(),
                    "mean_length": p.mean_length(),
                    "median_length": p.median_length(),
                    "stats": stats,
                    "events": events,
                });
                self.extend_json(&mut policy, p);
                policy
            })
            .collect();
        let checks: Vec<Value> = self
            .checks
            .iter()
            .map(|c| {
                json!({
                    "id": c.id,
                    "name": c.name,
                    "threshold": c.threshold,
                    "result": c.outcome.json(),
                    "detail": c.detail,
                })
            })
            .collect();
        let mut report = json!({
            "scenario": self.scenario,
            "max_steps": self.max_steps,
            "episodes": self.episodes,
            "seed": self.seed.to_string(),
            "policy_stream": POLICY_STREAM,
            "policies": policies,
            "checks": checks,
            "passed": self.checks.iter().all(|c| c.outcome != Outcome::Fail),
        });
        if let Some(n) = self.rollout_episodes {
            report["rollout_episodes"] = n.into();
        }
        if !self.witnesses.is_empty() {
            let witnesses: Vec<Value> = self
                .witnesses
                .iter()
                .map(|w| {
                    json!({
                        "path": w.path,
                        "seed": w.seed.to_string(),
                        "steps": w.steps,
                        "status": status_name(w.status),
                    })
                })
                .collect();
            report["witnesses"] = Value::Array(witnesses);
        }
        report
    }

    /// Adds the optional entries of `p` to its JSON entry: `episodes` for a
    /// policy given with `--policy`, with `rollout` for a rollout policy or
    /// `target` for a stat-targeting one; the feed and status metrics,
    /// `cards` and the `constrained_*` keys only when the scenario declares
    /// a feed, `statuses` only when it declares statuses.
    fn extend_json(&self, policy: &mut Value, p: &PolicyReport) {
        // `to_json` always builds `policy` with `json!({...})`, an object.
        let Some(entry) = policy.as_object_mut() else {
            return;
        };
        if p.policy.is_extra() {
            entry.insert("episodes".to_owned(), p.episodes().into());
        }
        match p.policy {
            Policy::Rollout(r) => {
                entry.insert(
                    "rollout".to_owned(),
                    json!({ "samples": r.samples.get(), "depth": r.depth }),
                );
            }
            Policy::Target(stat, direction) => {
                entry.insert(
                    "target".to_owned(),
                    json!({
                        "stat": self.stat_ids.get(stat.get()),
                        "direction": direction.name(),
                    }),
                );
            }
            Policy::Random | Policy::Greedy(_) => {}
        }
        let steps = p.steps();
        if !self.card_ids.is_empty() {
            let cards: Vec<Value> = self
                .card_ids
                .iter()
                .zip(&p.dealt)
                .map(|(id, &dealt)| {
                    json!({
                        "id": id,
                        "dealt_steps": dealt,
                        "deal_rate": ratio(dealt, steps),
                    })
                })
                .collect();
            entry.insert("cards".to_owned(), cards.into());
            entry.insert("constrained_steps".to_owned(), p.constrained.into());
            entry.insert(
                "constrained_rate".to_owned(),
                ratio(p.constrained, steps).into(),
            );
        }
        if !self.status_ids.is_empty() {
            let statuses: Vec<Value> = self
                .status_ids
                .iter()
                .zip(&p.active)
                .map(|(id, &active)| {
                    json!({
                        "id": id,
                        "active_steps": active,
                        "uptime": ratio(active, steps),
                    })
                })
                .collect();
            entry.insert("statuses".to_owned(), statuses.into());
        }
        if !self.outcome_sources.is_empty() {
            let outcomes: Vec<Value> = self
                .outcome_sources
                .iter()
                .zip(&p.outcomes)
                .map(|(source, totals)| {
                    let n = totals.occurrences();
                    let rates: Option<Vec<f64>> =
                        (n > 0).then(|| totals.chosen.iter().map(|&c| ratio(c, n)).collect());
                    json!({
                        "source": source.kind.name(),
                        "id": source.id,
                        "occurrences": n,
                        "chosen": totals.chosen,
                        "none": totals.none,
                        "rates": rates,
                        "none_rate": (n > 0).then(|| ratio(totals.none, n)),
                    })
                })
                .collect();
            entry.insert("outcomes".to_owned(), outcomes.into());
        }
        if !self.deck_ids.is_empty() {
            let decks: Vec<Value> = self
                .deck_ids
                .iter()
                .zip(&p.decks)
                .map(|(id, totals)| {
                    json!({
                        "id": id,
                        "candidate_steps": totals.candidate,
                        "dealt_steps": totals.dealt,
                        "deal_rate": (totals.candidate > 0)
                            .then(|| ratio(totals.dealt, totals.candidate)),
                    })
                })
                .collect();
            entry.insert("decks".to_owned(), decks.into());
        }
    }

    /// The report as Markdown, following the skill's report template.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        // Writing to a `String` cannot fail.
        let _ = self.write_markdown(&mut out);
        out
    }

    /// Writes the title and the run summary list.
    fn write_header(&self, out: &mut String) -> std::fmt::Result {
        // `episodes` is at least 1 (see `run`).
        let last = self.seed.wrapping_add(self.episodes - 1);
        writeln!(out, "### Balance report — `{}`", self.scenario)?;
        let wrap = if last < self.seed {
            ", wrapping at 2^64"
        } else {
            ""
        };
        writeln!(
            out,
            "- Episodes per policy: {} (seeds {}..{last}{wrap})",
            self.episodes, self.seed
        )?;
        writeln!(
            out,
            "- Policy randomness: PRNG stream {POLICY_STREAM}, separate from the engine's"
        )?;
        if let Some(n) = self.rollout_episodes {
            // `n` is at least 1 (see `Rollouts`).
            let last = self.seed.wrapping_add(n - 1);
            let wrap = if last < self.seed {
                ", wrapping at 2^64"
            } else {
                ""
            };
            writeln!(
                out,
                "- Rollout policies: {n} episodes each (seeds {}..{last}{wrap}), informational: \
                 no check judges them, and their lookahead sees the engine's future draws, \
                 so their rates are optimistic",
                self.seed
            )?;
        }
        let targets: Vec<&str> = self
            .policies
            .iter()
            .filter(|p| matches!(p.policy, Policy::Target(..)))
            .map(|p| p.name.as_str())
            .collect();
        if !targets.is_empty() {
            writeln!(
                out,
                "- Stat-targeting policies: {}, informational: no check judges them, and \
                 they count only declared `effects` and item prices, not outcomes or \
                 `action_scaling`",
                targets.join(", ")
            )?;
        }
        Ok(())
    }

    fn write_markdown(&self, out: &mut String) -> std::fmt::Result {
        self.write_header(out)?;
        writeln!(out)?;
        writeln!(
            out,
            "| Policy | Win % | Loss % | Trunc % | Mean len | Median len |"
        )?;
        writeln!(
            out,
            "|--------|-------|--------|---------|----------|------------|"
        )?;
        for p in &self.policies {
            let n = p.episodes();
            writeln!(
                out,
                "| {} | {} | {} | {} | {:.1} | {:.1} |",
                p.name,
                percent(ratio(p.wins, n)),
                percent(ratio(p.losses, n)),
                percent(ratio(p.truncations, n)),
                p.mean_length(),
                p.median_length()
            )?;
        }

        writeln!(out, "\nMean final stats:\n")?;
        self.write_table(out, &self.stat_ids, |p, i| {
            format!("{:.1}", p.mean_final(i))
        })?;

        if !self.event_ids.is_empty() {
            writeln!(
                out,
                "\nEvent trigger rates (fired / steps where the conditions held):\n"
            )?;
            self.write_table(out, &self.event_ids, |p, i| {
                let t = &p.events[i];
                let rate = if t.eligible == 0 {
                    "n/a".to_owned()
                } else {
                    format!("{} %", percent(ratio(t.fired, t.eligible)))
                };
                format!("{rate} ({}/{})", t.fired, t.eligible)
            })?;
        }

        self.write_feed_markdown(out)?;
        self.write_outcome_deck_markdown(out)?;

        writeln!(out, "\nSteps with the stat at min / max (%):\n")?;
        self.write_table(out, &self.stat_ids, |p, i| {
            let steps = p.steps();
            format!(
                "{} / {}",
                percent(ratio(p.stats[i].pinned_min, steps)),
                percent(ratio(p.stats[i].pinned_max, steps))
            )
        })?;

        if !self.witnesses.is_empty() {
            writeln!(out, "\nWitnesses:\n")?;
            writeln!(out, "| Witness | Seed | Steps | Status |")?;
            writeln!(out, "|---------|------|-------|--------|")?;
            for w in &self.witnesses {
                writeln!(
                    out,
                    "| {} | {} | {} | {} |",
                    w.path,
                    w.seed,
                    w.steps,
                    status_name(w.status)
                )?;
            }
        }

        writeln!(out, "\nChecks:\n")?;
        writeln!(out, "| Check | Threshold | Result | Detail |")?;
        writeln!(out, "|-------|-----------|--------|--------|")?;
        for c in &self.checks {
            let name = match c.id.split_once(':') {
                Some((_, subject)) => format!("{} (`{subject}`)", c.name),
                None => c.name.clone(),
            };
            writeln!(
                out,
                "| {name} | {} | {} | {} |",
                c.threshold,
                c.outcome.markdown(),
                c.detail
            )?;
        }
        Ok(())
    }

    /// Writes the card deal rate, status uptime, and constrained turn
    /// tables; each only when the scenario declares cards or statuses.
    fn write_feed_markdown(&self, out: &mut String) -> std::fmt::Result {
        if !self.card_ids.is_empty() {
            writeln!(
                out,
                "\nCard deal rates (steps with the card in the feed, %):\n"
            )?;
            self.write_table(out, &self.card_ids, |p, i| {
                percent(ratio(p.dealt[i], p.steps()))
            })?;
        }

        if !self.status_ids.is_empty() {
            writeln!(
                out,
                "\nStatus uptime (steps with the status active, %; hidden statuses included):\n"
            )?;
            self.write_table(out, &self.status_ids, |p, i| {
                percent(ratio(p.active[i], p.steps()))
            })?;
        }

        if !self.card_ids.is_empty() {
            writeln!(
                out,
                "\nConstrained turns (steps where only free reactions are legal):\n"
            )?;
            writeln!(out, "| Policy | Constrained % |")?;
            writeln!(out, "|--------|---------------|")?;
            for p in &self.policies {
                writeln!(
                    out,
                    "| {} | {} ({}/{}) |",
                    p.name,
                    percent(ratio(p.constrained, p.steps())),
                    p.constrained,
                    p.steps()
                )?;
            }
        }
        Ok(())
    }

    /// Writes the outcome rate and deck deal rate tables; each only when the
    /// scenario declares outcomes or decks.
    fn write_outcome_deck_markdown(&self, out: &mut String) -> std::fmt::Result {
        if !self.outcome_sources.is_empty() {
            writeln!(
                out,
                "\nOutcome rates (share of times each outcome was chosen; `none` when every weight was 0):\n"
            )?;
            writeln!(out, "| Policy | Source | Rates |")?;
            writeln!(out, "|--------|--------|-------|")?;
            for p in &self.policies {
                for (source, totals) in self.outcome_sources.iter().zip(&p.outcomes) {
                    let n = totals.occurrences();
                    let rates = if n == 0 {
                        "n/a".to_owned()
                    } else {
                        totals
                            .chosen
                            .iter()
                            .enumerate()
                            .map(|(i, &c)| format!("#{i} {} %", percent(ratio(c, n))))
                            .chain(std::iter::once(format!(
                                "none {} %",
                                percent(ratio(totals.none, n))
                            )))
                            .collect::<Vec<_>>()
                            .join(" · ")
                    };
                    writeln!(
                        out,
                        "| {} | {} `{}` | {rates} (n={n}) |",
                        p.name,
                        source.kind.name(),
                        source.id
                    )?;
                }
            }
        }

        if !self.deck_ids.is_empty() {
            writeln!(
                out,
                "\nDeck deal rates (steps where a member fired / steps with at least one candidate):\n"
            )?;
            self.write_table(out, &self.deck_ids, |p, i| {
                let t = &p.decks[i];
                let rate = if t.candidate == 0 {
                    "n/a".to_owned()
                } else {
                    format!("{} %", percent(ratio(t.dealt, t.candidate)))
                };
                format!("{rate} ({}/{})", t.dealt, t.candidate)
            })?;
        }
        Ok(())
    }

    /// Writes a table with one row per policy and one column per id.
    fn write_table(
        &self,
        out: &mut String,
        ids: &[String],
        cell: impl Fn(&PolicyReport, usize) -> String,
    ) -> std::fmt::Result {
        write!(out, "| Policy |")?;
        for id in ids {
            write!(out, " {id} |")?;
        }
        write!(out, "\n|--------|")?;
        for id in ids {
            write!(out, "{}|", "-".repeat(id.len() + 2))?;
        }
        writeln!(out)?;
        for p in &self.policies {
            write!(out, "| {} |", p.name)?;
            for i in 0..ids.len() {
                write!(out, " {} |", cell(p, i))?;
            }
            writeln!(out)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Check, DeckTotals, Direction, EventTotals, Outcome, OutcomeDeckCounter, OutcomeSource,
        OutcomeTotals, Policy, PolicyReport, PolicySpec, Report, Rollout, SourceKind, StatTotals,
        Target, checks, record_outcome,
    };

    /// A policy with the given outcomes; every episode lasts `length` steps.
    fn policy(name: &str, wins: u64, losses: u64, length: u64) -> PolicyReport {
        PolicyReport {
            name: name.to_owned(),
            policy: if name == "random" {
                Policy::Random
            } else {
                Policy::Greedy(0)
            },
            wins,
            losses,
            truncations: 0,
            lengths: vec![length; usize::try_from(wins + losses).expect("small")],
            stats: vec![StatTotals::default()],
            events: vec![EventTotals::default()],
            dealt: Vec::new(),
            active: Vec::new(),
            constrained: 0,
            outcomes: Vec::new(),
            decks: Vec::new(),
        }
    }

    /// A report on a 10-step scenario with one stat `s` and one event `e`.
    fn report(random: PolicyReport, greedy: PolicyReport) -> Report {
        Report {
            scenario: "fixture".to_owned(),
            max_steps: 10,
            stat_ids: vec!["s".to_owned()],
            event_ids: vec!["e".to_owned()],
            card_ids: Vec::new(),
            status_ids: Vec::new(),
            stat_two_valued: vec![false],
            event_certain: vec![None],
            event_in_deck: vec![false],
            outcome_sources: Vec::new(),
            deck_ids: Vec::new(),
            deck_certain: Vec::new(),
            episodes: random.episodes(),
            rollout_episodes: None,
            seed: 0,
            policies: vec![random, greedy],
            witnesses: Vec::new(),
            checks: Vec::new(),
        }
    }

    fn outcome(report: &Report, id: &str) -> Outcome {
        checks(report)
            .into_iter()
            .find(|c: &Check| c.id == id)
            .unwrap_or_else(|| panic!("no check {id}"))
            .outcome
    }

    /// Whether an applicable check passed; panics on a not-applicable one,
    /// so these tests can't pass by skipping the check.
    fn passed(report: &Report, id: &str) -> bool {
        match outcome(report, id) {
            Outcome::Pass => true,
            Outcome::Fail => false,
            Outcome::NotApplicable => panic!("{id} is not applicable"),
        }
    }

    /// `p` as the rollout policy `rollout:1x1`.
    fn as_rollout(mut p: PolicyReport) -> PolicyReport {
        let rollout: Rollout = "rollout:1x1".parse().expect("a valid spec");
        p.name = rollout.name();
        p.policy = Policy::Rollout(rollout);
        p
    }

    #[test]
    fn no_check_judges_a_rollout_policy() {
        let mut r = report(policy("random", 0, 10, 5), policy("greedy:a", 0, 10, 5));
        r.policies.push(as_rollout(policy("rollout", 10, 0, 5)));
        assert!(!passed(&r, "winnable"), "a rollout win is no evidence");
        assert!(passed(&r, "no_dominant_action"), "nor a dominant action");
        r.policies[1].wins = 1;
        r.policies[1].losses = 9;
        r.checks = checks(&r);
        let json = r.to_json();
        assert_eq!(check_detail(&json, "winnable"), "best: greedy:a 10.0 %");
    }

    #[test]
    fn no_check_judges_a_target_policy() {
        let scenario = tabboz_core::Scenario::from_json_str(include_str!(
            "../tests/fixtures/balance_target.json"
        ))
        .expect("the fixture loads");
        // `progress` is the fixture's first stat, so its index is `0`, the
        // index of the report's only stat `s`.
        let stat = scenario.stat_index("progress").expect("a declared stat");
        assert_eq!(stat.get(), 0);
        let mut r = report(policy("random", 0, 10, 5), policy("greedy:a", 0, 10, 5));
        let mut target = policy("max:s", 10, 0, 5);
        target.policy = Policy::Target(stat, Direction::Max);
        r.policies.push(target);
        assert!(!passed(&r, "winnable"), "a target win is no evidence");
        assert!(passed(&r, "no_dominant_action"), "nor a dominant action");
        assert_eq!(
            r.to_json()["policies"][2]["target"],
            serde_json::json!({ "stat": "s", "direction": "max" })
        );
    }

    #[test]
    fn policy_specs_parse_rollouts_and_targets() {
        assert_eq!(
            "max:gold".parse::<PolicySpec>(),
            Ok(PolicySpec::Target(Target {
                direction: Direction::Max,
                stat: "gold".to_owned(),
            }))
        );
        assert_eq!(
            "min:a:b".parse::<PolicySpec>(),
            Ok(PolicySpec::Target(Target {
                direction: Direction::Min,
                stat: "a:b".to_owned(),
            })),
            "the stat is resolved, and rejected, against the scenario"
        );
        assert_eq!(
            "rollout:2x3".parse::<PolicySpec>(),
            "rollout:2x3".parse::<Rollout>().map(PolicySpec::Rollout)
        );
        for spec in [
            "",
            "max",
            "max:",
            "min:",
            "Max:gold",
            "rollout:0x1",
            "greedy:a",
        ] {
            let error = spec.parse::<PolicySpec>().expect_err(spec);
            assert!(error.contains(&format!("\"{spec}\"")), "{error}");
        }
    }

    fn check_detail<'a>(json: &'a serde_json::Value, id: &str) -> &'a str {
        json["checks"]
            .as_array()
            .expect("an array")
            .iter()
            .find(|c| c["id"] == id)
            .and_then(|c| c["detail"].as_str())
            .unwrap_or_else(|| panic!("no check {id}"))
    }

    #[test]
    fn rollout_specs_parse_strictly() {
        let rollout: Rollout = "rollout:12x0".parse().expect("a valid spec");
        assert_eq!(rollout.samples.get(), 12);
        assert_eq!(rollout.depth, 0);
        assert_eq!(rollout.name(), "rollout:12x0");
        assert_eq!(
            "rollout:04x007".parse::<Rollout>().map(Rollout::name),
            Ok("rollout:4x7".to_owned())
        );
        for spec in [
            "",
            "random",
            "greedy:a",
            "rollout",
            "rollout:",
            "rollout:4",
            "rollout:x4",
            "rollout:4x",
            "rollout:0x4",
            "rollout:+4x4",
            "rollout:4x-1",
            "rollout:4x4x4",
            "rollout:4X4",
            "rollout: 4x4",
            "rollout:4294967296x1",
        ] {
            let error = spec.parse::<Rollout>().expect_err(spec);
            assert!(error.contains(&format!("\"{spec}\"")), "{error}");
        }
    }

    #[test]
    fn random_win_rate_must_stay_below_half() {
        let at_limit = report(policy("random", 1, 1, 5), policy("greedy:a", 0, 2, 5));
        assert!(!passed(&at_limit, "random_not_trivial"));
        let below = report(policy("random", 4, 5, 5), policy("greedy:a", 0, 9, 5));
        assert!(passed(&below, "random_not_trivial"));
    }

    #[test]
    fn winnable_needs_one_win_somewhere() {
        let none = report(policy("random", 0, 2, 5), policy("greedy:a", 0, 2, 5));
        assert!(!passed(&none, "winnable"));
        let greedy_only = report(policy("random", 0, 2, 5), policy("greedy:a", 1, 1, 5));
        assert!(passed(&greedy_only, "winnable"));
    }

    #[test]
    fn greedy_win_rate_may_reach_but_not_exceed_ninety_percent() {
        let at_limit = report(policy("random", 0, 10, 5), policy("greedy:a", 9, 1, 5));
        assert!(passed(&at_limit, "no_dominant_action"));
        let above = report(policy("random", 0, 10, 5), policy("greedy:a", 10, 0, 5));
        assert!(!passed(&above, "no_dominant_action"));
    }

    #[test]
    fn random_median_must_reach_a_tenth_of_max_steps() {
        let at_limit = report(policy("random", 0, 2, 1), policy("greedy:a", 0, 2, 1));
        assert!(passed(&at_limit, "not_instant"));
        let mut below = at_limit.clone();
        below.policies[0].lengths = vec![0, 1];
        assert!(!passed(&below, "not_instant"), "median 0.5 < 1.0");
    }

    #[test]
    fn event_rate_range_is_inclusive_and_needs_eligible_steps() {
        let mut r = report(policy("random", 0, 2, 5), policy("greedy:a", 0, 2, 5));
        let cases = [
            (0, 0, false),
            (0, 100, false),
            (1, 100, true),
            (2, 5, true),
            (41, 100, false),
        ];
        for (fired, eligible, expected) in cases {
            r.policies[0].events[0] = EventTotals { eligible, fired };
            assert_eq!(passed(&r, "event_rate:e"), expected, "{fired}/{eligible}");
        }
    }

    #[test]
    fn stat_may_be_pinned_on_at_most_eighty_percent_of_steps() {
        // 2 episodes of 5 steps: 10 random steps.
        let mut r = report(policy("random", 0, 2, 5), policy("greedy:a", 0, 2, 5));
        r.policies[0].stats[0] = StatTotals {
            final_sum: 0,
            pinned_min: 5,
            pinned_max: 3,
        };
        assert!(passed(&r, "stat_not_pinned:s"), "8 of 10 steps");
        r.policies[0].stats[0].pinned_max = 4;
        assert!(!passed(&r, "stat_not_pinned:s"), "9 of 10 steps");
    }

    #[test]
    fn event_rate_does_not_apply_to_probability_zero_or_one() {
        let mut r = report(policy("random", 0, 2, 5), policy("greedy:a", 0, 2, 5));
        // A 100 % rate (probability 1) and 0/0 (never eligible) would fail.
        for (certain, fired, eligible) in [(1, 10, 10), (1, 0, 0), (0, 0, 10)] {
            r.event_certain[0] = Some(certain);
            r.policies[0].events[0] = EventTotals { eligible, fired };
            assert_eq!(
                outcome(&r, "event_rate:e"),
                Outcome::NotApplicable,
                "probability {certain}, {fired}/{eligible}"
            );
        }
    }

    #[test]
    fn stat_not_pinned_does_not_apply_to_two_value_stats() {
        let mut r = report(policy("random", 0, 2, 5), policy("greedy:a", 0, 2, 5));
        r.stat_two_valued[0] = true;
        r.policies[0].stats[0] = StatTotals {
            final_sum: 0,
            pinned_min: 6,
            pinned_max: 4,
        };
        assert_eq!(outcome(&r, "stat_not_pinned:s"), Outcome::NotApplicable);
    }

    #[test]
    fn feed_and_status_metrics_are_rates_over_steps_and_only_when_declared() {
        // 2 episodes of 5 steps: 10 steps per policy.
        let mut r = report(policy("random", 0, 2, 5), policy("greedy:a", 0, 2, 5));
        let json = r.to_json();
        for key in ["cards", "statuses", "constrained_steps", "constrained_rate"] {
            assert!(json["policies"][0].get(key).is_none(), "{key}: {json}");
        }
        assert!(!r.to_markdown().contains("Constrained"));

        r.card_ids = vec!["c".to_owned(), "d".to_owned()];
        r.status_ids = vec!["s".to_owned()];
        for p in &mut r.policies {
            p.dealt = vec![10, 0];
            p.active = vec![3];
            p.constrained = 4;
        }
        let json = r.to_json();
        let random = &json["policies"][0];
        assert_eq!(random["cards"][0]["id"], "c");
        assert_eq!(random["cards"][0]["dealt_steps"], 10);
        assert_eq!(random["cards"][0]["deal_rate"], 1.0);
        assert_eq!(random["cards"][1]["deal_rate"], 0.0);
        assert_eq!(random["statuses"][0]["active_steps"], 3);
        assert_eq!(random["statuses"][0]["uptime"], 0.3);
        assert_eq!(random["constrained_steps"], 4);
        assert_eq!(random["constrained_rate"], 0.4);
        let text = r.to_markdown();
        assert!(text.contains("| random | 100.0 | 0.0 |\n"), "{text}");
        assert!(text.contains("| random | 30.0 |\n"), "{text}");
        assert!(text.contains("| greedy:a | 40.0 (4/10) |\n"), "{text}");

        // Statuses without a feed: no card or constrained metrics.
        r.card_ids.clear();
        let json = r.to_json();
        assert!(json["policies"][0].get("cards").is_none());
        assert!(json["policies"][0].get("constrained_steps").is_none());
        assert!(json["policies"][0].get("statuses").is_some());
    }

    #[test]
    fn report_passes_when_only_not_applicable_checks_would_fail() {
        // 10 random steps, median 5 of 10: the four global checks pass.
        let mut r = report(policy("random", 4, 6, 5), policy("greedy:a", 1, 9, 5));
        r.event_certain[0] = Some(1);
        r.policies[0].events[0] = EventTotals {
            eligible: 50,
            fired: 50,
        };
        r.stat_two_valued[0] = true;
        r.policies[0].stats[0].pinned_min = 50;
        r.checks = checks(&r);
        assert_eq!(r.to_json()["passed"], true, "{}", r.to_json());
        let text = r.to_markdown();
        assert!(text.contains("| N/A |"), "{text}");

        r.event_certain[0] = None;
        r.checks = checks(&r);
        assert_eq!(r.to_json()["passed"], false, "a 100 % rate fails again");
    }

    /// `r` with one deck `d` whose only member is the event `e`.
    fn with_deck(mut r: Report) -> Report {
        r.event_in_deck = vec![true];
        r.event_certain = vec![None];
        r.deck_ids = vec!["d".to_owned()];
        r.deck_certain = vec![None];
        for p in &mut r.policies {
            p.decks = vec![DeckTotals::default()];
        }
        r
    }

    #[test]
    fn deck_rate_range_is_inclusive_and_needs_candidate_steps() {
        let mut r = with_deck(report(
            policy("random", 0, 2, 5),
            policy("greedy:a", 0, 2, 5),
        ));
        let cases = [
            (0, 0, false),
            (0, 100, false),
            (1, 100, true),
            (40, 100, true),
            (41, 100, false),
        ];
        for (dealt, candidate, expected) in cases {
            r.policies[0].decks[0] = DeckTotals { candidate, dealt };
            assert_eq!(passed(&r, "deck_rate:d"), expected, "{dealt}/{candidate}");
        }
    }

    #[test]
    fn deck_rate_does_not_apply_to_probability_zero_or_one() {
        let mut r = with_deck(report(
            policy("random", 0, 2, 5),
            policy("greedy:a", 0, 2, 5),
        ));
        for (certain, dealt, candidate) in [(1, 10, 10), (1, 0, 0), (0, 0, 10), (0, 0, 0)] {
            r.deck_certain[0] = Some(certain);
            r.policies[0].decks[0] = DeckTotals { candidate, dealt };
            assert_eq!(
                outcome(&r, "deck_rate:d"),
                Outcome::NotApplicable,
                "probability {certain}, {dealt}/{candidate}"
            );
        }
    }

    #[test]
    fn deck_members_have_no_event_rate_check() {
        let mut r = with_deck(report(
            policy("random", 0, 2, 5),
            policy("greedy:a", 0, 2, 5),
        ));
        // A 100 % member rate would fail the independent-event range.
        r.policies[0].events[0] = EventTotals {
            eligible: 10,
            fired: 10,
        };
        r.policies[0].decks[0] = DeckTotals {
            candidate: 10,
            dealt: 2,
        };
        let ids: Vec<String> = checks(&r).into_iter().map(|c| c.id).collect();
        assert!(
            !ids.iter().any(|id| id.starts_with("event_rate:")),
            "{ids:?}"
        );
        assert!(passed(&r, "deck_rate:d"));
        // The member's rate is still reported.
        r.checks = checks(&r);
        assert_eq!(r.to_json()["policies"][0]["events"][0]["trigger_rate"], 1.0);
    }

    /// Two actions (`plain`, then `flip` with two outcomes), the event
    /// `side` with two outcomes, and the deck `d` (probability 1) whose
    /// member `m` needs `x >= 1`; `flip` sets `x` to 1.
    const COUNTER_FIXTURE: &str = r#"{
        "schema_version": "4", "id": "counter", "name": "Counter", "locale": "en",
        "max_steps": 5,
        "stats": [{ "id": "x", "label": "X", "min": 0, "max": 1, "initial": 0 }],
        "actions": [
            { "id": "plain", "label": "Plain" },
            { "id": "flip", "label": "Flip", "effects": { "x": 1 }, "outcomes": [
                { "weight": 1, "effects": { "x": 0 } },
                { "weight": 1, "effects": { "x": 0 } } ] }
        ],
        "decks": [{ "id": "d", "probability": 1 }],
        "events": [
            { "id": "side", "label": "Side", "probability": 1, "effects": { "x": 0 },
              "outcomes": [ { "weight": 1, "effects": { "x": 0 } },
                            { "weight": 1, "effects": { "x": 0 } } ] },
            { "id": "m", "label": "M", "deck": "d", "weight": 1, "effects": { "x": 0 },
              "conditions": [{ "stat": "x", "op": ">=", "value": 1 }] }
        ],
        "reward": { "stat_weights": { "x": 1 } }
    }"#;

    #[test]
    fn outcome_deck_counter_counts_outcomes_candidates_and_deals_of_a_step() {
        let scenario = tabboz_core::Scenario::from_json_str(COUNTER_FIXTURE).expect("valid");
        assert_eq!(
            super::outcome_sources(&scenario),
            [
                OutcomeSource {
                    kind: SourceKind::Action,
                    id: "flip".to_owned()
                },
                OutcomeSource {
                    kind: SourceKind::Event,
                    id: "side".to_owned()
                },
            ]
        );
        let mut counter = OutcomeDeckCounter::new(&scenario);
        assert_eq!(counter.action_slots, [None, Some(0)]);
        assert_eq!(counter.event_slots, [Some(1), None]);
        let mut p = policy("random", 0, 0, 0);
        p.outcomes = OutcomeDeckCounter::empty_totals(&scenario);
        p.decks = vec![DeckTotals::default()];
        let mut engine = tabboz_core::SimulationEngine::new(scenario.clone());
        engine.reset(0);
        // `plain` at x = 0: `m` is no candidate; `side` fires.
        let result = engine.step(0).expect("legal");
        counter.count(&mut p, &scenario, 0, &result);
        assert_eq!(p.decks[0], DeckTotals::default());
        // `flip` sets x to 1 before the events: `m` is a candidate and fires.
        let result = engine.step(1).expect("legal");
        counter.count(&mut p, &scenario, 1, &result);
        assert_eq!(
            p.decks[0],
            DeckTotals {
                candidate: 1,
                dealt: 1
            }
        );
        assert_eq!(p.outcomes[0].occurrences(), 1, "flip taken once");
        assert_eq!(p.outcomes[0].none, 0);
        assert_eq!(p.outcomes[1].occurrences(), 2, "side fired twice");
    }

    #[test]
    fn outcome_totals_count_chosen_and_none() {
        let mut t = OutcomeTotals {
            chosen: vec![0, 0],
            none: 0,
        };
        for chosen in [Some(0), Some(1), Some(1), None] {
            record_outcome(&mut t, chosen);
        }
        assert_eq!(t.chosen, [1, 2]);
        assert_eq!(t.none, 1);
        assert_eq!(t.occurrences(), 4);
    }

    #[test]
    fn outcome_and_deck_metrics_are_rates_and_only_when_declared() {
        let mut r = report(policy("random", 0, 2, 5), policy("greedy:a", 0, 2, 5));
        let json = r.to_json();
        for key in ["outcomes", "decks"] {
            assert!(json["policies"][0].get(key).is_none(), "{key}: {json}");
        }
        let text = r.to_markdown();
        assert!(!text.contains("Outcome rates") && !text.contains("Deck deal rates"));

        r = with_deck(r);
        r.outcome_sources = vec![OutcomeSource {
            kind: SourceKind::Action,
            id: "a".to_owned(),
        }];
        for p in &mut r.policies {
            p.outcomes = vec![OutcomeTotals {
                chosen: vec![3, 0],
                none: 1,
            }];
            p.decks = vec![DeckTotals {
                candidate: 8,
                dealt: 2,
            }];
        }
        let json = r.to_json();
        let random = &json["policies"][0];
        let entry = &random["outcomes"][0];
        assert_eq!(entry["source"], "action");
        assert_eq!(entry["id"], "a");
        assert_eq!(entry["occurrences"], 4);
        assert_eq!(entry["chosen"], serde_json::json!([3, 0]));
        assert_eq!(entry["none"], 1);
        assert_eq!(entry["rates"], serde_json::json!([0.75, 0.0]));
        assert_eq!(entry["none_rate"], 0.25);
        assert_eq!(random["decks"][0]["id"], "d");
        assert_eq!(random["decks"][0]["candidate_steps"], 8);
        assert_eq!(random["decks"][0]["dealt_steps"], 2);
        assert_eq!(random["decks"][0]["deal_rate"], 0.25);
        let text = r.to_markdown();
        assert!(
            text.contains("| random | action `a` | #0 75.0 % · #1 0.0 % · none 25.0 % (n=4) |\n"),
            "{text}"
        );
        assert!(text.contains("| random | 25.0 % (2/8) |\n"), "{text}");
    }
}
