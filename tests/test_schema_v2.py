"""Tests for the format v2 rules of ``schemas/scenario.schema.json``.

Each test builds a scenario from ``schemas/examples/minimal.json``, changes it, and
validates it with ``check-jsonschema``, the same tool the CI schema job uses. The
negative fixtures check that ``schema_version`` ``"1"`` stays strict: v2 fields are
rejected under ``"1"`` and accepted under ``"2"``.
"""

import copy
import json
import subprocess
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

REPO_ROOT = Path(__file__).resolve().parent.parent
SCHEMA = REPO_ROOT / "schemas" / "scenario.schema.json"
EXAMPLES = REPO_ROOT / "schemas" / "examples"

Scenario = dict[str, Any]

# check-jsonschema 0.39 needs Python >= 3.11, so the dev extra leaves it out on 3.10.
pytest.importorskip("check_jsonschema")


def minimal(version: str) -> Scenario:
    """Loads the minimal example with the given ``schema_version``.

    Args:
        version: Value written to ``schema_version``.

    Returns:
        A fresh copy of the minimal example.
    """
    scenario: Scenario = json.loads((EXAMPLES / "minimal.json").read_text(encoding="utf-8"))
    scenario["schema_version"] = version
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


def add_statuses(scenario: Scenario) -> None:
    """Declares a top-level status."""
    scenario["statuses"] = [{"id": "dazed", "label": "Dazed", "duration": 2}]


def add_tags(scenario: Scenario) -> None:
    """Declares a top-level tag and tags the only action with it."""
    scenario["tags"] = ["quiet"]
    scenario["actions"][0]["tags"] = ["quiet"]


def add_action_tags(scenario: Scenario) -> None:
    """Tags the only action, without declaring the tag."""
    scenario["actions"][0]["tags"] = ["quiet"]


def add_action_apply(scenario: Scenario) -> None:
    """Makes the only action apply and clear statuses."""
    add_statuses(scenario)
    scenario["actions"][0]["apply_statuses"] = ["dazed"]


def add_status_event(scenario: Scenario) -> None:
    """Adds an event that only applies a status (no ``effects``)."""
    add_statuses(scenario)
    scenario["events"] = [
        {"id": "trip", "label": "Trip", "probability": 0.5, "apply_statuses": ["dazed"]}
    ]


def add_feed(scenario: Scenario) -> None:
    """Adds a one-slot feed with one card and its free reaction."""
    scenario["feed"] = {"size": 1}
    scenario["cards"] = [{"id": "notice", "label": "Notice", "weight": 1}]
    scenario["actions"].append({"id": "skip_notice", "label": "Skip", "card": "notice"})


def add_status_condition(scenario: Scenario) -> None:
    """Makes the only action require an inactive status."""
    add_statuses(scenario)
    scenario["actions"][0]["requires"] = [{"status": "dazed", "op": "==", "value": 0}]


V2_FEATURES: dict[str, Callable[[Scenario], None]] = {
    "statuses": add_statuses,
    "tags": add_tags,
    "action_tags": add_action_tags,
    "action_apply_statuses": add_action_apply,
    "event_without_effects": add_status_event,
    "feed": add_feed,
}


V1_ISOLATED: dict[str, Callable[[Scenario], None]] = {
    "action_card": lambda s: s["actions"][0].update(card="notice"),
    "action_apply_statuses": lambda s: s["actions"][0].update(apply_statuses=["dazed"]),
    "action_clear_statuses": lambda s: s["actions"][0].update(clear_statuses=["dazed"]),
    "event_apply_statuses": lambda s: s.update(
        events=[
            {
                "id": "trip",
                "label": "Trip",
                "probability": 0.5,
                "effects": {"energy": -1},
                "apply_statuses": ["dazed"],
            }
        ]
    ),
    "event_clear_statuses": lambda s: s.update(
        events=[
            {
                "id": "trip",
                "label": "Trip",
                "probability": 0.5,
                "effects": {"energy": -1},
                "clear_statuses": ["dazed"],
            }
        ]
    ),
    "cards_without_feed": lambda s: s.update(
        cards=[{"id": "notice", "label": "Notice", "weight": 1}]
    ),
    "empty_tags": lambda s: s.update(tags=[]),
}


@pytest.mark.parametrize("feature", sorted(V1_ISOLATED))
def test_single_v2_field_is_rejected_under_v1(feature: str, tmp_path: Path) -> None:
    """Each v2 field is rejected under ``"1"`` on its own, with no other v2 field."""
    scenario = minimal("1")
    assert is_valid(scenario, tmp_path)
    V1_ISOLATED[feature](scenario)
    assert not is_valid(scenario, tmp_path)


@pytest.mark.parametrize("feature", sorted(V2_FEATURES))
def test_v2_feature_is_rejected_under_v1(feature: str, tmp_path: Path) -> None:
    """A v1 document using a v2 field is invalid."""
    scenario = minimal("1")
    V2_FEATURES[feature](scenario)
    assert not is_valid(scenario, tmp_path)


