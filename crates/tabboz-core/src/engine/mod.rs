//! The simulation engine: one episode of one scenario.
//!
//! [`SimulationEngine`] owns a validated [`Scenario`] and the current
//! [`GameState`]. It implements the parts of `docs/scenario-format.md`
//! that read the state without changing it (*Game state, observation, and
//! action mask*, and the check of *Step order* step 1); legality itself is
//! decided by the same rules the loader uses.

mod state;

pub use state::{GameState, Status};

use crate::error::InvalidActionError;
use crate::scenario::Scenario;
use crate::scenario::eval;

/// Runs episodes of a scenario.
///
/// A new engine starts in the state returned by `reset(0)`.
#[derive(Debug, Clone, PartialEq)]
pub struct SimulationEngine {
    scenario: Scenario,
    state: GameState,
}

impl SimulationEngine {
    /// Creates an engine for `scenario`, in the state of `reset(0)`.
    #[must_use]
    pub fn new(scenario: Scenario) -> Self {
        let state = GameState::initial(&scenario, 0);
        Self { scenario, state }
    }

    /// Returns the scenario being played.
    #[must_use]
    pub fn scenario(&self) -> &Scenario {
        &self.scenario
    }

    /// Returns the current state.
    #[must_use]
    pub fn state(&self) -> &GameState {
        &self.state
    }

    /// Starts a new episode: every stat at its `initial` value, no item
    /// owned, step `0`, the PRNG seeded from `seed`, and a running episode.
    ///
    /// Resetting draws nothing from the PRNG, so two resets with the same
    /// seed give equal states.
    pub fn reset(&mut self, seed: u64) -> &GameState {
        self.state = GameState::initial(&self.scenario, seed);
        &self.state
    }

    /// Returns the observation: the values of the observable stats in
    /// declaration order, followed by the owned counts of the observable
    /// items in declaration order. Normalization is left to adapters.
    #[must_use]
    pub fn observation(&self) -> Vec<i64> {
        let stats = self
            .scenario
            .stats()
            .iter()
            .zip(&self.state.stats)
            .filter(|(stat, _)| stat.observable())
            .map(|(_, value)| *value);
        let items = self
            .scenario
            .items()
            .iter()
            .zip(&self.state.items)
            .filter(|(item, _)| item.observable())
            // Owned counts never exceed `max_owned`, which the loader bounds
            // to 2^53-1, so the conversion is exact; saturating keeps it
            // panic-free.
            .map(|(_, count)| i64::try_from(*count).unwrap_or(i64::MAX));
        stats.chain(items).collect()
    }

    /// Returns one entry per declared action, in declaration order: `true`
    /// when the action is legal in the current state.
    ///
    /// Every entry is `false` when the episode has ended. A running state
    /// with no legal action is never produced by `reset` or a step (it ends
    /// the episode as a dead end); if one is restored, the mask is all
    /// `false` as well.
    #[must_use]
    pub fn action_mask(&self) -> Vec<bool> {
        self.scenario
            .actions()
            .iter()
            .map(|action| {
                !self.state.is_ended()
                    && eval::is_legal(&self.scenario, action, self.state.values())
            })
            .collect()
    }

    /// Returns the indices of the legal actions, in increasing order: the
    /// positions of the `true` entries of [`action_mask`](Self::action_mask).
    #[must_use]
    pub fn legal_actions(&self) -> Vec<usize> {
        self.action_mask()
            .iter()
            .enumerate()
            .filter_map(|(index, legal)| legal.then_some(index))
            .collect()
    }

