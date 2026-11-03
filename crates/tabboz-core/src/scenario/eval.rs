//! Pure evaluation of conditions and action legality.
//!
//! These functions are the single implementation of the rules in
//! `docs/scenario-format.md` (*Conditions and operators*, *Actions*): the
//! loader uses them to check the initial state, and the engine's step uses
//! them on every state. They read a minimal [`Values`] view, so they don't
//! depend on how the game state is stored.

use super::model::{Action, Condition, Item, Op, Scenario, Stat, Subject};

/// The current values a condition can read.
///
/// `stats[i]` is the value of stat `i` and `items[j]` the owned count of item
/// `j`, in declaration order. Both slices must be as long as the scenario's
/// `stats` and `items`: the indices stored in a loaded scenario are then
/// always in bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Values<'a> {
    pub(crate) stats: &'a [i64],
    pub(crate) items: &'a [u64],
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

/// Returns whether `item` can be acquired: its owned count is below
/// `max_owned` and, for every priced stat, `value - price >= min`.
fn can_acquire(item: &Item, owned: u64, stats: &[Stat], values: Values<'_>) -> bool {
    owned < item.max_owned
        && item.price.entries().iter().all(|(stat, price)| {
            let index = stat.get();
            // Stat values and prices are bounded by ±(2^53-1), so the
            // subtraction cannot overflow; saturating keeps it panic-free.
            values.stats[index].saturating_sub(*price) >= stats[index].min
        })
}

/// Returns whether `action` is legal for `values`, ignoring whether the
/// episode has ended (the caller checks that): every `requires` condition
/// holds and, if it acquires an item, that item can be acquired.
pub(crate) fn is_legal(scenario: &Scenario, action: &Action, values: Values<'_>) -> bool {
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
    all_hold(&action.requires, values)
        && action.acquires.is_none_or(|item| {
            let index = item.get();
            can_acquire(
                &scenario.items[index],
                values.items[index],
                &scenario.stats,
                values,
            )
        })
}

#[cfg(test)]
mod tests {
    use super::{Values, compare, first_holding, holds, is_legal};
    use crate::Scenario;
    use crate::scenario::model::{Condition, Op, Subject, item_index, stat_index};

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
    fn conditions_read_stats_and_item_counts() {
        let stats = [-3, 7];
        let items = [u64::MAX];
        let values = Values {
            stats: &stats,
            items: &items,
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
                "schema_version": "1", "id": "shop", "name": "Shop", "locale": "en",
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
        is_legal(scenario, &scenario.actions[action], Values { stats, items })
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
}
