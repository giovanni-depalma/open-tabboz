//! Pure evaluation of conditions and action legality.
//!
//! These functions are the single implementation of the rules in
//! `docs/scenario-format.md` (*Conditions and operators*, *Actions*): the
//! loader uses them to check the initial state, and the engine's step uses
//! them on every state. They read a minimal [`Values`] view, so they don't
//! depend on how the game state is stored.

use serde::Serialize;

use super::model::{
    Action, Card, Condition, ItemIndex, Op, Scenario, StatIndex, Subject, WeightModifier,
};

/// The current values a condition can read.
///
/// `stats[i]` is the value of stat `i`, `items[j]` the owned count of item
/// `j`, and `statuses[k]` the value of status `k`, in declaration order.
/// Each slice must be as long as the scenario's `stats`, `items`, and
/// `statuses`: the indices stored in a loaded scenario are then always in
/// bounds. `feed` holds the feed, encoded as in the observation (`0` for an
/// empty entry, otherwise `1 +` the card index); it is empty when the
/// scenario declares no feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Values<'a> {
    pub(crate) stats: &'a [i64],
    pub(crate) items: &'a [u64],
    pub(crate) statuses: &'a [u64],
    pub(crate) feed: &'a [u64],
}

/// Returns the feed value of card `card`: `1 +` its index.
pub(crate) fn feed_value(card: usize) -> u64 {
    // Card indices are below 65536, so the conversion is exact; saturating
    // keeps it panic-free.
    u64::try_from(card).map_or(u64::MAX, |index| index.saturating_add(1))
}

/// Returns whether card `card` is in the feed.
fn in_feed(values: Values<'_>, card: usize) -> bool {
    values.feed.contains(&feed_value(card))
}

/// Returns the weight of `card` for `values` (`docs/scenario-format.md`,
/// *Feed and cards*): `0` when its `conditions` do not all hold (it is not
/// eligible), otherwise its [`weight`].
pub(crate) fn card_weight(card: &Card, values: Values<'_>) -> u16 {
    if !all_hold(&card.conditions, values) {
        return 0;
    }
    weight(card.weight, &card.weight_modifiers, values)
}

/// Returns the weight of a card or an outcome for `values`: its `base`
/// weight plus the `add` of every modifier whose conditions hold, computed
/// exactly and clamped to `0..=65535`.
pub(crate) fn weight(base: u16, modifiers: &[WeightModifier], values: Values<'_>) -> u16 {
    // Every `add` is within ±(2^53-1), so an `i128` sum of at most
    // `isize::MAX` of them cannot overflow; saturating keeps it panic-free.
    let weight = modifiers
        .iter()
        .filter(|modifier| all_hold(&modifier.conditions, values))
        .fold(i128::from(base), |sum, modifier| {
            sum.saturating_add(i128::from(modifier.add))
        });
    u16::try_from(weight.clamp(0, i128::from(u16::MAX))).unwrap_or(u16::MAX)
}

/// Returns whether `card` is always eligible (spec rule 17): it has no
/// `conditions`, and its base weight plus the sum of its negative `add`
/// values is at least `1`, so no state can make its weight `0`.
pub(crate) fn always_eligible(card: &Card) -> bool {
    let lowest = card
        .weight_modifiers
        .iter()
        .map(|modifier| modifier.add.min(0))
        .fold(i128::from(card.weight), |sum, add| {
            sum.saturating_add(i128::from(add))
        });
    card.conditions.is_empty() && lowest >= 1
}

/// `current < value`.
fn lt(current: i128, value: i128) -> bool {
    current < value
}

/// `current <= value`.
fn le(current: i128, value: i128) -> bool {
    current <= value
}

/// `current == value`.
fn eq(current: i128, value: i128) -> bool {
    current == value
}

/// `current != value`.
fn ne(current: i128, value: i128) -> bool {
    current != value
}

/// `current >= value`.
fn ge(current: i128, value: i128) -> bool {
    current >= value
}

/// `current > value`.
fn gt(current: i128, value: i128) -> bool {
    current > value
}

/// Applies `op` to `current` and `value`. Both sides are widened to `i128`
/// so that an unsigned owned count compares exactly with a signed value.
pub(crate) fn compare(op: Op, current: i128, value: i128) -> bool {
    match op {
        Op::Lt => lt(current, value),
        Op::Le => le(current, value),
        Op::Eq => eq(current, value),
        Op::Ne => ne(current, value),
        Op::Ge => ge(current, value),
        Op::Gt => gt(current, value),
    }
}

