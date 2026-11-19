"""Tests for the format v3 rules of ``schemas/scenario.schema.json``.

Each test builds a scenario from ``schemas/examples/minimal.json``, changes it, and
validates it with ``check-jsonschema``, the same tool the CI schema job uses. The
negative fixtures are the invalid examples of format v3: v3 fields are rejected under
``"1"`` and ``"2"`` and accepted under ``"3"``, and the v3 rules the schema can express
(event source, event memory, weights, outcome counts) are enforced.
"""

import copy
import json
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

from test_schema_v2 import EXAMPLES, Scenario, is_valid, minimal

ITEM: dict[str, Any] = {"id": "lantern", "label": "Lantern"}
OUTCOMES: list[dict[str, Any]] = [
    {"weight": 3, "text": "Nothing happens."},
    {"weight": 1, "effects": {"energy": -1}},
]


def event(**fields: object) -> dict[str, Any]:
    """Builds an independent event with the given extra fields.

    Args:
        **fields: Fields added to, or replacing, the defaults.

    Returns:
        An event with ``id``, ``label``, and ``probability``.
    """
    return {"id": "trip", "label": "Trip", "probability": 0.5, **fields}


def deck_event(**fields: object) -> dict[str, Any]:
    """Builds a member of the deck ``street`` with the given extra fields.

    Args:
        **fields: Fields added to, or replacing, the defaults.

    Returns:
        An event with ``id``, ``label``, ``deck``, ``weight``, and ``effects``.
    """
    return {
        "id": "busker",
        "label": "Busker",
        "deck": "street",
        "weight": 2,
        "effects": {"energy": 1},
        **fields,
    }


def add_deck(scenario: Scenario) -> None:
    """Declares the deck ``street`` with one member event."""
    scenario["decks"] = [{"id": "street", "probability": 0.25}]
    scenario["events"] = [deck_event()]


def add_action_item_effects(scenario: Scenario) -> None:
    """Makes the only action give an item through ``item_effects``."""
    scenario["items"] = [copy.deepcopy(ITEM)]
    scenario["actions"][0]["item_effects"] = {"lantern": 1}


def add_action_outcomes(scenario: Scenario) -> None:
    """Gives the only action two outcomes."""
    scenario["actions"][0]["outcomes"] = copy.deepcopy(OUTCOMES)


def add_event_item_effects(scenario: Scenario) -> None:
    """Adds an event whose only content is ``item_effects``."""
    scenario["items"] = [copy.deepcopy(ITEM)]
    scenario["events"] = [event(item_effects={"lantern": -1})]


def add_event_outcomes(scenario: Scenario) -> None:
    """Adds an event whose only content is ``outcomes``."""
    scenario["events"] = [event(outcomes=copy.deepcopy(OUTCOMES))]


def add_event_once(scenario: Scenario) -> None:
    """Adds an event that fires at most once."""
    scenario["events"] = [event(effects={"energy": -1}, once=True)]


def add_event_cooldown(scenario: Scenario) -> None:
    """Adds an event with a cooldown."""
    scenario["events"] = [event(effects={"energy": -1}, cooldown=4)]


V3_FEATURES: dict[str, Callable[[Scenario], None]] = {
    "decks": add_deck,
    "empty_decks": lambda s: s.update(decks=[]),
    "action_item_effects": add_action_item_effects,
    "action_outcomes": add_action_outcomes,
    "event_item_effects": add_event_item_effects,
    "event_outcomes": add_event_outcomes,
    "event_once": add_event_once,
    "event_cooldown": add_event_cooldown,
}


@pytest.mark.parametrize("version", ["1", "2"])
@pytest.mark.parametrize("feature", sorted(V3_FEATURES))
def test_v3_feature_is_rejected_under_older_versions(
    feature: str, version: str, tmp_path: Path
) -> None:
    """A v1 or v2 document using a v3 field is invalid."""
    scenario = minimal(version)
    assert is_valid(scenario, tmp_path)
    V3_FEATURES[feature](scenario)
    assert not is_valid(scenario, tmp_path)


