//! Checks the scenario presentation view (`Session::scenario_view`) against
//! the core, natively and on `wasm32`:
//!
//! - for every golden scenario, every shipped scenario, and the
//!   `schemas/examples/full*.json` examples (which use every image field),
//!   each field of the view, images and the portrait included, equals the
//!   matching core accessor, so a renamed or dropped core field can't
//!   silently reach the UI as `undefined`;
//! - the list of shipped scenarios below covers `scenarios/*.json`;
//! - spot checks of labels, bounds, and indices on an inline fixture.

#[path = "../../tabboz-core/tests/support/golden.rs"]
#[allow(
    dead_code,
    reason = "shared with the core golden tests; only part of it is used here"
)]
mod golden;

use serde_json::{Value, json};
use tabboz_core::{Feed, Image, ItemIndex, LayerId, Portrait, Scenario, TagId, WeightedOutcome};
use tabboz_wasm::boundary::mirror;
use tabboz_wasm::view::{ImageView, OutcomeView, PortraitView, ScenarioView};
use tabboz_wasm::{ErrorKind, Session};

#[cfg(target_arch = "wasm32")]
use tsify::Tsify;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// The shipped scenarios, embedded so that the test also runs on `wasm32`.
/// `shipped_list_covers_the_scenarios_directory` keeps it complete.
const SHIPPED: &[(&str, &str)] = &[
    (
        "outrage_bubble.json",
        include_str!("../../../scenarios/outrage_bubble.json"),
    ),
    (
        "private_street.json",
        include_str!("../../../scenarios/private_street.json"),
    ),
    (
        "small_town_1997.json",
        include_str!("../../../scenarios/small_town_1997.json"),
    ),
];

/// The `schemas/examples/full*.json` examples, which together use every
/// image field. `example_list_covers_the_full_examples` keeps it complete.
const EXAMPLES: &[(&str, &str)] = &[
    (
        "full.json",
        include_str!("../../../schemas/examples/full.json"),
    ),
    (
        "full_decks.json",
        include_str!("../../../schemas/examples/full_decks.json"),
    ),
    (
        "full_feed.json",
        include_str!("../../../schemas/examples/full_feed.json"),
    ),
];

/// Records `what` when `ok` is false.
fn note(diffs: &mut Vec<String>, what: String, ok: bool) {
    if !ok {
        diffs.push(what);
    }
}

/// Whether the image of the view equals the core's.
fn image_matches(view: Option<&ImageView>, core: Option<&Image>) -> bool {
    match (view, core) {
        (None, None) => true,
        (Some(v), Some(c)) => {
            v.src == c.src()
                && v.alt == c.alt()
                && v.layer.as_deref() == c.layer().map(LayerId::as_str)
        }
        _ => false,
    }
}

/// Whether the portrait of the view equals the core's.
fn portrait_matches(view: Option<&PortraitView>, core: Option<&Portrait>) -> bool {
    match (view, core) {
        (None, None) => true,
        (Some(v), Some(c)) => {
            let layers: Vec<&str> = c.layers().iter().map(LayerId::as_str).collect();
            image_matches(Some(&v.base), Some(c.base())) && v.layers == layers
        }
        _ => false,
    }
}

/// Whether the outcome texts and images of the view equal the core's.
fn outcomes_match(view: &[OutcomeView], core: &[WeightedOutcome]) -> bool {
    view.len() == core.len()
        && view.iter().zip(core).all(|(v, c)| {
            v.text.as_deref() == c.text() && image_matches(v.image.as_ref(), c.image())
        })
}

