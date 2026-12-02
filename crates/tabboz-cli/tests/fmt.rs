//! Integration tests for `tabboz fmt`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};

use tabboz_core::Scenario;

/// A scenario with every kind of layout problem: keys out of order (also
/// inside stat value labels), stat maps out of declaration order,
/// single-line objects, escaped non-ASCII text, floats in non-shortest form,
/// no trailing newline.
const MESSY: &str = include_str!("fixtures/fmt/messy.json");
/// `MESSY` in canonical form, written by hand. Its extension keeps it out of
/// `*.json` globs: its `id` does not match its file name.
const EXPECTED: &str = include_str!("fixtures/fmt/messy.expected");
/// A scenario with every tag, status, and feed field (tags, statuses with
/// scaling, feed, cards with weight modifiers, status conditions, action and
/// event status lists) out of order and on few lines.
const MESSY_FEED: &str = include_str!("fixtures/fmt/messy_feed.json");
/// `MESSY_FEED` in canonical form, checked by hand against the key orders
/// in `src/fmt.rs`.
const EXPECTED_FEED: &str = include_str!("fixtures/fmt/messy_feed.expected");
/// A scenario with every outcome, deck, and memory field (outcomes with
/// weight modifiers, decks with conditions, deck events with `weight` and
/// `weight_modifiers`, `once`, `cooldown`, and `item_effects` keyed out of
/// item declaration order; stats declared out of alphabetical order) out of
/// order and on few lines.
const MESSY_OUTCOMES: &str = include_str!("fixtures/fmt/messy_outcomes.json");
/// `MESSY_OUTCOMES` in canonical form, written by hand from the key orders in
/// `src/fmt.rs`.
const EXPECTED_OUTCOMES: &str = include_str!("fixtures/fmt/messy_outcomes.expected");

fn full_example() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/examples/full.json");
    fs::read_to_string(path).expect("schemas/examples/full.json is readable")
}

/// Writes `files` (name, contents) into a fresh directory named after the test
/// and returns their paths.
fn write_files(test: &str, files: &[(&str, &str)]) -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("fmt")
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("the previous fixture directory can be removed");
    }
    fs::create_dir_all(&dir).expect("the fixture directory can be created");
    files
        .iter()
        .map(|(name, contents)| {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().expect("fixture paths have a parent"))
                .expect("the fixture directory can be created");
            fs::write(&path, contents).expect("the fixture file can be written");
            path
        })
        .collect()
}

fn fmt<P: AsRef<Path>>(args: &[&str], files: &[P]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tabboz"))
        .arg("fmt")
        .args(args)
        .args(files.iter().map(AsRef::as_ref))
        .output()
        .expect("the tabboz binary built by cargo must be runnable")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).expect("the fixture file is readable")
}

fn assert_success(output: &Output) {
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(output));
    assert_eq!(stderr(output), "");
}

#[test]
fn fmt_writes_canonical_output() {
    let files = write_files("canonical", &[("messy.json", MESSY)]);
    let output = fmt(&[], &files);
    assert_success(&output);
    assert_eq!(
        stdout(&output),
        format!("{}: formatted\n", files[0].display())
    );
    assert_eq!(read(&files[0]), EXPECTED);
}

#[test]
fn fmt_is_idempotent() {
    let files = write_files(
        "idempotent",
        &[("messy.json", MESSY), ("full.json", &full_example())],
    );
    assert_success(&fmt(&[], &files));
    let first: Vec<String> = files.iter().map(|file| read(file)).collect();
    let output = fmt(&[], &files);
    assert_success(&output);
    assert_eq!(stdout(&output), "", "nothing is rewritten the second time");
    let second: Vec<String> = files.iter().map(|file| read(file)).collect();
    assert_eq!(first, second);
}

#[test]
fn fmt_check_accepts_canonical() {
    let files = write_files("check_ok", &[("messy.json", EXPECTED)]);
    let output = fmt(&["--check"], &files);
    assert_success(&output);
    assert_eq!(stdout(&output), "");
    assert_eq!(read(&files[0]), EXPECTED);
}

#[test]
fn fmt_check_detects_noncanonical() {
    let files = write_files("check_fail", &[("messy.json", MESSY)]);
    let output = fmt(&["--check"], &files);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    assert_eq!(
        stderr(&output),
        format!("{}: not formatted\n", files[0].display())
    );
    assert_eq!(read(&files[0]), MESSY, "--check never writes");
}

#[test]
fn fmt_check_detects_missing_trailing_newline() {
    let contents = EXPECTED.trim_end();
    let files = write_files("check_newline", &[("messy.json", contents)]);
    let output = fmt(&["--check"], &files);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(read(&files[0]), contents);
}

