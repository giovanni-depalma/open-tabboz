//! Plays `tests/fixtures/patterns_outcome_deck_fixture.json` through `tabboz play` and
//! checks every outcome, deck, and memory pattern of
//! `docs/scenario-patterns.md`:
//! action with several results, surprise deck, once-only event, cooldown,
//! and losing or winning an item. If a pattern in the fixture (or the engine
//! behavior it relies on) changes, one of these tests fails.
//!
//! Most patterns are random by design, so the tests play the same script
//! with every seed in [`SEEDS`]: a property must hold on every trajectory,
//! and each random result must show up on at least one.

use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// The seeds every random pattern is played with.
const SEEDS: Range<u32> = 0..40;

/// The labels of the members of the `street` deck. The fixture has no
/// independent event, so every fired event is one of them.
const DECK: [&str; 4] = ["Lucky find", "Street band", "Pickpocket", "Gossip"];

/// The texts of the three outcomes of `park`, in list order.
const FINE: &str = "A warden tucks a fine under the seat.";
const NOTHING: &str = "Nobody notices.";
const TOW: &str = "The tow truck takes the scooter away.";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/patterns_outcome_deck_fixture.json")
}

/// Plays the fixture with `seed`, feeding one choice per line of `script`,
/// and returns stdout. The game must exit successfully.
fn play(seed: u32, script: &str) -> String {
    let path = fixture();
    let mut child = Command::new(env!("CARGO_BIN_EXE_tabboz"))
        .args([
            "play",
            path.to_str().expect("UTF-8 path"),
            "--seed",
            &seed.to_string(),
        ])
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

/// Ten walks: the whole episode, with no item and no status.
fn walks(seed: u32) -> String {
    play(seed, &"walk\n".repeat(10))
}

/// The output of step `n` (1-based): from its `--- Step n/10 ---` header to
/// the next header or the end of the output.
fn step(out: &str, n: u32) -> &str {
    let header = format!("--- Step {n}/10 ---");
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

/// The steps (1-based) of a ten-step game in which the event `label` fired.
fn fired_at(out: &str, label: &str) -> Vec<u32> {
    (1..=10)
        .filter(|&n| events(step(out, n)).contains(&label))
        .collect()
}

#[test]
fn fixture_validates() {
    let output = Command::new(env!("CARGO_BIN_EXE_tabboz"))
        .args(["validate", fixture().to_str().expect("UTF-8 path")])
        .output()
        .expect("tabboz exits");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn an_action_outcome_shows_its_text() {
    let mut seen = [false; 3];
    for seed in SEEDS {
        let out = play(seed, "buy_scooter\npark\nq\n");
        let parked = outcome(step(&out, 2));
        let texts: Vec<usize> = [FINE, NOTHING, TOW]
            .iter()
            .enumerate()
            .filter(|(_, text)| parked.contains(*text))
            .map(|(i, _)| i)
            .collect();
        // Every parking has exactly one of the three results.
        assert_eq!(texts.len(), 1, "seed {seed}: {parked}");
        seen[texts[0]] = true;
        // Cash is 7 after the purchase; the scooter pays 1 per step.
        match texts[0] {
            0 => assert!(parked.contains("  Cash: 7 -> 5 (-2)\n"), "{parked}"),
            1 => assert!(parked.contains("  Cash: 7 -> 8 (+1)\n"), "{parked}"),
            // The tow takes the scooter in step 4, before the item passives
            // of step 6: no passive in that step.
            _ => {
                assert!(parked.contains("Items lost: Scooter x1\n"), "{parked}");
                assert!(!parked.contains("Cash:"), "{parked}");
            }
        }
    }
    assert_eq!(
        seen, [true; 3],
        "some result never shows in seeds {SEEDS:?}"
    );
}

#[test]
fn a_status_rules_out_outcomes_through_weight_modifiers() {
    // The permit, applied in step 2, brings the fine and the tow to weight 0
    // while it lasts: every parking in steps 3 to 5 is the empty result.
    for seed in SEEDS {
        let out = play(seed, "buy_scooter\nbuy_permit\npark\npark\npark\nq\n");
        for n in 3..=5 {
            let parked = outcome(step(&out, n));
            assert!(parked.contains(NOTHING), "seed {seed}, step {n}: {parked}");
        }
        assert!(
            step(&out, 5).contains("Statuses expired: Parking permit\n"),
            "seed {seed}: {out}"
        );
    }
}

#[test]
fn a_deck_deals_at_most_one_surprise_per_step() {
    let mut dealt = 0;
    for seed in SEEDS {
        let out = walks(seed);
        for n in 1..=10 {
            let fired = events(step(&out, n));
            assert!(fired.len() <= 1, "seed {seed}, step {n}: {fired:?}");
            assert!(fired.iter().all(|label| DECK.contains(label)), "{fired:?}");
            dealt += fired.len();
        }
    }
    assert!(dealt > 0, "the deck never deals in seeds {SEEDS:?}");
}

#[test]
fn a_deck_member_shows_one_of_its_outcome_texts() {
    const TEXTS: [&str; 3] = [
        "The baker is getting married.",
        "The mayor sold his car.",
        "The bridge closes next week.",
    ];
    let mut seen = [false; 3];
    for seed in SEEDS {
        let out = walks(seed);
        for n in fired_at(&out, "Gossip") {
            let told = step(&out, n);
            let shown: Vec<usize> = (0..3).filter(|&i| told.contains(TEXTS[i])).collect();
            assert_eq!(shown.len(), 1, "seed {seed}, step {n}: {told}");
            assert!(
                told.contains(&format!("* Gossip\n  {}\n", TEXTS[shown[0]])),
                "seed {seed}, step {n}: {told}"
            );
            seen[shown[0]] = true;
        }
    }
    assert_eq!(
        seen, [true; 3],
        "some gossip never shows in seeds {SEEDS:?}"
    );
}

#[test]
fn a_once_event_never_fires_twice() {
    let mut found = 0;
    for seed in SEEDS {
        let out = walks(seed);
        let fired = fired_at(&out, "Lucky find");
        assert!(fired.len() <= 1, "seed {seed}: steps {fired:?}");
        found += fired.len();
    }
    assert!(found > 0, "the once event never fires in seeds {SEEDS:?}");
}

#[test]
fn a_cooldown_event_waits_n_steps() {
    // `cooldown: 2`: after firing in step k, the band can't play in steps
    // k + 1 and k + 2, and can play again from step k + 3.
    let mut shortest = u32::MAX;
    for seed in SEEDS {
        let fired = fired_at(&walks(seed), "Street band");
        for pair in fired.windows(2) {
            let gap = pair[1] - pair[0];
            assert!(gap >= 3, "seed {seed}: steps {fired:?}");
            shortest = shortest.min(gap);
        }
    }
    assert_eq!(shortest, 3, "the band never plays again as soon as allowed");
}

#[test]
fn an_event_takes_an_item_away() {
    let mut found = false;
    for seed in SEEDS {
        let out = walks(seed);
        // The once event gives the phone; only then can it be stolen.
        let gained = fired_at(&out, "Lucky find");
        for n in &gained {
            assert!(
                step(&out, *n).contains("Items gained: Phone x1\n"),
                "seed {seed}: {out}"
            );
        }
        for n in fired_at(&out, "Pickpocket") {
            assert!(gained.iter().any(|g| *g < n), "seed {seed}: {out}");
            assert!(
                step(&out, n).contains("Items lost: Phone x1\n"),
                "seed {seed}: {out}"
            );
            if n < 10 {
                assert!(
                    !screen(step(&out, n + 1)).contains("Phone"),
                    "seed {seed}: {out}"
                );
            }
            found = true;
        }
    }
    assert!(found, "the pickpocket never strikes in seeds {SEEDS:?}");
}

#[test]
fn selling_an_item_pays_and_removes_it() {
    let out = play(0, "buy_scooter\nsell_scooter\nq\n");
    let sold = outcome(step(&out, 2));
    // The sale pays 4, and the scooter lost in step 4 gives no passive.
    assert!(sold.contains("  Cash: 7 -> 11 (+4)\n"), "{sold}");
    assert!(sold.contains("Items lost: Scooter x1\n"), "{sold}");
    let after = screen(step(&out, 3));
    assert!(!after.contains("Scooter x1"), "{after}");
    assert!(
        after.contains("  3. Sell the scooter  (unavailable: needs Scooter owned >= 1)\n"),
        "{after}"
    );
}

#[test]
fn balance_reports_the_deck_rate_quoted_in_the_docs() {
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
        report.contains("\n| random | 29.3 % (2926/10000) |\n"),
        "{report}"
    );
}
