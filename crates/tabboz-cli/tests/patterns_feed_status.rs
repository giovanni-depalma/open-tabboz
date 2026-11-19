//! Plays `tests/fixtures/patterns_feed_status_fixture.json` through `tabboz play` and
//! checks every feed and status pattern of `docs/scenario-patterns.md`:
//! algorithmic feed, free reactions and constrained turns, trend of the day,
//! shadowban with a countermeasure, and passive perks. If a pattern in the
//! fixture (or the engine behavior it relies on) changes, one of these tests
//! fails.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

/// Any seed works for the scripts below: once the anger profile is `>= 1`,
/// only two cards are eligible for the two slots, so the deal is forced.
const SEED: &str = "1";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/patterns_feed_status_fixture.json")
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

/// The output of step `n` (1-based): from its `--- Step n/12 ---` header to
/// the next header or the end of the output.
fn step(out: &str, n: u32) -> &str {
    let header = format!("--- Step {n}/12 ---");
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

/// The screen part of a step: everything before the choice prompt.
fn screen(step: &str) -> &str {
    let end = step.find("Choose an action").unwrap_or(step.len());
    &step[..end]
}

/// The outcome part of a step: everything after the player's choice.
fn outcome(step: &str) -> &str {
    let start = step.find("> You chose: ").unwrap_or(step.len());
    &step[start..]
}

/// The fired-event lines (`* <label>`) of `text`, in order.
fn events(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.strip_prefix("* "))
        .collect()
}