#[test]
fn fmt_refuses_invalid_file() {
    let schema_error = EXPECTED.replace("\"max_steps\": 20", "\"max_steps\": 0");
    let semantic_error = EXPECTED.replace("\"acquires\": \"bike\"", "\"acquires\": \"car\"");
    let duplicate_key = EXPECTED.replace(
        "\"id\": \"messy\",",
        "\"id\": \"messy\",\n  \"id\": \"messy\",",
    );
    let syntax_error = MESSY.replace("\"stats\": [", "\"stats\" [");
    let files = write_files(
        "invalid",
        &[
            ("messy.json", &schema_error),
            ("semantic/messy.json", &semantic_error),
            ("duplicate/messy.json", &duplicate_key),
            ("syntax/messy.json", &syntax_error),
            ("other_name.json", MESSY),
        ],
    );
    let originals = [
        schema_error,
        semantic_error,
        duplicate_key,
        syntax_error,
        MESSY.to_owned(),
    ];
    for check in [false, true] {
        let args: &[&str] = if check { &["--check"] } else { &[] };
        let output = fmt(args, &files);
        assert_eq!(output.status.code(), Some(1), "check = {check}");
        assert_eq!(stdout(&output), "", "check = {check}");
        let validate = Command::new(env!("CARGO_BIN_EXE_tabboz"))
            .arg("validate")
            .args(&files)
            .output()
            .expect("the tabboz binary built by cargo must be runnable");
        assert_eq!(
            stderr(&output),
            stderr(&validate),
            "same errors as validate (check = {check})"
        );
        assert_eq!(stderr(&output).lines().count(), files.len());
        for (file, contents) in files.iter().zip(&originals) {
            assert_eq!(&read(file), contents, "{} is untouched", file.display());
        }
    }
}

#[test]
fn fmt_skips_unchanged_file() {
    let files = write_files("unchanged", &[("messy.json", EXPECTED)]);
    // A fixed mtime in the past: any write would replace it.
    let past = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    fs::File::options()
        .write(true)
        .open(&files[0])
        .and_then(|file| file.set_modified(past))
        .expect("the mtime can be set");
    let output = fmt(&[], &files);
    assert_success(&output);
    assert_eq!(stdout(&output), "");
    let after = fs::metadata(&files[0])
        .and_then(|metadata| metadata.modified())
        .expect("mtime is available");
    assert_eq!(after, past);
    assert_eq!(read(&files[0]), EXPECTED);
}

#[test]
fn fmt_processes_all_files() {
    let files = write_files(
        "several",
        &[
            ("messy.json", MESSY),
            ("broken.json", "{"),
            ("full.json", &full_example()),
        ],
    );
    let output = fmt(&[], &files);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout(&output),
        format!(
            "{}: formatted\n{}: formatted\n",
            files[0].display(),
            files[2].display()
        )
    );
    assert!(stderr(&output).starts_with(&format!("{}: ", files[1].display())));
    assert_eq!(read(&files[0]), EXPECTED);
    assert_eq!(read(&files[1]), "{");
}

#[test]
fn fmt_preserves_semantics() {
    let files = write_files(
        "semantics",
        &[("messy.json", MESSY), ("full.json", &full_example())],
    );
    let before: Vec<String> = files.iter().map(|file| read(file)).collect();
    assert_success(&fmt(&[], &files));
    for (file, before) in files.iter().zip(&before) {
        let after = read(file);
        assert_ne!(&after, before, "{} was reformatted", file.display());
        assert_eq!(
            Scenario::from_json_str(&after).expect("the formatted file loads"),
            Scenario::from_json_str(before).expect("the original file loads"),
            "{}",
            file.display()
        );
    }
}

#[test]
fn fmt_lays_out_feed_and_status_fields_canonically() {
    let files = write_files("canonical_feed", &[("messy_feed.json", MESSY_FEED)]);
    let output = fmt(&[], &files);
    assert_success(&output);
    assert_eq!(
        stdout(&output),
        format!("{}: formatted\n", files[0].display())
    );
    assert_eq!(read(&files[0]), EXPECTED_FEED);
    let check = fmt(&["--check"], &files);
    assert_success(&check);
    assert_eq!(
        Scenario::from_json_str(EXPECTED_FEED).expect("the formatted file loads"),
        Scenario::from_json_str(MESSY_FEED).expect("the original file loads")
    );
}

#[test]
fn fmt_lays_out_outcome_deck_and_memory_fields_canonically() {
    let files = write_files(
        "canonical_outcomes",
        &[("messy_outcomes.json", MESSY_OUTCOMES)],
    );
    let output = fmt(&[], &files);
    assert_success(&output);
    assert_eq!(
        stdout(&output),
        format!("{}: formatted\n", files[0].display())
    );
    assert_eq!(read(&files[0]), EXPECTED_OUTCOMES);
    let second = fmt(&[], &files);
    assert_success(&second);
    assert_eq!(stdout(&second), "", "nothing is rewritten the second time");
    assert_eq!(read(&files[0]), EXPECTED_OUTCOMES);
    assert_success(&fmt(&["--check"], &files));
    assert_eq!(
        Scenario::from_json_str(EXPECTED_OUTCOMES).expect("the formatted file loads"),
        Scenario::from_json_str(MESSY_OUTCOMES).expect("the original file loads")
    );
}
