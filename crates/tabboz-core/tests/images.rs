//! Presentation images and the layered portrait (`docs/scenario-format.md`,
//! *Images*): they load, are exposed on the model, are rejected with a JSON
//! path when malformed, and never change the game.

use serde_json::{Value, json};
use tabboz_core::{Image, LayerId, Scenario, ScenarioErrorKind, SimulationEngine};

fn image(src: &str, alt: &str) -> Value {
    json!({ "src": src, "alt": alt })
}

fn layered(src: &str, alt: &str, layer: &str) -> Value {
    json!({ "src": src, "alt": alt, "layer": layer })
}

/// A scenario with a status, an item, a feed card and its reaction, an
/// action with outcomes, and an event with outcomes. With `images`, every
/// entity that may carry an image has one, and the scenario has a cover and
/// a portrait.
fn fixture(images: bool) -> Value {
    let mut doc = json!({
        "schema_version": "5", "id": "pictures", "name": "Pictures", "locale": "it",
        "max_steps": 30,
        "stats": [
            { "id": "mood", "label": "Umore", "min": 0, "max": 100, "initial": 50 },
            { "id": "cash", "label": "Soldi", "min": 0, "max": 100, "initial": 20 }
        ],
        "statuses": [ { "id": "cool", "label": "Figo", "duration": 3 } ],
        "items": [ { "id": "jacket", "label": "Giubbotto", "price": { "cash": 10 } } ],
        "feed": { "size": 1 },
        "cards": [ { "id": "meme", "label": "Meme", "weight": 1 } ],
        "actions": [
            { "id": "laugh", "label": "Ridi", "card": "meme", "effects": { "mood": 1 } },
            { "id": "buy_jacket", "label": "Compra", "acquires": "jacket" },
            { "id": "show_off", "label": "Fai il figo",
              "outcomes": [
                  { "weight": 1, "text": "Bene", "apply_statuses": [ "cool" ] },
                  { "weight": 1, "text": "Male", "effects": { "mood": -3 } }
              ] }
        ],
        "events": [
            { "id": "rain", "label": "Pioggia", "probability": 0.4,
              "outcomes": [
                  { "weight": 1, "effects": { "mood": -2 } },
                  { "weight": 2, "effects": { "cash": 1 } }
              ] }
        ],
        "termination": { "failure": [ { "stat": "mood", "op": "<=", "value": 0 } ] },
        "reward": { "stat_weights": { "mood": 1.0 } }
    });
    if images {
        doc["image"] = image("cover.svg", "Copertina");
        doc["portrait"] = json!({
            "base": image("portrait/base.svg", "Un ragazzo"),
            "layers": [ "legs", "torso", "hair" ]
        });
        doc["statuses"][0]["image"] = layered("portrait/cool-hair.svg", "Capelli col gel", "hair");
        doc["items"][0]["image"] = layered("items/jacket.png", "Un giubbotto", "torso");
        doc["cards"][0]["image"] = image("cards/meme.webp", "Un meme");
        doc["actions"][0]["image"] = image("actions/laugh.svg", "Risata");
        doc["actions"][2]["outcomes"][1]["image"] = image("outcomes/flop.svg", "Figuraccia");
        doc["events"][0]["image"] = image("events/rain_1.svg", "Pioggia");
        doc["events"][0]["outcomes"][0]["image"] = image("events/puddle.svg", "Pozzanghera");
    }
    doc
}

fn load(doc: &Value) -> Result<Scenario, String> {
    Scenario::from_json_str(&doc.to_string()).map_err(|e| e.to_string())
}

fn src(image: Option<&Image>) -> Option<&str> {
    image.map(Image::src)
}

#[test]
fn images_load_on_every_entity() {
    let scenario = load(&fixture(true)).expect("valid");
    let cover = scenario.image().expect("cover");
    assert_eq!(
        (cover.src(), cover.alt(), cover.layer()),
        ("cover.svg", "Copertina", None)
    );

    let portrait = scenario.portrait().expect("portrait");
    assert_eq!(portrait.base().src(), "portrait/base.svg");
    let layers: Vec<&str> = portrait.layers().iter().map(LayerId::as_str).collect();
    assert_eq!(layers, ["legs", "torso", "hair"]);

    let status = scenario.statuses()[0].image().expect("status image");
    assert_eq!(status.layer().map(LayerId::as_str), Some("hair"));
    let item = scenario.items()[0].image().expect("item image");
    assert_eq!(
        (item.src(), item.alt()),
        ("items/jacket.png", "Un giubbotto")
    );
    assert_eq!(item.layer().map(LayerId::as_str), Some("torso"));
    assert_eq!(src(scenario.cards()[0].image()), Some("cards/meme.webp"));
    assert_eq!(
        src(scenario.actions()[0].image()),
        Some("actions/laugh.svg")
    );
    assert_eq!(src(scenario.actions()[1].image()), None);
    let outcomes = scenario.actions()[2].outcomes();
    assert_eq!(src(outcomes[0].image()), None);
    assert_eq!(src(outcomes[1].image()), Some("outcomes/flop.svg"));
    assert_eq!(src(scenario.events()[0].image()), Some("events/rain_1.svg"));
    assert_eq!(
        src(scenario.events()[0].outcomes()[0].image()),
        Some("events/puddle.svg")
    );
}

