//! The retirement search: each whole age one person could retire at, the
//! event their salary ends on moved to it, so everything the plan hangs on
//! that event moves with it, and each age run through the plan's own market
//! and its Monte Carlo markets.

use std::collections::BTreeSet;

use super::measure::Measure;
use crate::market::{History, monte_carlo};
use crate::params::TaxTables;
use crate::plan::{Income, IncomeKind, Plan, Trigger};
use crate::project::{Projection, Timeline, horizon_year, project};
use crate::search::{Progress, RunError};

/// The oldest age the search tries retiring at.
pub const LATEST_RETIREMENT_AGE: i16 = 75;

/// Where a refusal points: the person searched.
const PERSON: &str = "person";

/// Retiring at one age.
#[derive(Debug, Clone, PartialEq)]
pub struct RetirementAge {
    /// The whole age retired at.
    pub age: u8,
    /// The plan retiring at this age, in its own market.
    pub projection: Projection,
    /// Whether it succeeds in its own market.
    pub is_lasting: bool,
    /// The share of its Monte Carlo markets it succeeds in.
    pub success_rate: f64,
}

/// Every age one person could retire at.
#[derive(Debug, Clone, PartialEq)]
pub struct RetirementSearch {
    /// The event moved.
    pub event: String,
    /// The person whose age it is set to.
    pub owner: String,
    /// Everyone else whose salary ends on the event, and so retires with
    /// them.
    pub others: Vec<String>,
    /// The age the plan retires them at, where it is one of `ages`.
    pub current: Option<u8>,
    /// Every age tried, youngest first.
    pub ages: Vec<RetirementAge>,
}

impl RetirementSearch {
    /// The youngest age meeting `measure`.
    #[must_use]
    pub fn earliest(&self, measure: Measure) -> Option<&RetirementAge> {
        self.ages.iter().find(|age| match measure {
            Measure::Planned => age.is_lasting,
            Measure::Success(target) => age.success_rate >= target,
        })
    }
}

/// The ages `person` could retire at: their age in the plan's first year
/// through [`LATEST_RETIREMENT_AGE`], none past their age in the horizon's
/// last year; empty for someone the plan does not hold.
#[must_use]
pub fn ages_to_retire_at(plan: &Plan, person: &str) -> Vec<u8> {
    let Some(owner) = plan.person(person) else {
        return Vec::new();
    };
    let first = owner.age_in_year(plan.plan.start_year).max(0);
    let last = LATEST_RETIREMENT_AGE.min(owner.age_in_year(horizon_year(plan)));
    (first..=last)
        .filter_map(|age| u8::try_from(age).ok())
        .collect()
}

/// The salaries `person` is paid.
fn salaries_of<'p>(plan: &'p Plan, person: &str) -> impl Iterator<Item = &'p Income> {
    let incomes = plan.income.iter();
    incomes.filter(move |income| income.kind == IncomeKind::Salary && income.owner == person)
}

/// The event a salary's `end` names, where it names one.
fn end_event(salary: &Income) -> Option<&str> {
    salary.end.as_ref()?.event.as_deref()
}

/// The event `person`'s salaries end on: their retirement, as the search
/// moves it.
///
/// # Errors
///
/// [`RunError::Refused`] at `person` when the plan does not hold them, they
/// have no salary, a salary of theirs ends on no event, or their salaries
/// end on different events.
pub fn retirement_event<'a>(plan: &'a Plan, person: &str) -> Result<&'a str, RunError> {
    if plan.person(person).is_none() {
        return Err(refused(&format!("no one in the plan is `{person}`")));
    }
    let name = plan.person_name(person);
    let mut events = BTreeSet::new();
    for salary in salaries_of(plan, person) {
        let Some(event) = end_event(salary) else {
            return Err(refused(&format!(
                "{name}'s salary ends on no event; end it on one for the search to move"
            )));
        };
        events.insert(event);
    }
    match events.len() {
        0 => Err(refused(&format!("{name} has no salary to retire from"))),
        1 => Ok(events.pop_first().unwrap_or_default()),
        _ => {
            let named: Vec<&str> = events.into_iter().collect();
            Err(refused(&format!(
                "{name}'s salaries end on different events: {}",
                named.join(", ")
            )))
        }
    }
}

