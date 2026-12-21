"""Tests for the image and portrait rules of ``schemas/scenario.schema.json``.

Each test builds a scenario from ``schemas/examples/minimal.json``, changes it, and
validates it with ``check-jsonschema`` (see ``schema_helpers``). The image paths
are the ones ``crates/tabboz-core/tests/images.rs`` gives the loader, so the schema
and the loader accept and reject the same documents.
"""

from collections.abc import Callable
from pathlib import Path

import pytest

from schema_helpers import Scenario, is_valid, minimal


def with_images() -> Scenario:
    """Builds the minimal example with a cover, a portrait, and an item and action image.

    Returns:
        A valid scenario whose item image names the portrait layer ``torso``.
    """
    scenario = minimal()
    scenario["image"] = {"src": "cover.svg", "alt": "Cover"}
    scenario["portrait"] = {
        "base": {"src": "portrait/base.svg", "alt": "Base"},
        "layers": ["legs", "torso"],
    }
    scenario["items"] = [
        {"id": "jacket", "label": "Jacket", "image": {"src": "jacket.png", "alt": "A jacket"}}
    ]
    scenario["items"][0]["image"]["layer"] = "torso"
    scenario["actions"][0]["image"] = {"src": "actions/wait.webp", "alt": "Waiting"}
    return scenario


def test_images_are_accepted(tmp_path: Path) -> None:
    """A cover, a portrait, a layered item image, and an action image are valid."""
    assert is_valid(with_images(), tmp_path)


@pytest.mark.parametrize(
    "src",
    ["a.svg", "dir/sub_dir/file-1.name.png", "-.webp", "_x/y.svg", "a" * 252 + ".svg"],
)
def test_well_formed_paths_are_accepted(src: str, tmp_path: Path) -> None:
    """Relative paths of well-formed segments with an allowed extension are valid."""
    scenario = with_images()
    scenario["image"]["src"] = src
    assert is_valid(scenario, tmp_path)


@pytest.mark.parametrize(
    "src",
    [
        "../cover.svg",
        "a/../cover.svg",
        "./cover.svg",
        "/cover.svg",
        "a//cover.svg",
        "cover.svg/",
        "https://example.org/cover.svg",
        "Cover.svg",
        "cover.gif",
        "cover",
        ".svg",
        "a/.hidden.svg",
        "cover svg.svg",
        "",
        "a" * 253 + ".svg",
    ],
)
def test_malformed_paths_are_rejected(src: str, tmp_path: Path) -> None:
    """The paths the loader rejects (rule 29) are invalid."""
    scenario = with_images()
    scenario["image"]["src"] = src
    assert not is_valid(scenario, tmp_path)


def drop_alt(scenario: Scenario) -> None:
    """Removes the cover's ``alt``."""
    del scenario["image"]["alt"]


def empty_alt(scenario: Scenario) -> None:
    """Empties the action image's ``alt``."""
    scenario["actions"][0]["image"]["alt"] = ""


def extra_image_field(scenario: Scenario) -> None:
    """Adds an unknown field to the cover."""
    scenario["image"]["width"] = 32


def action_layer(scenario: Scenario) -> None:
    """Gives the action image a layer (rule 30)."""
    scenario["actions"][0]["image"]["layer"] = "torso"


def cover_layer(scenario: Scenario) -> None:
    """Gives the cover a layer (rule 30)."""
    scenario["image"]["layer"] = "torso"


def base_layer(scenario: Scenario) -> None:
    """Gives the portrait base a layer (rule 30)."""
    scenario["portrait"]["base"]["layer"] = "torso"


def bad_layer_id(scenario: Scenario) -> None:
    """Names a layer that is not an id."""
    scenario["items"][0]["image"]["layer"] = "Torso"


def no_layers(scenario: Scenario) -> None:
    """Empties the portrait layers."""
    scenario["portrait"]["layers"] = []


def repeated_layer(scenario: Scenario) -> None:
    """Lists a portrait layer twice (rule 13)."""
    scenario["portrait"]["layers"] = ["legs", "legs"]


def no_base(scenario: Scenario) -> None:
    """Removes the portrait base."""
    del scenario["portrait"]["base"]


def extra_portrait_field(scenario: Scenario) -> None:
    """Adds an unknown field to the portrait."""
    scenario["portrait"]["frame"] = True


@pytest.mark.parametrize(
    "edit",
    [
        drop_alt,
        empty_alt,
        extra_image_field,
        action_layer,
        cover_layer,
        base_layer,
        bad_layer_id,
        no_layers,
        repeated_layer,
        no_base,
        extra_portrait_field,
    ],
)
def test_malformed_images_are_rejected(edit: Callable[[Scenario], None], tmp_path: Path) -> None:
    """Missing or empty fields, unknown fields, and misplaced layers are invalid."""
    scenario = with_images()
    edit(scenario)
    assert not is_valid(scenario, tmp_path)


@pytest.mark.parametrize("entity", ["status", "card", "event", "outcome"])
def test_layers_are_limited_to_items_and_statuses(entity: str, tmp_path: Path) -> None:
    """A status image may name a layer; a card, event, or outcome image may not."""
    scenario = with_images()
    layered = {"src": "x.svg", "alt": "X", "layer": "legs"}
    if entity == "status":
        scenario["statuses"] = [{"id": "cool", "label": "Cool", "image": layered}]
    elif entity == "card":
        scenario["feed"] = {"size": 1}
        scenario["cards"] = [{"id": "meme", "label": "Meme", "weight": 1, "image": layered}]
        scenario["actions"].append({"id": "laugh", "label": "Laugh", "card": "meme"})
    elif entity == "event":
        scenario["events"] = [
            {
                "id": "rain",
                "label": "Rain",
                "probability": 0.5,
                "effects": {"energy": -1},
                "image": layered,
            }
        ]
    else:
        scenario["actions"][0]["outcomes"] = [
            {"weight": 1, "image": layered},
            {"weight": 1},
        ]
    assert is_valid(scenario, tmp_path) == (entity == "status")
