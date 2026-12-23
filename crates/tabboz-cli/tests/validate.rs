//! Integration tests for `tabboz validate`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A valid scenario whose `id` is `{id}`. Tests derive broken variants from it.
const VALID: &str = r#"{
  "schema_version": "5",
  "id": "{id}",
  "name": "Fixture",
  "locale": "en",
  "max_steps": 10,
  "stats": [
    { "id": "energy", "label": "Energy", "min": 0, "max": 10, "initial": 5 }
  ],
  "actions": [
    { "id": "wait", "label": "Wait", "effects": { "energy": 1 } }
  ]
}"#;

fn valid(id: &str) -> String {
    VALID.replace("{id}", id)
}

/// Writes `files` (name, contents) into a fresh directory named after the test
/// and returns their paths.
fn write_files(test: &str, files: &[(&str, &str)]) -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("validate")
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("the previous fixture directory can be removed");
    }
    fs::create_dir_all(&dir).expect("the fixture directory can be created");
    files
        .iter()
        .map(|(name, contents)| {
            let path = dir.join(name);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("the fixture subdirectory can be created");
            }
            fs::write(&path, contents).expect("the fixture file can be written");
            path
        })
        .collect()
}

fn validate<P: AsRef<Path>>(files: &[P]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tabboz"))
        .arg("validate")
        .args(files.iter().map(AsRef::as_ref))
        .output()
        .expect("the tabboz binary built by cargo must be runnable")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8")
}

/// Asserts that the command failed with exit code 1 and printed exactly
/// `expected` (one `<file>: <path>: <message>` line each) on stderr.
fn assert_errors(output: &Output, file: &Path, expected: &[&str]) {
    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(output));
    let lines: Vec<String> = expected
        .iter()
        .map(|line| format!("{}: {line}", file.display()))
        .collect();
    assert_eq!(stderr(output).lines().collect::<Vec<_>>(), lines);
}

#[test]
fn validate_accepts_valid_file() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/examples");
    let files = [
        examples.join("minimal.json"),
        examples.join("full.json"),
        examples.join("full_feed.json"),
        examples.join("full_decks.json"),
    ];
    let output = validate(&files);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert_eq!(stderr(&output), "");
    for file in &files {
        assert!(
            stdout(&output).contains(&format!("{}: OK", file.display())),
            "stdout: {}",
            stdout(&output)
        );
    }
}

