//! The schema examples load, and the typed model is index-based and keeps
//! declaration order (docs/scenario-format.md, design decision 12).

use tabboz_core::{Op, Scenario, Subject, Threshold};

const MINIMAL: &str = include_str!("../../../schemas/examples/minimal.json");
const FULL: &str = include_str!("../../../schemas/examples/full.json");
const FULL_V2: &str = include_str!("../../../schemas/examples/v2/full.json");
const FULL_V3: &str = include_str!("../../../schemas/examples/v3/full.json");

fn load(text: &str) -> Scenario {
    match Scenario::from_json_str(text) {
        Ok(scenario) => scenario,
        Err(error) => panic!("example failed to load: {error}"),
    }
}

#[test]
fn minimal_example_loads_with_defaults() {
    let scenario = load(MINIMAL);
    assert_eq!(scenario.stats().len(), 1);
    assert!(scenario.stats()[0].observable());
    assert!(scenario.description().is_none());
    assert!(scenario.per_step_effects().is_empty());
    assert!(scenario.items().is_empty());
    assert!(scenario.events().is_empty());
    assert!(scenario.termination().failure().is_empty());
    assert!(scenario.termination().victory().is_empty());
    assert!(scenario.reward().stat_weights().is_empty());
    assert_eq!(
        scenario.reward().victory_bonus().to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(
        scenario.reward().failure_penalty().to_bits(),
        0.0_f64.to_bits()
    );
}

#[test]
fn full_example_loads_in_declaration_order() {
    let scenario = load(FULL);
    assert_eq!(scenario.id().as_str(), "full");
    assert_eq!(scenario.locale(), "en");
    assert_eq!(scenario.max_steps(), 120);

    let stat_ids: Vec<&str> = scenario.stats().iter().map(|s| s.id().as_str()).collect();
    assert_eq!(stat_ids, ["lamp_oil", "morale", "coins", "sea_luck"]);
    assert!(!scenario.stats()[3].observable());
    let action_ids: Vec<&str> = scenario.actions().iter().map(|a| a.id().as_str()).collect();
    assert_eq!(
        action_ids,
        [
            "refill_lamp",
            "go_fishing",
            "write_letters",
            "buy_telescope",
            "buy_spare_lens"
        ]
    );
    let event_ids: Vec<&str> = scenario.events().iter().map(|e| e.id().as_str()).collect();
    assert_eq!(event_ids, ["winter_storm", "supply_boat"]);
}

#[test]
fn full_example_resolves_references_to_indices() {
    let scenario = load(FULL);
    let stat = |id: &str| scenario.stat_index(id).expect("declared stat");
    let item = |id: &str| scenario.item_index(id).expect("declared item");

    assert_eq!(stat("coins").get(), 2);
    assert_eq!(item("spare_lens").get(), 1);
    assert_eq!(scenario.action_index("buy_telescope"), Some(3));
    assert_eq!(scenario.event_index("supply_boat"), Some(1));
    assert_eq!(scenario.stat_index("missing"), None);

    let buy = &scenario.actions()[3];
    assert_eq!(buy.acquires(), Some(item("telescope")));
    assert_eq!(
        buy.requires()[0].subject(),
        Subject::Item(item("telescope"))
    );
    assert_eq!(buy.requires()[0].op(), Op::Eq);
    assert_eq!(buy.requires()[0].value(), 0);

    let telescope = &scenario.items()[0];
    assert_eq!(telescope.price().entries(), &[(stat("coins"), 60)]);
    assert_eq!(scenario.items()[1].max_owned(), 3);
    assert!(!scenario.items()[1].observable());
}

#[test]
fn stat_maps_follow_stat_order_not_key_order() {
    let scenario = load(FULL);
    let stat = |id: &str| scenario.stat_index(id).expect("declared stat");

    // Written as { "coins": 8, "morale": -3, "sea_luck": 1 }.
    let fishing = scenario.actions()[1].effects();
    assert_eq!(
        fishing.entries(),
        &[
            (stat("morale"), -3),
            (stat("coins"), 8),
            (stat("sea_luck"), 1)
        ]
    );
    assert_eq!(fishing.get(stat("coins")), Some(&8));
    assert_eq!(fishing.get(stat("lamp_oil")), None);

    // Written as { "coins": 0.01, "morale": 0.005 }.
    let weights = scenario.reward().stat_weights();
    let order: Vec<_> = weights.entries().iter().map(|(s, _)| *s).collect();
    assert_eq!(order, [stat("morale"), stat("coins")]);
}

#[test]
fn event_thresholds_are_computed_at_load_time() {
    let scenario = load(FULL);
    let storm = &scenario.events()[0];
    assert_eq!(
        storm.probability().map(f64::to_bits),
        Some(0.1_f64.to_bits())
    );
    assert_eq!(storm.threshold(), Threshold::from_probability(0.1));
    assert_eq!(storm.threshold().map(Threshold::get), Some(429_496_729));
    assert_eq!(storm.deck(), None);
}

#[test]
fn model_serializes() {
    let scenario = load(FULL);
    let value = serde_json::to_value(&scenario).expect("the model serializes");
    assert_eq!(value["events"][0]["threshold"], 429_496_729);
    assert_eq!(value["actions"][3]["requires"][0]["op"], "==");
    assert!(value.get("lookup").is_none());
}

/// The version 2 example (its `id` is also `full`, like its file stem) loads
/// with its feed, cards, and reactions in declaration order.
#[test]
fn full_v2_example_loads() {
    let scenario = load(FULL_V2);
    assert_eq!(scenario.id().as_str(), "full");
    assert_eq!(scenario.feed().map(tabboz_core::Feed::size), Some(2));
    let card_ids: Vec<&str> = scenario.cards().iter().map(|c| c.id().as_str()).collect();
    assert_eq!(
        card_ids,
        ["lost_cat_notice", "scandal_notice", "job_notice"]
    );
    let scandal = &scenario.cards()[1];
    assert_eq!(scandal.weight(), 2);
    assert_eq!(scandal.conditions().len(), 1);
    assert_eq!(scandal.weight_modifiers()[0].add(), 8);
    let reactions: Vec<Option<usize>> = scenario
        .actions()
        .iter()
        .map(tabboz_core::Action::card)
        .collect();
    assert_eq!(
        reactions,
        [Some(0), Some(0), Some(1), Some(1), Some(2), Some(2), None]
    );
    let value = serde_json::to_value(&scenario).expect("the model serializes");
    assert_eq!(value["feed"]["size"], 2);
    assert_eq!(value["actions"][2]["card"], 1);
}

/// The version 3 example loads, decks included, and its deck events keep
/// their deck and weight instead of a probability.
#[test]
fn full_v3_example_loads() {
    let scenario = load(FULL_V3);
    assert_eq!(scenario.id().as_str(), "full");
    assert!(!scenario.decks().is_empty());
    for deck in scenario.decks() {
        assert!(!deck.members().is_empty());
        for &member in deck.members() {
            let event = &scenario.events()[member];
            assert_eq!(event.deck(), scenario.deck_index(deck.id().as_str()));
            assert!(event.weight().is_some());
            assert_eq!(event.threshold(), None);
        }
    }
}