@pytest.mark.parametrize("feature", sorted(V2_FEATURES))
def test_v2_feature_is_accepted_under_v2(feature: str, tmp_path: Path) -> None:
    """The same document with ``schema_version`` ``"2"`` is valid."""
    scenario = minimal("2")
    V2_FEATURES[feature](scenario)
    assert is_valid(scenario, tmp_path)


def test_status_condition_is_accepted(tmp_path: Path) -> None:
    """A condition may compare a status instead of a stat or item."""
    scenario = minimal("2")
    add_status_condition(scenario)
    assert is_valid(scenario, tmp_path)


def test_condition_with_two_subjects_is_rejected(tmp_path: Path) -> None:
    """A condition names exactly one of ``stat``, ``item``, and ``status``."""
    scenario = minimal("2")
    add_status_condition(scenario)
    scenario["actions"][0]["requires"][0]["stat"] = "energy"
    assert not is_valid(scenario, tmp_path)


def test_v1_document_is_valid_under_v2(tmp_path: Path) -> None:
    """Every v1 example stays valid when its version is changed to ``"2"``."""
    for name in ("minimal.json", "full.json"):
        scenario: Scenario = json.loads((EXAMPLES / name).read_text(encoding="utf-8"))
        assert is_valid(scenario, tmp_path), name
        scenario["schema_version"] = "2"
        assert is_valid(scenario, tmp_path), name


def test_v1_event_needs_non_empty_effects(tmp_path: Path) -> None:
    """Under ``"1"`` an event with empty ``effects`` is invalid, as before."""
    scenario = minimal("1")
    scenario["events"] = [{"id": "nap", "label": "Nap", "probability": 0.5, "effects": {}}]
    assert not is_valid(scenario, tmp_path)


@pytest.mark.parametrize(
    "event",
    [
        {},
        {"effects": {}},
        {"apply_statuses": []},
        {"effects": {}, "clear_statuses": []},
    ],
    ids=["nothing", "empty_effects", "empty_apply", "all_empty"],
)
def test_v2_event_needs_an_outcome(event: dict[str, Any], tmp_path: Path) -> None:
    """Under ``"2"`` an event needs non-empty effects, apply, or clear lists."""
    scenario = minimal("2")
    add_statuses(scenario)
    scenario["events"] = [{"id": "nap", "label": "Nap", "probability": 0.5, **event}]
    assert not is_valid(scenario, tmp_path)


def test_unsupported_version_is_rejected(tmp_path: Path) -> None:
    """Only ``"1"`` and ``"2"`` are accepted."""
    assert not is_valid(minimal("3"), tmp_path)


def test_feed_requires_cards_and_cards_require_feed(tmp_path: Path) -> None:
    """``feed`` and ``cards`` are declared together."""
    with_feed = minimal("2")
    add_feed(with_feed)
    no_cards = copy.deepcopy(with_feed)
    del no_cards["cards"]
    no_feed = copy.deepcopy(with_feed)
    del no_feed["feed"]
    del no_feed["actions"][1]["card"]
    assert not is_valid(no_cards, tmp_path)
    assert not is_valid(no_feed, tmp_path)


@pytest.mark.parametrize(
    ("path", "value"),
    [
        (("cards", 0, "weight"), 65536),
        (("cards", 0, "weight"), -1),
        (("statuses", 0, "action_scaling"), [{"stats": ["energy"], "percent": 10001}]),
        (("statuses", 0, "action_scaling"), [{"tags": [], "stats": ["energy"], "percent": 50}]),
        (("statuses", 0, "action_scaling"), [{"stats": [], "percent": 50}]),
        (("statuses", 0, "event_scaling"), [{"events": [], "percent": 50}]),
        (("statuses", 0, "duration"), 0),
        (("actions", 0, "apply_statuses"), ["dazed", "dazed"]),
        (("tags",), ["quiet", "quiet"]),
        (("feed", "size"), 0),
    ],
    ids=[
        "weight_too_big",
        "weight_negative",
        "percent_too_big",
        "empty_scaling_tags",
        "empty_scaling_stats",
        "empty_scaling_events",
        "zero_duration",
        "duplicate_apply",
        "duplicate_tag",
        "zero_feed_size",
    ],
)
def test_v2_bounds(path: tuple[str | int, ...], value: object, tmp_path: Path) -> None:
    """The v2 numeric bounds and non-empty lists are enforced by the schema."""
    scenario = minimal("2")
    add_feed(scenario)
    add_tags(scenario)
    add_statuses(scenario)
    assert is_valid(scenario, tmp_path)
    target: Any = scenario
    for key in path[:-1]:
        target = target[key]
    target[path[-1]] = value
    assert not is_valid(scenario, tmp_path)


def test_v2_full_example_is_valid(tmp_path: Path) -> None:
    """``schemas/examples/v2/full.json`` validates and uses ``schema_version`` ``"2"``."""
    path = EXAMPLES / "v2" / "full.json"
    scenario: Scenario = json.loads(path.read_text(encoding="utf-8"))
    assert scenario["schema_version"] == "2"
    assert is_valid(scenario, tmp_path)
