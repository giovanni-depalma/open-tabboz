//! Plays `tests/fixtures/patterns_fixture.json` through `tabboz play` and
//! checks every design pattern of `docs/scenario-patterns.md`: cycle, forced
//! choice, narrative ending, compound ending, countdown, day-counted
//! countdown, chance after an action, and replaceable possession. If a
//! pattern in the fixture (or the engine behavior it relies on) changes, one
//! of these tests fails.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// A seed whose first jackpot roll fails.
const SEED_MISS: &str = "1";

/// A seed whose first jackpot roll succeeds.
const SEED_JACKPOT: &str = "2";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/patterns_fixture.json")
}

/// Plays the fixture with `seed`, feeding one choice per line of `script`,
/// and returns stdout. The game must exit successfully.
fn play(seed: &str, script: &str) -> String {
    let path = fixture();
    let mut child = Command::new(env!("CARGO_BIN_EXE_tabboz"))
        .args(["play", path.to_str().expect("UTF-8 path"), "--seed", seed])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the tabboz binary built by cargo must be runnable");
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(script.as_bytes())
        .expect("stdin accepts the script");
    let output: Output = child.wait_with_output().expect("tabboz exits");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "stderr: {stderr}");
    String::from_utf8(output.stdout).expect("stdout is UTF-8")
}

/// The output of step `n` (1-based): from its `--- Step n/11 ---` header to
/// the next header or the end screen.
fn step(out: &str, n: u32) -> &str {
    let header = format!("--- Step {n}/11 ---");
    let start = out
        .find(&header)
        .unwrap_or_else(|| panic!("no {header:?} in:\n{out}"));
    let rest = &out[start + header.len()..];
    let end = [rest.find("--- Step "), rest.find("=== Game over")]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(rest.len());
    &rest[..end]
}

/// The fired-event lines (`* <label>`) of `text`, in order.
fn events(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.strip_prefix("* "))
        .collect()
}

/// Everything printed after the last fired event and before the end screen.
fn before_end(out: &str) -> &str {
    let end = out.find("=== Game over").expect("the game ended");
    let last = out[..end].rfind("* ").expect("an event fired");
    &out[last..end]
}

