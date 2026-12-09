//! `tabboz play` and `tabboz replay`: the text-mode game.
//!
//! This module only presents the engine: it renders the state and the step
//! results returned by `tabboz-core` and turns typed choices into action
//! indices. Every rule (legality, effects, events, termination) is applied
//! by the engine. Player-facing strings (labels, descriptions, event texts)
//! come from the scenario, in its locale; the rest of the output is English.
//!
//! Hidden stats and items (`observable: false`) are not shown while the game
//! runs; the end screen reveals the hidden stats. An action blocked only by
//! requirements on hidden stats or items is left out of the turn's menu;
//! every action keeps its number (`1` for the first in the scenario), so the
//! menu may skip numbers. Hidden statuses are never shown, nor named when a
//! step applies, clears, or expires them.
//!
//! Unlisted stats (`Stat::listed`, presentation only) are observable but
//! left out of the stat bars of each turn and of the per-step `Changes:`
//! block, in `play` and `replay`; the end screen lists them with the others.
//! A blocker still names an unlisted stat, so an action it blocks stays in
//! the menu. A requirement on a stat shows the scenario's name for its value
//! (`needs Rank >= Veteran`) when there is one.
//!
//! Each turn of `play` also lists the active observable statuses with their
//! remaining steps (`GameState::statuses`) and the cards dealt to the feed
//! (`GameState::feed`) with their text; only the reactions to dealt cards
//! are listed among the actions. `play` and
//! `replay` print the statuses applied, cleared, and expired by each step,
//! and the screen after the last step shows the active statuses (and, when
//! a replay stops before the end, the feed). Each block prints nothing when
//! there is nothing to show, so a scenario without statuses or a feed
//! shows none of them.
//!
//! Headline statuses (`ScenarioStatus::headline`, presentation only), such as
//! a rank, are shown apart: the active ones on a `Where you stand:` line
//! above `Statuses:` (a permanent one without `(permanent)`), and a step that
//! applies one that was not active before prints it as `Milestone reached:`
//! instead of under `Statuses applied`. A refresh of an active headline
//! status is listed under `Statuses applied` like any other. A scenario
//! without headline statuses prints neither line.
//!
//! Each step also prints the text of the chosen action outcome
//! (`StepResult::action_outcome`) and, under each fired event, the text of
//! its outcome (`StepResult::event_outcomes`), both read by index from the
//! scenario; nothing is printed when the index is absent or the outcome has
//! no text. Observable items gained or lost are shown as
//! the net difference between the states before and after the step.
//!
//! A record (`--record`) is a [`GameRecord`] from `tabboz-core`, written as
//! JSON (`docs/game-record.md`). Golden trajectories (`tests/golden/`) store
//! a scenario path and action indices instead; a record's ids map to
//! indices through the scenario's `actions` order.

use std::io::{self, BufRead, Write};

use serde_json::Value;
use tabboz_core::{
    Blocker, GameRecord, GameState, InvalidActionError, Op, Scenario, ScenarioStatus,
    SimulationEngine, Stat, Status, StatusId, StepResult, Subject, WeightedOutcome,
};

/// Number of characters in a stat bar.
const BAR_WIDTH: i128 = 20;

/// How an interactive game stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// The episode ended (victory, failure, or truncation).
    Ended,
    /// The player quit.
    Quit,
    /// The input closed before the episode ended.
    InputClosed,
}

/// What the player typed at the prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    /// A legal action.
    Action(usize),
    /// `q` or `quit`.
    Quit,
    /// End of input.
    Closed,
}

/// Output style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    /// Grey out unavailable actions with ANSI escape codes.
    pub color: bool,
}

/// An interactive game: the engine and the indices of the actions taken.
#[derive(Debug, Clone)]
pub struct Game {
    engine: SimulationEngine,
    seed: u64,
    taken: Vec<usize>,
}

impl Game {
    /// Starts an episode of `scenario` with `seed`.
    pub fn new(scenario: Scenario, seed: u64) -> Self {
        let mut engine = SimulationEngine::new(scenario);
        engine.reset(seed);
        Self {
            engine,
            seed,
            taken: Vec::new(),
        }
    }

    /// Plays until the episode ends, the player quits, or `input` closes.
    ///
    /// # Errors
    ///
    /// Returns an I/O error from `input` or `out`.
    pub fn play(
        &mut self,
        input: &mut impl BufRead,
        out: &mut impl Write,
        style: Style,
    ) -> io::Result<Stop> {
        write_header(out, self.engine.scenario(), self.seed)?;
        while !self.engine.state().is_ended() {
            self.write_turn(out, style)?;
            match self.read_choice(input, out)? {
                Choice::Action(index) => self.take(index, out)?,
                Choice::Quit => return Ok(Stop::Quit),
                Choice::Closed => return Ok(Stop::InputClosed),
            }
        }
        write_end(out, &self.engine)?;
        Ok(Stop::Ended)
    }

