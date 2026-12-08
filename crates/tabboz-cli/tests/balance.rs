//! Integration tests for `tabboz balance`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// 90 steps; `rest` (+1 health) and `work` (-2 health, +10 gold); a theft
/// event that needs gold; failure at 0 health, victory at 100 gold.
fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/balance_fixture.json")
}

fn balance(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tabboz"))
        .arg("balance")
        .args(args)
        .output()
        .expect("the tabboz binary built by cargo must be runnable")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

fn report(extra: &[&str]) -> Value {
    report_of(&fixture(), extra)
}

fn report_of(path: &Path, extra: &[&str]) -> Value {
    let mut args = vec![path.to_str().expect("UTF-8 path"), "--json"];
    args.extend_from_slice(extra);
    let output = balance(&args);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    serde_json::from_str(&stdout(&output)).expect("--json prints one JSON document")
}

fn policy<'a>(report: &'a Value, name: &str) -> &'a Value {
    report["policies"]
        .as_array()
        .expect("policies is an array")
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no policy {name}"))
}

fn check<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["checks"]
        .as_array()
        .expect("checks is an array")
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no check {id}"))
}

#[test]
fn same_arguments_give_byte_identical_output() {
    let path = fixture();
    let path = path.to_str().expect("UTF-8 path");
    for format in [&[][..], &["--json"][..]] {
        let mut args = vec![path, "--episodes", "200", "--seed", "7"];
        args.extend_from_slice(format);
        let first = balance(&args);
        let second = balance(&args);
        assert!(first.status.success(), "stderr: {}", stderr(&first));
        assert!(!first.stdout.is_empty());
        assert_eq!(first.stdout, second.stdout, "format {format:?}");
    }
}

#[test]
fn the_seed_changes_the_random_rollouts() {
    let a = report(&["--episodes", "100", "--seed", "1"]);
    let b = report(&["--episodes", "100", "--seed", "2"]);
    assert_ne!(policy(&a, "random"), policy(&b, "random"));
}

#[test]
fn runs_random_and_one_greedy_policy_per_action() {
    let report = report(&["--episodes", "50"]);
    let names: Vec<&str> = report["policies"]
        .as_array()
        .expect("an array")
        .iter()
        .map(|p| p["name"].as_str().expect("a name"))
        .collect();
    assert_eq!(names, ["random", "greedy:rest", "greedy:work"]);
    assert_eq!(report["scenario"], "balance_fixture");
    assert_eq!(report["episodes"], 50);
    assert_eq!(report["seed"], "0");
    for p in report["policies"].as_array().expect("an array") {
        let total = p["wins"].as_u64().expect("count")
            + p["losses"].as_u64().expect("count")
            + p["truncations"].as_u64().expect("count");
        assert_eq!(total, 50, "{}", p["name"]);
    }
}

#[test]
fn greedy_work_always_loses_in_three_steps() {
    let report = report(&["--episodes", "20"]);
    let work = policy(&report, "greedy:work");
    assert_eq!(work["losses"], 20);
    assert_eq!(work["loss_rate"], 1.0);
    assert_eq!(work["mean_length"], 3.0);
    assert_eq!(work["median_length"], 3.0);
    assert_eq!(work["steps"], 60);
    let health = &work["stats"][1];
    assert_eq!(health["id"], "health");
    assert_eq!(health["mean_final"], 0.0);
    // 5 -> 3 -> 1 -> 0: one step in three at the minimum.
    assert_eq!(health["pinned_min_steps"], 20);
}

#[test]
fn greedy_rest_truncates_with_health_pinned_and_no_eligible_event() {
    let report = report(&["--episodes", "10"]);
    let rest = policy(&report, "greedy:rest");
    assert_eq!(rest["truncations"], 10);
    assert_eq!(rest["truncation_rate"], 1.0);
    assert_eq!(rest["median_length"], 90.0);
    let health = &rest["stats"][1];
    // Health reaches its maximum of 10 on step 5 and stays there.
    assert_eq!(health["pinned_max_steps"], 860);
    assert_eq!(health["mean_final"], 10.0);
    let theft = &rest["events"][0];
    assert_eq!(theft["id"], "theft");
    assert_eq!(theft["eligible_steps"], 0);
    assert_eq!(theft["fired"], 0);
    assert_eq!(theft["trigger_rate"], Value::Null);
}

#[test]
fn event_rate_counts_only_steps_where_the_conditions_held() {
    let report = report(&["--episodes", "300"]);
    let random = policy(&report, "random");
    let theft = &random["events"][0];
    let eligible = theft["eligible_steps"].as_u64().expect("count");
    let fired = theft["fired"].as_u64().expect("count");
    assert!(eligible > 0 && eligible < random["steps"].as_u64().expect("count"));
    let rate = theft["trigger_rate"].as_f64().expect("a rate");
    assert!((rate - 0.2).abs() < 0.03, "rate {rate} for probability 0.2");
    #[expect(clippy::cast_precision_loss, reason = "small counts, exact as doubles")]
    let expected = fired as f64 / eligible as f64;
    #[expect(clippy::float_cmp, reason = "the report holds the exact quotient")]
    let exact = rate == expected;
    assert!(exact, "rate {rate}, fired/eligible {expected}");
}