/// Compares the root fields, stats, actions, and items.
fn check_menu(view: &ScenarioView, core: &Scenario, diffs: &mut Vec<String>) {
    note(diffs, "id".into(), view.id == core.id().as_str());
    note(diffs, "name".into(), view.name == core.name());
    note(
        diffs,
        "description".into(),
        view.description.as_deref() == core.description(),
    );
    note(
        diffs,
        "image".into(),
        image_matches(view.image.as_ref(), core.image()),
    );
    note(
        diffs,
        "portrait".into(),
        portrait_matches(view.portrait.as_ref(), core.portrait()),
    );
    note(diffs, "locale".into(), view.locale == core.locale());
    note(
        diffs,
        "max_steps".into(),
        view.max_steps == core.max_steps(),
    );

    note(
        diffs,
        "stats.len".into(),
        view.stats.len() == core.stats().len(),
    );
    for (i, (v, c)) in view.stats.iter().zip(core.stats()).enumerate() {
        let ok = v.id == c.id().as_str()
            && v.label == c.label()
            && v.min == c.min()
            && v.max == c.max()
            && v.initial == c.initial()
            && v.observable == c.observable()
            && v.listed == c.listed()
            && v.value_labels.len() == c.value_labels().len()
            && v.value_labels
                .iter()
                .zip(c.value_labels())
                .all(|(v, c)| v.value == c.value() && v.label == c.label());
        note(diffs, format!("stats[{i}]"), ok);
    }

    note(
        diffs,
        "actions.len".into(),
        view.actions.len() == core.actions().len(),
    );
    for (i, (v, c)) in view.actions.iter().zip(core.actions()).enumerate() {
        let tags: Vec<&str> = c.tags().iter().map(TagId::as_str).collect();
        let ok = v.id == c.id().as_str()
            && v.label == c.label()
            && v.description.as_deref() == c.description()
            && v.tags == tags
            && v.card == c.card()
            && v.answers == c.answers()
            && v.acquires == c.acquires().map(ItemIndex::get)
            && image_matches(v.image.as_ref(), c.image())
            && outcomes_match(&v.outcomes, c.outcomes());
        note(diffs, format!("actions[{i}]"), ok);
    }

    note(
        diffs,
        "items.len".into(),
        view.items.len() == core.items().len(),
    );
    for (i, (v, c)) in view.items.iter().zip(core.items()).enumerate() {
        let ok = v.id == c.id().as_str()
            && v.label == c.label()
            && v.description.as_deref() == c.description()
            && v.max_owned == c.max_owned()
            && v.observable == c.observable()
            && image_matches(v.image.as_ref(), c.image());
        note(diffs, format!("items[{i}]"), ok);
    }
}

/// Compares the statuses, feed, cards, and events.
fn check_world(view: &ScenarioView, core: &Scenario, diffs: &mut Vec<String>) {
    note(
        diffs,
        "statuses.len".into(),
        view.statuses.len() == core.statuses().len(),
    );
    for (i, (v, c)) in view.statuses.iter().zip(core.statuses()).enumerate() {
        let ok = v.id == c.id().as_str()
            && v.label == c.label()
            && v.description.as_deref() == c.description()
            && v.duration == c.duration()
            && v.observable == c.observable()
            && v.headline == c.headline()
            && image_matches(v.image.as_ref(), c.image());
        note(diffs, format!("statuses[{i}]"), ok);
    }

    note(
        diffs,
        "feed".into(),
        view.feed.as_ref().map(|feed| feed.size) == core.feed().map(Feed::size),
    );
    note(
        diffs,
        "cards.len".into(),
        view.cards.len() == core.cards().len(),
    );
    for (i, (v, c)) in view.cards.iter().zip(core.cards()).enumerate() {
        let ok = v.id == c.id().as_str()
            && v.label == c.label()
            && v.text.as_deref() == c.text()
            && image_matches(v.image.as_ref(), c.image());
        note(diffs, format!("cards[{i}]"), ok);
    }

    note(
        diffs,
        "events.len".into(),
        view.events.len() == core.events().len(),
    );
    for (i, (v, c)) in view.events.iter().zip(core.events()).enumerate() {
        let ok = v.id == c.id().as_str()
            && v.label == c.label()
            && v.text.as_deref() == c.text()
            && image_matches(v.image.as_ref(), c.image())
            && outcomes_match(&v.outcomes, c.outcomes());
        note(diffs, format!("events[{i}]"), ok);
    }
}

/// Compares every field of the view with the core accessors.
fn check(view: &ScenarioView, core: &Scenario) -> Result<(), String> {
    let mut diffs = Vec::new();
    check_menu(view, core, &mut diffs);
    check_world(view, core, &mut diffs);
    if diffs.is_empty() {
        Ok(())
    } else {
        Err(diffs.join(", "))
    }
}

fn check_document(name: &str, json: &str) -> Result<(), String> {
    let session = Session::new(json).map_err(|err| format!("{name}: {err}"))?;
    let view = session
        .scenario_view()
        .map_err(|err| format!("{name}: {err}"))?;
    let core = Scenario::from_json_str(json).map_err(|err| format!("{name}: {err}"))?;
    check(&view, &core).map_err(|diff| format!("{name}: view differs at {diff}"))
}