    /// Takes action `index`, which must be legal, and prints its result.
    fn take(&mut self, index: usize, out: &mut impl Write) -> io::Result<()> {
        let label = self.engine.scenario().actions()[index].label().to_owned();
        let before = self.engine.state().clone();
        match self.engine.step(index) {
            Ok(result) => {
                self.taken.push(index);
                writeln!(out, "You chose: {label}")?;
                write_result(
                    out,
                    self.engine.scenario(),
                    index,
                    &before,
                    self.engine.state(),
                    &result,
                )
            }
            // `read_choice` only returns legal actions.
            Err(error) => Err(io::Error::other(error.to_string())),
        }
    }

    /// Prints the step header, the visible state, and the action menu.
    fn write_turn(&self, out: &mut impl Write, style: Style) -> io::Result<()> {
        let scenario = self.engine.scenario();
        let state = self.engine.state();
        writeln!(
            out,
            "\n--- Step {}/{} ---",
            state.step() + 1,
            scenario.max_steps()
        )?;
        write_stats(out, scenario, state, false)?;
        write_items(out, scenario, state)?;
        write_statuses(out, scenario, state)?;
        write_feed(out, scenario, state)?;
        writeln!(out, "\nActions:")?;
        for (index, action) in scenario.actions().iter().enumerate() {
            let mut line = format!("  {}. {}", index + 1, action.label());
            let blockers = self.engine.blockers(index).unwrap_or_default();
            // Reactions to cards that are not in the feed are not listed
            // (ADR-0003), like actions blocked only by hidden requirements.
            if !blockers.is_empty()
                && (blockers
                    .iter()
                    .all(|blocker| is_hidden_requirement(scenario, blocker))
                    || blockers
                        .iter()
                        .any(|blocker| matches!(blocker, Blocker::NotInFeed { .. })))
            {
                continue;
            }
            if blockers.is_empty() {
                if let Some(description) = action.description() {
                    line.push_str(" - ");
                    line.push_str(description);
                }
                writeln!(out, "{line}")?;
            } else {
                line.push_str("  (unavailable: ");
                line.push_str(&explain(scenario, &blockers));
                line.push(')');
                if style.color {
                    writeln!(out, "\u{1b}[2m{line}\u{1b}[0m")?;
                } else {
                    writeln!(out, "{line}")?;
                }
            }
        }
        Ok(())
    }

    /// Reads choices until one names a legal action, the player quits, or
    /// the input closes.
    fn read_choice(&self, input: &mut impl BufRead, out: &mut impl Write) -> io::Result<Choice> {
        let scenario = self.engine.scenario();
        loop {
            write!(out, "Choose an action (number or id, q to quit)\n> ")?;
            out.flush()?;
            let mut line = String::new();
            if input.read_line(&mut line)? == 0 {
                writeln!(out)?;
                return Ok(Choice::Closed);
            }
            let choice = line.trim();
            if choice.is_empty() {
                continue;
            }
            if choice == "q" || choice == "quit" {
                return Ok(Choice::Quit);
            }
            let index = choice
                .parse::<usize>()
                .ok()
                .and_then(|number| number.checked_sub(1))
                .filter(|index| *index < scenario.actions().len())
                .or_else(|| scenario.action_index(choice));
            let Some(index) = index else {
                writeln!(out, "Unknown choice {choice:?}.")?;
                continue;
            };
            match self.engine.blockers(index) {
                Ok(blockers) if blockers.is_empty() => return Ok(Choice::Action(index)),
                Ok(blockers) => writeln!(
                    out,
                    "{} is not available: {}.",
                    scenario.actions()[index].label(),
                    explain(scenario, &blockers)
                )?,
                Err(error) => writeln!(out, "{error}.")?,
            }
        }
    }

    /// Returns the record of the game so far: scenario id, seed, action ids,
    /// and the current state.
    pub fn record(&self) -> GameRecord {
        GameRecord::new(
            self.engine.scenario(),
            self.seed,
            &self.taken,
            self.engine.state(),
        )
    }
}

/// Replays a record written by `--record` on `scenario`, printing each step
/// and the end screen, and checks the recorded final state if there is one.
///
/// Returns `Ok(true)` when the final states match (or none was recorded).
///
/// # Errors
///
/// Returns a message, prefixed by the JSON path inside the record when there
/// is one, when the record is malformed, was made for another scenario, or
/// names an action that is unknown or not legal when replayed; or an I/O
/// error message from `out`.
pub fn replay(scenario: Scenario, record: &Value, out: &mut impl Write) -> Result<bool, String> {
    run_record(scenario, record, out).map(|run| run.matches)
}

/// A record that replayed on its scenario and reached its recorded final
/// state.
#[derive(Debug, Clone, PartialEq)]
pub struct Verified {
    /// The seed of the record.
    pub seed: u64,
    /// The state after the last recorded action.
    pub state: GameState,
}

