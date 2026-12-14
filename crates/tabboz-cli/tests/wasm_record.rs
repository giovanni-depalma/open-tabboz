//! A record exported by the web game's engine session (`tabboz-wasm`) is
//! accepted by `tabboz replay`, with a matching final state.

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;
use tabboz_wasm::Session;

#[test]
fn a_wasm_session_record_replays_in_the_cli() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let golden: Value = serde_json::from_str(
        &fs::read_to_string(root.join("tests/golden/tabboz_1997_study_failure.json"))
            .expect("golden file"),
    )
    .expect("golden JSON");
    let scenario_path = root.join("tests/golden/scenarios/tabboz_1997.json");
    let scenario = fs::read_to_string(&scenario_path).expect("scenario");

    let mut session = Session::new(&scenario).expect("scenario loads");
    session
        .reset(golden["seed"].as_str().expect("seed"))
        .expect("seed");
    for action in golden["actions"].as_array().expect("actions") {
        let action = usize::try_from(action.as_u64().expect("index")).expect("fits");
        session.step(action).expect("golden actions are legal");
    }
    let record = session.record().expect("a played game has a history");

    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("wasm_record");
    // A stale directory from an earlier run is replaced.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir is writable");
    let record_path = dir.join("game.json");
    fs::write(&record_path, record).expect("record written");

    let output = Command::new(env!("CARGO_BIN_EXE_tabboz"))
        .arg("replay")
        .arg(&scenario_path)
        .arg(&record_path)
        .output()
        .expect("tabboz runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains("Final state matches the recording."),
        "{stdout}"
    );
}