#[test]
fn checks_cover_every_threshold() {
    let report = report(&["--episodes", "100"]);
    let ids: Vec<&str> = report["checks"]
        .as_array()
        .expect("an array")
        .iter()
        .map(|c| c["id"].as_str().expect("an id"))
        .collect();
    assert_eq!(
        ids,
        [
            "random_not_trivial",
            "winnable",
            "no_dominant_action",
            "not_instant",
            "event_rate:theft",
            "stat_not_pinned:clock",
            "stat_not_pinned:health",
            "stat_not_pinned:gold",
        ]
    );
    // Greedy `rest` never wins and greedy `work` always loses, so whether
    // the game is winnable depends on the random policy alone.
    let random_wins = policy(&report, "random")["wins"].as_u64().expect("count");
    let winnable = if random_wins > 0 { "pass" } else { "fail" };
    assert_eq!(check(&report, "winnable")["result"], winnable);
    assert_eq!(check(&report, "no_dominant_action")["result"], "pass");
    // The random policy loses fast on this fixture: a median of 7 steps is
    // below 10 % of 90.
    assert_eq!(check(&report, "not_instant")["result"], "fail");
    assert_eq!(report["passed"], false);
    let theft = check(&report, "event_rate:theft");
    assert_eq!(theft["result"], "pass", "{theft}");
}

/// The patterns fixture of `docs/scenario-patterns.md`: nine
/// `probability: 1` events, `jackpot` at 0.5, three `0..1` stats (`bike`,
/// `ticket`, `ending`), and wider ones, `pending` and `tired` (`0..2`)
/// included.
#[test]
fn pattern_bookkeeping_is_not_applicable() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/patterns_fixture.json");
    let report = report_of(&path, &["--episodes", "50"]);
    let result = |id: &str| check(&report, id)["result"].as_str().expect("a result");
    for event in [
        "new_day",
        "bike_delivery",
        "ticket_discarded",
        "musician",
        "neighbour",
        "collapse",
        "stranded",
        "savings_goal",
        "time_up",
    ] {
        assert_eq!(
            result(&format!("event_rate:{event}")),
            "not_applicable",
            "{event}"
        );
    }
    assert_ne!(result("event_rate:jackpot"), "not_applicable");
    for stat in ["bike", "ticket", "ending"] {
        assert_eq!(
            result(&format!("stat_not_pinned:{stat}")),
            "not_applicable",
            "{stat}"
        );
    }
    for stat in ["slot", "cash", "health", "ban", "pending", "turns", "tired"] {
        assert_ne!(
            result(&format!("stat_not_pinned:{stat}")),
            "not_applicable",
            "{stat}"
        );
    }
    for c in report["checks"].as_array().expect("an array") {
        assert!(c.get("passed").is_none(), "per-check `passed` is gone: {c}");
    }
}

#[test]
fn markdown_report_has_the_summary_table_and_checks() {
    let path = fixture();
    let output = balance(&[path.to_str().expect("UTF-8 path"), "--episodes", "10"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.starts_with("### Balance report — `balance_fixture`\n"),
        "{text}"
    );
    assert!(
        text.contains("- Episodes per policy: 10 (seeds 0..9)\n"),
        "{text}"
    );
    assert!(
        text.contains("| Policy | Win % | Loss % | Trunc % | Mean len | Median len |\n"),
        "{text}"
    );
    assert!(
        text.contains("| greedy:work | 0.0 | 100.0 | 0.0 | 3.0 | 3.0 |\n"),
        "{text}"
    );
    assert!(text.contains("| greedy:rest | n/a (0/0) |\n"), "{text}");
    assert!(
        text.contains("| Check | Threshold | Result | Detail |\n"),
        "{text}"
    );
    assert!(text.ends_with('\n'));

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/patterns_fixture.json");
    let output = balance(&[path.to_str().expect("UTF-8 path"), "--episodes", "10"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("| Stats aren't pinned (`bike`) | at min or max on <= 80.0 % of random steps | N/A | two-value stat: always at min or max |\n"),
        "{text}"
    );
}

#[test]
fn rejects_an_invalid_scenario() {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("balance_broken.json");
    std::fs::write(&path, "{").expect("the fixture can be written");
    let output = balance(&[path.to_str().expect("UTF-8 path")]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).is_empty());
    assert!(
        stderr(&output).starts_with(&format!("{}: ", path.display())),
        "{}",
        stderr(&output)
    );
}

#[test]
fn rejects_zero_episodes() {
    let path = fixture();
    let output = balance(&[path.to_str().expect("UTF-8 path"), "--episodes", "0"]);
    assert_eq!(output.status.code(), Some(2), "clap usage error");
    assert!(stdout(&output).is_empty());
}

/// 4 steps, a two-slot feed: `post` is always dealt, `ad` only at a mood
/// of 7 or more. `like` (on `post`, +1 mood, applies the 2-step `buzz`), `skip`
/// (on `ad`), and the static `rest` (needs mood >= 6, -1 mood, applies the
/// hidden permanent `rested`).
fn feed_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/balance_feed.json")
}