/// Replays a record written by `--record` on `scenario` without printing,
/// with the same checks as [`replay`].
///
/// A record without a final state is accepted, as in [`replay`].
///
/// # Errors
///
/// Returns the messages of [`replay`], or `final state differs from the
/// recording` when the replayed state is not the recorded one.
pub fn verify(scenario: Scenario, record: &Value) -> Result<Verified, String> {
    let run = run_record(scenario, record, &mut io::sink())?;
    if run.matches {
        Ok(Verified {
            seed: run.seed,
            state: run.state,
        })
    } else {
        Err("final state differs from the recording".to_owned())
    }
}

/// The result of [`run_record`].
struct Run {
    seed: u64,
    state: GameState,
    /// Whether the state equals the recorded one (or none was recorded).
    matches: bool,
}

/// Replays `record` on `scenario`, printing to `out`; shared by [`replay`]
/// and [`verify`].
fn run_record(scenario: Scenario, record: &Value, out: &mut impl Write) -> Result<Run, String> {
    let parsed = GameRecord::from_value(record).map_err(|error| error.to_string())?;
    let actions = parsed
        .action_indices(&scenario)
        .map_err(|error| error.to_string())?;
    let mut game = Game::new(scenario, parsed.seed);
    let io = |error: io::Error| error.to_string();
    write_header(out, game.engine.scenario(), parsed.seed).map_err(io)?;
    for (position, index) in actions.into_iter().enumerate() {
        game.engine
            .check_action(index)
            .map_err(|error: InvalidActionError| format!("actions[{position}]: {error}"))?;
        let header = format!(
            "\n--- Step {}/{} ---",
            game.engine.state().step() + 1,
            game.engine.scenario().max_steps()
        );
        writeln!(out, "{header}").map_err(io)?;
        game.take(index, out).map_err(io)?;
    }
    if game.engine.state().is_ended() {
        write_end(out, &game.engine).map_err(io)?;
    } else {
        writeln!(out, "\nThe recording stops before the game ends.").map_err(io)?;
        let engine = &game.engine;
        write_stats(out, engine.scenario(), engine.state(), false).map_err(io)?;
        write_items(out, engine.scenario(), engine.state()).map_err(io)?;
        write_statuses(out, engine.scenario(), engine.state()).map_err(io)?;
        write_feed(out, engine.scenario(), engine.state()).map_err(io)?;
    }
    let state = game.engine.state().clone();
    let matches = match parsed.final_state {
        None => {
            writeln!(out, "\nNo final state recorded; nothing to compare.").map_err(io)?;
            true
        }
        Some(expected) if expected == state => {
            writeln!(out, "\nFinal state matches the recording.").map_err(io)?;
            true
        }
        Some(_) => false,
    };
    Ok(Run {
        seed: parsed.seed,
        state,
        matches,
    })
}

fn write_header(out: &mut impl Write, scenario: &Scenario, seed: u64) -> io::Result<()> {
    writeln!(out, "{}", scenario.name())?;
    if let Some(description) = scenario.description() {
        writeln!(out, "{description}")?;
    }
    writeln!(out, "Seed: {seed}")
}

/// Prints one line per stat with a bar; hidden and unlisted stats only with
/// `reveal`.
fn write_stats(
    out: &mut impl Write,
    scenario: &Scenario,
    state: &GameState,
    reveal: bool,
) -> io::Result<()> {
    let declared = scenario.stats();
    let label_width = declared
        .iter()
        .map(|stat| stat.label().chars().count())
        .max()
        .unwrap_or(0);
    let value_width = declared
        .iter()
        .flat_map(|stat| [stat.min(), stat.max()])
        .map(|bound| bound.to_string().len())
        .max()
        .unwrap_or(0);
    for (stat, value) in declared.iter().zip(state.stats()) {
        if !is_listed(stat) && !reveal {
            continue;
        }
        let hidden = if stat.observable() { "" } else { "  (hidden)" };
        let shown = match stat.value_label(*value) {
            Some(name) => format!("{name} ({value}/{})", stat.max()),
            None => format!("{value:>value_width$}/{}", stat.max()),
        };
        writeln!(
            out,
            "{:<label_width$}  {}  {shown}{hidden}",
            stat.label(),
            bar(*value, stat.min(), stat.max()),
        )?;
    }
    Ok(())
}

/// Whether the stat bars and the `Changes:` block of a running game show
/// `stat`: observable and listed. Presentation only.
fn is_listed(stat: &Stat) -> bool {
    stat.observable() && stat.listed()
}

/// The scenario's name for `value` of `stat`, or the number when it has none.
fn value_text(stat: &Stat, value: i64) -> String {
    stat.value_label(value)
        .map_or_else(|| value.to_string(), str::to_owned)
}