#[test]
fn fixture_validates() {
    let path = fixture();
    let output = Command::new(env!("CARGO_BIN_EXE_tabboz"))
        .args(["validate", path.to_str().expect("UTF-8 path")])
        .output()
        .expect("tabboz exits");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn cycle_wraps_and_announces_the_new_slot() {
    let out = play(SEED_MISS, "rest\nrest\nwalk_past\nq\n");
    for (n, slot) in [(1, 0), (2, 1), (3, 2), (4, 0)] {
        let line = step(&out, n)
            .lines()
            .find(|line| line.starts_with("Time of day "))
            .expect("the slot is shown");
        assert!(line.ends_with(&format!("{slot}/3")), "step {n}: {line}");
    }
    let wrap = step(&out, 3);
    assert!(wrap.contains("  Time of day: 2 -> 0 (-2)\n"), "{wrap}");
    assert_eq!(events(wrap), ["A new day"]);
    // The last slot is reached, the value `max` never is.
    assert!(
        !out.lines()
            .any(|line| line.starts_with("Time of day ") && line.ends_with("3/3")),
        "{out}"
    );
}

#[test]
fn forced_choice_blocks_other_actions_until_answered() {
    let out = play(SEED_MISS, "rest\nrest\nwork\nrest\nwalk_past\nwork\nq\n");
    assert_eq!(events(step(&out, 2)), ["A street musician"]);
    let choice = step(&out, 3);
    assert!(
        choice.contains("Work is not available: a hidden requirement.\n"),
        "{choice}"
    );
    assert!(
        choice.contains("Rest is not available: a hidden requirement.\n"),
        "{choice}"
    );
    // The blocked actions are left out of the menu, numbers unchanged.
    assert!(!choice.contains("  1. Work"), "{choice}");
    assert!(!choice.contains("  2. Rest"), "{choice}");
    assert!(choice.contains("  6. Tip the musician\n"), "{choice}");
    assert!(choice.contains("  7. Walk past\n"), "{choice}");
    assert!(choice.contains("You chose: Walk past\n"), "{choice}");
    // Answering clears the flag: the normal actions are legal again.
    assert!(step(&out, 4).contains("You chose: Work\n"), "{out}");
}

#[test]
fn a_second_encounter_shares_the_pending_stat() {
    let out = play(SEED_MISS, "buy_bike\nwalk_past\nkeep_bike\nq\n");
    assert_eq!(events(step(&out, 1)), ["Bike delivery", "Your neighbour"]);
    let choice = step(&out, 2);
    // Only the neighbour's answers are legal, not the musician's.
    assert!(
        choice.contains("Walk past is not available: a hidden requirement.\n"),
        "{choice}"
    );
    assert!(choice.contains("  8. Lend the bike\n"), "{choice}");
    assert!(choice.contains("You chose: Keep the bike\n"), "{choice}");
    // The musician only waits for the neighbour's encounter to end.
    assert!(events(choice).contains(&"A street musician"), "{choice}");
}

#[test]
fn ending_text_precedes_the_failure_screen() {
    // Health runs out on the musician's slot, then on the neighbour's slot
    // with the bike owned: the guards keep the encounters and the bike's
    // passive silent, so the ending text is the only event.
    let musician_slot = "work\nwork\nwalk_past\nbusk\nwork\n";
    let neighbour_slot = "buy_bike\nkeep_bike\nwalk_past\nwork\n".to_owned()
        + "keep_bike\nwalk_past\nwork\nkeep_bike\nwalk_past\nwork\n";
    for (script, last) in [(musician_slot, 5), (neighbour_slot.as_str(), 10)] {
        let out = play(SEED_MISS, script);
        assert!(out.contains("=== Game over: failure ==="), "{out}");
        assert_eq!(events(step(&out, last)), ["Collapse"], "{out}");
        assert!(
            before_end(&out)
                .starts_with("* Collapse\n  Your legs give way and you sleep for a week.\n"),
            "{out}"
        );
    }
    assert!(step(&play(SEED_MISS, musician_slot), 5).contains("  Time of day: 1 -> 2 (+1)\n"));
}

#[test]
fn ending_text_precedes_the_victory_screen() {
    let out = play(
        SEED_JACKPOT,
        "buy_ticket\nwork\nwalk_past\nwork\nrest\nwalk_past\nwork\nbusk\n",
    );
    let last = step(&out, 8);
    // The musician's slot is reached, but its guard keeps it silent.
    assert!(last.contains("  Time of day: 1 -> 2 (+1)\n"), "{last}");
    assert_eq!(events(last), ["Savings goal"]);
    assert!(
        before_end(&out)
            .starts_with("* Savings goal\n  Your jar is full: you can finally pay the rent.\n"),
        "{out}"
    );
    assert!(out.contains("=== Game over: victory ==="), "{out}");
}

#[test]
fn ending_text_precedes_the_truncation_screen() {
    let out = play(
        SEED_MISS,
        &("rest\nrest\nwalk_past\n".repeat(3) + "rest\nrest\n"),
    );
    let last = step(&out, 11);
    // The last step reaches the musician's slot, but its guard keeps it silent.
    assert!(last.contains("  Time of day: 1 -> 2 (+1)\n"), "{last}");
    assert_eq!(events(last), ["Time is up"]);
    assert!(
        before_end(&out)
            .starts_with("* Time is up\n  The month is over and the jar is still not full.\n"),
        "{out}"
    );
    assert!(out.contains("=== Game over: out of time ==="), "{out}");
}

#[test]
fn countdown_blocks_then_releases() {
    let out = play(SEED_MISS, "busk\nbusk\nrest\nwalk_past\nbusk\nq\n");
    assert!(
        step(&out, 1).contains("  Busking ban: 0 -> 2 (+2)\n"),
        "{out}"
    );
    let blocked = step(&out, 2);
    assert!(
        blocked.contains("Busk in the square is not available: needs Busking ban == 0.\n"),
        "{blocked}"
    );
    assert!(
        step(&out, 3).contains("  Busking ban: 1 -> 0 (-1)\n"),
        "{out}"
    );
    // An action's delta of 3 blocks for 2 turns: busking works again at step 4.
    assert!(
        step(&out, 4).contains("You chose: Busk in the square\n"),
        "{out}"
    );
}

#[test]
fn chance_rolls_both_outcomes_and_clears_its_flag() {
    let miss = play(SEED_MISS, "buy_ticket\nrest\nq\n");
    assert_eq!(events(step(&miss, 1)), ["You throw the ticket away"]);
    assert!(step(&miss, 1).contains("  Cash: 5 -> 4 (-1)\n"), "{miss}");

    let win = play(SEED_JACKPOT, "buy_ticket\nrest\nq\n");
    let first = step(&win, 1);
    assert_eq!(events(first), ["Jackpot", "You throw the ticket away"]);
    assert!(first.contains("  Cash: 5 -> 10 (+5)\n"), "{first}");
    // The flag was cleared: the ticket events stay quiet on the next step.
    assert_eq!(events(step(&win, 2)), ["A street musician"]);
}

#[test]
fn possession_can_be_bought_lost_and_rebought() {
    let out = play(
        SEED_MISS,
        "buy_bike\nlend_bike\nwalk_past\nwork\nbuy_bike\nq\n",
    );
    let bought = step(&out, 1);
    assert!(bought.contains("  Bike: 0 -> 1 (+1)\n"), "{bought}");
    // The passive: a conditional event pays while the bike is owned.
    assert!(events(bought).contains(&"Bike delivery"), "{bought}");
    assert!(step(&out, 2).contains("  Bike: 1 -> 0 (-1)\n"), "{out}");
    assert!(
        !events(step(&out, 4)).contains(&"Bike delivery"),
        "no passive without the bike: {out}"
    );
    // Buying again needs the price: 2 cash after lending, 5 after working.
    assert!(
        step(&out, 4).contains("  5. Buy a bike  (unavailable: needs Cash >= 4)\n"),
        "{out}"
    );
    assert!(step(&out, 5).contains("  Bike: 0 -> 1 (+1)\n"), "{out}");
}

#[test]
fn compound_ending_needs_both_conditions() {
    // Buy the bike, lend it away, then tip the musician twice: cash reaches 0
    // only on the second tip, when the bike is already gone.
    let out = play(
        SEED_MISS,
        "buy_bike\nlend_bike\ntip_musician\nrest\nrest\ntip_musician\n",
    );
    assert!(step(&out, 2).contains("  Bike: 1 -> 0 (-1)\n"), "{out}");
    // Steps 3 to 5: no bike, but cash is still 1, so the game goes on.
    assert!(step(&out, 3).contains("  Cash: 2 -> 1 (-1)\n"), "{out}");
    for n in 1..=5 {
        assert!(
            !events(step(&out, n)).contains(&"Stranded"),
            "step {n}: {out}"
        );
    }
    // Both hold after the second tip: the ending text closes the game.
    let last = step(&out, 6);
    assert!(last.contains("  Cash: 1 -> 0 (-1)\n"), "{last}");
    assert_eq!(events(last), ["A new day", "Stranded"], "{last}");
    assert!(
        before_end(&out).starts_with(
            "* Stranded\n  No coins and no bike: you walk home and give up the flat.\n"
        ),
        "{out}"
    );
    assert!(out.contains("=== Game over: failure ==="), "{out}");
}

#[test]
fn day_countdown_drops_once_per_cycle() {
    let out = play(
        SEED_MISS,
        "night_shift\nnight_shift\nrest\nwalk_past\nnight_shift\nrest\nrest\nwalk_past\nnight_shift\nq\n",
    );
    assert!(step(&out, 1).contains("  Tired: 0 -> 2 (+2)\n"), "{out}");
    // Within a day the countdown keeps its value; it drops by 1 on each step
    // that crosses into a new day.
    for (n, change) in [
        (2, None),
        (3, Some("  Tired: 2 -> 1 (-1)\n")),
        (4, None),
        (5, None),
        (6, Some("  Tired: 1 -> 0 (-1)\n")),
    ] {
        let text = step(&out, n);
        if let Some(change) = change {
            assert_eq!(events(text), ["A new day"], "step {n}: {text}");
            assert!(text.contains(change), "step {n}: {text}");
        } else {
            assert!(!events(text).contains(&"A new day"), "step {n}: {text}");
            assert!(!text.contains("  Tired:"), "step {n}: {text}");
        }
    }
    // Blocked at Tired 2 and at Tired 1.
    for n in [2, 4] {
        let blocked = step(&out, n);
        assert!(
            blocked.contains("Night shift is not available: needs Tired == 0.\n"),
            "step {n}: {blocked}"
        );
    }
    // Two day boundaries later the shift is legal again.
    assert!(step(&out, 7).contains("You chose: Night shift\n"), "{out}");
}

#[test]
fn day_countdown_set_on_the_last_slot_loses_a_day() {
    let out = play(
        SEED_MISS,
        "rest\nrest\nplay_along\nrest\nrest\nplay_along\nwalk_past\nq\n",
    );
    let set = step(&out, 3);
    assert!(set.contains("You chose: Play along till dawn\n"), "{set}");
    // The reset in the same step takes one day off at once: 0 + 2 - 1.
    assert_eq!(events(set), ["A new day"], "{set}");
    assert!(set.contains("  Tired: 0 -> 1 (+1)\n"), "{set}");
    // A single day later the musician is back: still blocked, and the next
    // reset clears the countdown, one day short of the delta.
    let blocked = step(&out, 6);
    assert!(
        blocked.contains("Play along till dawn is not available: needs Tired == 0.\n"),
        "{blocked}"
    );
    assert!(blocked.contains("  Tired: 1 -> 0 (-1)\n"), "{blocked}");
}