    /// Checks that action `index` can be taken now (*Step order* step 1).
    ///
    /// # Errors
    ///
    /// Returns [`InvalidActionError::EpisodeEnded`] when the episode has
    /// ended, [`InvalidActionError::OutOfRange`] when `index` is not a
    /// declared action, and [`InvalidActionError::Illegal`] when the action
    /// is not legal in the current state, checked in that order.
    pub fn check_action(&self, index: usize) -> Result<(), InvalidActionError> {
        if self.state.is_ended() {
            return Err(InvalidActionError::EpisodeEnded);
        }
        let actions = self.scenario.actions();
        let action = actions.get(index).ok_or(InvalidActionError::OutOfRange {
            index,
            count: actions.len(),
        })?;
        if eval::is_legal(&self.scenario, action, self.state.values()) {
            Ok(())
        } else {
            Err(InvalidActionError::Illegal {
                index,
                id: action.id().clone(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{SimulationEngine, Status};
    use crate::{InvalidActionError, Rng, Scenario};

    fn load(document: &Value) -> Scenario {
        Scenario::from_json_str(&document.to_string()).expect("fixture loads")
    }

    /// Two stats (one hidden), an item, and a few actions.
    fn fixture() -> Value {
        json!({
            "schema_version": "1", "id": "fixture", "name": "Fixture", "locale": "en",
            "max_steps": 10,
            "stats": [
                { "id": "alpha", "label": "Alpha", "min": 0, "max": 10, "initial": 5 },
                { "id": "beta", "label": "Beta", "min": -5, "max": 5, "initial": -2,
                  "observable": false },
                { "id": "gamma", "label": "Gamma", "min": 0, "max": 3, "initial": 3 }
            ],
            "actions": [
                { "id": "wait", "label": "Wait" },
                { "id": "buy", "label": "Buy", "acquires": "gadget" },
                { "id": "push", "label": "Push",
                  "requires": [ { "stat": "alpha", "op": ">", "value": 7 } ] }
            ],
            "items": [
                { "id": "gadget", "label": "Gadget", "price": { "alpha": 3 },
                  "max_owned": 2 },
                { "id": "widget", "label": "Widget", "observable": false }
            ]
        })
    }

    fn engine() -> SimulationEngine {
        SimulationEngine::new(load(&fixture()))
    }

    #[test]
    fn new_starts_like_reset_zero() {
        let fresh = engine();
        let mut reset = engine();
        reset.reset(0);
        assert_eq!(fresh.state(), reset.state());
    }

    #[test]
    fn reset_restores_initial_values() {
        let mut e = engine();
        e.state.stats = vec![1, 1, 1];
        e.state.items = vec![2, 1];
        e.state.step = 4;
        e.state.status = Status::Victory;
        let state = e.reset(9).clone();
        assert_eq!(state.stats(), &[5, -2, 3]);
        assert_eq!(state.items(), &[0, 0]);
        assert_eq!(state.step(), 0);
        assert_eq!(state.status(), Status::Running);
        assert!(!state.is_ended());
        assert_eq!(state.rng(), &Rng::new(9));
    }

    #[test]
    fn reset_same_seed_is_identical() {
        let mut a = engine();
        let mut b = engine();
        assert_eq!(a.reset(42), b.reset(42));
        // Resetting the same engine twice gives the same state too.
        let first = a.state().clone();
        assert_eq!(a.reset(42), &first);
    }

    #[test]
    fn reset_seeds_differ_only_in_rng() {
        let mut e = engine();
        let one = e.reset(1).clone();
        let two = e.reset(2).clone();
        assert_ne!(one.rng(), two.rng());
        // Swapping in the other RNG makes the states equal, whatever fields
        // GameState gains later.
        let mut patched = one;
        patched.rng = two.rng().clone();
        assert_eq!(patched, two);
    }

    #[test]
    fn observation_lists_observable_stats_then_items() {
        let mut e = engine();
        assert_eq!(e.observation(), vec![5, 3, 0]);
        e.state.items = vec![2, 1];
        e.state.stats = vec![7, 4, 0];
        assert_eq!(e.observation(), vec![7, 0, 2]);
    }

    /// One action per (subject, operator, value) triple, with stat `s`
    /// initially `5` and item `t` owned `0` times. Action `w` is always legal
    /// so the fixture loads.
    fn operator_fixture() -> (Value, Vec<bool>) {
        let ops = ["<", "<=", "==", "!=", ">=", ">"];
        let compare = |op: &str, current: i64, value: i64| match op {
            "<" => current < value,
            "<=" => current <= value,
            "==" => current == value,
            "!=" => current != value,
            ">=" => current >= value,
            _ => current > value,
        };
        let mut actions = vec![json!({ "id": "w", "label": "W" })];
        let mut expected = vec![true];
        for (subject, current) in [("stat", 5), ("item", 0)] {
            for (o, op) in ops.iter().enumerate() {
                for delta in [-1, 0, 1] {
                    let value = current + delta;
                    let reference = if subject == "stat" { "s" } else { "t" };
                    actions.push(json!({
                        "id": format!("a{}", actions.len()),
                        "label": format!("{subject} {op} {value} ({o})"),
                        "requires": [ { subject: reference, "op": op, "value": value } ]
                    }));
                    expected.push(compare(op, current, value));
                }
            }
        }
        let document = json!({
            "schema_version": "1", "id": "ops", "name": "Ops", "locale": "en",
            "max_steps": 1,
            "stats": [ { "id": "s", "label": "S", "min": 0, "max": 10, "initial": 5 } ],
            "items": [ { "id": "t", "label": "T" } ],
            "actions": actions
        });
        (document, expected)
    }

    #[test]
    fn mask_each_operator() {
        let (document, expected) = operator_fixture();
        assert_eq!(expected.len(), 1 + 2 * 6 * 3);
        // Each (subject, operator) group of three is both true and false.
        for group in expected[1..].chunks(3) {
            assert!(group.contains(&true) && group.contains(&false), "{group:?}");
        }
        let e = SimulationEngine::new(load(&document));
        assert_eq!(e.action_mask(), expected);
    }

    #[test]
    fn mask_item_affordability() {
        let mut e = engine();
        // alpha 5, price 3, min 0: affordable; push needs alpha > 7.
        assert_eq!(e.action_mask(), vec![true, true, false]);
        e.state.stats[0] = 3;
        assert_eq!(e.action_mask(), vec![true, true, false], "exactly to min");
        e.state.stats[0] = 2;
        assert_eq!(e.action_mask(), vec![true, false, false], "below min");
        e.state.stats[0] = 9;
        e.state.items[0] = 2;
        assert_eq!(
            e.action_mask(),
            vec![true, false, true],
            "max_owned reached"
        );
        assert_eq!(e.legal_actions(), vec![0, 2]);
    }

    #[test]
    fn mask_all_illegal_running() {
        let mut document = fixture();
        document["actions"] = json!([
            { "id": "buy", "label": "Buy", "acquires": "gadget" },
            { "id": "push", "label": "Push",
              "requires": [ { "stat": "alpha", "op": ">", "value": 2 } ] }
        ]);
        let mut e = SimulationEngine::new(load(&document));
        assert_eq!(e.action_mask(), vec![true, true]);
        // A running state with no legal action can only be restored, never
        // reached by a step; the mask is then all false.
        e.state.stats[0] = 1;
        assert_eq!(e.state().status(), Status::Running);
        assert_eq!(e.action_mask(), vec![false, false]);
        assert!(e.legal_actions().is_empty());
    }

    #[test]
    fn mask_ended_episode() {
        for status in [Status::Victory, Status::Failure, Status::Truncated] {
            let mut e = engine();
            e.state.status = status;
            assert!(e.state().is_ended());
            assert_eq!(e.action_mask(), vec![false; 3], "{status:?}");
            assert!(e.legal_actions().is_empty());
        }
    }

    #[test]
    fn check_action_errors() {
        let mut e = engine();
        assert_eq!(e.check_action(0), Ok(()));
        assert_eq!(e.check_action(1), Ok(()));
        let out_of_range = e.check_action(3).expect_err("index 3 is not declared");
        assert_eq!(
            out_of_range,
            InvalidActionError::OutOfRange { index: 3, count: 3 }
        );
        assert_eq!(
            out_of_range.to_string(),
            "action index 3 is out of range (the scenario has 3 actions)"
        );
        let illegal = e.check_action(2).expect_err("push needs alpha > 7");
        assert!(matches!(
            &illegal,
            InvalidActionError::Illegal { index: 2, id } if id.as_str() == "push"
        ));
        assert_eq!(
            illegal.to_string(),
            "action 2 (\"push\") is not legal in the current state"
        );
        // An ended episode is reported first, whatever the index.
        e.state.status = Status::Failure;
        for index in [0, 2, 3] {
            assert_eq!(e.check_action(index), Err(InvalidActionError::EpisodeEnded));
        }
        assert_eq!(
            InvalidActionError::EpisodeEnded.to_string(),
            "the episode has ended; reset to start a new one"
        );
    }

    #[test]
    fn state_serializes_to_the_documented_shape() {
        let mut e = engine();
        e.reset(42);
        e.state.items = vec![2, 0];
        let rng = serde_json::to_value(Rng::new(42)).expect("serializes");
        assert_eq!(
            serde_json::to_value(e.state()).expect("serializes"),
            json!({
                "stats": [5, -2, 3],
                "items": [2, 0],
                "step": 0,
                "rng": rng,
                "status": "running"
            })
        );
        assert!(rng["state"].is_string() && rng["inc"].is_string());
    }

    #[test]
    fn status_serializes_as_snake_case() {
        let names: Vec<String> = [
            Status::Running,
            Status::Victory,
            Status::Failure,
            Status::Truncated,
        ]
        .iter()
        .map(|s| serde_json::to_string(s).expect("serializes"))
        .collect();
        assert_eq!(
            names,
            ["\"running\"", "\"victory\"", "\"failure\"", "\"truncated\""]
        );
    }
}
