//! Integration tests for `tabboz play` and `tabboz replay`, driven by
//! scripted stdin.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

/// Energy 3/5, gold 0/20, a hidden stat. `rest` (+2 energy), `work`
/// (-2 energy, +5 gold), `party` (needs 10 gold), `buy_hat` (5 gold); a
/// certain tip event once the hat is owned. Failure at 0 energy, victory at
/// 20 gold.
fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/play_fixture.json")
}

/// Choices that win the fixture in 7 steps, by number and by id.
const VICTORY: &str = "2\n1\n2\n1\nwork\nrest\n2\n";

/// Choices that lose the fixture in 2 steps.
const FAILURE: &str = "2\n2\n";

fn run(args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_tabboz"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the tabboz binary built by cargo must be runnable");
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(stdin.as_bytes())
        .expect("stdin accepts the script");
    child.wait_with_output().expect("tabboz exits")
}

fn play(extra: &[&str], stdin: &str) -> Output {
    let path = fixture();
    let mut args = vec!["play", path.to_str().expect("UTF-8 path"), "--seed", "7"];
    args.extend_from_slice(extra);
    run(&args, stdin)
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

/// The text printed after the last `marker`.
fn after<'a>(text: &'a str, marker: &str) -> &'a str {
    let start = text
        .rfind(marker)
        .unwrap_or_else(|| panic!("no {marker:?} in:\n{text}"));
    &text[start..]
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    // A stale directory from an earlier run is replaced.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir is writable");
    dir
}

#[test]
fn a_scripted_game_ends_in_victory() {
    let output = play(&[], VICTORY);
    let out = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let end = after(&out, "=== Game over");
    assert!(end.starts_with("=== Game over: victory ==="), "{end}");
    assert!(end.contains("Steps: 7/10"), "{end}");
    assert!(
        end.contains("Gold    [####################]  20/20"),
        "{end}"
    );
    assert!(
        end.contains("Energy  [####----------------]   1/5"),
        "{end}"
    );
    // The end screen reveals hidden stats.
    assert!(
        end.contains("Secret  [######--------------]   3/9  (hidden)"),
        "{end}"
    );
    assert!(
        !out[..out.len() - end.len()].contains("Secret"),
        "hidden during play"
    );
}

#[test]
fn a_scripted_game_ends_in_failure() {
    let output = play(&[], FAILURE);
    let out = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let end = after(&out, "=== Game over");
    assert!(end.starts_with("=== Game over: failure ==="), "{end}");
    assert!(end.contains("Steps: 2/10"), "{end}");
    assert!(
        end.contains("Energy  [--------------------]   0/5"),
        "{end}"
    );
}

#[test]
fn the_first_screen_shows_stats_and_explains_unavailable_actions() {
    let output = play(&[], FAILURE);
    let out = stdout(&output);
    assert!(
        out.starts_with("Play fixture\nTest data for tabboz play"),
        "{out}"
    );
    assert!(out.contains("Seed: 7"), "{out}");
    let first = &out[..out.find("> ").expect("a prompt")];
    assert!(first.contains("--- Step 1/10 ---"), "{first}");
    assert!(
        first.contains("Energy  [############--------]   3/5"),
        "{first}"
    );
    assert!(
        first.contains("Gold    [--------------------]   0/20"),
        "{first}"
    );
    assert!(
        first.contains("  1. Rest - Recover some energy.\n"),
        "{first}"
    );
    assert!(first.contains("  2. Work\n"), "{first}");
    assert!(
        first.contains("  3. Party  (unavailable: needs Gold >= 10)\n"),
        "{first}"
    );
    assert!(
        first.contains("  4. Buy a hat  (unavailable: not enough Gold: costs 5)\n"),
        "{first}"
    );
    // Not a terminal: no escape codes for greyed-out actions.
    assert!(!out.contains('\u{1b}'), "{out}");
}