#[test]
fn images_lists_every_image_with_its_path() {
    let scenario = load(&fixture(true)).expect("valid");
    let listed: Vec<(String, &str)> = scenario
        .images()
        .into_iter()
        .map(|(path, image)| (path.to_string(), image.src()))
        .collect();
    let expected = [
        ("image", "cover.svg"),
        ("portrait.base", "portrait/base.svg"),
        ("statuses[0].image", "portrait/cool-hair.svg"),
        ("items[0].image", "items/jacket.png"),
        ("cards[0].image", "cards/meme.webp"),
        ("actions[0].image", "actions/laugh.svg"),
        ("actions[2].outcomes[1].image", "outcomes/flop.svg"),
        ("events[0].image", "events/rain_1.svg"),
        ("events[0].outcomes[0].image", "events/puddle.svg"),
    ];
    let expected: Vec<(String, &str)> = expected
        .iter()
        .map(|(p, s)| ((*p).to_owned(), *s))
        .collect();
    assert_eq!(listed, expected);
}

#[test]
fn a_scenario_without_images_has_none() {
    let scenario = load(&fixture(false)).expect("valid");
    assert!(scenario.image().is_none());
    assert!(scenario.portrait().is_none());
    assert!(scenario.images().is_empty());
}

#[test]
fn images_do_not_change_trajectory() {
    let engine = |images| {
        let scenario = load(&fixture(images)).expect("valid");
        let mut engine = SimulationEngine::new(scenario);
        engine.reset(11);
        engine
    };
    let mut plain = engine(false);
    let mut pictured = engine(true);
    assert_eq!(plain.state(), pictured.state());
    for step in 0..30 {
        assert_eq!(plain.observation(), pictured.observation(), "step {step}");
        assert_eq!(plain.action_mask(), pictured.action_mask(), "step {step}");
        let legal = plain.legal_actions();
        let action = legal[step % legal.len()];
        let a = plain.step(action);
        let b = pictured.step(action);
        assert_eq!(a, b, "step {step}");
        assert_eq!(plain.state(), pictured.state(), "step {step}");
        if a.is_ok_and(|r| r.terminated() || r.truncated()) {
            break;
        }
    }
}

/// Applies `edit` to the fixture with images and returns the load error.
fn error(edit: impl FnOnce(&mut Value)) -> String {
    let mut doc = fixture(true);
    edit(&mut doc);
    load(&doc).expect_err("rejected")
}

const PATH_HINT: &str = "(expected a relative path of segments made of a-z, 0-9, \
                         \"_\", \"-\", and \".\", none starting with \".\", ending in \
                         .svg, .png, or .webp, at most 256 bytes)";

#[test]
fn malformed_sources_are_rejected() {
    let long = format!("{}.svg", "a".repeat(253));
    for bad in [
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
        long.as_str(),
    ] {
        let message = error(|doc| doc["items"][0]["image"]["src"] = json!(bad));
        assert_eq!(
            message,
            format!("items[0].image.src: invalid image path {bad:?} {PATH_HINT}"),
            "{bad:?}"
        );
    }
    let longest = format!("{}.svg", "a".repeat(252));
    for good in [
        "a.svg",
        "dir/sub_dir/file-1.name.png",
        "-.webp",
        "_x/y.svg",
        longest.as_str(),
    ] {
        let mut doc = fixture(true);
        doc["image"]["src"] = json!(good);
        load(&doc).unwrap_or_else(|e| panic!("{good:?}: {e}"));
    }
}