/// The `field` of the entry with the given `id` in the policy's `list`.
fn metric(policy: &Value, list: &str, id: &str, field: &str) -> Value {
    policy[list]
        .as_array()
        .unwrap_or_else(|| panic!("{list} is an array"))
        .iter()
        .find(|entry| entry["id"] == id)
        .unwrap_or_else(|| panic!("no {list} entry {id}"))[field]
        .clone()
}

#[test]
fn reports_deal_rate_uptime_and_constrained_turns_before_each_step() {
    let report = report_of(&feed_fixture(), &["--episodes", "10"]);
    // Mood before the four steps: 5, 6, 5, 6. `rest` is illegal at 5, where
    // `like` is the only legal action: steps 1 and 3 are constrained. Buzz
    // is active from step 2 on, `rested` from step 3 on; `ad` is never dealt.
    let rest = policy(&report, "greedy:rest");
    assert_eq!(rest["steps"], 40);
    assert_eq!(metric(rest, "cards", "post", "dealt_steps"), 40);
    assert_eq!(metric(rest, "cards", "post", "deal_rate"), 1.0);
    assert_eq!(metric(rest, "cards", "ad", "dealt_steps"), 0);
    assert_eq!(metric(rest, "cards", "ad", "deal_rate"), 0.0);
    assert_eq!(metric(rest, "statuses", "buzz", "active_steps"), 30);
    assert_eq!(metric(rest, "statuses", "buzz", "uptime"), 0.75);
    assert_eq!(metric(rest, "statuses", "rested", "active_steps"), 20);
    assert_eq!(metric(rest, "statuses", "rested", "uptime"), 0.5);
    assert_eq!(rest["constrained_steps"], 20);
    assert_eq!(rest["constrained_rate"], 0.5);
    // Mood before the four steps: 5, 6, 7, 8. `ad` is dealt at 7 and 8; the
    // deal after the last step is never seen, so it isn't counted.
    let like = policy(&report, "greedy:like");
    assert_eq!(metric(like, "cards", "ad", "dealt_steps"), 20);
    assert_eq!(metric(like, "cards", "ad", "deal_rate"), 0.5);
    assert_eq!(metric(like, "statuses", "buzz", "active_steps"), 30);
    assert_eq!(metric(like, "statuses", "rested", "active_steps"), 0);
    assert_eq!(like["constrained_steps"], 10);
    assert_eq!(like["constrained_rate"], 0.25);
    // Every policy gets the metrics, the random one included.
    let random = policy(&report, "random");
    assert_eq!(metric(random, "cards", "post", "deal_rate"), 1.0);
    assert_eq!(random["constrained_steps"], 16);
}

#[test]
fn feed_and_status_metrics_appear_only_when_declared() {
    let plain = report(&["--episodes", "5"]);
    for p in plain["policies"].as_array().expect("an array") {
        for key in ["cards", "statuses", "constrained_steps", "constrained_rate"] {
            assert!(
                p.get(key).is_none(),
                "{key} without a feed or statuses: {p}"
            );
        }
    }
    let path = fixture();
    let output = balance(&[path.to_str().expect("UTF-8 path"), "--episodes", "5"]);
    let text = stdout(&output);
    for heading in ["Card deal rates", "Status uptime", "Constrained turns"] {
        assert!(
            !text.contains(heading),
            "{heading} without a feed or statuses: {text}"
        );
    }

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/play_feed.json");
    let with_feed = report_of(&path, &["--episodes", "5"]);
    let random = policy(&with_feed, "random");
    let ids = |list: &str| -> Vec<String> {
        random[list]
            .as_array()
            .unwrap_or_else(|| panic!("{list} is an array"))
            .iter()
            .map(|e| e["id"].as_str().expect("an id").to_owned())
            .collect()
    };
    assert_eq!(ids("cards"), ["cat_photo", "gadget_ad", "rumor"]);
    // Hidden statuses are reported too: this is a designer's tool.
    assert_eq!(ids("statuses"), ["buzz", "verified", "tracked"]);
    // The static actions are always legal: no step is constrained.
    assert_eq!(random["constrained_steps"], 0);
}

#[test]
fn markdown_report_has_the_feed_and_status_tables() {
    let path = feed_fixture();
    let output = balance(&[path.to_str().expect("UTF-8 path"), "--episodes", "10"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains(
            "\nCard deal rates (steps with the card in the feed, %):\n\n| Policy | post | ad |\n"
        ),
        "{text}"
    );
    assert!(text.contains("| greedy:rest | 100.0 | 0.0 |\n"), "{text}");
    assert!(
        text.contains(
            "\nStatus uptime (steps with the status active, %; hidden statuses included):\n\n| Policy | buzz | rested |\n"
        ),
        "{text}"
    );
    assert!(text.contains("| greedy:rest | 75.0 | 50.0 |\n"), "{text}");
    assert!(
        text.contains("\nConstrained turns (steps where only free reactions are legal):\n\n| Policy | Constrained % |\n"),
        "{text}"
    );
    assert!(text.contains("| greedy:like | 25.0 (10/40) |\n"), "{text}");
}

/// 4 steps, `mood` from 5. `cheer` (+1, then outcome +1 at weight 3 or -1 at
/// weight 1) and `sulk` (-1, both outcome weights always `0`). Independent
/// `breeze` (0.2); decks `street` (probability 1, `parade` with two
/// outcomes), `never` (probability 0, `fog`), `night` (0.5, needs mood >= 7,
/// `owl`) and `empty` (0.3, `ghost` needs mood > 10: never a candidate).
fn outcomes_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/balance_outcomes.json")
}