#[test]
fn a_step_shows_changes_items_and_event_texts() {
    let output = play(&[], "2\n4\nq\n");
    let out = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let step = after(&out, "You chose: Buy a hat");
    assert!(step.contains("Acquired: Hat\n"), "{step}");
    assert!(step.contains("  Gold: 5 -> 1 (-4)\n"), "{step}");
    assert!(
        step.contains("* Tip\n  Someone admires your hat and tips you.\n"),
        "{step}"
    );
    assert!(step.contains("Items: Hat x1"), "{step}");
    assert!(step.contains("  4. Buy a hat  (unavailable: already own the maximum of Hat (1); not enough Gold: costs 5)\n"), "{step}");
}

#[test]
fn unknown_and_unavailable_choices_are_asked_again() {
    let output = play(&[], "9\nparty\nnap\n2\n2\n");
    let out = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(out.contains("Unknown choice \"9\""), "{out}");
    assert!(out.contains("Unknown choice \"nap\""), "{out}");
    assert!(
        out.contains("Party is not available: needs Gold >= 10"),
        "{out}"
    );
    assert!(out.contains("=== Game over: failure ==="), "{out}");
}

#[test]
fn closed_input_before_the_end_fails() {
    let output = play(&[], "2\n");
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("input closed before the game ended"));
}

#[test]
fn a_recorded_game_replays_to_the_same_final_state() {
    let dir = temp_dir("play_record_replay");
    let record = dir.join("game.json");
    let record_arg = record.to_str().expect("UTF-8 path");
    let played = play(&["--record", record_arg], VICTORY);
    assert!(played.status.success(), "stderr: {}", stderr(&played));

    let saved: Value = serde_json::from_str(&fs::read_to_string(&record).expect("record written"))
        .expect("record is JSON");
    assert_eq!(saved["format"], 1);
    assert_eq!(saved["scenario"], "play_fixture");
    assert_eq!(saved["seed"], "7");
    assert_eq!(
        saved["actions"],
        serde_json::json!(["work", "rest", "work", "rest", "work", "rest", "work"])
    );
    assert_eq!(saved["final_state"]["status"], "victory");

    let path = fixture();
    let replayed = run(
        &["replay", path.to_str().expect("UTF-8 path"), record_arg],
        "",
    );
    assert!(replayed.status.success(), "stderr: {}", stderr(&replayed));
    let out = stdout(&replayed);
    assert!(out.contains("Final state matches the recording."), "{out}");
    // The replay shows the same end screen as the game.
    assert_eq!(
        after(&out, "=== Game over")
            .lines()
            .take(5)
            .collect::<Vec<_>>(),
        after(&stdout(&played), "=== Game over")
            .lines()
            .take(5)
            .collect::<Vec<_>>()
    );
}

/// The record file keeps its layout: keys sorted, two-space indentation.
#[test]
fn the_record_file_has_sorted_keys() {
    let dir = temp_dir("play_record_layout");
    let record = dir.join("game.json");
    let output = play(
        &["--record", record.to_str().expect("UTF-8 path")],
        "1\nq\n",
    );
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = fs::read_to_string(&record).expect("record written");
    let keys: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix("  \""))
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert_eq!(
        keys,
        ["actions", "final_state", "format", "scenario", "seed"],
        "{text}"
    );
    assert!(text.ends_with("}\n"), "{text}");
}

#[test]
fn quitting_still_writes_the_record() {
    let dir = temp_dir("play_quit_record");
    let record = dir.join("game.json");
    let output = play(
        &["--record", record.to_str().expect("UTF-8 path")],
        "1\nq\n",
    );
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let saved: Value = serde_json::from_str(&fs::read_to_string(&record).expect("record written"))
        .expect("record is JSON");
    assert_eq!(saved["actions"], serde_json::json!(["rest"]));
    assert_eq!(saved["final_state"]["status"], "running");
}

