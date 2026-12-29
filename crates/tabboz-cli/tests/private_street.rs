//! Smoke tests of `scenarios/private_street.json` (issue #302): every failure
//! ending comes while its warning is active since an earlier step, the feed
//! deals to each day of the week only the cards of that day, and the last turn
//! of the game ends it without starting a week that does not exist. The story
//! arcs (issue #304) play each chapter once, in order, on one branch. Special
//! weeks last exactly their five turns, and every event is seen (issue #305).
//! The two milestones come once, on their Monday (issue #309).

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
        "beat_voicemail",
        "beat_printer",
        "ghost_writer",
        "school_diary",
        "beat_courtyard",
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
        "nonna_profile",
        "conspiracy_thread",
        "voice_clone",
        "charity_stream",
        "name_dispute",
        "fan_letter",
    ],
    &[
        "playlist_editor",
        "rival_same_day",
        "strike_friday",
        "plugin_down",
        "merch_drop",
        "rival_staged_fight",
        "radio_live",
        "courtyard_blackout",
        "vinyl_offer",
        "chart_day",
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
        "samu_cold",
        "samu_knows",
        "rap_contest",
        "notary_gala",
        "sandwich_van",
        "taxi_father",
        "rooftop_shoot",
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
        "book_club",
        "mock_exam",
        "first_communion",
        "carmen_day_off",
    ],
];

