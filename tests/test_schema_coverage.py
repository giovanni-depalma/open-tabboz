"""Tests for ``scripts/check_schema_coverage.sh``, the CI field-coverage check of the schema.

Each test copies the schema, its examples, and the format spec into a temporary root,
injects one gap, and checks that the script rejects it with a message naming the field.
"""

import json
import shutil
import subprocess
from pathlib import Path
from typing import Any

import pytest

REPO_ROOT = Path(__file__).resolve().parent.parent
SCRIPT = REPO_ROOT / "scripts" / "check_schema_coverage.sh"


def run_check(root: Path) -> subprocess.CompletedProcess[str]:
    """Runs the coverage script against a repository root.

    Args:
        root: Root passed to the script.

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
def root(tmp_path: Path) -> Path:
    """Builds a root holding copies of ``schemas/`` and ``docs/scenario-format.md``.

    Args:
        tmp_path: Per-test temporary directory provided by pytest.

    Returns:
        The root of the copy.
    """
    shutil.copytree(REPO_ROOT / "schemas", tmp_path / "schemas")
    (tmp_path / "docs").mkdir()
    shutil.copy2(REPO_ROOT / "docs" / "scenario-format.md", tmp_path / "docs")
    return tmp_path


def add_schema_property(root: Path, name: str) -> None:
    """Adds an optional boolean property to the schema's ``stat`` definition.

    Args:
        root: Root holding the schema copy.
        name: Name of the new property.
    """
    path = root / "schemas" / "scenario.schema.json"
    schema: dict[str, Any] = json.loads(path.read_text(encoding="utf-8"))
    schema["$defs"]["stat"]["properties"][name] = {"type": "boolean"}
    path.write_text(json.dumps(schema, indent=2) + "\n", encoding="utf-8")


def add_to_full_example(root: Path, name: str) -> None:
    """Sets a property on the first stat of ``schemas/examples/full.json``.

    Args:
        root: Root holding the example copy.
        name: Name of the property to set.
    """
    path = root / "schemas" / "examples" / "full.json"
    example: dict[str, Any] = json.loads(path.read_text(encoding="utf-8"))
    example["stats"][0][name] = True
    path.write_text(json.dumps(example, indent=2) + "\n", encoding="utf-8")


def add_to_v2_full_example(root: Path, name: str) -> None:
    """Sets a property on the first status of ``schemas/examples/v2/full.json``.

    Args:
        root: Root holding the example copy.
        name: Name of the property to set.
    """
    path = root / "schemas" / "examples" / "v2" / "full.json"
    example: dict[str, Any] = json.loads(path.read_text(encoding="utf-8"))
    example["statuses"][0][name] = True
    path.write_text(json.dumps(example, indent=2) + "\n", encoding="utf-8")


def add_to_v3_full_example(root: Path, name: str) -> None:
    """Sets a property on the first deck of ``schemas/examples/v3/full.json``.

    Args:
        root: Root holding the example copy.
        name: Name of the property to set.
    """
    path = root / "schemas" / "examples" / "v3" / "full.json"
    example: dict[str, Any] = json.loads(path.read_text(encoding="utf-8"))
    example["decks"][0][name] = True
    path.write_text(json.dumps(example, indent=2) + "\n", encoding="utf-8")


def add_doc_row(root: Path, name: str) -> None:
    """Appends a field-table row for a property to the format spec.

    Args:
        root: Root holding the spec copy.
        name: Name of the documented property.
    """
    path = root / "docs" / "scenario-format.md"
    row = f"\n| `{name}` | boolean | no | `false` | Test field. |\n"
    path.write_text(path.read_text(encoding="utf-8") + row, encoding="utf-8")


def test_repository_is_covered() -> None:
    """The real repository passes the check."""
    result = run_check(REPO_ROOT)
    assert result.returncode == 0, result.stderr
    assert "schema-coverage: OK" in result.stdout


def test_documented_and_exemplified_property_passes(root: Path) -> None:
    """A new property both documented and used in ``full.json`` is accepted."""
    add_schema_property(root, "pinned")
    add_doc_row(root, "pinned")
    add_to_full_example(root, "pinned")
    result = run_check(root)
    assert result.returncode == 0, result.stderr


def test_property_used_only_in_v2_example_passes(root: Path) -> None:
    """A property used only in ``v2/full.json`` counts as exemplified."""
    add_schema_property(root, "pinned")
    add_doc_row(root, "pinned")
    add_to_v2_full_example(root, "pinned")
    result = run_check(root)
    assert result.returncode == 0, result.stderr


def test_property_used_only_in_v3_example_passes(root: Path) -> None:
    """A property used only in ``v3/full.json`` counts as exemplified."""
    add_schema_property(root, "pinned")
    add_doc_row(root, "pinned")
    add_to_v3_full_example(root, "pinned")
    result = run_check(root)
    assert result.returncode == 0, result.stderr


@pytest.mark.parametrize("version", ["v2", "v3"])
def test_missing_versioned_example_fails(root: Path, version: str) -> None:
    """The check needs every full example."""
    (root / "schemas" / "examples" / version / "full.json").unlink()
    result = run_check(root)
    assert result.returncode == 1
    assert f"{version}/full.json does not exist" in result.stderr


def test_undocumented_property_fails(root: Path) -> None:
    """A schema property without a field-table row in the spec is rejected."""
    add_schema_property(root, "pinned")
    add_to_full_example(root, "pinned")
    result = run_check(root)
    assert result.returncode == 1
    assert 'property "pinned" is not documented' in result.stderr


def test_mention_outside_field_table_fails(root: Path) -> None:
    """Prose that mentions a property does not count as documenting it."""
    add_schema_property(root, "pinned")
    add_to_full_example(root, "pinned")
    path = root / "docs" / "scenario-format.md"
    path.write_text(path.read_text(encoding="utf-8") + "\nSee `pinned`.\n", encoding="utf-8")
    result = run_check(root)
    assert result.returncode == 1
    assert 'property "pinned" is not documented' in result.stderr


def test_property_missing_from_full_examples_fails(root: Path) -> None:
    """A schema property used in no full example is rejected."""
    add_schema_property(root, "pinned")
    add_doc_row(root, "pinned")
    result = run_check(root)
    assert result.returncode == 1
    assert (
        'property "pinned" is missing from schemas/examples/full.json,'
        " schemas/examples/v2/full.json, and schemas/examples/v3/full.json"
    ) in result.stderr


def test_every_gap_is_reported(root: Path) -> None:
    """Both gaps of one property are reported in a single run."""
    add_schema_property(root, "pinned")
    result = run_check(root)
    assert result.returncode == 1
    assert 'property "pinned" is not documented' in result.stderr
    assert 'property "pinned" is missing from' in result.stderr