#[test]
fn view_matches_core_accessors() {
    let golden = golden::GOLDEN
        .iter()
        .map(|case| check_document(case.name, case.scenario));
    let shipped = SHIPPED
        .iter()
        .map(|(name, json)| check_document(name, json));
    let examples = EXAMPLES
        .iter()
        .map(|(name, json)| check_document(name, json));
    let failures: Vec<String> = golden
        .chain(shipped)
        .chain(examples)
        .filter_map(Result::err)
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every file in `scenarios/` is in [`SHIPPED`]. Native only: `wasm32` has
/// no filesystem.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn shipped_list_covers_the_scenarios_directory() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios");
    let mut on_disk: Vec<String> = std::fs::read_dir(&dir)
        .expect("scenarios/ is readable")
        .map(|entry| entry.expect("directory entry").file_name())
        .filter_map(|name| name.into_string().ok())
        .filter(|name| {
            std::path::Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();
    on_disk.sort();
    let listed: Vec<&str> = SHIPPED.iter().map(|(name, _)| *name).collect();
    assert_eq!(on_disk, listed, "update SHIPPED in this file");
}

/// Every `schemas/examples/full*.json` is in [`EXAMPLES`]. Native only:
/// `wasm32` has no filesystem.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn example_list_covers_the_full_examples() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/examples");
    let mut on_disk: Vec<String> = std::fs::read_dir(&dir)
        .expect("schemas/examples/ is readable")
        .map(|entry| entry.expect("directory entry").file_name())
        .filter_map(|name| name.into_string().ok())
        .filter(|name| {
            name.starts_with("full")
                && std::path::Path::new(name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();
    on_disk.sort();
    let listed: Vec<&str> = EXAMPLES.iter().map(|(name, _)| *name).collect();
    assert_eq!(on_disk, listed, "update EXAMPLES in this file");
}

/// The examples put an image on every kind of object that takes one, and a
/// portrait layer on an item image, so the comparison above covers each of
/// them with a value, not only with `None`. The inline fixture covers a
/// layered status image and an event outcome image.
#[test]
fn examples_carry_every_image_field() {
    let views: Vec<ScenarioView> = EXAMPLES
        .iter()
        .map(|(_, json)| {
            Session::new(json)
                .expect("example loads")
                .scenario_view()
                .expect("view builds")
        })
        .collect();
    let outcome_image = |outcomes: &[OutcomeView]| outcomes.iter().any(|o| o.image.is_some());
    let any = |f: &dyn Fn(&ScenarioView) -> bool| views.iter().any(f);
    let seen = [
        ("cover", any(&|v| v.image.is_some())),
        ("portrait", any(&|v| v.portrait.is_some())),
        (
            "action",
            any(&|v| v.actions.iter().any(|a| a.image.is_some())),
        ),
        (
            "outcome",
            any(&|v| {
                v.actions.iter().any(|a| outcome_image(&a.outcomes))
                    || v.events.iter().any(|e| outcome_image(&e.outcomes))
            }),
        ),
        ("item", any(&|v| v.items.iter().any(|i| i.image.is_some()))),
        (
            "item layer",
            any(&|v| {
                v.items
                    .iter()
                    .any(|i| i.image.as_ref().is_some_and(|m| m.layer.is_some()))
            }),
        ),
        (
            "status",
            any(&|v| v.statuses.iter().any(|s| s.image.is_some())),
        ),
        ("card", any(&|v| v.cards.iter().any(|c| c.image.is_some()))),
        (
            "event",
            any(&|v| v.events.iter().any(|e| e.image.is_some())),
        ),
    ];
    let missing: Vec<&str> = seen
        .iter()
        .filter(|(_, ok)| !ok)
        .map(|(name, _)| *name)
        .collect();
    assert!(missing.is_empty(), "no example uses: {missing:?}");
}

fn fixture() -> String {
    json!({
        "schema_version": "5", "id": "view_fixture", "name": "View fixture",
        "description": "A small world.", "locale": "en", "max_steps": 7,
        "image": { "src": "cover.png", "alt": "A small town." },
        "portrait": { "base": { "src": "me.svg", "alt": "Me." }, "layers": ["body", "head"] },
        "tags": ["social"],
        "stats": [
            { "id": "mood", "label": "Mood", "min": -5, "max": 5, "initial": 1,
              "value_labels": [ { "value": 5, "label": "Elated" },
                                { "value": -5, "label": "Gloomy" } ] },
            { "id": "secret", "label": "Secret", "min": 0, "max": 9, "initial": 0,
              "observable": false },
            { "id": "level", "label": "Level", "min": 0, "max": 3, "initial": 0,
              "listed": false }
        ],
        "statuses": [ { "id": "tired", "label": "Tired", "duration": 2 },
                      { "id": "rank", "label": "Rank", "headline": true,
                        "image": { "src": "rank.svg", "alt": "A badge.", "layer": "body" } } ],
        "feed": { "size": 1 },
        "cards": [ { "id": "rumor", "label": "Rumor", "text": "Did you hear?", "weight": 1,
                     "image": { "src": "rumor.png", "alt": "Whispers." } } ],
        "actions": [
            { "id": "rest", "label": "Rest", "description": "Sit down.",
              "image": { "src": "rest.png", "alt": "A bench." } },
            { "id": "chat", "label": "Chat", "tags": ["social"], "card": "rumor",
              "outcomes": [ { "weight": 1, "text": "Fun.",
                              "image": { "src": "fun.png", "alt": "Laughs." } },
                            { "weight": 1 } ] },
            { "id": "buy", "label": "Buy", "acquires": "hat" },
            { "id": "shelter", "label": "Shelter", "answers": "rain" }
        ],
        "items": [ { "id": "hat", "label": "Hat", "price": { "mood": 1 }, "max_owned": 3,
                     "image": { "src": "hat.svg", "alt": "A hat.", "layer": "head" } } ],
        "events": [
            { "id": "rain", "label": "Rain", "text": "It rains.", "probability": 0.5,
              "image": { "src": "rain.png", "alt": "Clouds." },
              "outcomes": [ { "weight": 1, "effects": { "mood": -1 },
                              "image": { "src": "wet.png", "alt": "Soaked." } },
                            { "weight": 1 } ] },
            { "id": "wind", "label": "Wind", "probability": 0.5, "effects": { "mood": 1 } }
        ]
    })
    .to_string()
}

/// The source, text alternative, and layer of an image of the view.
fn image(view: Option<&ImageView>) -> Option<(&str, &str, Option<&str>)> {
    view.map(|image| {
        (
            image.src.as_str(),
            image.alt.as_str(),
            image.layer.as_deref(),
        )
    })
}

#[test]
fn view_spot_checks_inline_fixture() {
    let view = Session::new(&fixture())
        .expect("fixture loads")
        .scenario_view()
        .expect("view builds");
    assert_eq!(view.name, "View fixture");
    assert_eq!(view.description.as_deref(), Some("A small world."));
    assert_eq!(view.locale, "en");
    assert_eq!(view.max_steps, 7);
    assert_eq!((view.stats[0].min, view.stats[0].max), (-5, 5));
    assert!(view.stats[0].observable && !view.stats[1].observable);
    assert!(view.stats[0].listed && view.stats[1].listed && !view.stats[2].listed);
    let labels: Vec<(i64, &str)> = view.stats[0]
        .value_labels
        .iter()
        .map(|entry| (entry.value, entry.label.as_str()))
        .collect();
    assert_eq!(labels, [(5, "Elated"), (-5, "Gloomy")]);
    assert!(view.stats[1].value_labels.is_empty());
    assert_eq!(view.actions[0].description.as_deref(), Some("Sit down."));
    assert_eq!(view.actions[0].card, None);
    assert!(view.actions[0].tags.is_empty() && view.actions[0].outcomes.is_empty());
    assert_eq!(view.actions[1].card, Some(0));
    assert_eq!(view.actions[1].tags, ["social"]);
    assert_eq!(view.actions[1].outcomes[0].text.as_deref(), Some("Fun."));
    assert_eq!(view.actions[1].outcomes[1].text, None);
    assert_eq!(view.actions[2].acquires, Some(0));
    assert_eq!(view.actions[2].description, None);
    assert_eq!(view.actions[3].answers, Some(0));
    assert!(
        view.actions[..3]
            .iter()
            .all(|action| action.answers.is_none())
    );
    assert_eq!(view.items[0].label, "Hat");
    assert_eq!(view.items[0].max_owned, 3);
    assert_eq!(view.statuses[0].duration, Some(2));
    assert!(!view.statuses[0].headline && view.statuses[1].headline);
    assert_eq!(view.statuses[1].duration, None);
    assert_eq!(view.feed.as_ref().map(|feed| feed.size), Some(1));
    assert_eq!(view.cards[0].text.as_deref(), Some("Did you hear?"));
    assert_eq!(view.events[0].text.as_deref(), Some("It rains."));
    assert!(view.events[1].outcomes.is_empty() && view.events[1].image.is_none());
    assert_eq!(
        image(view.image.as_ref()),
        Some(("cover.png", "A small town.", None))
    );
    let portrait = view.portrait.as_ref().expect("portrait");
    assert_eq!(image(Some(&portrait.base)), Some(("me.svg", "Me.", None)));
    assert_eq!(portrait.layers, ["body", "head"]);
    assert_eq!(
        image(view.actions[0].image.as_ref()),
        Some(("rest.png", "A bench.", None))
    );
    assert_eq!(
        image(view.actions[1].outcomes[0].image.as_ref()),
        Some(("fun.png", "Laughs.", None))
    );
    assert_eq!(view.actions[1].outcomes[1].image, None);
    assert_eq!(view.actions[2].image, None);
    assert_eq!(
        image(view.items[0].image.as_ref()),
        Some(("hat.svg", "A hat.", Some("head")))
    );
    assert_eq!(view.statuses[0].image, None);
    assert_eq!(
        image(view.statuses[1].image.as_ref()),
        Some(("rank.svg", "A badge.", Some("body")))
    );
    assert_eq!(
        image(view.cards[0].image.as_ref()),
        Some(("rumor.png", "Whispers.", None))
    );
    assert_eq!(
        image(view.events[0].image.as_ref()),
        Some(("rain.png", "Clouds.", None))
    );
    assert_eq!(
        image(view.events[0].outcomes[0].image.as_ref()),
        Some(("wet.png", "Soaked.", None))
    );
}

/// The fixture's images and portrait also pass the full comparison with the
/// core accessors.
#[test]
fn fixture_images_match_core_accessors() {
    check_document("fixture", &fixture()).expect("view matches the core");
}

/// Optional keys the core always writes stay required in the view, so a
/// core rename fails instead of reading as absent.
#[test]
fn a_missing_always_written_key_is_an_error() {
    let scenario = Scenario::from_json_str(&fixture()).expect("fixture loads");
    let mut core = serde_json::to_value(&scenario).expect("serializes");
    mirror::<_, ScenarioView>(&core).expect("a known shape converts");
    for (path, key) in [("/actions/0", "description"), ("/events/0", "text")] {
        let mut broken = core.clone();
        broken
            .pointer_mut(path)
            .and_then(Value::as_object_mut)
            .expect("object")
            .remove(key);
        let err = mirror::<_, ScenarioView>(&broken).expect_err(key);
        assert_eq!(err.kind, ErrorKind::Internal, "{path}/{key}");
    }
    // Unknown fields are ignored: the view is a projection.
    core["surprise"] = json!(1);
    mirror::<_, ScenarioView>(&core).expect("an unknown field is dropped");
}

/// On `wasm32`, the view converts to a JavaScript value with absent texts,
/// indices, and empty lists left out.
#[cfg(target_arch = "wasm32")]
#[test]
fn view_converts_to_javascript() {
    let view = Session::new(&fixture())
        .expect("fixture loads")
        .scenario_view()
        .expect("view builds");
    let js: wasm_bindgen::JsValue = view.into_ts().expect("converts to JS").into();
    // A required key whose value is `None` arrives as `undefined`, not
    // `null`, as the declaration says; JSON can't tell the two apart.
    let get = |value: &wasm_bindgen::JsValue, key: &str| {
        js_sys::Reflect::get(value, &key.into()).expect("readable property")
    };
    let buy = js_sys::Reflect::get_u32(&get(&js, "actions"), 2).expect("third action");
    let rest = js_sys::Reflect::get_u32(&get(&js, "actions"), 0).expect("first action");
    assert!(get(&buy, "description").is_undefined());
    assert!(get(&rest, "acquires").is_undefined());
    let seen: Value = serde_wasm_bindgen::from_value(js).expect("reads back as JSON");
    assert_eq!(seen["stats"][0]["max"], json!(5));
    assert_eq!(
        seen["stats"][0]["value_labels"][0],
        json!({ "value": 5, "label": "Elated" })
    );
    assert!(seen["stats"][1].get("value_labels").is_none());
    assert_eq!(seen["actions"][1]["tags"], json!(["social"]));
    assert_eq!(seen["actions"][1]["card"], json!(0));
    assert_eq!(seen["actions"][3]["answers"], json!(0));
    for key in ["tags", "card", "answers", "outcomes"] {
        assert!(seen["actions"][0].get(key).is_none(), "{key}");
    }
    assert!(seen["actions"][1]["outcomes"][1].get("text").is_none());
    assert_eq!(
        seen["portrait"],
        json!({ "base": { "src": "me.svg", "alt": "Me." }, "layers": ["body", "head"] })
    );
    assert_eq!(
        seen["items"][0]["image"],
        json!({ "src": "hat.svg", "alt": "A hat.", "layer": "head" })
    );
    // An image without a layer leaves the key out; an entity without an
    // image leaves `image` out.
    assert!(seen["image"].get("layer").is_none());
    assert!(seen["actions"][2].get("image").is_none());
    assert!(seen["statuses"][0].get("image").is_none());
    for key in ["outcomes", "image"] {
        assert!(seen["events"][1].get(key).is_none(), "{key}");
    }
}