#[test]
fn replay_reports_a_diverging_final_state() {
    let dir = temp_dir("replay_diverging");
    let record = dir.join("game.json");
    let record_arg = record.to_str().expect("UTF-8 path");
    let played = play(&["--record", record_arg], FAILURE);
    assert!(played.status.success(), "stderr: {}", stderr(&played));
    let mut saved: Value =
        serde_json::from_str(&fs::read_to_string(&record).expect("record written"))
            .expect("record is JSON");
    saved["final_state"]["stats"][1] = Value::from(19);
    fs::write(&record, saved.to_string()).expect("record is writable");

    let path = fixture();
    let replayed = run(
        &["replay", path.to_str().expect("UTF-8 path"), record_arg],
        "",
    );
    assert_eq!(replayed.status.code(), Some(1));
    assert!(
        stderr(&replayed).contains("final state differs from the recording"),
        "{}",
        stderr(&replayed)
    );
}

#[test]
fn replay_rejects_records_that_do_not_fit_the_scenario() {
    let dir = temp_dir("replay_rejects");
    let path = fixture();
    let scenario = path.to_str().expect("UTF-8 path");
    let cases = [
        (
            r#"{"format":1,"scenario":"other","seed":"7","actions":[],"final_state":null}"#,
            "recorded for scenario \"other\", not \"play_fixture\"",
        ),
        (
            r#"{"format":1,"scenario":"play_fixture","seed":"7","actions":["nap"]}"#,
            "actions[0]: unknown action \"nap\"",
        ),
        (
            r#"{"format":1,"scenario":"play_fixture","seed":"7","actions":["party"]}"#,
            "actions[0]: action 2 (\"party\") is not legal in the current state",
        ),
        (
            r#"{"format":2,"scenario":"play_fixture","seed":"7","actions":[]}"#,
            "format: unsupported record format 2",
        ),
        (
            r#"{"format":1,"scenario":"play_fixture","seed":7,"actions":[]}"#,
            "seed: expected a decimal string",
        ),
    ];
    for (index, (text, message)) in cases.into_iter().enumerate() {
        let record = dir.join(format!("case{index}.json"));
        fs::write(&record, text).expect("record is writable");
        let output = run(
            &["replay", scenario, record.to_str().expect("UTF-8 path")],
            "",
        );
        assert_eq!(output.status.code(), Some(1), "case {index}");
        assert!(
            stderr(&output).contains(message),
            "case {index}: {}",
            stderr(&output)
        );
    }
}

/// Status requirements are explained like stat ones, and a hidden status
/// stays hidden.
#[test]
fn status_requirements_are_explained() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/play_statuses.json");
    let path = path.to_str().expect("UTF-8 path");
    let output = run(&["play", path, "--seed", "1"], "nap\njog\ndream\nnap\n");
    let out = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(
        out.contains("Jog is not available: needs Drowsy status == 0"),
        "{out}"
    );
    assert!(
        out.contains("Dream is not available: a hidden requirement"),
        "{out}"
    );
}

/// A fixture with a two-slot feed (a cat photo with text, a gadget ad), a
/// rumor card dealt only at low mood, a timed (`Buzz`, 2 steps), a
/// permanent (`Verified`), and a hidden (`Tracked`) status.
fn feed_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/play_feed.json")
}

/// Applies `Verified`, applies `Buzz` (and the hidden `Tracked`), lets
/// `Buzz` tick down and expire, then clears `Verified`.
const FEED_SCRIPT: &str = "verify\nlike\nhide_ad\nhide_ad\nlog_out\n";

/// The text of step `step`, from its header to the next one.
fn step_screen(text: &str, step: u64) -> &str {
    let marker = format!("--- Step {step}/");
    let start = text
        .find(&marker)
        .unwrap_or_else(|| panic!("no {marker:?} in:\n{text}"));
    let rest = &text[start + marker.len()..];
    let end = rest.find("--- Step ").map_or(rest.len(), |end| end);
    &text[start..start + marker.len() + end]
}

