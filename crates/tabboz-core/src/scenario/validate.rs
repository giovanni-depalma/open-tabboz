//! Semantic checks on a decoded scenario that need the initial state or the
//! whole scenario (`docs/scenario-format.md`, *Loader validation rules* 6,
//! 7, 16, 17, and 8).

use super::eval::{self, Values};
use super::model::Scenario;
use crate::error::{JsonPath, ScenarioError, ScenarioErrorKind as Kind};

/// Checks rules 6 (no instant ending), then either 7 (playable start,
/// without a feed) or 16 (free reactions) and 17 (always-eligible card,
/// with a feed), then 8 (something to observe), in that order.
pub(crate) fn initial_state(scenario: &Scenario) -> Result<(), ScenarioError> {
    let stats: Vec<i64> = scenario.stats.iter().map(|s| s.initial).collect();
    let items = vec![0; scenario.items.len()];
    let statuses = vec![0; scenario.statuses.len()];
    let values = Values {
        stats: &stats,
        items: &items,
        statuses: &statuses,
        // The initial feed depends on the seed; rules 16 and 17 replace the
        // check that needs it.
        feed: &[],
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

    if scenario.feed.is_some() {
        feed_rules(scenario)?;
    } else if !scenario
        .actions
        .iter()
        .any(|action| eval::is_legal(scenario, action, values))
    {
        return Err(ScenarioError::new(
            JsonPath::root().key("actions"),
            Kind::NoLegalAction,
        ));
    }

    if scenario.feed.is_none()
        && !scenario.stats.iter().any(|s| s.observable)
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

/// Checks rule 16 (every card, in declaration order, has a free reaction),
/// then rule 17 (some card is always eligible).
fn feed_rules(scenario: &Scenario) -> Result<(), ScenarioError> {
    for (index, card) in scenario.cards.iter().enumerate() {
        if !scenario
            .actions
            .iter()
            .any(|action| action.card == Some(index) && action.is_free_reaction())
        {
            return Err(ScenarioError::new(
                JsonPath::root().key("cards").index(index),
                Kind::NoFreeReaction {
                    card: card.id.as_str().to_owned(),
                },
            ));
        }
    }
    if !scenario.cards.iter().any(eval::always_eligible) {
        return Err(ScenarioError::new(
            JsonPath::root().key("cards"),
            Kind::NoAlwaysEligibleCard,
        ));
    }
    Ok(())
}
