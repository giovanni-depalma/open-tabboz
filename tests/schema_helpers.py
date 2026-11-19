"""Shared helpers for the tests of ``schemas/scenario.schema.json``.

The schema tests build a scenario from ``schemas/examples/minimal.json``, change it,
and validate it with ``check-jsonschema``, the same tool the CI schema job uses.
"""

import json
import subprocess
import sys
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent
SCHEMA = REPO_ROOT / "schemas" / "scenario.schema.json"
EXAMPLES = REPO_ROOT / "schemas" / "examples"

Scenario = dict[str, Any]


def minimal() -> Scenario:
    """Loads the minimal example.

    Returns:
        A fresh copy of the minimal example.
    """
    scenario: Scenario = json.loads((EXAMPLES / "minimal.json").read_text(encoding="utf-8"))
    return scenario


def is_valid(scenario: Scenario, tmp_path: Path) -> bool:
    """Validates a scenario against the schema with ``check-jsonschema``.

    Args:
        scenario: Scenario document to validate.
        tmp_path: Directory where the document is written.

    Returns:
        Whether the document is valid.

    Raises:
        AssertionError: If ``check-jsonschema`` fails for another reason than an
            invalid document (for example, when it is not installed).
    """
    path = tmp_path / "scenario.json"
    path.write_text(json.dumps(scenario), encoding="utf-8")
    result = subprocess.run(
        [sys.executable, "-m", "check_jsonschema", "--schemafile", str(SCHEMA), str(path)],
        capture_output=True,
        text=True,
        check=False,
    )
    output = result.stdout + result.stderr
    if result.returncode == 0 and "ok -- validation done" in output:
        return True
    assert result.returncode == 1, output
    assert "Schema validation errors were encountered." in output, output
    return False