/// The chapters of each story arc, in order. A chapter with several cards has
/// as many branches: [`branch`] says which one is dealt.
const ARCS: [&[&[&str]]; 5] = [
    &[
        &["samu_demo"],
        &["samu_dinner"],
        &["samu_verse_found", "samu_feature", "samu_cold"],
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

/// The status of each special week, with the week it colours.
const WEEKS: [(&str, usize); 4] = [
    ("festival_week", 6),
    ("fashion_week", 9),
    ("easter_week", 13),
    ("sofa_week", 16),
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

/// Plays one random game that protects itself from the two most common
/// failures, or few games last to the late weeks. `on_pick` sees every action.
fn careful_game(
    json: &Value,
    scenario: &Scenario,
    seed: u64,
    on_turn: impl FnMut(&SimulationEngine),
    mut on_pick: impl FnMut(usize),
) -> Vec<Vec<String>> {
    let stat = |id: &str| index_of(json, "stats", id);
    let action = |id: &str| index_of(json, "actions", id);
    let careful = [
        (action("family_lunch"), stat("father_patience"), 0..=6),
        (action("clean_profile"), stat("suspicion"), 60..=100),
    ];
    let mut policy = Rng::with_stream(seed, 8);
    play(scenario, seed, on_turn, |engine, legal| {
        let stats = engine.state().stats();
        let safe = careful
            .iter()
            .find(|(id, stat, range)| legal.contains(id) && range.contains(&stats[*stat]));
        let bound = u32::try_from(legal.len()).ok().and_then(NonZeroU32::new)?;
        let random = legal[policy.next_below(bound) as usize];
        let pick = safe.map_or(random, |(id, _, _)| *id);
        on_pick(pick);
        Some(pick)
    })
}

/// The ids of the cards in the feed, which is never short of cards.
fn dealt_cards<'json>(json: &'json Value, engine: &SimulationEngine) -> Vec<&'json str> {
    let slots = engine.state().feed().iter();
    slots
        .map(|slot| {
            let card = usize::try_from(*slot)
                .ok()
                .and_then(|slot| slot.checked_sub(1));
            json["cards"][card.expect("no feed slot is empty")]["id"]
                .as_str()
                .expect("a card has an id")
        })
        .collect()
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
            for id in dealt_cards(&json, engine) {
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

/// The seed and the actions of a recorded victory.
fn read_witness(scenario: &Scenario, name: &str) -> (u64, Vec<usize>) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scenarios/witnesses/private_street")
        .join(format!("{name}.json"));
    let record: Value =
        serde_json::from_str(&fs::read_to_string(path).expect("the witness is readable"))
            .expect("the witness is JSON");
    let record = GameRecord::from_value(&record).expect("the witness is a record");
    let actions = record
        .action_indices(scenario)
        .expect("the witness fits the scenario");
    (record.seed, actions)
}

/// The last turn of the king's victory, with other stats: `family_lunch`.
fn last_turn(changes: &[(&str, i64)]) -> (Vec<String>, Option<usize>) {
    ending("king_of_milan", "family_lunch", changes)
}

/// Replays a witness up to its last turn, sets the given stats, takes
/// `action`, and returns the ids of the events and the index of the text of
/// the ending without failure that fired, if any.
fn ending(witness: &str, action: &str, changes: &[(&str, i64)]) -> (Vec<String>, Option<usize>) {
    let (json, scenario) = load();
    let (seed, actions) = read_witness(&scenario, witness);
    let mut engine = SimulationEngine::new(scenario);
    engine.reset(seed);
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
        .step(index_of(&json, "actions", action))
        .expect("the last action is legal");
    let events: Vec<String> = result
        .events()
        .iter()
        .map(|event| event.id().as_str().to_owned())
        .collect();
    let variant = events
        .iter()
        .position(|event| ["king_of_milan", "notarys_son", "time_up"].contains(&event.as_str()))
        .and_then(|position| result.event_outcomes().and_then(|all| all[position]));
    (events, variant)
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

/// The chapters with more than one branch.
const BRANCHED: [&[&str]; 2] = [ARCS[0][2], ARCS[1][3]];

/// The card that a branched chapter deals, from the choices made before.
fn branch(first_card: &str, value: &dyn Fn(&str) -> i64) -> &'static str {
    match first_card {
        "samu_verse_found" if value("stolen_verse") == 1 => "samu_verse_found",
        "samu_verse_found" if value("samu") == 0 => "samu_cold",
        "samu_verse_found" => "samu_feature",
        _ if value("rival") <= 1 => "rival_revenge",
        _ => "rival_joint_tape",
    }
}

#[test]
fn private_street_remembers_the_friends_in_both_victories() {
    // The concert: with the rival, without Samu, or with neither remark.
    for rival in 0..=4 {
        for samu in 0..=5 {
            let (events, variant) = last_turn(&[
                ("rank", 4),
                ("street_cred", 60),
                ("suspicion", 40),
                ("rival", rival),
                ("samu", samu),
            ]);
            let expected = match (rival, samu) {
                (3.., _) => 0,
                (_, 0) => 1,
                _ => 2,
            };
            assert_eq!(events, ["king_of_milan"], "rival {rival}, samu {samu}");
            assert_eq!(variant, Some(expected), "rival {rival}, samu {samu}");
        }
    }
    // The confession: the father's flute, then Samu as a friend, lost, or in
    // between.
    for flute in 0..=3 {
        for samu in 0..=5 {
            let expected = match (flute, samu) {
                (3, _) => 0,
                (_, 3..) => 1,
                (_, 0) => 2,
                _ => 3,
            };
            let (events, variant) = ending(
                "notarys_son",
                "confess_live",
                &[("flute", flute), ("samu", samu)],
            );
            assert_eq!(events, ["notarys_son"], "flute {flute}, samu {samu}");
            assert_eq!(variant, Some(expected), "flute {flute}, samu {samu}");
        }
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
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for seed in 0..ROLLOUTS {
        let mut answered: Vec<&str> = Vec::new();
        let mut branches: Vec<(Vec<&str>, &str)> = Vec::new();
        careful_game(
            &json,
            &scenario,
            seed,
            |engine| {
                let dealt = dealt_cards(&json, engine);
                let value = |id: &str| engine.state().stats()[stat(id)];
                for expected in BRANCHED {
                    let cards: Vec<&str> = dealt
                        .iter()
                        .copied()
                        .filter(|card| expected.contains(card))
                        .collect();
                    if !cards.is_empty() {
                        branches.push((cards, branch(expected[0], &value)));
                    }
                }
            },
            |pick| answered.extend(card_of[pick]),
        );
        for (cards, expected) in branches {
            assert_eq!(cards, [expected], "seed {seed}: the wrong branch is dealt");
        }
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

#[test]
fn private_street_keeps_each_special_week_to_its_five_turns() {
    let (json, scenario) = load();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for seed in 0..ROLLOUTS / 4 {
        let mut turn = 0;
        careful_game(
            &json,
            &scenario,
            seed,
            |engine| {
                let week = turn / CARDS.len() + 1;
                for (status, its_week) in WEEKS {
                    let value = engine.state().statuses()[index_of(&json, "statuses", status)];
                    assert_eq!(
                        value > 0,
                        week == its_week,
                        "seed {seed}, turn {turn} of week {week}: {status} is {value}",
                    );
                    if value > 0 {
                        seen.insert(status);
                    }
                }
                turn += 1;
            },
            |_| {},
        );
    }
    assert_eq!(seen.len(), WEEKS.len(), "only {seen:?} were reached");
}

#[test]
fn private_street_scales_what_each_perk_and_week_promises() {
    let (json, scenario) = load();
    // The change of a stat after one action, with or without the status.
    let change = |status: Option<&str>, day: i64, action: &str, stat: &str| {
        let mut engine = SimulationEngine::new(scenario.clone());
        engine.reset(1);
        let mut state = serde_json::to_value(engine.state()).expect("a state serializes");
        for (id, value) in [("slot", day), ("rank", 1), ("hype", 40), ("track_kind", 1)] {
            state["stats"][index_of(&json, "stats", id)] = Value::from(value);
        }
        if let Some(status) = status {
            state["statuses"][index_of(&json, "statuses", status)] = Value::from(1);
        }
        engine
            .load_state(serde_json::from_value(state).expect("a state deserializes"))
            .expect("the state is valid");
        let index = index_of(&json, "stats", stat);
        let before = engine.state().stats()[index];
        engine
            .step(index_of(&json, "actions", action))
            .expect("the action is legal");
        engine.state().stats()[index] - before
    };
    for (status, day, action, stat, bonus) in [
        ("perk_liar", 3, "mom_suv_ride", "suspicion", -2),
        ("perk_writer", 0, "polish_track", "quality", 1),
        ("perk_son", 4, "family_lunch", "father_patience", 1),
        ("festival_week", 1, "tease_track", "hype", 4),
        // With this seed the outcome of the gig pays too, and is scaled too.
        ("fashion_week", 3, "club_gig", "street_cred", 2),
        ("easter_week", 4, "family_lunch", "father_patience", 1),
        ("sofa_week", 1, "delivery_shift", "money", 24),
    ] {
        assert_eq!(
            change(Some(status), day, action, stat) - change(None, day, action, stat),
            bonus,
            "{status} on {action}",
        );
    }
}

#[test]
fn private_street_shows_every_event() {
    let (json, scenario) = load();
    let mut shown: BTreeSet<String> = BTreeSet::new();
    for seed in 0..ROLLOUTS {
        let steps = careful_game(&json, &scenario, seed, |_| {}, |_| {});
        shown.extend(steps.into_iter().flatten());
        shown.extend(random_game(&scenario, seed, |_| {}).into_iter().flatten());
    }
    // Random play hardly ever wins: the witnesses do.
    for name in ["king_of_milan", "notarys_son"] {
        let (seed, actions) = read_witness(&scenario, name);
        let mut actions = actions.into_iter();
        let steps = play(&scenario, seed, |_| {}, |_, _| actions.next());
        shown.extend(steps.into_iter().flatten());
    }
    let missing: Vec<&str> = json["events"]
        .as_array()
        .expect("events is an array")
        .iter()
        .filter_map(|event| event["id"].as_str())
        .filter(|id| !shown.contains(*id))
        .collect();
    assert_eq!(missing, [""; 0]);
}

#[test]
fn private_street_marks_half_time_and_the_last_month_once() {
    let (json, scenario) = load();
    let mut marked = BTreeMap::new();
    for seed in 0..ROLLOUTS / 4 {
        let steps = careful_game(&json, &scenario, seed, |_| {}, |_| {});
        for (milestone, week) in [("half_time", 12), ("last_month", 20)] {
            // The Monday of a week begins at the end of the Sunday before.
            let monday = (week - 1) * CARDS.len();
            let turns: Vec<usize> = (1..)
                .zip(&steps)
                .filter(|(_, events)| events.iter().any(|event| event == milestone))
                .map(|(turn, _)| turn)
                .collect();
            if steps.len() > monday {
                assert_eq!(turns, [monday], "seed {seed}: {milestone}");
                *marked.entry(milestone).or_insert(0) += 1;
            } else {
                assert!(turns.len() <= 1, "seed {seed}: {milestone}");
            }
        }
    }
    assert_eq!(marked.len(), 2, "only {marked:?} were reached");
}

#[test]
fn private_street_tells_each_milestone_to_the_right_player() {
    let (json, scenario) = load();
    // The text of the milestone that opens the week after `week`.
    let text_of = |milestone: &str, week: i64, rank: i64, album: i64| {
        let mut engine = SimulationEngine::new(scenario.clone());
        engine.reset(1);
        let mut state = serde_json::to_value(engine.state()).expect("a state serializes");
        for (id, value) in [
            ("slot", 4),
            ("week", week),
            ("rank", rank),
            ("album", album),
        ] {
            state["stats"][index_of(&json, "stats", id)] = Value::from(value);
        }
        engine
            .load_state(serde_json::from_value(state).expect("a state deserializes"))
            .expect("the state is valid");
        let result = engine
            .step(index_of(&json, "actions", "family_lunch"))
            .expect("lunch is always served");
        let position = result
            .events()
            .iter()
            .position(|event| event.id().as_str() == milestone)?;
        result.event_outcomes().and_then(|all| all[position])
    };
    for rank in 0..=4 {
        for album in 0..=12 {
            let half_time = match rank {
                0 | 1 => 0,
                2 => 1,
                _ => 2,
            };
            assert_eq!(
                text_of("half_time", 11, rank, album),
                Some(half_time),
                "half time at rank {rank} with {album} honest tracks",
            );
            // Both ways open, the crown to win, the crown to keep, neither.
            let last_month = match (rank, album) {
                (..=2, _) => 3,
                (_, 5..) => 0,
                (3, _) => 1,
                _ => 2,
            };
            assert_eq!(
                text_of("last_month", 19, rank, album),
                Some(last_month),
                "the last month at rank {rank} with {album} honest tracks",
            );
        }
    }
}