/// Returns whether `condition` holds for `values`.
pub(crate) fn holds(condition: &Condition, values: Values<'_>) -> bool {
    let current = match condition.subject {
        Subject::Stat(stat) => i128::from(values.stats[stat.get()]),
        Subject::Item(item) => i128::from(values.items[item.get()]),
        Subject::Status(status) => i128::from(values.statuses[status.get()]),
    };
    compare(condition.op, current, i128::from(condition.value))
}

/// Returns whether every condition holds; an empty list always holds.
pub(crate) fn all_hold(conditions: &[Condition], values: Values<'_>) -> bool {
    conditions.iter().all(|c| holds(c, values))
}

/// Returns the position of the first condition that holds, if any.
pub(crate) fn first_holding(conditions: &[Condition], values: Values<'_>) -> Option<usize> {
    conditions.iter().position(|c| holds(c, values))
}

/// Why an action is not legal in a state (`docs/scenario-format.md`,
/// *Actions*): one rule of legality that does not hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Blocker {
    /// A `requires` condition of the action does not hold.
    Requirement(Condition),
    /// The acquired item is already owned `max_owned` times.
    MaxOwned {
        /// The acquired item.
        item: ItemIndex,
    },
    /// Paying the price of the acquired item would take a stat below its
    /// `min`.
    Price {
        /// The acquired item.
        item: ItemIndex,
        /// The priced stat.
        stat: StatIndex,
        /// The price for that stat.
        price: i64,
    },
    /// The action is a reaction to a card that is not in the feed (format
    /// version 2).
    NotInFeed {
        /// The position of the card in [`Scenario::cards`].
        card: usize,
    },
}

/// Returns why `action` is not legal for `values`, ignoring whether the
/// episode has ended (the caller checks that): every `requires` condition
/// that does not hold, in declaration order, then, if it acquires an item,
/// [`Blocker::MaxOwned`] when its owned count has reached `max_owned` and a
/// [`Blocker::Price`] for every priced stat where `value - price < min`, in
/// price order, then, if it reacts to a card, [`Blocker::NotInFeed`] when
/// the card is not in the feed. The action is legal exactly when the list
/// is empty.
pub(crate) fn blockers(scenario: &Scenario, action: &Action, values: Values<'_>) -> Vec<Blocker> {
    debug_assert_eq!(
        values.stats.len(),
        scenario.stats.len(),
        "one value per stat"
    );
    debug_assert_eq!(
        values.items.len(),
        scenario.items.len(),
        "one count per item"
    );
    debug_assert_eq!(
        values.statuses.len(),
        scenario.statuses.len(),
        "one value per status"
    );
    let mut found: Vec<Blocker> = action
        .requires
        .iter()
        .filter(|condition| !holds(condition, values))
        .cloned()
        .map(Blocker::Requirement)
        .collect();
    if let Some(item) = action.acquires {
        let declared = &scenario.items[item.get()];
        if values.items[item.get()] >= declared.max_owned {
            found.push(Blocker::MaxOwned { item });
        }
        for (stat, price) in declared.price.entries() {
            if !affordable(scenario, values, *stat, *price) {
                found.push(Blocker::Price {
                    item,
                    stat: *stat,
                    price: *price,
                });
            }
        }
    }
    if let Some(card) = action.card.filter(|&card| !in_feed(values, card)) {
        found.push(Blocker::NotInFeed { card });
    }
    found
}

/// Returns whether paying `price` keeps `stat` at or above its `min`.
fn affordable(scenario: &Scenario, values: Values<'_>, stat: StatIndex, price: i64) -> bool {
    let index = stat.get();
    // Stat values and prices are bounded by ±(2^53-1), so the subtraction
    // cannot overflow; saturating keeps it panic-free.
    values.stats[index].saturating_sub(price) >= scenario.stats[index].min
}

/// Returns whether `action` is legal for `values`, ignoring whether the
/// episode has ended (the caller checks that): every `requires` condition
/// holds, if it acquires an item, its owned count is below `max_owned` and
/// every price is [affordable], and, if it reacts to a card, the card is in
/// the feed. It is the short-circuiting,
/// allocation-free form of "[`blockers`] is empty" (a test checks that they
/// agree), because the action mask calls it for every action on every step.
pub(crate) fn is_legal(scenario: &Scenario, action: &Action, values: Values<'_>) -> bool {
    all_hold(&action.requires, values)
        && action.acquires.is_none_or(|item| {
            let declared = &scenario.items[item.get()];
            values.items[item.get()] < declared.max_owned
                && declared
                    .price
                    .entries()
                    .iter()
                    .all(|(stat, price)| affordable(scenario, values, *stat, *price))
        })
        && action.card.is_none_or(|card| in_feed(values, card))
}