#[test]
fn validate_reports_schema_error_with_path() {
    let text = valid("broken")
        .replace(r#""min": 0"#, r#""min": "zero""#)
        .replace(r#""label": "Wait", "#, "")
        .replace(r#""locale": "en""#, r#""locale": 7"#);
    let files = write_files("schema_error", &[("broken.json", &text)]);
    let output = validate(&files);
    let err = stderr(&output);
    assert_eq!(output.status.code(), Some(1), "stderr: {err}");
    let paths: Vec<&str> = err
        .lines()
        .map(|line| {
            let rest = line
                .strip_prefix(&format!("{}: ", files[0].display()))
                .expect("every line starts with the file name");
            rest.split(": ").next().expect("every line has a path")
        })
        .collect();
    // Sorted by path, core style (not JSON pointers), one line per error.
    assert_eq!(paths, ["actions[0].label", "locale", "stats[0].min"]);
    assert!(
        err.contains("actions[0].label: missing required field"),
        "required errors use the child path and the core's message: {err}"
    );
}

#[test]
fn validate_sorts_indices_numerically() {
    let stats: Vec<String> = (0..11)
        .map(|i| {
            // Stats 2 and 10 have a non-integer `min`; stat 10 also lacks a
            // `label` (two errors at the same index, sorted by path too).
            let min = if i == 2 || i == 10 { r#""low""# } else { "0" };
            let label = if i == 10 {
                String::new()
            } else {
                format!(r#""label": "S{i}", "#)
            };
            format!(r#"{{ "id": "s{i}", {label}"min": {min}, "max": 10, "initial": 5 }}"#)
        })
        .collect();
    let text = valid("indices").replace(
        r#"{ "id": "energy", "label": "Energy", "min": 0, "max": 10, "initial": 5 }"#,
        &stats.join(",\n    "),
    );
    let text = text.replace(r#"{ "energy": 1 }"#, r#"{ "s0": 1 }"#);
    let files = write_files("indices", &[("indices.json", &text)]);
    let output = validate(&files);
    let err = stderr(&output);
    assert_eq!(output.status.code(), Some(1), "stderr: {err}");
    let prefix = format!("{}: ", files[0].display());
    let paths: Vec<&str> = err
        .lines()
        .map(|line| {
            let rest = line.strip_prefix(&prefix).expect("file name prefix");
            rest.split(": ").next().expect("path")
        })
        .collect();
    // `stats[2]` before `stats[10]` (numeric, not string, order), one line
    // per error.
    assert_eq!(
        paths,
        ["stats[2].min", "stats[10].label", "stats[10].min"],
        "stderr: {err}"
    );
}

#[test]
fn validate_reports_syntax_error() {
    let files = write_files("syntax", &[("syntax.json", r#"{ "schema_version": "5", "#)]);
    let output = validate(&files);
    let err = stderr(&output);
    assert_eq!(output.status.code(), Some(1), "stderr: {err}");
    assert_eq!(err.lines().count(), 1, "stderr: {err}");
    assert!(err.contains(": invalid JSON: "), "stderr: {err}");
}

#[test]
fn validate_reports_retired_version_with_migration_hint() {
    for version in ["1", "2", "3", "4"] {
        let text = valid("retired").replace(
            r#""schema_version": "5""#,
            &format!(r#""schema_version": "{version}""#),
        );
        let files = write_files(&format!("retired_{version}"), &[("retired.json", &text)]);
        let output = validate(&files);
        let expected = format!(
            r#"schema_version: version "{version}" is no longer supported; change it to "5" (every version 1, 2, 3, or 4 document is a valid version 5 document and plays identically)"#
        );
        assert_errors(&output, &files[0], &[&expected]);
    }
}

#[test]
fn validate_reports_unsupported_version() {
    // The unknown field is not reported: a newer version may define it.
    let text = valid("future").replace(
        r#""schema_version": "5","#,
        r#""schema_version": "6", "new_field": true,"#,
    );
    let files = write_files("unsupported_version", &[("future.json", &text)]);
    let output = validate(&files);
    assert_errors(
        &output,
        &files[0],
        &[r#"schema_version: unsupported version "6" (supported: "5")"#],
    );
}

#[test]
fn validate_reports_duplicate_key() {
    let text = valid("dup").replace(
        r#""name": "Fixture","#,
        r#""name": "Fixture", "name": "Again","#,
    );
    let files = write_files("duplicate_key", &[("dup.json", &text)]);
    let output = validate(&files);
    assert_errors(&output, &files[0], &[r#"name: duplicate key "name""#]);
}

#[test]
fn validate_reports_semantic_error() {
    let text = valid("semantic").replace(r#"{ "energy": 1 }"#, r#"{ "hp": 1 }"#);
    let files = write_files("semantic", &[("semantic.json", &text)]);
    let output = validate(&files);
    assert_errors(
        &output,
        &files[0],
        &[r#"actions[0].effects.hp: unknown stat "hp""#],
    );
}

#[test]
fn validate_rejects_id_not_matching_stem() {
    let files = write_files("stem", &[("other.json", &valid("fixture"))]);
    let output = validate(&files);
    assert_errors(
        &output,
        &files[0],
        &[r#"id: "fixture" does not match the file name "other.json""#],
    );
}

#[test]
fn validate_checks_all_files() {
    let bad = valid("bad").replace(r#""max_steps": 10"#, r#""max_steps": 0"#);
    let files = write_files(
        "all_files",
        &[("bad.json", &bad), ("good.json", &valid("good"))],
    );
    let missing = files[0].with_file_name("missing.json");
    let output = validate(&[files[0].clone(), missing.clone(), files[1].clone()]);
    let err = stderr(&output);
    assert_eq!(output.status.code(), Some(1), "stderr: {err}");
    assert!(
        err.contains(&format!("{}: max_steps: ", files[0].display())),
        "stderr: {err}"
    );
    assert!(
        err.contains(&format!("{}: cannot read file: ", missing.display())),
        "unreadable files fail too: {err}"
    );
    assert!(
        stdout(&output).contains(&format!("{}: OK", files[1].display())),
        "files after a failure are still checked: {}",
        stdout(&output)
    );
}

#[test]
fn validate_without_files_is_a_usage_error() {
    let output = validate::<&Path>(&[]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
}

/// Every shipped scenario in `scenarios/` validates and is in canonical
/// layout (`AGENTS.md` §6: every file in `scenarios/` is loaded by a test).
#[test]
fn every_shipped_scenario_validates_and_is_formatted() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios");
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|err| panic!("cannot read {}: {err}", dir.display()))
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "scenarios/ contains no scenario files");

    let output = validate(&files);
    assert!(
        output.status.success(),
        "tabboz validate failed:\n{}",
        stderr(&output)
    );

    let output = Command::new(env!("CARGO_BIN_EXE_tabboz"))
        .args(["fmt", "--check"])
        .args(&files)
        .output()
        .expect("the tabboz binary built by cargo must be runnable");
    assert!(
        output.status.success(),
        "tabboz fmt --check failed:\n{}",
        stderr(&output)
    );
}

/// Every committed witness, `scenarios/witnesses/<scenario id>/*.json`, as
/// the path of its scenario and its own path, sorted.
fn committed_witnesses() -> Vec<(PathBuf, PathBuf)> {
    let scenarios = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios");
    let mut witnesses: Vec<(PathBuf, PathBuf)> = Vec::new();
    for entry in fs::read_dir(scenarios.join("witnesses")).expect("scenarios/witnesses exists") {
        let dir = entry.expect("directory entry").path();
        if !dir.is_dir() {
            // A README or a `.gitkeep` next to the per-scenario directories.
            continue;
        }
        let stem = dir.file_name().expect("a directory name").to_owned();
        let scenario = scenarios.join(stem).with_extension("json");
        for record in fs::read_dir(&dir).expect("a witness directory") {
            let record = record.expect("directory entry").path();
            if record.extension().is_some_and(|ext| ext == "json") {
                witnesses.push((scenario.clone(), record));
            }
        }
    }
    witnesses.sort();
    assert!(!witnesses.is_empty(), "scenarios/witnesses holds no record");
    witnesses
}

/// Every committed witness replays on its scenario to its recorded final
/// state, so a scenario change that breaks one fails here instead of in a
/// later `tabboz balance` run.
#[test]
fn every_committed_witness_replays_to_its_final_state() {
    let witnesses = committed_witnesses();
    for (scenario, record) in &witnesses {
        let output = Command::new(env!("CARGO_BIN_EXE_tabboz"))
            .arg("replay")
            .args([scenario, record])
            .output()
            .expect("the tabboz binary built by cargo must be runnable");
        assert!(
            output.status.success(),
            "{} does not replay on {}:\n{}",
            record.display(),
            scenario.display(),
            stderr(&output)
        );
        assert!(
            stdout(&output).ends_with("Final state matches the recording.\n"),
            "{} has no final state to check",
            record.display()
        );
    }
}

/// Each scenario with committed witnesses has one that ends in victory, which
/// proves that it can be won. The others may show how it is lost. The recorded
/// status is the real one: the test above replays every record.
#[test]
fn every_scenario_with_witnesses_has_a_victory() {
    let mut has_victory: BTreeMap<PathBuf, bool> = BTreeMap::new();
    for (scenario, record) in committed_witnesses() {
        let text = fs::read_to_string(&record).expect("a readable witness");
        let json: serde_json::Value = serde_json::from_str(&text).expect("a JSON witness");
        *has_victory.entry(scenario).or_default() |= json["final_state"]["status"] == "victory";
    }
    let never: Vec<&PathBuf> = has_victory
        .iter()
        .filter(|(_, won)| !**won)
        .map(|(scenario, _)| scenario)
        .collect();
    assert!(never.is_empty(), "no winning witness for {never:?}");
}

/// A valid scenario with a feed, whose `id` is `{id}`: `meme` is
/// the always-eligible card, `rant` is dealt only above 3 energy.
const VALID_FEED: &str = r#"{
  "schema_version": "5",
  "id": "{id}",
  "name": "Feed fixture",
  "locale": "en",
  "max_steps": 10,
  "stats": [
    { "id": "energy", "label": "Energy", "min": 0, "max": 10, "initial": 5 }
  ],
  "statuses": [ { "id": "tired", "label": "Tired", "duration": 2 } ],
  "feed": { "size": 1 },
  "cards": [
    { "id": "meme", "label": "Meme", "weight": 2 },
    { "id": "rant", "label": "Rant", "weight": 1,
      "conditions": [ { "stat": "energy", "op": ">", "value": 3 } ] }
  ],
  "actions": [
    { "id": "laugh", "label": "Laugh", "card": "meme" },
    { "id": "reply", "label": "Reply", "card": "rant", "effects": { "energy": -1 },
      "apply_statuses": [ "tired" ] },
    { "id": "rest", "label": "Rest", "effects": { "energy": 1 } }
  ]
}"#;

fn valid_feed(id: &str) -> String {
    VALID_FEED.replace("{id}", id)
}

#[test]
fn validate_accepts_valid_feed_file() {
    let text = valid_feed("feed_ok");
    let files = write_files("feed_ok", &[("feed_ok.json", &text)]);
    let output = validate(&files);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), format!("{}: OK\n", files[0].display()));
}

#[test]
fn validate_reports_card_without_free_reaction() {
    let text = valid_feed("no_free_reaction").replace(
        r#""card": "rant", "effects""#,
        r#""card": "rant", "requires": [ { "stat": "energy", "op": ">", "value": 0 } ], "effects""#,
    );
    let files = write_files("no_free_reaction", &[("no_free_reaction.json", &text)]);
    let output = validate(&files);
    assert_errors(
        &output,
        &files[0],
        &[r#"cards[1]: no free reaction (an action with card "rant", no requires, no acquires)"#],
    );
}

#[test]
fn validate_reports_no_always_eligible_card() {
    let text = valid_feed("no_eligible_card").replace(
        r#"{ "id": "meme", "label": "Meme", "weight": 2 }"#,
        r#"{ "id": "meme", "label": "Meme", "weight": 2,
      "conditions": [ { "stat": "energy", "op": "<", "value": 9 } ] }"#,
    );
    let files = write_files("no_eligible_card", &[("no_eligible_card.json", &text)]);
    let output = validate(&files);
    assert_errors(&output, &files[0], &["cards: no card is always eligible"]);
}

/// A valid scenario with an item, a deck, and a deck event.
const VALID_WITH_DECK: &str = r#"{
  "schema_version": "5",
  "id": "with_deck",
  "name": "Fixture",
  "locale": "en",
  "max_steps": 10,
  "stats": [
    { "id": "energy", "label": "Energy", "min": 0, "max": 10, "initial": 5 }
  ],
  "items": [ { "id": "gem", "label": "Gem" } ],
  "actions": [
    { "id": "wait", "label": "Wait", "effects": { "energy": 1 }, "item_effects": { "gem": 1 } }
  ],
  "decks": [ { "id": "street", "probability": 0.5 } ],
  "events": [
    { "id": "gust", "label": "Gust", "deck": "street", "weight": 1, "effects": { "energy": -1 } }
  ]
}"#;

#[test]
fn validate_accepts_a_valid_file_with_a_deck() {
    let files = write_files("with_deck_valid", &[("with_deck.json", VALID_WITH_DECK)]);
    let output = validate(&files);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
}

#[test]
fn validate_reports_item_and_deck_core_errors_with_json_paths() {
    let unknown_item = VALID_WITH_DECK.replace(r#""gem": 1"#, r#""gold": 1"#);
    let unknown_deck = VALID_WITH_DECK.replace(r#""deck": "street""#, r#""deck": "nope""#);
    let files = write_files(
        "with_deck_errors",
        &[
            ("with_deck.json", &unknown_item),
            ("with_deck_unknown_deck.json", &unknown_deck),
        ],
    );
    assert_errors(
        &validate(&files[..1]),
        &files[0],
        &[r#"actions[0].item_effects.gold: unknown item "gold""#],
    );
    assert_errors(
        &validate(&files[1..]),
        &files[1],
        &[r#"events[0].deck: unknown deck "nope""#],
    );
}

/// A valid scenario with a cover, a portrait, a layered item, and eleven
/// actions, of which `actions[2]` and `actions[10]` have an image.
fn with_images(id: &str) -> String {
    let actions: Vec<String> = (0..11)
        .map(|index| {
            let image = if index == 2 || index == 10 {
                format!(r#", "image": {{ "src": "actions/act_{index}.svg", "alt": "Act {index}" }}"#)
            } else {
                String::new()
            };
            format!(
                r#"{{ "id": "act_{index}", "label": "Act {index}", "effects": {{ "energy": 1 }}{image} }}"#
            )
        })
        .collect();
    format!(
        r#"{{
  "schema_version": "5",
  "id": "{id}",
  "name": "Fixture",
  "locale": "en",
  "image": {{ "src": "cover.svg", "alt": "Cover" }},
  "portrait": {{
    "base": {{ "src": "portrait/base.svg", "alt": "The player" }},
    "layers": ["torso"]
  }},
  "max_steps": 10,
  "stats": [
    {{ "id": "energy", "label": "Energy", "min": 0, "max": 10, "initial": 5 }}
  ],
  "items": [
    {{
      "id": "jacket",
      "label": "Jacket",
      "image": {{ "src": "items/jacket.png", "alt": "A jacket", "layer": "torso" }}
    }}
  ],
  "actions": [{}]
}}"#,
        actions.join(", ")
    )
}

/// The image files of [`with_images`], relative to the image directory.
const IMAGE_FILES: [&str; 5] = [
    "cover.svg",
    "portrait/base.svg",
    "items/jacket.png",
    "actions/act_2.svg",
    "actions/act_10.svg",
];

/// Writes `pictured.json` and the image files named by `images`, under the
/// `pictured/` image directory.
fn write_pictured(test: &str, images: &[&str]) -> Vec<PathBuf> {
    let scenario = with_images("pictured");
    let image_paths: Vec<String> = images.iter().map(|src| format!("pictured/{src}")).collect();
    let mut files: Vec<(&str, &str)> = vec![("pictured.json", &scenario)];
    files.extend(image_paths.iter().map(|path| (path.as_str(), "<svg/>")));
    write_files(test, &files)
}

#[test]
fn validate_accepts_present_image_files() {
    let files = write_pictured("images_present", &IMAGE_FILES);
    let output = validate(&files[..1]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), format!("{}: OK\n", files[0].display()));
}

#[test]
fn validate_reports_every_missing_image_sorted_by_path() {
    let files = write_pictured("images_missing", &[]);
    let dir = files[0].with_file_name("pictured");
    let looked_for = |src: &str| dir.join(src).display().to_string();
    let expected = [
        format!(
            "actions[2].image.src: image file not found: {}",
            looked_for("actions/act_2.svg")
        ),
        format!(
            "actions[10].image.src: image file not found: {}",
            looked_for("actions/act_10.svg")
        ),
        format!(
            "image.src: image file not found: {}",
            looked_for("cover.svg")
        ),
        format!(
            "items[0].image.src: image file not found: {}",
            looked_for("items/jacket.png")
        ),
        format!(
            "portrait.base.src: image file not found: {}",
            looked_for("portrait/base.svg")
        ),
    ];
    let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
    assert_errors(&validate(&files[..1]), &files[0], &expected);
}

#[test]
fn validate_requires_image_paths_to_be_regular_files() {
    let present: Vec<&str> = IMAGE_FILES
        .iter()
        .copied()
        .filter(|src| *src != "cover.svg")
        .collect();
    let files = write_pictured("images_directory", &present);
    let cover = files[0].with_file_name("pictured").join("cover.svg");
    fs::create_dir_all(&cover).expect("a directory can stand where the cover is expected");
    assert_errors(
        &validate(&files[..1]),
        &files[0],
        &[&format!(
            "image.src: image file not found: {}",
            cover.display()
        )],
    );
}

#[test]
fn validate_needs_no_image_directory_without_images() {
    let files = write_files("images_none", &[("plain.json", &valid("plain"))]);
    assert!(!files[0].with_file_name("plain").exists());
    let output = validate(&files);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
}