#[test]
fn image_fields_are_checked() {
    let cases: Vec<(String, &str)> = vec![
        (
            error(|doc| doc["events"][0]["image"]["alt"] = json!("")),
            "events[0].image.alt: must not be empty",
        ),
        (
            error(|doc| {
                doc["cards"][0]["image"]
                    .as_object_mut()
                    .expect("object")
                    .remove("alt");
            }),
            "cards[0].image.alt: missing required field",
        ),
        (
            error(|doc| {
                doc["image"].as_object_mut().expect("object").remove("src");
            }),
            "image.src: missing required field",
        ),
        (
            error(|doc| doc["actions"][0]["image"]["width"] = json!(32)),
            "actions[0].image.width: unknown field (expected one of: src, alt, layer)",
        ),
        (
            error(|doc| doc["actions"][0]["image"] = json!("laugh.svg")),
            "actions[0].image: expected an object, found string",
        ),
    ];
    for (found, expected) in cases {
        assert_eq!(found, expected);
    }
}

#[test]
fn layers_are_checked() {
    let cases: Vec<(String, &str)> = vec![
        (
            error(|doc| doc["items"][0]["image"]["layer"] = json!("hat")),
            r#"items[0].image.layer: unknown layer "hat""#,
        ),
        (
            error(|doc| {
                doc.as_object_mut().expect("object").remove("portrait");
            }),
            r#"statuses[0].image.layer: unknown layer "hair""#,
        ),
        (
            error(|doc| doc["items"][0]["image"]["layer"] = json!("Torso")),
            r#"items[0].image.layer: invalid id "Torso" (expected snake_case matching ^[a-z][a-z0-9]*(_[a-z0-9]+)*$, at most 64 characters)"#,
        ),
        (
            error(|doc| doc["actions"][0]["image"]["layer"] = json!("torso")),
            "actions[0].image.layer: only item and status images can name a layer",
        ),
        (
            error(|doc| doc["actions"][2]["outcomes"][1]["image"]["layer"] = json!("torso")),
            "actions[2].outcomes[1].image.layer: only item and status images can name a layer",
        ),
        (
            error(|doc| doc["events"][0]["image"]["layer"] = json!("torso")),
            "events[0].image.layer: only item and status images can name a layer",
        ),
        (
            error(|doc| doc["cards"][0]["image"]["layer"] = json!("torso")),
            "cards[0].image.layer: only item and status images can name a layer",
        ),
        (
            error(|doc| doc["image"]["layer"] = json!("torso")),
            "image.layer: only item and status images can name a layer",
        ),
        (
            error(|doc| doc["portrait"]["base"]["layer"] = json!("torso")),
            "portrait.base.layer: only item and status images can name a layer",
        ),
        (
            error(|doc| doc["portrait"]["layers"] = json!([])),
            "portrait.layers: must contain at least one element",
        ),
        (
            error(|doc| doc["portrait"]["layers"] = json!(["legs", "torso", "legs"])),
            "portrait.layers[2]: duplicate layer \"legs\" (first listed at portrait.layers[0])",
        ),
        (
            error(|doc| {
                doc["portrait"]
                    .as_object_mut()
                    .expect("object")
                    .remove("base");
            }),
            "portrait.base: missing required field",
        ),
        (
            error(|doc| doc["portrait"]["frame"] = json!(true)),
            "portrait.frame: unknown field (expected one of: base, layers)",
        ),
    ];
    for (found, expected) in cases {
        assert_eq!(found, expected);
    }
}

/// Applies `edit` to the fixture with images and returns the error kind.
fn error_kind(edit: impl FnOnce(&mut Value)) -> ScenarioErrorKind {
    let mut doc = fixture(true);
    edit(&mut doc);
    Scenario::from_json_str(&doc.to_string())
        .expect_err("rejected")
        .kind
}

#[test]
fn image_error_kinds_are_exposed() {
    assert_eq!(
        error_kind(|doc| doc["image"]["src"] = json!("../cover.svg")),
        ScenarioErrorKind::InvalidImagePath {
            src: "../cover.svg".to_owned()
        }
    );
    assert_eq!(
        error_kind(|doc| doc["items"][0]["image"]["layer"] = json!("hat")),
        ScenarioErrorKind::UnknownLayer {
            id: "hat".to_owned()
        }
    );
    assert_eq!(
        error_kind(|doc| doc["cards"][0]["image"]["layer"] = json!("Torso")),
        ScenarioErrorKind::LayerNotAllowed
    );
    let ScenarioErrorKind::DuplicateLayer { id, first } =
        error_kind(|doc| doc["portrait"]["layers"] = json!(["legs", "legs"]))
    else {
        panic!("expected a duplicate layer");
    };
    assert_eq!(id, "legs");
    assert_eq!(first.to_string(), "portrait.layers[0]");
}