/// The card labels in the `Feed:` block of a step screen, in order.
fn feed(step: &str) -> Vec<&str> {
    screen(step)
        .lines()
        .skip_while(|line| *line != "Feed:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.strip_prefix("  - "))
        .collect()
}

/// The `n` lines `choice\n`, repeated.
fn repeat(choice: &str, n: usize) -> String {
    format!("{choice}\n").repeat(n)
}

/// Writes `scenario` as `<id>.json` in a fresh directory and runs
/// `tabboz validate` on it.
fn validate_variant(scenario: &Value) -> Output {
    let id = scenario["id"].as_str().expect("the variant has an id");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(id);
    // A stale directory from an earlier run is replaced.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir is writable");
    let path = dir.join(format!("{id}.json"));
    fs::write(&path, scenario.to_string()).expect("the variant is writable");
    Command::new(env!("CARGO_BIN_EXE_tabboz"))
        .args(["validate", path.to_str().expect("UTF-8 path")])
        .output()
        .expect("tabboz exits")
}

fn load_fixture() -> Value {
    let text = fs::read_to_string(fixture()).expect("the fixture is readable");
    serde_json::from_str(&text).expect("the fixture is JSON")
}

#[test]
fn fixture_validates() {
    let output = validate_variant(&load_fixture());
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn the_anger_profile_narrows_the_feed() {
    // One talk show raises the hidden profile to 1: the recipe's weight drops
    // to 0, so only the weather and the outrage card are left for two slots.
    let out = play(SEED, "watch_talk_show\nrage_comment\nshare_meme\nq\n");
    for n in 2..=4 {
        assert_eq!(
            feed(step(&out, n)),
            ["Weather forecast", "Cricket-flour crackers"],
            "step {n}"
        );
    }
    // The menu lists only the reactions to the dealt cards: the recipe's is
    // left out, its number skipped.
    let menu = screen(step(&out, 2));
    assert!(menu.contains("  2. Rage comment\n"), "{menu}");
    assert!(!menu.contains("Save the recipe"), "{menu}");
    // The profile is hidden: the player never sees it.
    assert!(!out.contains("Anger profile"), "{out}");
}

#[test]
fn the_recipe_card_is_dealt_only_with_a_calm_profile() {
    let calm = (0..20)
        .any(|seed| feed(step(&play(&seed.to_string(), "q\n"), 1)).contains(&"Grandma's recipe"));
    assert!(calm, "no seed in 0..20 deals the recipe at reset");
}

#[test]
fn free_reactions_stay_legal_on_a_constrained_turn() {
    // Six talk shows spend all the energy; step 7 is on slot 0, so Rest is
    // out of reach too. Only the free reactions are legal.
    let out = play(
        SEED,
        &format!("{}scroll_cricket\nq\n", repeat("watch_talk_show", 6)),
    );
    let menu = screen(step(&out, 7));
    assert!(menu.contains("  1. Scroll on\n"), "{menu}");
    assert!(menu.contains("  4. Scroll on\n"), "{menu}");
    for action in ["Rage comment", "Share a meme", "Watch a talk show"] {
        assert!(
            menu.contains(&format!("{action}  (unavailable: needs Energy >= 1)")),
            "{action}: {menu}"
        );
    }
    // A free reaction still has its engagement cost.
    assert!(
        outcome(step(&out, 7)).contains("  Followers: 5 -> 4 (-1)\n"),
        "{out}"
    );
}

#[test]
fn balance_reports_the_constrained_share_quoted_in_the_docs() {
    let path = fixture();
    let output = Command::new(env!("CARGO_BIN_EXE_tabboz"))
        .args([
            "balance",
            path.to_str().expect("UTF-8 path"),
            "--episodes",
            "1000",
            "--seed",
            "0",
        ])
        .output()
        .expect("tabboz exits");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = String::from_utf8(output.stdout).expect("stdout is UTF-8");
    // `docs/scenario-patterns.md` quotes this line; update both together.
    assert!(
        report.contains("\n| random | 6.9 (822/12000) |\n"),
        "{report}"
    );
}

#[test]
fn feed_loader_rules_are_enforced() {
    // A card whose only reactions have `requires` has no free reaction.
    let mut gated = load_fixture();
    gated["id"] = "patterns_feed_status_gated".into();
    for action in gated["actions"].as_array_mut().expect("actions") {
        if action["id"] == "scroll_cricket" {
            action["requires"] = serde_json::json!([
                { "stat": "energy", "op": ">=", "value": 1 }
            ]);
        }
    }
    let output = validate_variant(&gated);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("cards[1]: no free reaction (an action with card \"cricket_flour\""),
        "{stderr}"
    );

    // With the weather able to drop to 0 and the outrage card starting at 0,
    // no card is always eligible.
    let mut fragile = load_fixture();
    fragile["id"] = "patterns_feed_status_fragile".into();
    fragile["cards"][0]["weight_modifiers"][0]["add"] = (-2).into();
    fragile["cards"][1]["weight"] = 0.into();
    let output = validate_variant(&fragile);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("cards: no card is always eligible"),
        "{stderr}"
    );
}

#[test]
fn the_trend_of_the_day_lasts_one_day() {
    let script = "watch_talk_show\nrage_comment\nrest\n\
                  scroll_weather\nscroll_weather\nrest\n\
                  rage_comment\nq\n";
    let out = play(SEED, script);
    // Day 1 has no trend: no reset has run yet.
    assert!(!screen(step(&out, 2)).contains("Statuses:"), "{out}");
    assert!(
        outcome(step(&out, 2)).contains("  Followers: 5 -> 8 (+3)\n"),
        "{out}"
    );
    // The reset step applies the trend of the new weekday.
    assert_eq!(events(step(&out, 3)), ["A new day", "Trend of the day"]);
    assert!(
        step(&out, 3).contains("Statuses applied: Trend: train strike\n"),
        "{out}"
    );
    // Duration 3 = one day of three slots: it expires on the next reset,
    // where the next trend is applied.
    for (n, left) in [(4, "3 steps"), (5, "2 steps"), (6, "1 step")] {
        assert!(
            screen(step(&out, n)).contains(&format!("Trend: train strike ({left} left)")),
            "step {n}: {out}"
        );
    }
    let wrap = step(&out, 6);
    assert_eq!(
        events(wrap),
        ["A new day", "A new week", "Trend of the day"]
    );
    assert!(
        wrap.contains("Statuses applied: Trend: boiler directive\n"),
        "{wrap}"
    );
    assert!(
        wrap.contains("Statuses expired: Trend: train strike\n"),
        "{wrap}"
    );
    // The boiler directive doubles the followers of outrage reactions.
    assert!(
        outcome(step(&out, 7)).contains("  Followers: 6 -> 12 (+6)\n"),
        "{out}"
    );
}

