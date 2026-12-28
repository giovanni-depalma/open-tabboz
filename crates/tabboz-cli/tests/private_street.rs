//! Smoke tests of `scenarios/private_street.json` (issue #302): every failure
//! ending comes while its warning is active since an earlier step, the feed
//! deals to each day of the week only the cards of that day, and the last turn
//! of the game ends it without starting a week that does not exist. The story
//! arcs (issue #304) play each chapter once, in order, on one branch.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tabboz_core::{GameRecord, Rng, Scenario, SimulationEngine};

/// Number of seeded random rollouts.
const ROLLOUTS: u64 = 600;

/// Each failure ending event, with the status that announces it.
const WARNINGS: [(&str, &str); 4] = [
    ("unmasked", "suspicion_warning"),
    ("human_meme", "cringe_warning"),
    ("studio_locked", "rent_warning"),
    ("law_firm", "patience_warning"),
];

/// Every ending, victories and the end of time included.
const ENDINGS: [&str; 7] = [
    "unmasked",
    "human_meme",
    "studio_locked",
    "law_firm",
    "notarys_son",
    "king_of_milan",
    "time_up",
];

/// The card that can be dealt on any day, so that the feed is never empty.
const ANY_DAY: &str = "mom_comment";

/// The cards of each day of the week, from Monday's studio to Sunday's lunch.
const CARDS: [&[&str]; 5] = [
    &[
        "beat_fridge",
        "beat_elevator",
        "beat_spritz",
        "beat_deed",
        "beat_piano",
    ],
    &[
        "zone_question",
        "rival_diss",
        "drink_sponsor",
        "ski_photo",
        "dance_challenge",
        "rhyme_blog",
        "rival_elevator",
        "rival_exposed",
        "rival_revenge",
        "rival_joint_tape",
        "classmate_favour",
        "classmate_mc",
        "classmate_book",
    ],
    &[
        "playlist_editor",
        "rival_same_day",
        "strike_friday",
        "plugin_down",
        "merch_drop",
        "rival_staged_fight",
    ],
    &[
        "lake_party",
        "samu_jam",
        "video_props",
        "club_queue",
        "mystery_package",
        "samu_demo",
        "samu_dinner",
        "samu_verse_found",
        "samu_feature",
        "samu_knows",
    ],
    &[
        "law_question",
        "nonna_loan",
        "uncle_judge",
        "tennis_double",
        "little_cousin",
        "doorman_daughter",
        "doorman_offer",
        "flute_attic",
        "flute_night",
        "flute_invite",
    ],
];

/// The chapters of each story arc, in order. A chapter with two cards has two
/// branches: which one is dealt depends on what the player did before.
const ARCS: [&[&[&str]]; 5] = [
    &[
        &["samu_demo"],
        &["samu_dinner"],
        &["samu_verse_found", "samu_feature"],
        &["samu_knows"],
    ],
    &[
        &["rival_elevator"],
        &["rival_staged_fight"],
        &["rival_exposed"],
        &["rival_revenge", "rival_joint_tape"],
    ],
    &[
        &["classmate_favour"],
        &["classmate_mc"],
        &["classmate_book"],
    ],
    &[&["doorman_daughter"], &["doorman_offer"]],
    &[&["flute_attic"], &["flute_night"], &["flute_invite"]],
];

fn load() -> (Value, Scenario) {
    let path: PathBuf =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/private_street.json");
    let text = fs::read_to_string(path).expect("the scenario is readable");
    let json = serde_json::from_str(&text).expect("the scenario is JSON");
    let scenario = Scenario::from_json_str(&text).expect("the scenario loads");
    (json, scenario)
}

/// Plays one random game. `on_turn` sees the engine before every step; the
/// result is the ids of the events of every step, in order.
fn random_game(
    scenario: &Scenario,
    seed: u64,
    on_turn: impl FnMut(&SimulationEngine),
) -> Vec<Vec<String>> {
    play(scenario, seed, on_turn, |_, _| None)
}

