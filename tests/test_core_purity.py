"""Tests for ``scripts/check_core_purity.sh``, the CI guard of the ``tabboz-core`` boundaries.

Each test copies the core crate into a temporary single-crate workspace, injects one
violation, and checks that the script rejects it with a message naming the culprit.
"""

import re
import shutil
import subprocess
from pathlib import Path

import pytest

REPO_ROOT = Path(__file__).resolve().parent.parent
SCRIPT = REPO_ROOT / "scripts" / "check_core_purity.sh"


def run_check(root: Path) -> subprocess.CompletedProcess[str]:
    """Runs the purity script against a workspace.

    Args:
        root: Workspace root passed to the script.

    Returns:
        The completed process, with captured text output.
    """
    return subprocess.run(
        ["bash", str(SCRIPT), str(root)],
        capture_output=True,
        text=True,
        check=False,
    )


@pytest.fixture
def workspace(tmp_path: Path) -> Path:
    """Builds a workspace holding only a copy of ``tabboz-core``.

    Args:
        tmp_path: Per-test temporary directory provided by pytest.

    Returns:
        The root of the copied workspace.
    """
    for name in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml"):
        shutil.copy2(REPO_ROOT / name, tmp_path / name)
    shutil.copytree(
        REPO_ROOT / "crates" / "tabboz-core",
        tmp_path / "crates" / "tabboz-core",
        ignore=shutil.ignore_patterns("target"),
    )
    manifest = tmp_path / "Cargo.toml"
    text = re.sub(
        r"^default-members = .*$",
        'default-members = ["crates/tabboz-core"]',
        manifest.read_text(encoding="utf-8"),
        flags=re.MULTILINE,
    )
    manifest.write_text(text, encoding="utf-8")
    return tmp_path


def append_to_core(root: Path, code: str) -> None:
    """Appends Rust source to the core crate's ``lib.rs``.

    Args:
        root: Workspace root.
        code: Source text to append.
    """
    lib = root / "crates" / "tabboz-core" / "src" / "lib.rs"
    lib.write_text(lib.read_text(encoding="utf-8") + code, encoding="utf-8")


def test_repository_core_is_pure() -> None:
    """The real repository passes the check."""
    result = run_check(REPO_ROOT)
    assert result.returncode == 0, result.stderr
    assert "core-purity: OK" in result.stdout


def test_clean_copy_passes(workspace: Path) -> None:
    """An untouched copy of the core passes, so the fixture itself is sound."""
    result = run_check(workspace)
    assert result.returncode == 0, result.stderr


@pytest.mark.parametrize(
    "section",
    ["[dependencies]", "[target.'cfg(target_arch = \"wasm32\")'.dependencies]"],
)
def test_extra_dependency_fails(workspace: Path, section: str) -> None:
    """A dependency besides serde/serde_json is rejected, including target-specific ones."""
    extra = workspace / "crates" / "extra_dep"
    (extra / "src").mkdir(parents=True)
    (extra / "Cargo.toml").write_text(
        '[package]\nname = "extra_dep"\nversion = "0.1.0"\nedition = "2024"\n',
        encoding="utf-8",
    )
    (extra / "src" / "lib.rs").write_text("//! Fixture.\n", encoding="utf-8")
    manifest = workspace / "crates" / "tabboz-core" / "Cargo.toml"
    text = manifest.read_text(encoding="utf-8")
    line = 'extra_dep = { path = "../extra_dep" }\n'
    if f"{section}\n" in text:
        text = text.replace(f"{section}\n", f"{section}\n{line}")
    else:
        text += f"\n{section}\n{line}"
    manifest.write_text(text, encoding="utf-8")
    result = run_check(workspace)
    assert result.returncode == 1
    assert "forbidden dependency of tabboz-core: extra_dep" in result.stderr


@pytest.mark.parametrize(
    "code",
    [
        'fn f() { let _ = std::fs::read("x"); }\n',
        "use std::net::TcpStream;\n",
        "fn f() { let _ = std::time::Instant::now(); }\n",
        "use std::{collections::BTreeMap, thread};\n",
        'fn f() { println!("x"); }\n',
        "fn f() { dbg!(1); }\n",
        "fn f() { unsafe { } }\n",
        'const U: &str = "http://x"; fn h() { let _ = std::fs::read("x"); }\n',
        "use ::std::thread;\n",
    ],
)
def test_forbidden_api_fails(workspace: Path, code: str) -> None:
    """I/O, clock, threads, printing, and ``unsafe`` are rejected."""
    append_to_core(workspace, code)
    result = run_check(workspace)
    assert result.returncode == 1
    assert "forbidden API" in result.stderr
    assert code.strip() in result.stderr