/// One line of the `Changes:` list: `  Cash: 50 -> 40 (-10)`.
///
/// Between two values the scenario names (`  Day: Mon -> Tue`) the delta is
/// left out: it is a number of the scenario's encoding (a weekday wrapping
/// around to 0), not something the player reads in the names. The web
/// game's log follows the same rule.
fn change_line(stat: &Stat, old: i64, new: i64) -> String {
    let values = format!(
        "  {}: {} -> {}",
        stat.label(),
        value_text(stat, old),
        value_text(stat, new)
    );
    if stat.value_label(old).is_some() && stat.value_label(new).is_some() {
        values
    } else {
        let delta = i128::from(new) - i128::from(old);
        format!("{values} ({delta:+})")
    }
}

/// A bar of [`BAR_WIDTH`] characters, `#` for the share of `[min, max]`
/// reached by `value`, rounded down.
fn bar(value: i64, min: i64, max: i64) -> String {
    let span = i128::from(max) - i128::from(min);
    let filled = if span == 0 {
        BAR_WIDTH
    } else {
        (i128::from(value) - i128::from(min)) * BAR_WIDTH / span
    };
    let filled = usize::try_from(filled.clamp(0, BAR_WIDTH)).unwrap_or(0);
    let empty = usize::try_from(BAR_WIDTH).unwrap_or(0) - filled;
    format!("[{}{}]", "#".repeat(filled), "-".repeat(empty))
}

/// Prints the owned observable items, if any.
fn write_items(out: &mut impl Write, scenario: &Scenario, state: &GameState) -> io::Result<()> {
    let owned: Vec<String> = scenario
        .items()
        .iter()
        .zip(state.items())
        .filter(|(item, count)| item.observable() && **count > 0)
        .map(|(item, count)| format!("{} x{count}", item.label()))
        .collect();
    if owned.is_empty() {
        Ok(())
    } else {
        writeln!(out, "Items: {}", owned.join(", "))
    }
}

/// Prints the active observable statuses, if any, with their remaining
/// steps: first the headline statuses on a `Where you stand:` line, then the
/// others on a `Statuses:` line. Each line is left out when it lists nothing.
/// A permanent status reads `(permanent)`, except a headline one, which is
/// shown by its label alone.
fn write_statuses(out: &mut impl Write, scenario: &Scenario, state: &GameState) -> io::Result<()> {
    for (heading, headline) in [("Where you stand", true), ("Statuses", false)] {
        let active: Vec<String> = scenario
            .statuses()
            .iter()
            .zip(state.statuses())
            .filter(|(status, value)| {
                status.observable() && status.headline() == headline && **value > 0
            })
            .map(|(status, value)| match (status.duration(), value) {
                (None, _) if headline => status.label().to_owned(),
                (None, _) => format!("{} (permanent)", status.label()),
                (Some(_), 1) => format!("{} (1 step left)", status.label()),
                (Some(_), steps) => format!("{} ({steps} steps left)", status.label()),
            })
            .collect();
        if !active.is_empty() {
            writeln!(out, "{heading}: {}", active.join(", "))?;
        }
    }
    Ok(())
}

/// Prints the cards dealt to the feed, in feed order, each with its text on
/// the next line; empty entries are skipped. Prints nothing without a feed.
fn write_feed(out: &mut impl Write, scenario: &Scenario, state: &GameState) -> io::Result<()> {
    // A feed value is `0` for an empty entry, otherwise `1 +` the card index.
    let dealt: Vec<_> = state
        .feed()
        .iter()
        .filter_map(|value| value.checked_sub(1))
        .filter_map(|index| usize::try_from(index).ok())
        .filter_map(|index| scenario.cards().get(index))
        .collect();
    if dealt.is_empty() {
        return Ok(());
    }
    writeln!(out, "Feed:")?;
    for card in dealt {
        writeln!(out, "  - {}", card.label())?;
        if let Some(text) = card.text() {
            writeln!(out, "    {text}")?;
        }
    }
    Ok(())
}

/// Prints `<heading>: <labels>` for the observable statuses among `ids`
/// that `keep` accepts, or nothing when there is none.
fn write_status_changes(
    out: &mut impl Write,
    scenario: &Scenario,
    heading: &str,
    ids: Option<&[StatusId]>,
    keep: impl Fn(usize, &ScenarioStatus) -> bool,
) -> io::Result<()> {
    let labels: Vec<&str> = ids
        .unwrap_or_default()
        .iter()
        .filter_map(|id| scenario.status_index(id.as_str()))
        .map(|index| (index.get(), &scenario.statuses()[index.get()]))
        .filter(|(index, status)| status.observable() && keep(*index, status))
        .map(|(_, status)| status.label())
        .collect();
    if labels.is_empty() {
        Ok(())
    } else {
        writeln!(out, "{heading}: {}", labels.join(", "))
    }
}

/// The text of the outcome at `chosen` in `outcomes`, if the core reported
/// one and it has text.
fn outcome_text(outcomes: &[WeightedOutcome], chosen: Option<usize>) -> Option<&str> {
    outcomes.get(chosen?)?.text()
}