#[cfg(test)]
mod tests {
    use super::{Blocker, Values, blockers, compare, first_holding, holds, is_legal, weight};
    use crate::Scenario;
    use crate::scenario::model::{
        Condition, Op, Subject, WeightModifier, item_index, stat_index, status_index,
    };

    #[test]
    fn weight_sums_holding_modifiers_and_clamps() {
        let stats = [5];
        let values = Values {
            stats: &stats,
            items: &[],
            statuses: &[],
            feed: &[],
        };
        let modifier = |op, add| WeightModifier {
            conditions: vec![Condition {
                subject: Subject::Stat(stat_index(0)),
                op,
                value: 5,
            }],
            add,
        };
        let cases = [
            (3, vec![], 3),
            (3, vec![modifier(Op::Eq, 4), modifier(Op::Ne, 100)], 7),
            (3, vec![modifier(Op::Eq, -4)], 0),
            (65535, vec![modifier(Op::Eq, 1)], 65535),
            (1, vec![modifier(Op::Eq, 9_007_199_254_740_991)], 65535),
            (1, vec![modifier(Op::Eq, -9_007_199_254_740_991)], 0),
        ];
        for (base, modifiers, expected) in cases {
            assert_eq!(
                weight(base, &modifiers, values),
                expected,
                "{base} {modifiers:?}"
            );
        }
    }

    #[test]
    fn each_operator_compares_as_specified() {
        // (op, results for current = 4, 5, 6 against value 5)
        let table = [
            (Op::Lt, [true, false, false]),
            (Op::Le, [true, true, false]),
            (Op::Eq, [false, true, false]),
            (Op::Ne, [true, false, true]),
            (Op::Ge, [false, true, true]),
            (Op::Gt, [false, false, true]),
        ];
        for (op, expected) in table {
            let actual = [4, 5, 6].map(|current| compare(op, current, 5));
            assert_eq!(actual, expected, "{op:?}");
        }
    }

    #[test]
    fn conditions_read_status_values() {
        let statuses = [0, 3];
        let values = Values {
            stats: &[],
            items: &[],
            statuses: &statuses,
            feed: &[],
        };
        let condition = |status, op, value| Condition {
            subject: Subject::Status(status_index(status)),
            op,
            value,
        };
        assert!(holds(&condition(0, Op::Eq, 0), values), "inactive is 0");
        assert!(holds(&condition(1, Op::Eq, 3), values), "remaining steps");
        assert!(!holds(&condition(1, Op::Lt, 3), values));
    }

    #[test]
    fn conditions_read_stats_and_item_counts() {
        let stats = [-3, 7];
        let items = [u64::MAX];
        let values = Values {
            stats: &stats,
            items: &items,
            statuses: &[],
            feed: &[],
        };
        let on_stat = Condition {
            subject: Subject::Stat(stat_index(1)),
            op: Op::Eq,
            value: 7,
        };
        let on_negative = Condition {
            subject: Subject::Stat(stat_index(0)),
            op: Op::Lt,
            value: 0,
        };
        // A count beyond i64::MAX still compares exactly.
        let on_item = Condition {
            subject: Subject::Item(item_index(0)),
            op: Op::Gt,
            value: i64::MAX,
        };
        assert!(holds(&on_stat, values));
        assert!(holds(&on_negative, values));
        assert!(holds(&on_item, values));
        let failing = Condition {
            value: 8,
            ..on_stat.clone()
        };
        assert_eq!(first_holding(&[failing.clone(), on_stat], values), Some(1));
        assert_eq!(first_holding(&[failing], values), None);
        assert_eq!(first_holding(&[], values), None);
    }

