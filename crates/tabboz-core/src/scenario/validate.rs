//! Semantic checks on a decoded scenario that need the initial state
//! (`docs/scenario-format.md`, *Loader validation rules* 6, 7 and 8).

use super::eval::{self, Values};
use super::model::Scenario;
use crate::error::{JsonPath, ScenarioError, ScenarioErrorKind as Kind};

/// Checks rules 6 (no instant ending), 7 (playable start) and 8 (something
/// to observe), in that order.
pub(crate) fn initial_state(scenario: &Scenario) -> Result<(), ScenarioError> {
    let stats: Vec<i64> = scenario.stats.iter().map(|s| s.initial).collect();
    let items = vec![0; scenario.items.len()];
    let statuses = vec![0; scenario.statuses.len()];
    let values = Values {
        stats: &stats,
        items: &items,
        statuses: &statuses,
    };

    let termination = JsonPath::root().key("termination");
    for (name, conditions) in [
        ("failure", &scenario.termination.failure),
        ("victory", &scenario.termination.victory),
    ] {
        if let Some(index) = eval::first_holding(conditions, values) {
            return Err(ScenarioError::new(
                termination.key(name).index(index),
                Kind::AlreadyTrue,
            ));
        }
    }

    if !scenario
        .actions
        .iter()
        .any(|action| eval::is_legal(scenario, action, values))
    {
        return Err(ScenarioError::new(
            JsonPath::root().key("actions"),
            Kind::NoLegalAction,
        ));
    }

    if !scenario.stats.iter().any(|s| s.observable)
        && !scenario.items.iter().any(|i| i.observable)
        && !scenario.statuses.iter().any(|s| s.observable)
    {
        return Err(ScenarioError::new(
            JsonPath::root().key("stats"),
            Kind::NothingObservable,
        ));
    }
    Ok(())
}