/// Prints `Items gained:` and `Items lost:` for the observable items whose
/// owned count differs between `before` and `after`, with the size of the
/// change.
///
/// This is the net difference of the two states, not a log: a gain and a
/// loss of the same item in one step cancel out and are not shown. The item
/// bought by the action (`acquired`) is already printed as `Acquired:`, so
/// its purchase is left out of the difference.
fn write_item_changes(
    out: &mut impl Write,
    scenario: &Scenario,
    before: &GameState,
    after: &GameState,
    result: &StepResult,
) -> io::Result<()> {
    let bought = result.acquired().map(tabboz_core::ItemIndex::get);
    let mut gained = Vec::new();
    let mut lost = Vec::new();
    for (index, item) in scenario.items().iter().enumerate() {
        if !item.observable() {
            continue;
        }
        // The purchase shown as `Acquired:` is not repeated. Signed, because
        // a later removal in the same step can leave fewer than the purchase.
        let bought_here = i128::from(bought == Some(index));
        let change =
            i128::from(after.items()[index]) - bought_here - i128::from(before.items()[index]);
        match change.cmp(&0) {
            std::cmp::Ordering::Greater => gained.push(format!("{} x{change}", item.label())),
            std::cmp::Ordering::Less => lost.push(format!("{} x{}", item.label(), -change)),
            std::cmp::Ordering::Equal => {}
        }
    }
    if !gained.is_empty() {
        writeln!(out, "Items gained: {}", gained.join(", "))?;
    }
    if !lost.is_empty() {
        writeln!(out, "Items lost: {}", lost.join(", "))?;
    }
    Ok(())
}

/// Prints the acquired item, the text of the chosen action outcome, the net
/// change of every visible stat and owned item, the fired events with the
/// text of their outcomes, the observable headline statuses newly applied
/// (milestones), and the other observable statuses applied (refreshes
/// included), cleared, and expired in the step.
fn write_result(
    out: &mut impl Write,
    scenario: &Scenario,
    action: usize,
    before: &GameState,
    after_state: &GameState,
    result: &StepResult,
) -> io::Result<()> {
    if let Some(item) = result.acquired() {
        let item = &scenario.items()[item.get()];
        if item.observable() {
            writeln!(out, "Acquired: {}", item.label())?;
        }
    }
    if let Some(text) = outcome_text(
        scenario.actions()[action].outcomes(),
        result.action_outcome(),
    ) {
        writeln!(out, "{text}")?;
    }
    let mut after = before.stats().to_vec();
    for change in result.changes() {
        after[change.stat.get()] = change.after;
    }
    let changed: Vec<String> = scenario
        .stats()
        .iter()
        .zip(before.stats().iter().zip(&after))
        .filter(|(stat, (old, new))| is_listed(stat) && old != new)
        .map(|(stat, (old, new))| change_line(stat, *old, *new))
        .collect();
    if !changed.is_empty() {
        writeln!(out, "Changes:")?;
        for line in changed {
            writeln!(out, "{line}")?;
        }
    }
    write_item_changes(out, scenario, before, after_state, result)?;
    let event_outcomes = result.event_outcomes().unwrap_or_default();
    for (position, event) in result.events().iter().enumerate() {
        let declared = &scenario.events()[event.index()];
        writeln!(out, "* {}", declared.label())?;
        if let Some(text) = event.text() {
            writeln!(out, "  {text}")?;
        }
        let chosen = event_outcomes.get(position).copied().flatten();
        if let Some(text) = outcome_text(declared.outcomes(), chosen) {
            writeln!(out, "  {text}")?;
        }
    }
    // A headline status that was not active before the step is a milestone;
    // a refresh of an active one is listed with the other statuses applied.
    let milestone =
        |index: usize, status: &ScenarioStatus| status.headline() && before.statuses()[index] == 0;
    write_status_changes(
        out,
        scenario,
        "Milestone reached",
        result.applied(),
        milestone,
    )?;
    write_status_changes(
        out,
        scenario,
        "Statuses applied",
        result.applied(),
        |index, status| !milestone(index, status),
    )?;
    write_status_changes(
        out,
        scenario,
        "Statuses cleared",
        result.cleared(),
        |_, _| true,
    )?;
    write_status_changes(
        out,
        scenario,
        "Statuses expired",
        result.expired(),
        |_, _| true,
    )
}

/// Prints the outcome, the step count, every stat, the owned items, and the
/// active observable statuses.
fn write_end(out: &mut impl Write, engine: &SimulationEngine) -> io::Result<()> {
    let scenario = engine.scenario();
    let state = engine.state();
    let outcome = match state.status() {
        Status::Victory => "victory",
        Status::Failure => "failure",
        Status::Truncated => "out of time",
        Status::Running => "not finished",
    };
    writeln!(out, "\n=== Game over: {outcome} ===")?;
    writeln!(out, "Steps: {}/{}", state.step(), scenario.max_steps())?;
    write_stats(out, scenario, state, true)?;
    write_items(out, scenario, state)?;
    write_statuses(out, scenario, state)
}