/// The entry of the policy's `outcomes` list for the given source and id.
fn outcome_entry<'a>(policy: &'a Value, source: &str, id: &str) -> &'a Value {
    policy["outcomes"]
        .as_array()
        .expect("outcomes is an array")
        .iter()
        .find(|e| e["source"] == source && e["id"] == id)
        .unwrap_or_else(|| panic!("no outcome entry {source} {id}"))
}

#[test]
fn reports_outcome_rates_for_every_source_that_declares_outcomes() {
    let report = report_of(&outcomes_fixture(), &["--episodes", "10"]);
    let sulk = policy(&report, "greedy:sulk");
    let sources: Vec<(&str, &str)> = sulk["outcomes"]
        .as_array()
        .expect("an array")
        .iter()
        .map(|e| {
            (
                e["source"].as_str().expect("a source"),
                e["id"].as_str().expect("an id"),
            )
        })
        .collect();
    assert_eq!(
        sources,
        [("action", "cheer"), ("action", "sulk"), ("event", "parade")]
    );
    // Every weight of `sulk` is 0: no outcome is ever chosen.
    let entry = outcome_entry(sulk, "action", "sulk");
    assert_eq!(entry["occurrences"], 40);
    assert_eq!(entry["chosen"], serde_json::json!([0, 0]));
    assert_eq!(entry["none"], 40);
    assert_eq!(entry["rates"], serde_json::json!([0.0, 0.0]));
    assert_eq!(entry["none_rate"], 1.0);
    // `cheer` is never taken: no rate.
    let entry = outcome_entry(sulk, "action", "cheer");
    assert_eq!(entry["occurrences"], 0);
    assert_eq!(entry["rates"], Value::Null);
    assert_eq!(entry["none_rate"], Value::Null);
    // `parade` is dealt on every step and always chooses an outcome.
    let entry = outcome_entry(sulk, "event", "parade");
    assert_eq!(entry["occurrences"], 40);
    assert_eq!(entry["none"], 0);
    let chosen: u64 = entry["chosen"]
        .as_array()
        .expect("an array")
        .iter()
        .map(|c| c.as_u64().expect("a count"))
        .sum();
    assert_eq!(chosen, 40);

    let many = report_of(&outcomes_fixture(), &["--episodes", "300"]);
    let random = policy(&many, "random");
    let cheer = outcome_entry(random, "action", "cheer");
    let rate = cheer["rates"][0].as_f64().expect("a rate");
    assert!((rate - 0.75).abs() < 0.05, "rate {rate} for weight 3 of 4");
    assert_eq!(cheer["none"], 0);
}

#[test]
fn reports_deck_deal_rates_over_steps_with_a_candidate() {
    let report = report_of(&outcomes_fixture(), &["--episodes", "10"]);
    let sulk = policy(&report, "greedy:sulk");
    let deck = |id: &str, field: &str| metric(sulk, "decks", id, field);
    assert_eq!(deck("street", "candidate_steps"), 40);
    assert_eq!(deck("street", "dealt_steps"), 40);
    assert_eq!(deck("street", "deal_rate"), 1.0);
    assert_eq!(deck("never", "candidate_steps"), 40);
    assert_eq!(deck("never", "dealt_steps"), 0);
    assert_eq!(deck("never", "deal_rate"), 0.0);
    // Mood only falls under `sulk`: the night deck never has a candidate.
    assert_eq!(deck("night", "candidate_steps"), 0);
    assert_eq!(deck("night", "deal_rate"), Value::Null);
    assert_eq!(deck("empty", "candidate_steps"), 0);
    assert_eq!(deck("empty", "dealt_steps"), 0);

    let many = report_of(&outcomes_fixture(), &["--episodes", "300"]);
    let random = policy(&many, "random");
    let candidates = metric(random, "decks", "night", "candidate_steps")
        .as_u64()
        .expect("a count");
    assert!(candidates > 0, "mood reaches 7 under random");
    let rate = metric(random, "decks", "night", "deal_rate")
        .as_f64()
        .expect("a rate");
    assert!((rate - 0.5).abs() < 0.1, "rate {rate} for probability 0.5");
}