/// Plays one game: `choose` picks the action among the legal ones, or `None`
/// for a random one.
fn play(
    scenario: &Scenario,
    seed: u64,
    mut on_turn: impl FnMut(&SimulationEngine),
    mut choose: impl FnMut(&SimulationEngine, &[usize]) -> Option<usize>,
) -> Vec<Vec<String>> {
    let mut engine = SimulationEngine::new(scenario.clone());
    engine.reset(seed);
    // The policy has its own stream, so it never touches the game's PRNG.
    let mut policy = Rng::with_stream(seed, 7);
    let mut steps = Vec::new();
    while !engine.state().is_ended() {
        on_turn(&engine);
        let legal = engine.legal_actions();
        let bound = u32::try_from(legal.len())
            .ok()
            .and_then(NonZeroU32::new)
            .expect("a running game has a legal action");
        let random = legal[policy.next_below(bound) as usize];
        let pick = choose(&engine, &legal).unwrap_or(random);
        let result = engine.step(pick).expect("a legal action steps");
        steps.push(
            result
                .events()
                .iter()
                .map(|event| event.id().as_str().to_owned())
                .collect(),
        );
    }
    steps
}

/// The position of the entry `id` in the array `list` of the scenario.
fn index_of(json: &Value, list: &str, id: &str) -> usize {
    json[list]
        .as_array()
        .expect("the list is an array")
        .iter()
        .position(|entry| entry["id"] == id)
        .unwrap_or_else(|| panic!("the scenario declares {id} in {list}"))
}

#[test]
fn private_street_warns_before_each_failure_ending() {
    let (json, scenario) = load();
    // How many games ended in each failure ending, so that a rebalance
    // can't make the test pass by never reaching one.
    let mut reached: BTreeMap<&str, u32> = BTreeMap::new();
    for seed in 0..ROLLOUTS {
        // The statuses when the last step began.
        let mut statuses = Vec::new();
        let steps = random_game(&scenario, seed, |engine| {
            statuses = engine.state().statuses().to_vec();
        });
        let last = steps.last().expect("a game has a step");
        for (ending, warning) in WARNINGS {
            if !last.iter().any(|event| event == ending) {
                continue;
            }
            *reached.entry(ending).or_default() += 1;
            assert!(
                statuses[index_of(&json, "statuses", warning)] > 0,
                "seed {seed}: {ending} at step {} without an active {warning}",
                steps.len(),
            );
        }
    }
    for (ending, _) in WARNINGS {
        assert!(
            reached.contains_key(ending),
            "no rollout ended in {ending}: the test checks nothing for it",
        );
    }
}

#[test]
fn private_street_tells_nothing_after_an_ending() {
    let (_, scenario) = load();
    for seed in 0..ROLLOUTS {
        let steps = random_game(&scenario, seed, |_| {});
        let last = steps.last().expect("a game has a step");
        assert!(
            last.last()
                .is_some_and(|event| ENDINGS.contains(&event.as_str())),
            "seed {seed}: the game ends on {last:?}",
        );
    }
}

#[test]
fn private_street_deals_each_day_its_own_cards() {
    let (json, scenario) = load();
    let mut dealt: BTreeSet<&str> = BTreeSet::new();
    for seed in 0..ROLLOUTS {
        let mut turn = 0;
        random_game(&scenario, seed, |engine| {
            for slot in engine.state().feed() {
                let card = usize::try_from(*slot)
                    .ok()
                    .and_then(|slot| slot.checked_sub(1))
                    .unwrap_or_else(|| panic!("seed {seed}, turn {turn}: an empty feed slot"));
                let id = json["cards"][card]["id"]
                    .as_str()
                    .expect("a card has an id");
                let day = turn % CARDS.len();
                assert!(
                    id == ANY_DAY || CARDS[day].contains(&id),
                    "seed {seed}, turn {turn}: {id} is not a card of day {day}",
                );
                dealt.insert(id);
            }
            turn += 1;
        });
    }
    for id in CARDS.concat() {
        assert!(dealt.contains(id), "{id} was never dealt");
    }
    assert!(dealt.contains(ANY_DAY), "{ANY_DAY} was never dealt");
}