#[test]
fn play_shows_the_feed_and_only_its_reactions() {
    let path = feed_fixture();
    let output = run(
        &["play", path.to_str().expect("UTF-8 path"), "--seed", "3"],
        "q\n",
    );
    let out = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let first = step_screen(&out, 1);
    assert!(
        first.contains(
            "Feed:\n  - Cat photo\n    A friend posts a photo of a sleeping cat.\n  - Gadget ad\n\nActions:\n"
        ),
        "{first}"
    );
    assert!(
        !first.contains("Rumor") && !first.contains("Spread"),
        "{first}"
    );
    assert!(first.contains("  1. Like\n"), "{first}");
    assert!(
        first.contains("  3. Buy  (unavailable: needs Mood >= 8)\n"),
        "{first}"
    );
    assert!(first.contains("  5. Verify account\n"), "{first}");
    // No status is active yet: no status line.
    assert!(!first.contains("Statuses"), "{first}");
}

#[test]
fn play_shows_active_statuses_and_their_changes() {
    let path = feed_fixture();
    let output = run(
        &["play", path.to_str().expect("UTF-8 path"), "--seed", "3"],
        &format!("{FEED_SCRIPT}q\n"),
    );
    let out = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(
        step_screen(&out, 1).contains("You chose: Verify account\nStatuses applied: Verified\n"),
        "{out}"
    );
    let second = step_screen(&out, 2);
    assert!(
        second.contains("\nStatuses: Verified (permanent)\n"),
        "{second}"
    );
    assert!(second.contains("Statuses applied: Buzz\n"), "{second}");
    assert!(
        step_screen(&out, 3).contains("\nStatuses: Buzz (2 steps left), Verified (permanent)\n"),
        "{out}"
    );
    let fourth = step_screen(&out, 4);
    assert!(
        fourth.contains("\nStatuses: Buzz (1 step left), Verified (permanent)\n"),
        "{fourth}"
    );
    assert!(fourth.contains("Statuses expired: Buzz\n"), "{fourth}");
    let fifth = step_screen(&out, 5);
    assert!(
        fifth.contains("\nStatuses: Verified (permanent)\n"),
        "{fifth}"
    );
    assert!(fifth.contains("Statuses cleared: Verified\n"), "{fifth}");
    assert!(!step_screen(&out, 6).contains("Statuses"), "{out}");
    // The hidden status is never named, even when applied or expired.
    assert!(!out.contains("Tracked"), "{out}");
}

#[test]
fn replay_shows_the_same_status_changes() {
    let dir = temp_dir("replay_feed_statuses");
    let record = dir.join("game.json");
    let record_arg = record.to_str().expect("UTF-8 path");
    let path = feed_fixture();
    let path = path.to_str().expect("UTF-8 path");
    let played = run(
        &["play", path, "--seed", "3", "--record", record_arg],
        &format!("{FEED_SCRIPT}like\nq\n"),
    );
    assert!(played.status.success(), "stderr: {}", stderr(&played));
    let replayed = run(&["replay", path, record_arg], "");
    assert!(replayed.status.success(), "stderr: {}", stderr(&replayed));
    let out = stdout(&replayed);
    for line in [
        "Statuses applied: Verified\n",
        "Statuses applied: Buzz\n",
        "Statuses expired: Buzz\n",
        "Statuses cleared: Verified\n",
    ] {
        assert!(out.contains(line), "{line:?} in:\n{out}");
    }
    // The screen after the last recorded step shows the active statuses.
    let last = after(&out, "The recording stops before the game ends.");
    assert!(
        last.contains("\nStatuses: Buzz (2 steps left)\nFeed:\n  - Cat photo\n"),
        "{last}"
    );
    assert!(!out.contains("Tracked"), "{out}");
}

/// A weekday with labels for its first three values, and an unlabeled
/// energy that runs out after two steps; `rest` needs weekday >= 2.
fn value_labels_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/play_value_labels.json")
}