@pytest.mark.parametrize("feature", sorted(V3_FEATURES))
def test_v3_feature_is_accepted_under_v3(feature: str, tmp_path: Path) -> None:
    """The same document with ``schema_version`` ``"3"`` is valid."""
    scenario = minimal("3")
    V3_FEATURES[feature](scenario)
    assert is_valid(scenario, tmp_path)


@pytest.mark.parametrize(
    "extra",
    [
        {"deck": "street", "weight": 1},
        {"weight": 1},
        {"weight_modifiers": []},
        {"item_effects": {"lantern": 1}},
        {"once": False},
    ],
    ids=["deck", "weight", "weight_modifiers", "item_effects", "once_false"],
)
@pytest.mark.parametrize("version", ["1", "2"])
def test_single_v3_event_field_is_rejected_under_older_versions(
    extra: dict[str, Any], version: str, tmp_path: Path
) -> None:
    """Each v3 event field is rejected on its own on an otherwise valid event."""
    scenario = minimal(version)
    scenario["events"] = [event(effects={"energy": -1})]
    assert is_valid(scenario, tmp_path)
    scenario["events"][0].update(extra)
    assert not is_valid(scenario, tmp_path)


@pytest.mark.parametrize("version", ["1", "2"])
def test_older_event_needs_a_probability(version: str, tmp_path: Path) -> None:
    """Under ``"1"`` and ``"2"`` every event has a ``probability``, as before."""
    scenario = minimal(version)
    scenario["events"] = [{"id": "trip", "label": "Trip", "effects": {"energy": -1}}]
    assert not is_valid(scenario, tmp_path)


@pytest.mark.parametrize(
    ("name", "version"),
    [("minimal.json", "1"), ("full.json", "1"), ("full_feed.json", "2")],
)
def test_older_document_is_valid_under_v3(name: str, version: str, tmp_path: Path) -> None:
    """An example without version 3 content is valid both as ``version`` and as ``"3"``."""
    scenario: Scenario = json.loads((EXAMPLES / name).read_text(encoding="utf-8"))
    assert is_valid(scenario, tmp_path)
    scenario["schema_version"] = version
    assert is_valid(scenario, tmp_path)


def test_unsupported_version_is_rejected(tmp_path: Path) -> None:
    """Only ``"1"``, ``"2"``, and ``"3"`` are accepted."""
    assert not is_valid(minimal("4"), tmp_path)
    assert not is_valid(minimal("0"), tmp_path)


@pytest.mark.parametrize(
    "fields",
    [
        {"probability": 0.5, "deck": "street", "weight": 1},
        {},
        {"deck": "street"},
        {"probability": 0.5, "weight": 1},
        {"probability": 0.5, "weight_modifiers": []},
    ],
    ids=[
        "probability_and_deck",
        "neither",
        "deck_without_weight",
        "weight_without_deck",
        "modifiers_without_deck",
    ],
)
def test_event_source_rules(fields: dict[str, Any], tmp_path: Path) -> None:
    """An event has exactly one of ``probability`` and ``deck``; weights go with a deck."""
    scenario = minimal("3")
    add_deck(scenario)
    assert is_valid(scenario, tmp_path)
    scenario["events"] = [{"id": "trip", "label": "Trip", "effects": {"energy": -1}, **fields}]
    assert not is_valid(scenario, tmp_path)


@pytest.mark.parametrize("once", [True, False])
def test_once_with_cooldown_is_rejected(once: bool, tmp_path: Path) -> None:
    """``once`` and ``cooldown`` are mutually exclusive, whatever the value of ``once``."""
    scenario = minimal("3")
    scenario["events"] = [event(effects={"energy": -1}, once=once)]
    assert is_valid(scenario, tmp_path)
    scenario["events"][0]["cooldown"] = 3
    assert not is_valid(scenario, tmp_path)