#[test]
fn decks_are_judged_as_a_whole_and_their_members_are_not() {
    let report = report_of(&outcomes_fixture(), &["--episodes", "100"]);
    let ids: Vec<&str> = report["checks"]
        .as_array()
        .expect("an array")
        .iter()
        .map(|c| c["id"].as_str().expect("an id"))
        .collect();
    assert_eq!(
        ids,
        [
            "random_not_trivial",
            "winnable",
            "no_dominant_action",
            "not_instant",
            "event_rate:breeze",
            "deck_rate:street",
            "deck_rate:never",
            "deck_rate:night",
            "deck_rate:empty",
            "stat_not_pinned:mood",
        ]
    );
    assert_eq!(
        check(&report, "deck_rate:street")["result"],
        "not_applicable"
    );
    assert_eq!(
        check(&report, "deck_rate:never")["result"],
        "not_applicable"
    );
    assert_eq!(
        check(&report, "deck_rate:night")["result"],
        "fail",
        "about 50 %"
    );
    let empty = check(&report, "deck_rate:empty");
    assert_eq!(empty["result"], "fail");
    assert_eq!(empty["detail"], "no member was a candidate under random");
    // Member rates stay informational.
    let random = policy(&report, "random");
    assert_eq!(metric(random, "events", "parade", "trigger_rate"), 1.0);
}

#[test]
fn markdown_report_has_the_outcome_and_deck_tables() {
    let path = outcomes_fixture();
    let output = balance(&[path.to_str().expect("UTF-8 path"), "--episodes", "10"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("\nOutcome rates (share of times each outcome was chosen; `none` when every weight was 0):\n\n| Policy | Source | Rates |\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "| greedy:sulk | action `sulk` | #0 0.0 % · #1 0.0 % · none 100.0 % (n=40) |\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("| greedy:sulk | action `cheer` | n/a (n=0) |\n"),
        "{text}"
    );
    assert!(
        text.contains("\nDeck deal rates (steps where a member fired / steps with at least one candidate):\n\n| Policy | street | never | night | empty |\n"),
        "{text}"
    );
    assert!(
        text.contains("| greedy:sulk | 100.0 % (40/40) | 0.0 % (0/40) | n/a (0/0) | n/a (0/0) |\n"),
        "{text}"
    );
    assert!(
        text.contains("| Events matter but don't dominate (`street`) | 1.0-40.0 % of steps where the deck has a candidate | N/A | deck always deals when it has a candidate (40/40) |\n"),
        "{text}"
    );
}

#[test]
fn reports_without_outcomes_or_decks_have_no_outcome_or_deck_metrics() {
    for (path, episodes) in [
        (fixture(), "5"),
        (feed_fixture(), "5"),
        (
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/play_feed.json"),
            "5",
        ),
    ] {
        let report = report_of(&path, &["--episodes", episodes]);
        for p in report["policies"].as_array().expect("an array") {
            for key in ["outcomes", "decks"] {
                assert!(p.get(key).is_none(), "{key} in {}: {p}", path.display());
            }
        }
        for c in report["checks"].as_array().expect("an array") {
            let id = c["id"].as_str().expect("an id");
            assert!(!id.starts_with("deck_rate:"), "{id}");
        }
        let output = balance(&[path.to_str().expect("UTF-8 path"), "--episodes", episodes]);
        let text = stdout(&output);
        for heading in ["Outcome rates", "Deck deal rates"] {
            assert!(!text.contains(heading), "{heading} in {}", path.display());
        }
    }
}

/// 60 steps; `ping` and `pong` must alternate (20 pongs win), and the
/// always-legal `fumble` loses at once, so no policy wins by chance.
fn witness_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/balance_witness.json")
}

/// A record of `balance_witness` made with `tabboz play --record`: `victory`
/// (seed 5, 40 steps) or `failure` (seed 9, `ping` then `fumble`).
fn witness_record(outcome: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "tests/fixtures/balance_witness_{outcome}.record.json"
    ))
}

/// Writes `record` with `edit` applied to a temporary file.
fn edited_record(name: &str, record: &Path, edit: impl FnOnce(&mut Value)) -> PathBuf {
    let text = std::fs::read_to_string(record).expect("the record can be read");
    let mut value: Value = serde_json::from_str(&text).expect("the record is JSON");
    edit(&mut value);
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, value.to_string()).expect("the record can be written");
    path
}

fn witness_report(witnesses: &[&Path]) -> Value {
    let mut args = vec!["--episodes", "50"];
    for w in witnesses {
        args.extend(["--witness", w.to_str().expect("UTF-8 path")]);
    }
    report_of(&witness_fixture(), &args)
}

#[test]
fn without_witnesses_no_policy_wins_the_witness_fixture() {
    let report = witness_report(&[]);
    for p in report["policies"].as_array().expect("an array") {
        assert_eq!(p["wins"], 0, "{}", p["name"]);
    }
    assert_eq!(check(&report, "winnable")["result"], "fail");
    assert!(report.get("witnesses").is_none(), "{report}");
}

#[test]
fn a_victory_witness_makes_the_game_winnable() {
    let victory = witness_record("victory");
    let report = witness_report(&[&victory]);
    let winnable = check(&report, "winnable");
    assert_eq!(winnable["result"], "pass");
    assert_eq!(
        winnable["threshold"],
        "some policy has win rate > 0 %, or a witness ends in victory"
    );
    let detail = winnable["detail"].as_str().expect("a detail");
    assert!(
        detail.contains(&format!("witness {} (seed 5, 40 steps)", victory.display())),
        "{detail}"
    );
    assert_eq!(
        report["witnesses"],
        serde_json::json!([{
            "path": victory.display().to_string(),
            "seed": "5",
            "steps": 40,
            "status": "victory",
        }])
    );
}