/// Replays the witness of the king's victory up to the last turn, sets the
/// given stats, takes `family_lunch`, and returns the ids of the events and
/// the index of the epilogue of `time_up`, if it fired.
fn last_turn(changes: &[(&str, i64)]) -> (Vec<String>, Option<usize>) {
    let (json, scenario) = load();
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scenarios/witnesses/private_street/king_of_milan.json");
    let record: Value =
        serde_json::from_str(&fs::read_to_string(path).expect("the witness is readable"))
            .expect("the witness is JSON");
    let record = GameRecord::from_value(&record).expect("the witness is a record");
    let actions = record
        .action_indices(&scenario)
        .expect("the witness fits the scenario");
    let mut engine = SimulationEngine::new(scenario);
    engine.reset(record.seed);
    let (_, before) = actions.split_last().expect("the witness has a last turn");
    for action in before {
        engine.step(*action).expect("the witness is legal");
    }
    let mut state = serde_json::to_value(engine.state()).expect("a state serializes");
    for (stat, value) in changes {
        state["stats"][index_of(&json, "stats", stat)] = Value::from(*value);
    }
    engine
        .load_state(serde_json::from_value(state).expect("a state deserializes"))
        .expect("the patched state is valid");
    let result = engine
        .step(index_of(&json, "actions", "family_lunch"))
        .expect("lunch is always served");
    let events: Vec<String> = result
        .events()
        .iter()
        .map(|event| event.id().as_str().to_owned())
        .collect();
    let epilogue = events
        .iter()
        .position(|event| event == "time_up")
        .and_then(|position| result.event_outcomes().and_then(|all| all[position]));
    (events, epilogue)
}

#[test]
fn private_street_crowns_the_king_at_the_promised_threshold() {
    let (events, _) = last_turn(&[("rank", 4), ("street_cred", 50), ("suspicion", 40)]);
    assert_eq!(events, ["king_of_milan"]);
    let (events, _) = last_turn(&[("rank", 4), ("street_cred", 49), ("suspicion", 40)]);
    assert_eq!(events, ["time_up"]);
}

#[test]
fn private_street_has_an_epilogue_for_each_rank() {
    for (rank, expected) in [(0, 0), (1, 0), (2, 1), (3, 2), (4, 3)] {
        let (events, epilogue) = last_turn(&[
            ("rank", rank),
            ("streams", 0),
            ("street_cred", 10),
            ("suspicion", 40),
        ]);
        assert_eq!(events, ["time_up"], "rank {rank}");
        assert_eq!(epilogue, Some(expected), "rank {rank}");
    }
}

#[test]
fn private_street_plays_each_chapter_once_and_in_order() {
    let (json, scenario) = load();
    let card_of: Vec<Option<&str>> = json["actions"]
        .as_array()
        .expect("actions is an array")
        .iter()
        .map(|action| action["card"].as_str())
        .collect();
    let stat = |id: &str| index_of(&json, "stats", id);
    let action = |id: &str| index_of(&json, "actions", id);
    let (patience, suspicion) = (stat("father_patience"), stat("suspicion"));
    let careful = [
        (action("family_lunch"), patience, 0..=6),
        (action("clean_profile"), suspicion, 60..=100),
    ];
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for seed in 0..ROLLOUTS {
        let mut answered: Vec<&str> = Vec::new();
        let mut policy = Rng::with_stream(seed, 8);
        // Random play that protects itself, or no game lasts to the late
        // chapters. The choice is recorded, so it always makes one.
        play(
            &scenario,
            seed,
            |_| {},
            |engine, legal| {
                let stats = engine.state().stats();
                let safe = careful
                    .iter()
                    .find(|(id, stat, range)| legal.contains(id) && range.contains(&stats[*stat]));
                let bound = u32::try_from(legal.len()).ok().and_then(NonZeroU32::new)?;
                let random = legal[policy.next_below(bound) as usize];
                let pick = safe.map_or(random, |(id, _, _)| *id);
                answered.extend(card_of[pick]);
                Some(pick)
            },
        );
        for arc in ARCS {
            let played: Vec<&str> = answered
                .iter()
                .copied()
                .filter(|card| arc.concat().contains(card))
                .collect();
            assert!(
                played.len() <= arc.len()
                    && played
                        .iter()
                        .zip(arc)
                        .all(|(card, chapter)| chapter.contains(card)),
                "seed {seed}: the chapters were played as {played:?}",
            );
            seen.extend(played);
        }
    }
    for card in ARCS.concat().concat() {
        assert!(seen.contains(card), "{card} was never played");
    }
}
