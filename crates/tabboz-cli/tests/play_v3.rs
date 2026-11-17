//! Integration tests for `tabboz play` and `tabboz replay` on a format
//! version 3 scenario: outcome texts, item changes, and event memory.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

/// Actions: `busk` (outcome text, gains `charm` and a hidden key), `swap`
/// (`charm` -> `ticket`), `idle` (outcomes without text), `wait`. Every step
/// fires the `parade` deck event, whose outcome has text; `echo` has a
/// cooldown. Every outcome list has two equal outcomes, so the output does
/// not depend on the seed.
fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/play_v3.json")
}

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
    let mut args = vec!["play", path.to_str().expect("UTF-8 path"), "--seed", "3"];
    args.extend_from_slice(extra);
    run(&args, stdin)
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

/// The output of the step that starts at `You chose: {label}`, up to the
/// next step header.
fn step_output<'a>(text: &'a str, label: &str) -> &'a str {
    let start = text
        .find(&format!("You chose: {label}"))
        .unwrap_or_else(|| panic!("no step {label:?} in:\n{text}"));
    let rest = &text[start..];
    &rest[..rest.find("\n--- Step").unwrap_or(rest.len())]
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    // A stale directory from an earlier run is replaced.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir is writable");
    dir
}

#[test]
fn an_action_outcome_text_is_printed() {
    let out = stdout(&play(&[], "busk\nq\n"));
    let step = step_output(&out, "Busk");
    assert!(
        step.contains("A stranger drops a charm in your hat."),
        "{step}"
    );
}

#[test]
fn an_outcome_without_text_prints_nothing() {
    let out = stdout(&play(&[], "idle\nq\n"));
    let step = step_output(&out, "Idle");
    // Only the event narrative and the event outcome text are printed.
    assert!(!step.contains("stranger"), "{step}");
    assert!(step.contains("Changes:"), "{step}");
}

#[test]
fn an_event_prints_its_text_and_its_outcome_text() {
    let out = stdout(&play(&[], "wait\nq\n"));
    let step = step_output(&out, "Wait");
    assert!(
        step.contains("* Parade\n  A parade passes by.\n  You cheer along.\n"),
        "{step}"
    );
    assert!(step.contains("* Echo\n"), "{step}");
}

#[test]
fn an_action_without_outcomes_prints_no_outcome_line() {
    let out = stdout(&play(&[], "wait\nq\n"));
    let step = step_output(&out, "Wait");
    assert!(!step.contains("stranger"), "{step}");
}

#[test]
fn items_gained_and_lost_are_shown_and_hidden_ones_are_not() {
    let out = stdout(&play(&[], "busk\nswap\nq\n"));
    let busk = step_output(&out, "Busk");
    assert!(busk.contains("Items gained: Charm x1"), "{busk}");
    assert!(!busk.to_lowercase().contains("secret"), "{busk}");
    let swap = step_output(&out, "Swap a charm for a ticket");
    assert!(swap.contains("Items gained: Ticket x1"), "{swap}");
    assert!(swap.contains("Items lost: Charm x1"), "{swap}");
}

#[test]
fn a_step_without_item_changes_prints_no_item_lines() {
    let out = stdout(&play(&[], "wait\nq\n"));
    let step = step_output(&out, "Wait");
    assert!(!step.contains("Items gained"), "{step}");
    // The purchase is `Acquired:`; the theft that follows is a real loss.
    assert!(step.contains("Items lost: Gem x1"), "{step}");
}

/// Records a game and returns the path of the record.
fn record(name: &str, stdin: &str) -> PathBuf {
    let dir = temp_dir(name);
    let path = dir.join("game.json");
    let played = play(&["--record", path.to_str().expect("UTF-8 path")], stdin);
    assert!(played.status.success(), "stderr: {}", stderr(&played));
    path
}

fn replay(record: &Path) -> Output {
    let path = fixture();
    run(
        &[
            "replay",
            path.to_str().expect("UTF-8 path"),
            record.to_str().expect("UTF-8 path"),
        ],
        "",
    )
}

#[test]
fn a_v3_recording_replays_to_the_same_final_state_with_cooldowns() {
    let path = record("play_v3_replay", "busk\nswap\nwait\nq\n");
    let saved: Value =
        serde_json::from_str(&fs::read_to_string(&path).expect("record written")).expect("JSON");
    assert!(
        saved["final_state"]["cooldowns"].is_array(),
        "{}",
        saved["final_state"]
    );
    let replayed = replay(&path);
    assert!(replayed.status.success(), "stderr: {}", stderr(&replayed));
    let out = stdout(&replayed);
    assert!(out.contains("Final state matches the recording."), "{out}");
    // The replay prints the same outcome texts and item changes as the game.
    assert!(
        out.contains("A stranger drops a charm in your hat."),
        "{out}"
    );
    assert!(out.contains("Items gained: Charm x1"), "{out}");
}

#[test]
fn replay_reports_a_tampered_cooldown() {
    let path = record("play_v3_tampered", "busk\nswap\nq\n");
    let mut saved: Value =
        serde_json::from_str(&fs::read_to_string(&path).expect("record written")).expect("JSON");
    let cooldowns = saved["final_state"]["cooldowns"]
        .as_array_mut()
        .expect("cooldowns are recorded");
    let first = cooldowns[0].as_u64().expect("a cooldown is a number");
    cooldowns[0] = json!(first + 1);
    fs::write(&path, saved.to_string()).expect("record is writable");
    let replayed = replay(&path);
    assert_eq!(replayed.status.code(), Some(1), "{}", stderr(&replayed));
    assert!(
        stderr(&replayed).contains("final state differs from the recording"),
        "{}",
        stderr(&replayed)
    );
}

/// A purchase followed by a same-step removal of the same item must not
/// panic; the purchase is reported as `Acquired:` and the removal as a loss.
#[test]
fn an_acquired_item_removed_in_the_same_step_does_not_panic() {
    let scenario = r#"{
  "schema_version": "3", "id": "play_v3_acquire", "name": "Acquire", "locale": "en",
  "max_steps": 3,
  "stats": [ { "id": "coins", "label": "Coins", "min": 0, "max": 50, "initial": 10 } ],
  "items": [ { "id": "gem", "label": "Gem", "price": { "coins": 1 } } ],
  "actions": [ { "id": "buy", "label": "Buy", "acquires": "gem" } ],
  "events": [
    { "id": "thief", "label": "Thief", "probability": 1, "item_effects": { "gem": -1 } }
  ]
}"#;
    let dir = temp_dir("play_v3_acquire");
    let path = dir.join("play_v3_acquire.json");
    fs::write(&path, scenario).expect("scenario is writable");
    let output = run(
        &["play", path.to_str().expect("UTF-8 path"), "--seed", "1"],
        "buy\nq\n",
    );
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let out = stdout(&output);
    let step = step_output(&out, "Buy");
    assert!(step.contains("Acquired: Gem"), "{step}");
    // The purchase is `Acquired:`; the theft that follows is a real loss.
    assert!(step.contains("Items lost: Gem x1"), "{step}");
}