/// Whether `blocker` is a requirement on a hidden stat, item, or status.
fn is_hidden_requirement(scenario: &Scenario, blocker: &Blocker) -> bool {
    match blocker {
        Blocker::Requirement(condition) => !match condition.subject() {
            Subject::Stat(stat) => scenario.stats()[stat.get()].observable(),
            Subject::Item(item) => scenario.items()[item.get()].observable(),
            Subject::Status(status) => scenario.statuses()[status.get()].observable(),
        },
        _ => false,
    }
}

/// Joins the explanations of `blockers` with `; `.
fn explain(scenario: &Scenario, blockers: &[Blocker]) -> String {
    let parts: Vec<String> = blockers
        .iter()
        .map(|blocker| match blocker {
            Blocker::Requirement(_) if is_hidden_requirement(scenario, blocker) => {
                "a hidden requirement".to_owned()
            }
            Blocker::Requirement(condition) => {
                let value = condition.value();
                let (label, value) = match condition.subject() {
                    Subject::Stat(stat) => {
                        let stat = &scenario.stats()[stat.get()];
                        (stat.label().to_owned(), value_text(stat, value))
                    }
                    Subject::Item(item) => (
                        format!("{} owned", scenario.items()[item.get()].label()),
                        value.to_string(),
                    ),
                    Subject::Status(status) => (
                        format!("{} status", scenario.statuses()[status.get()].label()),
                        value.to_string(),
                    ),
                };
                format!("needs {label} {} {value}", op_symbol(condition.op()))
            }
            Blocker::MaxOwned { item } => {
                let item = &scenario.items()[item.get()];
                if item.observable() {
                    format!(
                        "already own the maximum of {} ({})",
                        item.label(),
                        item.max_owned()
                    )
                } else {
                    "a hidden limit".to_owned()
                }
            }
            Blocker::Price { stat, price, .. } => {
                let stat = &scenario.stats()[stat.get()];
                if stat.observable() {
                    format!("not enough {}: costs {price}", stat.label())
                } else {
                    "a hidden cost".to_owned()
                }
            }
            Blocker::NotInFeed { card } => {
                format!("{} is not in the feed", scenario.cards()[*card].label())
            }
            // `Blocker` is non-exhaustive: a new rule still gets a reason.
            _ => "not allowed now".to_owned(),
        })
        .collect();
    parts.join("; ")
}

fn op_symbol(op: Op) -> &'static str {
    match op {
        Op::Lt => "<",
        Op::Le => "<=",
        Op::Eq => "==",
        Op::Ne => "!=",
        Op::Ge => ">=",
        Op::Gt => ">",
    }
}

#[cfg(test)]
mod tests {
    use tabboz_core::Scenario;

    use super::{Game, Style, bar, change_line};

