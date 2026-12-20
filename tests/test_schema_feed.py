"""Tests for the tag, status, feed, and stat ``listed`` rules of ``schemas/scenario.schema.json``.

Each test builds a scenario from ``schemas/examples/minimal.json``, changes it, and
validates it with ``check-jsonschema`` (see ``schema_helpers``). It also checks that
``schema_version`` accepts only ``"5"``.
"""

import copy
import json
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

from schema_helpers import EXAMPLES, Scenario, is_valid, minimal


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


FEATURES: dict[str, Callable[[Scenario], None]] = {
    "statuses": add_statuses,
    "tags": add_tags,
    "action_tags": add_action_tags,
    "action_apply_statuses": add_action_apply,
    "event_without_effects": add_status_event,
    "feed": add_feed,
}


@pytest.mark.parametrize("feature", sorted(FEATURES))
def test_feature_is_accepted(feature: str, tmp_path: Path) -> None:
    """The minimal example with one tag, status, or feed feature added is valid."""
    scenario = minimal()
    FEATURES[feature](scenario)
    assert is_valid(scenario, tmp_path)


def test_status_condition_is_accepted(tmp_path: Path) -> None:
    """A condition may compare a status instead of a stat or item."""
    scenario = minimal()
    add_status_condition(scenario)
    assert is_valid(scenario, tmp_path)


def test_condition_with_two_subjects_is_rejected(tmp_path: Path) -> None:
    """A condition names exactly one of ``stat``, ``item``, and ``status``."""
    scenario = minimal()
    add_status_condition(scenario)
    scenario["actions"][0]["requires"][0]["stat"] = "energy"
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
def test_event_with_empty_status_lists_needs_content(event: dict[str, Any], tmp_path: Path) -> None:
    """Empty ``effects`` and status lists are not content: the event is invalid."""
    scenario = minimal()
    add_statuses(scenario)
    scenario["events"] = [{"id": "nap", "label": "Nap", "probability": 0.5, **event}]
    assert not is_valid(scenario, tmp_path)


@pytest.mark.parametrize("version", ["1", "2", "3", "4", "6", "0", "5.0"])
def test_only_version_5_is_accepted(version: str, tmp_path: Path) -> None:
    """``schema_version`` is ``"5"``; retired and unknown versions are invalid."""
    scenario = minimal()
    assert scenario["schema_version"] == "5"
    assert is_valid(scenario, tmp_path)
    scenario["schema_version"] = version
    assert not is_valid(scenario, tmp_path)


def test_feed_requires_cards_and_cards_require_feed(tmp_path: Path) -> None:
    """``feed`` and ``cards`` are declared together."""
    with_feed = minimal()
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
def test_feed_and_status_bounds(path: tuple[str | int, ...], value: object, tmp_path: Path) -> None:
    """The tag, status, and feed bounds and non-empty lists are enforced by the schema."""
    scenario = minimal()
    add_feed(scenario)
    add_tags(scenario)
    add_statuses(scenario)
    assert is_valid(scenario, tmp_path)
    target: Any = scenario
    for key in path[:-1]:
        target = target[key]
    target[path[-1]] = value
    assert not is_valid(scenario, tmp_path)


def test_feed_example_is_valid(tmp_path: Path) -> None:
    """``schemas/examples/full_feed.json`` validates and uses ``schema_version`` ``"5"``."""
    path = EXAMPLES / "full_feed.json"
    scenario: Scenario = json.loads(path.read_text(encoding="utf-8"))
    assert scenario["schema_version"] == "5"
    assert is_valid(scenario, tmp_path)


@pytest.mark.parametrize(
    ("fields", "valid"),
    [
        ({"headline": True}, True),
        ({"headline": True, "observable": True}, True),
        ({"headline": False, "observable": False}, True),
        ({"observable": False}, True),
        ({"headline": True, "observable": False}, False),
        ({"headline": 1}, False),
    ],
)
def test_headline_status_must_be_observable(
    fields: dict[str, Any], valid: bool, tmp_path: Path
) -> None:
    """``headline`` is a boolean, and a headline status is observable (loader rule 26)."""
    scenario = minimal()
    add_statuses(scenario)
    scenario["statuses"][0].update(fields)
    assert is_valid(scenario, tmp_path) is valid


@pytest.mark.parametrize(
    ("fields", "valid"),
    [
        ({"listed": False}, True),
        ({"listed": False, "observable": True}, True),
        ({"listed": True, "observable": False}, True),
        ({"observable": False}, True),
        ({"listed": False, "observable": False}, False),
        ({"listed": 0}, False),
    ],
)
def test_unlisted_stat_must_be_observable(
    fields: dict[str, Any], valid: bool, tmp_path: Path
) -> None:
    """``listed`` is a boolean, and an unlisted stat is observable (loader rule 27)."""
    scenario = minimal()
    scenario["stats"][0].update(fields)
    assert is_valid(scenario, tmp_path) is valid