    fn shop() -> Scenario {
        Scenario::from_json_str(
            r#"{
                "schema_version": "3", "id": "shop", "name": "Shop", "locale": "en",
                "max_steps": 5,
                "stats": [
                    { "id": "gold", "label": "Gold", "min": 1, "max": 100, "initial": 10 },
                    { "id": "level", "label": "Level", "min": 0, "max": 9, "initial": 0 }
                ],
                "actions": [
                    { "id": "rest", "label": "Rest" },
                    { "id": "train", "label": "Train",
                      "requires": [ { "stat": "level", "op": "<", "value": 3 },
                                    { "stat": "gold", "op": ">", "value": 2 } ] },
                    { "id": "buy", "label": "Buy", "acquires": "tool" }
                ],
                "items": [
                    { "id": "tool", "label": "Tool", "price": { "gold": 4 }, "max_owned": 2 }
                ]
            }"#,
        )
        .expect("fixture loads")
    }

    fn legal(scenario: &Scenario, action: usize, stats: &[i64], items: &[u64]) -> bool {
        let values = Values {
            stats,
            items,
            statuses: &[],
            feed: &[],
        };
        is_legal(scenario, &scenario.actions[action], values)
    }

    #[test]
    fn requires_is_a_conjunction() {
        let s = shop();
        assert!(legal(&s, 0, &[1, 9], &[0]), "no requirements");
        assert!(legal(&s, 1, &[3, 2], &[0]));
        assert!(!legal(&s, 1, &[3, 3], &[0]), "first condition fails");
        assert!(!legal(&s, 1, &[2, 2], &[0]), "second condition fails");
    }

    #[test]
    fn acquiring_needs_an_affordable_price() {
        let s = shop();
        // gold - 4 >= min (1)
        assert!(legal(&s, 2, &[5, 0], &[0]), "exactly affordable");
        assert!(!legal(&s, 2, &[4, 0], &[0]), "would drop below min");
    }

    #[test]
    fn acquiring_stops_at_max_owned() {
        let s = shop();
        assert!(legal(&s, 2, &[50, 0], &[1]));
        assert!(!legal(&s, 2, &[50, 0], &[2]), "max_owned reached");
    }

    fn blocked(scenario: &Scenario, action: usize, stats: &[i64], items: &[u64]) -> Vec<Blocker> {
        let values = Values {
            stats,
            items,
            statuses: &[],
            feed: &[],
        };
        blockers(scenario, &scenario.actions[action], values)
    }

    #[test]
    fn blockers_list_every_failing_requirement_in_order() {
        let s = shop();
        assert_eq!(blocked(&s, 1, &[3, 2], &[0]), []);
        assert_eq!(
            blocked(&s, 1, &[2, 3], &[0]),
            [
                Blocker::Requirement(s.actions[1].requires[0].clone()),
                Blocker::Requirement(s.actions[1].requires[1].clone()),
            ]
        );
        assert_eq!(
            blocked(&s, 1, &[3, 3], &[0]),
            [Blocker::Requirement(s.actions[1].requires[0].clone())]
        );
    }

    #[test]
    fn blockers_report_max_owned_and_unaffordable_prices() {
        let s = shop();
        let tool = item_index(0);
        let gold = stat_index(0);
        assert_eq!(blocked(&s, 2, &[5, 0], &[0]), []);
        assert_eq!(
            blocked(&s, 2, &[4, 0], &[0]),
            [Blocker::Price {
                item: tool,
                stat: gold,
                price: 4
            }]
        );
        assert_eq!(
            blocked(&s, 2, &[4, 0], &[2]),
            [
                Blocker::MaxOwned { item: tool },
                Blocker::Price {
                    item: tool,
                    stat: gold,
                    price: 4
                }
            ]
        );
    }

    #[test]
    fn an_action_is_legal_exactly_when_nothing_blocks_it() {
        let s = shop();
        for gold in 1..=6 {
            for level in 0..=4 {
                for owned in 0..=2 {
                    for action in 0..s.actions.len() {
                        let (stats, items) = ([gold, level], [owned]);
                        assert_eq!(
                            legal(&s, action, &stats, &items),
                            blocked(&s, action, &stats, &items).is_empty(),
                            "action {action}, stats {stats:?}, items {items:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn blockers_serialize_with_a_kind_tag() {
        let s = shop();
        let shapes = blocked(&s, 1, &[2, 3], &[0])
            .into_iter()
            .chain(blocked(&s, 2, &[4, 0], &[2]))
            .map(|blocker| serde_json::to_value(blocker).expect("serializes"))
            .collect::<Vec<_>>();
        assert_eq!(
            shapes,
            [
                serde_json::json!({ "kind": "requirement", "subject": { "stat": 1 }, "op": "<", "value": 3 }),
                serde_json::json!({ "kind": "requirement", "subject": { "stat": 0 }, "op": ">", "value": 2 }),
                serde_json::json!({ "kind": "max_owned", "item": 0 }),
                serde_json::json!({ "kind": "price", "item": 0, "stat": 0, "price": 4 }),
            ]
        );
    }
}