@pytest.mark.parametrize(
    "code",
    [
        "use std::{\n    collections::BTreeMap,\n    fs,\n};\n",
        "use std::{collections::{BTreeMap, BTreeSet}, net};\n",
        "use ::std::{\n    sync::Arc,\n    time::{Duration, Instant},\n};\n",
    ],
)
def test_forbidden_grouped_import_fails(workspace: Path, code: str) -> None:
    """Grouped ``use std::{...}`` imports are checked across lines and nested braces."""
    append_to_core(workspace, code)
    result = run_check(workspace)
    assert result.returncode == 1
    assert "use std::{fs|net|time|thread}" in result.stderr


def test_allowed_grouped_import_passes(workspace: Path) -> None:
    """A grouped import of allowed modules passes, even after code mentioning ``time``."""
    append_to_core(
        workspace,
        'const TIME_LABEL: &str = "time; fs";\n'
        "use std::{\n    collections::BTreeMap,\n    fmt,\n};\n",
    )
    result = run_check(workspace)
    assert result.returncode == 0, result.stderr


def test_forbidden_api_in_comment_passes(workspace: Path) -> None:
    """Comments may name forbidden APIs, e.g. to document the rules."""
    append_to_core(workspace, "// Never call println! or std::fs here; no unsafe.\n")
    result = run_check(workspace)
    assert result.returncode == 0, result.stderr


def test_missing_forbid_unsafe_fails(workspace: Path) -> None:
    """Removing ``#![forbid(unsafe_code)]`` is rejected."""
    lib = workspace / "crates" / "tabboz-core" / "src" / "lib.rs"
    lib.write_text(
        lib.read_text(encoding="utf-8").replace("#![forbid(unsafe_code)]\n", ""),
        encoding="utf-8",
    )
    result = run_check(workspace)
    assert result.returncode == 1
    assert "#![forbid(unsafe_code)]" in result.stderr


def test_scenario_identifier_fails(workspace: Path) -> None:
    """Any ``id`` from a scenario file, at any depth, is rejected in core sources."""
    scenarios = workspace / "scenarios"
    scenarios.mkdir()
    (scenarios / "fixture.json").write_text(
        '{"id": "fixture", "stats": [{"id": "glitter_points"}],'
        ' "events": [{"id": "rain_storm"}]}\n',
        encoding="utf-8",
    )
    append_to_core(workspace, "// Adds GLITTER_POINTS.\nconst RAIN_STORM: u8 = 0;\n")
    result = run_check(workspace)
    assert result.returncode == 1
    assert 'scenario identifier "glitter_points"' in result.stderr
    assert 'scenario identifier "rain_storm"' in result.stderr


def test_scenario_identifier_part_of_word_passes(workspace: Path) -> None:
    """An identifier only matches as a whole word, not as part of a longer one."""
    scenarios = workspace / "scenarios"
    scenarios.mkdir()
    (scenarios / "fixture.json").write_text('{"stats": [{"id": "glitter"}]}\n', encoding="utf-8")
    append_to_core(workspace, "// glitter_free code.\n")
    result = run_check(workspace)
    assert result.returncode == 0, result.stderr


def test_scenario_map_key_and_reference_fail(workspace: Path) -> None:
    """Identifiers used only as map keys or references are rejected too, not just ``id``s."""
    scenarios = workspace / "scenarios"
    scenarios.mkdir()
    (scenarios / "fixture.json").write_text(
        '{"per_step_effects": {"glitter_points": -1},'
        ' "items": [{"price": {"gold_coins": 3}, "passive_effects": {"mood_level": 1}}],'
        ' "actions": [{"acquires": "shiny_hat", "effects": {"hat_count": 1},'
        ' "requires": [{"item": "old_boot", "op": "==", "value": 0}]}],'
        ' "events": [{"conditions": [{"stat": "rain_level", "op": ">", "value": 1}]}],'
        ' "reward": {"stat_weights": {"fame_score": 0.5}}}\n',
        encoding="utf-8",
    )
    names = [
        "glitter_points",
        "gold_coins",
        "mood_level",
        "shiny_hat",
        "hat_count",
        "old_boot",
        "rain_level",
        "fame_score",
    ]
    append_to_core(workspace, "".join(f"// {name}\n" for name in names))
    result = run_check(workspace)
    assert result.returncode == 1
    for name in names:
        assert f'scenario identifier "{name}"' in result.stderr