#[test]
fn the_shadowban_mutes_online_gains_until_bought_off() {
    let out = play(SEED, "spam\nspam\nspam\nbuy_fake_account\nspam\nq\n");
    // The second report applies the shadowban; its own step still pays.
    let flagged = step(&out, 2);
    assert!(flagged.contains("  Followers: 7 -> 9 (+2)\n"), "{flagged}");
    assert_eq!(events(flagged), ["Flagged as spam"]);
    assert!(
        flagged.contains("Statuses applied: Shadowban\n"),
        "{flagged}"
    );
    // From the next step, online followers gains are scaled to 0 (the
    // energy cost is not).
    let muted = outcome(step(&out, 3));
    assert!(!muted.contains("Followers:"), "{muted}");
    assert!(muted.contains("  Energy: 4 -> 3 (-1)\n"), "{muted}");
    // The countermeasure: its own effects apply at once, and the clear ends
    // the shadowban from the next step.
    let bought = step(&out, 4);
    assert!(
        screen(bought).contains("  9. Buy a fake account\n"),
        "{bought}"
    );
    assert!(bought.contains("  Followers: 9 -> 0 (-9)\n"), "{bought}");
    assert!(bought.contains("  Cash: 10 -> 5 (-5)\n"), "{bought}");
    assert!(bought.contains("Statuses cleared: Shadowban\n"), "{bought}");
    assert!(
        outcome(step(&out, 5)).contains("  Followers: 0 -> 2 (+2)\n"),
        "{out}"
    );
}

#[test]
fn the_countermeasure_needs_the_shadowban() {
    let out = play(SEED, "q\n");
    assert!(
        out.contains("  9. Buy a fake account  (unavailable: needs Shadowban status >= 1)\n"),
        "{out}"
    );
}

#[test]
fn a_perk_unlocks_at_a_threshold_and_scales_an_event() {
    let out = play(SEED, "park\npark\npark\npark\nq\n");
    // Before the perk, every parking is fined.
    assert_eq!(events(step(&out, 1)), ["Parking fine"]);
    // The second parking unlocks the perk, but is still fined: the status
    // acts from the next step.
    let unlock = step(&out, 2);
    assert_eq!(
        events(unlock),
        ["Parking fine", "Perk unlocked: quantum parker"]
    );
    assert!(
        unlock.contains("Statuses applied: Quantum parker\n"),
        "{unlock}"
    );
    // From then on the fine's probability is scaled to 0, and the perk is
    // never applied again.
    for n in 3..=4 {
        let later = step(&out, n);
        assert!(
            screen(later).contains("Quantum parker (permanent)"),
            "step {n}: {later}"
        );
        assert!(
            !events(later).contains(&"Parking fine"),
            "step {n}: {later}"
        );
        assert!(!later.contains("Perk unlocked"), "step {n}: {later}");
        assert!(!outcome(later).contains("Cash:"), "step {n}: {later}");
    }
    // Step 4 is on the train-strike day: the drive action costs no energy.
    assert!(!outcome(step(&out, 4)).contains("Energy:"), "{out}");
}

#[test]
fn reports_during_the_shadowban_refresh_it() {
    let out = play(SEED, &format!("{}q\n", repeat("spam", 5)));
    // Steps 3 and 4 report twice under the ban: it is applied again, from
    // a full duration.
    let again = step(&out, 4);
    assert_eq!(events(again), ["Flagged as spam"]);
    assert!(again.contains("Statuses applied: Shadowban\n"), "{again}");
    assert!(
        screen(step(&out, 5)).contains("Shadowban (3 steps left)"),
        "{out}"
    );
    assert!(!outcome(step(&out, 5)).contains("Followers:"), "{out}");
}