#[test]
fn a_non_victory_witness_is_listed_but_does_not_count() {
    let failure = witness_record("failure");
    let report = witness_report(&[&failure]);
    assert_eq!(check(&report, "winnable")["result"], "fail");
    let witnesses = report["witnesses"].as_array().expect("an array");
    assert_eq!(witnesses.len(), 1);
    assert_eq!(witnesses[0]["status"], "failure");
    assert_eq!(witnesses[0]["steps"], 2);

    let output = balance(&[
        witness_fixture().to_str().expect("UTF-8 path"),
        "--episodes",
        "5",
        "--witness",
        failure.to_str().expect("UTF-8 path"),
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("\nWitnesses:\n\n| Witness | Seed | Steps | Status |\n|---------|------|-------|--------|\n"),
        "{text}"
    );
    assert!(
        text.contains(&format!("| {} | 9 | 2 | failure |\n", failure.display())),
        "{text}"
    );
}

#[test]
fn markdown_report_has_no_witness_table_without_witnesses() {
    let output = balance(&[
        witness_fixture().to_str().expect("UTF-8 path"),
        "--episodes",
        "5",
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(!stdout(&output).contains("Witnesses"));
}

/// Runs `balance` on the witness fixture with one bad witness and checks
/// that it exits with 1, printing nothing on stdout and `<path>: <reason>`.
fn assert_rejected(witness: &Path, reason: &str) {
    let output = balance(&[
        witness_fixture().to_str().expect("UTF-8 path"),
        "--episodes",
        "5",
        "--witness",
        witness_record("victory").to_str().expect("UTF-8 path"),
        "--witness",
        witness.to_str().expect("UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).is_empty(), "{}", stdout(&output));
    let expected = format!("{}: {reason}", witness.display());
    assert!(stderr(&output).contains(&expected), "{}", stderr(&output));
}

#[test]
fn a_witness_recorded_on_another_scenario_is_rejected() {
    let other = edited_record("witness_other.json", &witness_record("victory"), |r| {
        r["scenario"] = "balance_fixture".into();
    });
    assert_rejected(
        &other,
        "recorded for scenario \"balance_fixture\", not \"balance_witness\"",
    );
}

#[test]
fn a_witness_whose_final_state_differs_is_rejected() {
    let mismatch = edited_record("witness_mismatch.json", &witness_record("victory"), |r| {
        r["final_state"]["stats"][1] = 19.into();
    });
    assert_rejected(&mismatch, "final state differs from the recording");
}

#[test]
fn a_witness_with_an_illegal_action_is_rejected() {
    let illegal = edited_record("witness_illegal.json", &witness_record("victory"), |r| {
        r["actions"][0] = "pong".into();
    });
    assert_rejected(&illegal, "actions[0]: ");
}

#[test]
fn a_witness_that_does_not_load_is_rejected() {
    let missing = Path::new(env!("CARGO_TARGET_TMPDIR")).join("witness_missing.json");
    let _ = std::fs::remove_file(&missing);
    assert_rejected(&missing, "cannot read file: ");
}

fn policy_names(report: &Value) -> Vec<&str> {
    report["policies"]
        .as_array()
        .expect("an array")
        .iter()
        .map(|p| p["name"].as_str().expect("a name"))
        .collect()
}

#[test]
fn a_rollout_policy_is_an_extra_row_with_its_own_episode_budget() {
    let report = report(&[
        "--episodes",
        "30",
        "--policy",
        "rollout:2x5",
        "--rollout-episodes",
        "6",
    ]);
    assert_eq!(
        policy_names(&report),
        ["random", "greedy:rest", "greedy:work", "rollout:2x5"]
    );
    assert_eq!(report["episodes"], 30);
    assert_eq!(report["rollout_episodes"], 6);
    let rollout = policy(&report, "rollout:2x5");
    assert_eq!(rollout["episodes"], 6);
    assert_eq!(rollout["greedy_action"], Value::Null);
    assert_eq!(rollout["rollout"]["samples"], 2);
    assert_eq!(rollout["rollout"]["depth"], 5);
    let total = rollout["wins"].as_u64().expect("count")
        + rollout["losses"].as_u64().expect("count")
        + rollout["truncations"].as_u64().expect("count");
    assert_eq!(total, 6);
}

#[test]
fn rollout_episodes_default_to_twenty_and_policies_repeat() {
    let report = report(&[
        "--episodes",
        "5",
        "--policy",
        "rollout:1x0",
        "--policy",
        "rollout:2x3",
        "--policy",
        "rollout:01x0",
    ]);
    assert_eq!(
        policy_names(&report)[3..],
        ["rollout:1x0", "rollout:2x3"],
        "a repeated spec is listed once"
    );
    assert_eq!(report["rollout_episodes"], 20);
    assert_eq!(policy(&report, "rollout:1x0")["episodes"], 20);
    assert_eq!(policy(&report, "rollout:2x3")["episodes"], 20);
}

#[test]
fn rollout_policies_leave_the_default_report_and_the_checks_unchanged() {
    let plain = report(&["--episodes", "40", "--seed", "3"]);
    assert!(plain.get("rollout_episodes").is_none(), "{plain}");
    for p in plain["policies"].as_array().expect("an array") {
        assert!(p.get("rollout").is_none() && p.get("episodes").is_none());
    }
    let mut with = report(&[
        "--episodes",
        "40",
        "--seed",
        "3",
        "--policy",
        "rollout:2x5",
        "--rollout-episodes",
        "5",
    ]);
    let object = with.as_object_mut().expect("an object");
    object.remove("rollout_episodes");
    object["policies"]
        .as_array_mut()
        .expect("an array")
        .retain(|p| p["name"] != "rollout:2x5");
    assert_eq!(with, plain);
}

#[test]
fn rollout_reports_are_deterministic() {
    let path = fixture();
    let path = path.to_str().expect("UTF-8 path");
    for format in [&[][..], &["--json"][..]] {
        let mut args = vec![
            path,
            "--episodes",
            "5",
            "--policy",
            "rollout:3x8",
            "--rollout-episodes",
            "8",
        ];
        args.extend_from_slice(format);
        let first = balance(&args);
        let second = balance(&args);
        assert!(first.status.success(), "stderr: {}", stderr(&first));
        assert_eq!(first.stdout, second.stdout, "format {format:?}");
    }
}

#[test]
fn a_rollout_policy_beats_random_when_the_reward_shows_the_way() {
    // Gold is the only weighted stat, and working at low health ends the
    // game with the failure penalty: a lookahead learns to rest first.
    let report = report(&[
        "--episodes",
        "50",
        "--policy",
        "rollout:4x10",
        "--rollout-episodes",
        "50",
    ]);
    let random = policy(&report, "random")["win_rate"]
        .as_f64()
        .expect("rate");
    let rollout = policy(&report, "rollout:4x10")["win_rate"]
        .as_f64()
        .expect("rate");
    assert!(rollout > random, "rollout {rollout} vs random {random}");
}

#[test]
fn markdown_report_marks_rollout_policies_as_informational() {
    let path = fixture();
    let path = path.to_str().expect("UTF-8 path");
    let plain = balance(&[path, "--episodes", "5"]);
    assert!(!stdout(&plain).contains("Rollout"), "{}", stdout(&plain));
    let output = balance(&[
        path,
        "--episodes",
        "5",
        "--policy",
        "rollout:1x2",
        "--rollout-episodes",
        "3",
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains(
            "- Rollout policies: 3 episodes each (seeds 0..2), informational: no check judges them"
        ),
        "{text}"
    );
    assert!(text.contains("| rollout:1x2 |"), "{text}");
}

#[test]
fn rejects_a_malformed_policy() {
    let path = fixture();
    let path = path.to_str().expect("UTF-8 path");
    for spec in [
        "foo",
        "rollout:",
        "rollout:4",
        "rollout:0x5",
        "rollout:4x",
        "rollout:ax2",
    ] {
        let output = balance(&[path, "--policy", spec]);
        assert_eq!(output.status.code(), Some(2), "{spec}: clap usage error");
        assert!(stdout(&output).is_empty());
        assert!(
            stderr(&output).contains(spec),
            "{spec}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn rejects_zero_rollout_episodes() {
    let path = fixture();
    let path = path.to_str().expect("UTF-8 path");
    let output = balance(&[path, "--policy", "rollout:1x1", "--rollout-episodes", "0"]);
    assert_eq!(output.status.code(), Some(2), "clap usage error");
}

#[test]
fn rollout_episodes_need_a_rollout_policy() {
    let path = fixture();
    let path = path.to_str().expect("UTF-8 path");
    let output = balance(&[path, "--rollout-episodes", "7"]);
    assert_eq!(output.status.code(), Some(2), "clap usage error");
    assert!(stderr(&output).contains("--policy"), "{}", stderr(&output));
}

/// 35 steps, victory at 60 progress: `push` and `echo` (+2) win in 30
/// steps; `bribe` declares +5 but its token costs 4; `gamble` has only
/// outcomes (+3 or -3); `echo`'s outcomes only count its uses.
fn target_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/balance_target.json")
}

fn target_report(extra: &[&str]) -> Value {
    report_of(&target_fixture(), extra)
}

#[test]
fn max_policy_reaches_a_threshold_random_never_reaches() {
    let report = target_report(&["--episodes", "200", "--policy", "max:progress"]);
    assert_eq!(policy(&report, "random")["wins"], 0);
    let max = policy(&report, "max:progress");
    assert_eq!(max["wins"], 200);
    assert_eq!(max["episodes"], 200);
    assert_eq!(max["greedy_action"], Value::Null);
    assert_eq!(
        max["target"],
        serde_json::json!({ "stat": "progress", "direction": "max" })
    );
    // +2 every step: the bribe nets +1 once its price is counted.
    assert_eq!(max["median_length"], 30.0);
    assert_eq!(max["mean_length"], 30.0);
    // `gamble` declares no effect of its own: its outcomes are ignored.
    assert_eq!(outcome_entry(max, "action", "gamble")["occurrences"], 0);
}

#[test]
fn min_policy_takes_the_most_negative_delta() {
    let report = target_report(&["--episodes", "20", "--policy", "min:progress"]);
    let min = policy(&report, "min:progress");
    assert_eq!(min["truncations"], 20);
    assert_eq!(
        min["target"],
        serde_json::json!({ "stat": "progress", "direction": "min" })
    );
    let progress = &min["stats"].as_array().expect("an array")[0];
    assert_eq!(progress["id"], "progress");
    assert_eq!(progress["mean_final"], 0.0);
    assert_eq!(progress["pinned_min_steps"], 20 * 35);
}

#[test]
fn target_policy_breaks_ties_on_the_policy_stream() {
    // `push` and `echo` tie at +2; every use of `echo` picks an outcome.
    let report = target_report(&["--episodes", "100", "--policy", "max:progress"]);
    let max = policy(&report, "max:progress");
    let echo = outcome_entry(max, "action", "echo")["occurrences"]
        .as_u64()
        .expect("a count");
    let steps = max["steps"].as_u64().expect("a count");
    assert_eq!(steps, 100 * 30);
    assert!(
        (steps * 2 / 5..=steps * 3 / 5).contains(&echo),
        "echo taken {echo} of {steps} steps"
    );
    let again = target_report(&["--episodes", "100", "--policy", "max:progress"]);
    assert_eq!(again, report);
    let other = target_report(&[
        "--episodes",
        "100",
        "--seed",
        "1",
        "--policy",
        "max:progress",
    ]);
    let other_echo =
        outcome_entry(policy(&other, "max:progress"), "action", "echo")["occurrences"].clone();
    assert_ne!(other_echo, echo, "another seed draws other ties");
}

#[test]
fn target_policies_keep_command_line_order_and_change_no_check() {
    let plain = target_report(&["--episodes", "30"]);
    let mut with = target_report(&[
        "--episodes",
        "30",
        "--policy",
        "min:tally",
        "--policy",
        "rollout:1x2",
        "--policy",
        "max:progress",
        "--policy",
        "min:tally",
        "--rollout-episodes",
        "3",
    ]);
    assert_eq!(
        policy_names(&with)[7..],
        ["min:tally", "rollout:1x2", "max:progress"],
        "a repeated spec is listed once"
    );
    assert_eq!(policy(&with, "rollout:1x2")["episodes"], 3);
    assert_eq!(policy(&with, "min:tally")["episodes"], 30);
    let object = with.as_object_mut().expect("an object");
    object.remove("rollout_episodes");
    object["policies"]
        .as_array_mut()
        .expect("an array")
        .truncate(7);
    assert_eq!(with, plain);
}

#[test]
fn a_target_policy_without_rollouts_has_no_rollout_budget() {
    let report = target_report(&["--episodes", "5", "--policy", "max:progress"]);
    assert!(report.get("rollout_episodes").is_none(), "{report}");
    let output = balance(&[
        target_fixture().to_str().expect("UTF-8 path"),
        "--episodes",
        "5",
        "--policy",
        "max:progress",
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let markdown = stdout(&output);
    assert!(!markdown.contains("Rollout policies"), "{markdown}");
    assert!(
        markdown.contains("- Stat-targeting policies: max:progress, informational"),
        "{markdown}"
    );
    assert!(markdown.contains("| max:progress |"), "{markdown}");
}

#[test]
fn rejects_a_target_policy_on_an_unknown_stat() {
    let path = target_fixture();
    let path = path.to_str().expect("UTF-8 path");
    for spec in ["max:money", "min:Progress"] {
        let output = balance(&[path, "--episodes", "5", "--policy", spec]);
        assert_eq!(output.status.code(), Some(2), "{spec}: usage error");
        assert!(stdout(&output).is_empty());
        let stat = &spec[4..];
        assert!(
            stderr(&output).contains(&format!(
                "invalid policy \"{spec}\": unknown stat \"{stat}\""
            )),
            "{spec}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn rejects_a_malformed_target_policy() {
    let path = target_fixture();
    let path = path.to_str().expect("UTF-8 path");
    for spec in ["max:", "min:", "max", "maximum:progress", "MAX:progress"] {
        let output = balance(&[path, "--policy", spec]);
        assert_eq!(output.status.code(), Some(2), "{spec}: clap usage error");
        assert!(
            stderr(&output).contains(&format!("\"{spec}\"")),
            "{spec}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn rollout_episodes_need_a_rollout_policy_among_the_policies() {
    let path = target_fixture();
    let path = path.to_str().expect("UTF-8 path");
    let output = balance(&[path, "--policy", "max:progress", "--rollout-episodes", "9"]);
    assert_eq!(output.status.code(), Some(2), "usage error");
    assert!(stdout(&output).is_empty());
    assert!(
        stderr(&output).contains("--rollout-episodes needs a rollout:<samples>x<depth> policy"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn an_unknown_target_stat_is_reported_before_the_witnesses() {
    let missing = Path::new(env!("CARGO_TARGET_TMPDIR")).join("witness_never_written.json");
    let _ = std::fs::remove_file(&missing);
    let output = balance(&[
        target_fixture().to_str().expect("UTF-8 path"),
        "--policy",
        "max:money",
        "--witness",
        missing.to_str().expect("UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("unknown stat \"money\""),
        "{}",
        stderr(&output)
    );
}
