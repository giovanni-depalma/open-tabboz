//! Integration test for `tabboz --version`.

use std::process::Command;

#[test]
fn version_flag_prints_core_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_tabboz"))
        .arg("--version")
        .output()
        .expect("the tabboz binary built by cargo must be runnable");
    assert!(output.status.success(), "exit status: {}", output.status);
    let stdout = String::from_utf8(output.stdout).expect("version output is UTF-8");
    assert_eq!(
        stdout.trim_end(),
        format!("tabboz {}", tabboz_core::version())
    );
}