#[test]
fn play_shows_stat_value_labels() {
    let path = value_labels_fixture();
    let output = run(
        &["play", path.to_str().expect("UTF-8 path"), "--seed", "1"],
        "1\n1\n",
    );
    let out = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let first = step_screen(&out, 1);
    assert!(
        first.contains("Giorno  [--------------------]  lunedì (0/6)\n"),
        "{first}"
    );
    // A requirement shows the name of its value.
    assert!(
        first.contains("  2. Riposa  (unavailable: needs Giorno >= mercoledì)\n"),
        "{first}"
    );
    // An unlabeled stat keeps the plain number.
    assert!(
        first.contains("Forza   [#############-------]  2/3\n"),
        "{first}"
    );
    let step = after(&out, "You chose: Aspetta");
    // Between two named values the delta is left out.
    assert!(step.contains("  Giorno: martedì -> mercoledì\n"), "{step}");
    assert!(step.contains("  Forza: 1 -> 0 (-1)\n"), "{step}");
    let end = after(&out, "=== Game over");
    assert!(
        end.contains("Giorno  [######--------------]  mercoledì (2/6)\n"),
        "{end}"
    );
}

/// A listed energy and an unlisted rank with value labels. `climb` (-1
/// energy, +1 rank) and `speech` (needs rank >= 2); victory at rank 3.
fn unlisted_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/play_unlisted.json")
}

#[test]
fn play_leaves_unlisted_stats_out_of_bars_and_changes() {
    let path = unlisted_fixture();
    let output = run(
        &["play", path.to_str().expect("UTF-8 path"), "--seed", "1"],
        "climb\nclimb\nclimb\n",
    );
    let out = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let first = step_screen(&out, 1);
    assert!(
        first.contains("Energy  [####################]  5/5\n"),
        "{first}"
    );
    assert!(!first.contains("Rank  "), "{first}");
    // A blocker still names the unlisted stat, with its value label, and
    // the action stays in the menu.
    assert!(
        first.contains("  2. Speech  (unavailable: needs Rank >= Veteran)\n"),
        "{first}"
    );
    let step = after(&out, "You chose: Climb");
    assert!(step.contains("Changes:\n  Energy: 3 -> 2 (-1)\n"), "{step}");
    assert!(!out.contains("  Rank: "), "{out}");
    // The end screen lists every stat.
    let end = after(&out, "=== Game over");
    assert!(
        end.contains("Rank    [####################]  Legend (3/3)\n"),
        "{end}"
    );
}

#[test]
fn replay_leaves_unlisted_stats_out_of_changes() {
    let dir = temp_dir("replay_unlisted");
    let record = dir.join("game.json");
    let record_arg = record.to_str().expect("UTF-8 path");
    let path = unlisted_fixture();
    let path = path.to_str().expect("UTF-8 path");
    let played = run(
        &["play", path, "--seed", "1", "--record", record_arg],
        "climb\nq\n",
    );
    assert!(played.status.success(), "stderr: {}", stderr(&played));
    let replayed = run(&["replay", path, record_arg], "");
    assert!(replayed.status.success(), "stderr: {}", stderr(&replayed));
    let out = stdout(&replayed);
    assert!(out.contains("Changes:\n  Energy: 5 -> 4 (-1)\n"), "{out}");
    assert!(
        !out.contains("  Rank: ") && !out.contains("Rank  ["),
        "{out}"
    );
    let last = after(&out, "The recording stops before the game ends.");
    assert!(
        last.contains("Energy  [################----]  4/5\n"),
        "{last}"
    );
}

/// Smoke test on the shipped `outrage_bubble`: its rank is shown on the
/// `Where you stand:` line, not again as a stat bar, while blockers still
/// name it. Only labels are checked, so rebalancing does not break it.
#[test]
fn outrage_bubble_shows_the_rank_once() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/outrage_bubble.json");
    // A menu action (not a reaction to a dealt card), legal on the first
    // turn, typed by id so that the menu order does not matter.
    let output = run(
        &["play", path.to_str().expect("UTF-8 path"), "--seed", "1997"],
        "watch_patriotic_tv\nq\n",
    );
    let out = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let second = step_screen(&out, 2);
    assert!(second.contains("\nWhere you stand: Grado "), "{second}");
    assert!(
        !second
            .lines()
            .any(|line| line.starts_with("Grado nella bolla ")),
        "{second}"
    );
    assert!(
        second.contains("needs Grado nella bolla >= Voce del territorio"),
        "{second}"
    );
}