    #[test]
    fn change_line_leaves_out_the_delta_between_two_named_values() {
        let scenario = Scenario::from_json_str(
            r#"{
                "schema_version": "4", "id": "named", "name": "Named",
                "locale": "en", "max_steps": 5,
                "stats": [
                    { "id": "day", "label": "Day", "min": 0, "max": 6, "initial": 0,
                      "value_labels": [
                          { "value": 0, "label": "Mon" }, { "value": 1, "label": "Tue" }
                      ] },
                    { "id": "plain", "label": "Plain", "min": 0, "max": 9, "initial": 0 }
                ],
                "actions": [ { "id": "wait", "label": "Wait" } ]
            }"#,
        )
        .expect("fixture loads");
        let [day, plain] = scenario.stats() else {
            panic!("two stats");
        };
        assert_eq!(change_line(day, 0, 1), "  Day: Mon -> Tue");
        assert_eq!(change_line(day, 1, 0), "  Day: Tue -> Mon");
        assert_eq!(change_line(day, 1, 3), "  Day: Tue -> 3 (+2)");
        assert_eq!(change_line(day, 4, 0), "  Day: 4 -> Mon (-4)");
        assert_eq!(change_line(plain, 7, 2), "  Plain: 7 -> 2 (-5)");
    }

    /// A visible and a hidden stat, a hidden item, one action blocked by
    /// each hidden rule once `grab` has been taken, and one action blocked
    /// by a visible requirement.
    fn hidden_rules() -> Game {
        let scenario = Scenario::from_json_str(
            r#"{
                "schema_version": "4", "id": "hidden_rules", "name": "Hidden rules",
                "locale": "en", "max_steps": 5,
                "stats": [
                    { "id": "shown", "label": "Shown", "min": 0, "max": 9, "initial": 5 },
                    { "id": "secret", "label": "Secret", "min": 0, "max": 9, "initial": 0,
                      "observable": false }
                ],
                "actions": [
                    { "id": "wait", "label": "Wait" },
                    { "id": "grab", "label": "Grab", "acquires": "charm" },
                    { "id": "peek", "label": "Peek",
                      "requires": [ { "stat": "secret", "op": ">=", "value": 1 } ] },
                    { "id": "pay", "label": "Pay", "acquires": "coin" },
                    { "id": "lift", "label": "Lift",
                      "requires": [ { "stat": "shown", "op": ">=", "value": 9 } ] }
                ],
                "items": [
                    { "id": "charm", "label": "Charm", "observable": false },
                    { "id": "coin", "label": "Coin", "price": { "secret": 1 } }
                ]
            }"#,
        )
        .expect("fixture loads");
        Game::new(scenario, 0)
    }

    fn turn(game: &Game, color: bool) -> String {
        let mut out = Vec::new();
        game.write_turn(&mut out, Style { color })
            .expect("writing to a Vec cannot fail");
        String::from_utf8(out).expect("UTF-8")
    }

    #[test]
    fn hidden_rules_are_not_revealed() {
        let mut game = hidden_rules();
        game.take(1, &mut Vec::new()).expect("grab is legal");
        let text = turn(&game, false);
        assert!(
            text.contains("  2. Grab  (unavailable: a hidden limit)\n"),
            "{text}"
        );
        assert!(!text.contains("Peek"), "{text}");
        assert!(
            text.contains("  4. Pay  (unavailable: a hidden cost)\n"),
            "{text}"
        );
        assert!(
            !text.contains("Secret") && !text.contains("Charm"),
            "{text}"
        );
    }

    #[test]
    fn unavailable_actions_are_dimmed_in_color() {
        let text = turn(&hidden_rules(), true);
        assert!(text.contains("  1. Wait\n"), "{text}");
        assert!(
            text.contains("\u{1b}[2m  5. Lift  (unavailable: needs Shown >= 9)\u{1b}[0m\n"),
            "{text}"
        );
    }

    #[test]
    fn reactions_to_cards_outside_the_feed_are_left_out() {
        let scenario = Scenario::from_json_str(
            r#"{
                "schema_version": "4", "id": "feed", "name": "Feed", "locale": "en",
                "max_steps": 5,
                "stats": [ { "id": "mood", "label": "Mood", "min": 0, "max": 9, "initial": 5 } ],
                "feed": { "size": 1 },
                "cards": [
                    { "id": "shown", "label": "Shown card", "weight": 1 },
                    { "id": "unseen", "label": "Unseen card", "weight": 0 }
                ],
                "actions": [
                    { "id": "like", "label": "Like", "card": "shown" },
                    { "id": "skip", "label": "Skip", "card": "unseen" }
                ]
            }"#,
        )
        .expect("fixture loads");
        let game = Game::new(scenario, 0);
        let text = turn(&game, false);
        assert!(text.contains("  1. Like\n"), "{text}");
        assert!(!text.contains("Skip"), "{text}");
        let mut out = Vec::new();
        let choice = game
            .read_choice(&mut "skip\nq\n".as_bytes(), &mut out)
            .expect("reading from a slice cannot fail");
        assert!(matches!(choice, super::Choice::Quit));
        let out = String::from_utf8(out).expect("UTF-8");
        assert!(
            out.contains("Skip is not available: Unseen card is not in the feed."),
            "{out}"
        );
    }

    #[test]
    fn hidden_requirement_actions_are_left_out() {
        let text = turn(&hidden_rules(), false);
        // Blocked only by a hidden requirement: not listed at all.
        assert!(!text.contains("Peek"), "{text}");
        assert!(!text.contains("  3. "), "{text}");
        // Blocked by a visible requirement: listed with its reason.
        assert!(
            text.contains("  5. Lift  (unavailable: needs Shown >= 9)\n"),
            "{text}"
        );
        // Numbers stay stable: the gap is kept, later actions keep theirs.
        assert!(text.contains("  2. Grab\n"), "{text}");
        assert!(
            text.contains("  4. Pay  (unavailable: a hidden cost)\n"),
            "{text}"
        );
    }

    /// A two-entry feed with a single eligible card, so one entry stays
    /// empty, and an active timed, permanent, and hidden status after `boot`.
    fn feed_and_statuses() -> Game {
        let scenario = Scenario::from_json_str(
            r#"{
                "schema_version": "4", "id": "feed_statuses", "name": "Feed statuses",
                "locale": "en", "max_steps": 1,
                "stats": [ { "id": "mood", "label": "Mood", "min": 0, "max": 9, "initial": 5 } ],
                "statuses": [
                    { "id": "glow", "label": "Glow", "duration": 3 },
                    { "id": "fame", "label": "Fame" },
                    { "id": "watched", "label": "Watched", "duration": 2,
                      "observable": false }
                ],
                "feed": { "size": 2 },
                "cards": [
                    { "id": "news", "label": "News", "text": "Rain tomorrow.", "weight": 1 },
                    { "id": "rare", "label": "Rare", "weight": 1,
                      "conditions": [ { "stat": "mood", "op": ">", "value": 8 } ] }
                ],
                "actions": [
                    { "id": "read", "label": "Read", "card": "news" },
                    { "id": "shrug", "label": "Shrug", "card": "rare" },
                    { "id": "boot", "label": "Boot",
                      "apply_statuses": [ "glow", "fame", "watched" ] }
                ]
            }"#,
        )
        .expect("fixture loads");
        Game::new(scenario, 0)
    }

    #[test]
    fn empty_feed_entries_are_skipped() {
        let game = feed_and_statuses();
        assert_eq!(game.engine.state().feed(), &[1, 0]);
        let text = turn(&game, false);
        assert!(
            text.contains("Mood  [###########---------]  5/9\nFeed:\n  - News\n    Rain tomorrow.\n\nActions:\n"),
            "{text}"
        );
        assert!(!text.contains("Rare") && !text.contains("Shrug"), "{text}");
    }

    #[test]
    fn hidden_statuses_are_not_shown() {
        let mut game = feed_and_statuses();
        let mut out = Vec::new();
        game.take(2, &mut out).expect("boot is legal");
        let out = String::from_utf8(out).expect("UTF-8");
        assert!(out.ends_with("Statuses applied: Glow, Fame\n"), "{out}");
        // The episode ended (one step): the end screen lists the statuses.
        let mut end = Vec::new();
        super::write_end(&mut end, &game.engine).expect("writing to a Vec cannot fail");
        let end = String::from_utf8(end).expect("UTF-8");
        assert!(
            end.ends_with("Statuses: Glow (3 steps left), Fame (permanent)\n"),
            "{end}"
        );
        assert!(
            !out.contains("Watched") && !end.contains("Watched"),
            "{out}{end}"
        );
        // No headline status: neither headline line is printed.
        assert!(
            !out.contains("Milestone") && !end.contains("Where you stand"),
            "{out}{end}"
        );
    }

    /// Two headline statuses (one permanent, one timed) and an ordinary one.
    /// A hidden headline status cannot be declared (format rule 26).
    fn headlines() -> Game {
        let scenario = Scenario::from_json_str(
            r#"{
                "schema_version": "4", "id": "headlines", "name": "Headlines",
                "locale": "en", "max_steps": 9,
                "stats": [ { "id": "mood", "label": "Mood", "min": 0, "max": 9, "initial": 5 } ],
                "statuses": [
                    { "id": "glow", "label": "Glow", "duration": 3 },
                    { "id": "rank", "label": "Rank 1", "headline": true },
                    { "id": "spotlight", "label": "Spotlight", "duration": 4,
                      "headline": true }
                ],
                "actions": [
                    { "id": "wait", "label": "Wait" },
                    { "id": "rise", "label": "Rise", "apply_statuses": [ "glow", "rank" ] },
                    { "id": "shine", "label": "Shine", "apply_statuses": [ "spotlight" ] }
                ]
            }"#,
        )
        .expect("fixture loads");
        Game::new(scenario, 0)
    }

    fn take(game: &mut Game, index: usize) -> String {
        let mut out = Vec::new();
        game.take(index, &mut out).expect("the action is legal");
        String::from_utf8(out).expect("UTF-8")
    }

    #[test]
    fn headline_statuses_are_shown_apart() {
        let mut game = headlines();
        assert!(!turn(&game, false).contains("Where you stand"));
        take(&mut game, 1);
        take(&mut game, 2);
        let text = turn(&game, false);
        assert!(
            text.contains(
                "Where you stand: Rank 1, Spotlight (4 steps left)\n\
                 Statuses: Glow (2 steps left)\n"
            ),
            "{text}"
        );
        let mut end = Vec::new();
        super::write_end(&mut end, &game.engine).expect("writing to a Vec cannot fail");
        let end = String::from_utf8(end).expect("UTF-8");
        assert!(
            end.ends_with(
                "Where you stand: Rank 1, Spotlight (4 steps left)\nStatuses: Glow (2 steps left)\n"
            ),
            "{end}"
        );
    }

    #[test]
    fn a_new_headline_status_is_a_milestone() {
        let mut game = headlines();
        let out = take(&mut game, 1);
        assert!(
            out.ends_with("Milestone reached: Rank 1\nStatuses applied: Glow\n"),
            "{out}"
        );
        // A refresh of an active headline status is not a milestone.
        let out = take(&mut game, 1);
        assert!(out.ends_with("Statuses applied: Glow, Rank 1\n"), "{out}");
        assert!(!out.contains("Milestone"), "{out}");
    }

    #[test]
    fn bars_round_down_and_handle_extremes() {
        assert_eq!(bar(0, 0, 5), format!("[{}]", "-".repeat(20)));
        assert_eq!(bar(5, 0, 5), format!("[{}]", "#".repeat(20)));
        assert_eq!(
            bar(3, 0, 9),
            format!("[{}{}]", "#".repeat(6), "-".repeat(14))
        );
        assert_eq!(
            bar(-5, -10, 10),
            format!("[{}{}]", "#".repeat(5), "-".repeat(15))
        );
        assert_eq!(bar(7, 7, 7), format!("[{}]", "#".repeat(20)));
        assert_eq!(
            bar(i64::MAX, i64::MIN, i64::MAX),
            format!("[{}]", "#".repeat(20))
        );
    }
}