/// Who the search retires where no one is named: the first person whose
/// salaries end on one event, else the first with a salary, else the first
/// person - whom the search then refuses, saying why.
#[must_use]
pub fn default_retiree(plan: &Plan) -> String {
    let people = &plan.household.people;
    let movable = people
        .iter()
        .find(|it| retirement_event(plan, &it.id).is_ok());
    let paid = || {
        let earns = |id: &str| salaries_of(plan, id).next().is_some();
        people.iter().find(|it| earns(&it.id))
    };
    movable
        .or_else(paid)
        .or_else(|| people.first())
        .map(|person| person.id.clone())
        .unwrap_or_default()
}

/// Everyone but `person` whose salary ends on `event`, in the household's
/// order.
fn others_retiring(plan: &Plan, event: &str, person: &str) -> Vec<String> {
    let ends_on = |id: &str| salaries_of(plan, id).any(|salary| end_event(salary) == Some(event));
    let people = plan.household.people.iter();
    people
        .filter(|other| other.id != person && ends_on(&other.id))
        .map(|other| other.id.clone())
        .collect()
}

fn refused(message: &str) -> RunError {
    RunError::refused(PERSON, message)
}

/// Tries every age in [`ages_to_retire_at`] for `person`: the event their
/// salaries end on set to that age, so whatever names it moves too, each
/// age run through the plan's Monte Carlo markets - every age through the
/// same markets - and projected in its own.
///
/// # Errors
///
/// [`RunError::Refused`] at `person` when the plan does not hold them, they
/// have no salary, a salary of theirs ends on no event, their salaries end
/// on different events, the event falls before the plan's first year, or
/// no age is left to try; [`RunError::Cancelled`] when `progress` is
/// cancelled before every age is run.
pub fn retirement_ages(
    plan: &Plan,
    tables: &TaxTables,
    history: &History,
    person: &str,
    progress: &Progress,
) -> Result<RetirementSearch, RunError> {
    let event = retirement_event(plan, person)?;
    let stated = Timeline::new(plan).events.get(event).copied().flatten();
    if stated.is_some_and(|year| year < plan.plan.start_year) {
        let name = plan.person_name(person);
        return Err(refused(&format!("{name} has already retired")));
    }
    let tried = ages_to_retire_at(plan, person);
    if tried.is_empty() {
        return Err(refused("no age is left to retire at"));
    }
    let current = stated
        .zip(plan.person(person))
        .map(|(year, owner)| owner.age_in(year))
        .filter(|age| tried.contains(age));
    let mut ages = Vec::with_capacity(tried.len());
    for age in tried {
        let mut candidate = plan.clone();
        apply_retirement(&mut candidate, event, person, age);
        let runs = monte_carlo(&candidate, tables, history, progress)?.runs;
        ages.push(RetirementAge {
            age,
            projection: project(&candidate, tables),
            is_lasting: runs.planned.is_success,
            success_rate: runs.success_rate(),
        });
    }
    Ok(RetirementSearch {
        event: event.to_owned(),
        owner: person.to_owned(),
        others: others_retiring(plan, event, person),
        current,
        ages,
    })
}

/// What retiring at `age` does to `plan`: `event` fires the year `owner`
/// turns `age`, its trigger replaced whole; a plan without the event is
/// left as it is.
pub fn apply_retirement(plan: &mut Plan, event: &str, owner: &str, age: u8) {
    if let Some(fired) = plan.events.iter_mut().find(|it| it.id == event) {
        fired.trigger = Trigger::at_age(owner, age);
    }
}