@pytest.mark.parametrize(
    "content",
    [
        {},
        {"effects": {}},
        {"item_effects": {}},
        {"effects": {}, "item_effects": {}, "apply_statuses": [], "clear_statuses": []},
    ],
    ids=["nothing", "empty_effects", "empty_item_effects", "all_empty"],
)
def test_v3_event_needs_content(content: dict[str, Any], tmp_path: Path) -> None:
    """Under ``"3"`` an event needs non-empty effects, item effects, status lists, or outcomes."""
    scenario = minimal("3")
    scenario["events"] = [event(**content)]
    assert not is_valid(scenario, tmp_path)


@pytest.mark.parametrize(
    ("path", "value"),
    [
        (("actions", 0, "outcomes"), [{"weight": 1}]),
        (("actions", 0, "outcomes"), [{"weight": 1}] * 257),
        (("actions", 0, "outcomes", 0, "weight"), 0),
        (("actions", 0, "outcomes", 0, "weight"), 65536),
        (("actions", 0, "outcomes", 0), {"text": "No weight."}),
        (("actions", 0, "outcomes", 0, "probability"), 0.5),
        (("actions", 0, "outcomes", 0, "weight_modifiers"), [{"conditions": [], "add": 1}]),
        (("actions", 0, "outcomes", 0, "apply_statuses"), ["dazed", "dazed"]),
        (("actions", 0, "item_effects"), {"lantern": 0}),
        (("actions", 0, "item_effects"), {"lantern": 1.5}),
        (("actions", 0, "item_effects"), {"Bad Key": 1}),
        (("events", 0, "weight"), 0),
        (("events", 0, "weight"), 65536),
        (("events", 0, "cooldown"), 0),
        (("events", 0, "once"), "yes"),
        (("decks", 0, "probability"), 1.5),
        (("decks", 0), {"id": "street"}),
        (("decks", 0, "label"), "Street"),
    ],
    ids=[
        "one_outcome",
        "too_many_outcomes",
        "outcome_weight_zero",
        "outcome_weight_too_big",
        "outcome_without_weight",
        "outcome_unknown_field",
        "outcome_modifier_without_conditions",
        "outcome_duplicate_apply",
        "item_delta_zero",
        "item_delta_fraction",
        "item_bad_id",
        "deck_weight_zero",
        "deck_weight_too_big",
        "zero_cooldown",
        "once_not_boolean",
        "deck_probability_too_big",
        "deck_without_probability",
        "deck_unknown_field",
    ],
)
def test_v3_bounds(path: tuple[str | int, ...], value: object, tmp_path: Path) -> None:
    """The v3 numeric bounds, counts, and object shapes are enforced by the schema."""
    scenario = minimal("3")
    add_deck(scenario)
    add_action_item_effects(scenario)
    add_action_outcomes(scenario)
    assert is_valid(scenario, tmp_path)
    target: Any = scenario
    for key in path[:-1]:
        target = target[key]
    target[path[-1]] = value
    assert not is_valid(scenario, tmp_path)


def test_outcome_limits_are_accepted(tmp_path: Path) -> None:
    """An outcome list may hold 256 entries of weight 65535, and an outcome may be empty."""
    scenario = minimal("3")
    scenario["actions"][0]["outcomes"] = [{"weight": 65535}] * 256
    assert is_valid(scenario, tmp_path)


def test_decks_example_is_valid(tmp_path: Path) -> None:
    """``schemas/examples/full_decks.json`` validates and uses ``schema_version`` ``"3"``."""
    path = EXAMPLES / "full_decks.json"
    scenario: Scenario = json.loads(path.read_text(encoding="utf-8"))
    assert scenario["schema_version"] == "3"
    assert is_valid(scenario, tmp_path)


@pytest.mark.parametrize("version", ["1", "2"])
def test_decks_example_is_invalid_under_older_versions(version: str, tmp_path: Path) -> None:
    """The decks example uses fields that versions 1 and 2 forbid."""
    path = EXAMPLES / "full_decks.json"
    scenario: Scenario = json.loads(path.read_text(encoding="utf-8"))
    scenario["schema_version"] = version
    assert not is_valid(scenario, tmp_path)
