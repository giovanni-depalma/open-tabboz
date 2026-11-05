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
