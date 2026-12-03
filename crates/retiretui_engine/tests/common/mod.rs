//! Helpers the engine's test crates share.
#![allow(dead_code, reason = "each test crate uses its own share of these")]

use retiretui_engine::optimize::{OptimizeOptions, SweptBracket, optimize_conversions};
use retiretui_engine::params::{
    BenefitParams, Inflation, Source, StateParams, TaxParams, TaxTables,
};
use retiretui_engine::plan::{Dollars, Issue, Plan, PlanDate};
use retiretui_engine::project::{Action, ContributionNote, Projection, project};
use retiretui_engine::tax::{PersonIncome, StateIncome};

pub const FULL: &str = include_str!("../fixtures/full.toml");

/// The embedded benefit formula's parameters as a 2026 plan reads them.
pub fn benefit_params() -> BenefitParams {
    TaxTables::embedded()
        .params_for(2026, &Inflation::constant(0.025))
        .social_security
        .benefit
        .unwrap()
}

/// The embedded 2026 tables as a zero-inflation plan reads them.
pub fn params_2026() -> TaxParams {
    params_in(2026)
}

/// The embedded tables as a zero-inflation plan reads `year`.
pub fn params_in(year: i16) -> TaxParams {
    TaxTables::embedded().params_for(year, &Inflation::constant(0.0))
}

/// A ladder from `k` into `r`, held to nothing.
pub fn ladder_options() -> OptimizeOptions {
    OptimizeOptions {
        sources: vec!["k".to_owned()],
        destination: "r".to_owned(),
        start_year: None,
        end_year: None,
        annual_max: None,
        total_max: None,
        headroom: 0,
        irmaa_tier: None,
        max_magi: None,
        gains_rate: None,
    }
}

pub fn searched_ladder(plan: &Plan, options: &OptimizeOptions, rate: f64) -> SweptBracket {
    optimize_conversions(plan, &TaxTables::embedded(), options, rate)
        .unwrap()
        .ladder
}

pub fn plan_from(text: &str) -> Plan {
    let plan = Plan::from_toml_str(text).unwrap();
    assert!(plan.validate().is_empty(), "{:?}", plan.validate());
    plan
}

pub fn issues(text: &str) -> Vec<Issue> {
    Plan::from_toml_str(text).unwrap().validate()
}

pub fn run(text: &str) -> Projection {
    project(&plan_from(text), &TaxTables::embedded())
}

/// The embedded tax tables under the override fixture's 2027.
pub fn with_override() -> TaxTables {
    let mut tables = TaxTables::embedded();
    tables
        .add_dir(std::path::Path::new("tests/fixtures/tax-override"))
        .unwrap();
    tables
}

/// The embedded tables with `state` - a `[states.xx]` table and whatever
/// hangs off it - added to 2026's.
pub fn tables_with(state: &str) -> TaxTables {
    let text = format!("{}\n{state}", include_str!("../../tax/2026.toml"));
    let mut tables = TaxTables::embedded();
    tables.add_source(&text, "test").unwrap();
    tables
}

/// Brackets taking a tenth of everything.
pub const TENTH: &str =
    "[brackets]\nsingle = [{ over = 0, rate = 0.1 }]\nmarried-joint = [{ over = 0, rate = 0.1 }]\n";

/// A state taking a tenth of everything, with `keys` before its brackets.
pub fn flat_tenth(keys: &str) -> StateParams {
    toml::from_str(&format!("{keys}\n{TENTH}")).unwrap()
}

/// Someone born on the 15th of `month` in `year`, with `income` by source.
pub fn person(year: i16, month: i8, income: &[(Source, Dollars)]) -> PersonIncome {
    let mut person = PersonIncome::new(PlanDate(jiff::civil::date(year, month, 15)));
    for &(source, amount) in income {
        person.add(source, amount);
    }
    person
}

/// `year` for `people`, with nothing but their own income.
pub fn in_year(year: i16, people: &[PersonIncome]) -> StateIncome<'_> {
    StateIncome {
        year,
        people,
        gains: 0,
        taxable_social_security: 0,
        deferred: 0,
        federal_tax: 0,
        agi: 0,
    }
}

/// A plan's body: a salary of `amount`.
pub fn salary(amount: Dollars) -> String {
    format!("\n[[income]]\nid = \"pay\"\nkind = \"salary\"\nowner = \"me\"\namount = {amount}\n")
}

/// What `year` drew on `account`, what the year taxed, and the penalty it
/// paid.
#[track_caller]
pub fn drawn(projection: &Projection, account: &str, year: i16) -> [Dollars; 3] {
    let row = projection.row(year).unwrap();
    let amount = row.withdrawals.get(account).copied().unwrap_or(0);
    [amount, row.taxes.magi, row.taxes.penalty]
}

#[track_caller]
pub fn assert_issue(found: &[Issue], path: &str, message: &str) {
    assert!(
        found
            .iter()
            .any(|issue| issue.path == path && issue.message.contains(message)),
        "no issue at `{path}` containing `{message}` in {found:?}"
    );
}

/// A plan from 2026 without inflation, for someone born in June of
/// `birth_year`.
pub fn born_in(birth_year: i16, body: &str) -> String {
    format!(
        r#"
schema = 1

[plan]
start_year = 2026
horizon_age = 70
inflation = 0.0

[household]
filing = "single"

[[household.people]]
id = "me"
birth = {birth_year}-06-15
{body}
"#
    )
}

/// Someone born in June of `birth_year` living in `state` with cash enough
/// for every tax, and `body`.
pub fn living_in(state: &str, birth_year: i16, body: &str) -> String {
    let home = format!(
        "[[residency]]\ncountry = \"us\"\nstate = \"{state}\"\n\n[[accounts]]\nid = \"cash\"\nkind = \"cash\"\nowner = \"me\"\nbalance = 500000\n{body}"
    );
    born_in(birth_year, &home)
}

/// 50,000 moved in 2026 out of `owner`'s 401(k), whose table ends with
/// `stated`, into a brokerage of theirs.
pub fn cashing_out(owner: &str, stated: &str) -> String {
    format!(
        r#"
[[accounts]]
id = "k-{owner}"
kind = "401k"
owner = "{owner}"
balance = 400000
{stated}

[[accounts]]
id = "brokerage-{owner}"
kind = "brokerage"
owner = "{owner}"
balance = 0

[[transfers]]
id = "cash-out-{owner}"
from = "k-{owner}"
to = "brokerage-{owner}"
amount = 50000
on = {{ date = 2026-01-01 }}
"#
    )
}

pub fn head(text: &str) -> String {
    format!(
        r#"
schema = 1

[plan]
start_year = 2026
horizon_age = 70
inflation = 0.025

[household]
filing = "single"

[[household.people]]
id = "me"
birth = 1980-06-15
{text}
"#
    )
}

/// The year's contribution into `account`: employee and employer amounts
/// and its notes, or nothing paid.
pub fn contribution<'a>(
    projection: &'a Projection,
    year: usize,
    account: &str,
) -> (i64, i64, &'a [ContributionNote]) {
    projection.years[year]
        .actions
        .iter()
        .find_map(|action| match action {
            Action::Contribution {
                account: paid,
                employee,
                employer,
                notes,
            } if paid == account => Some((*employee, *employer, notes.as_slice())),
            _ => None,
        })
        .unwrap_or((0, 0, &[]))
}

/// A groceries expense of $6,000 a year.
pub const GROCERIES: &str = r#"
[[expenses]]
id = "groceries"
amount = 6000
"#;

/// A single filer's plan from 2026 with a cash account, and `expenses`.
pub fn spending_plan(expenses: &str) -> Plan {
    Plan::from_toml_str(&format!(
        r#"
schema = 1

[plan]
start_year = 2026
horizon_age = 90
inflation = 0.03

[household]
filing = "single"

[[household.people]]
id = "me"
birth = 1960-06-15

[[accounts]]
id = "cash"
kind = "cash"
owner = "me"
balance = 100000
{expenses}
"#
    ))
    .unwrap()
}

/// What the proposal gathering `category` sets its expense to a year.
pub fn proposal_amount(
    estimate: &retiretui_engine::estimate::Estimate,
    category: retiretui_engine::estimate::Category,
) -> Option<i64> {
    estimate
        .proposals
        .iter()
        .find(|p| gathers(p, category))
        .map(|p| p.amount)
}

pub fn gathers(
    proposal: &retiretui_engine::estimate::Proposal,
    category: retiretui_engine::estimate::Category,
) -> bool {
    proposal
        .categories
        .iter()
        .any(|each| each.category == category)
}
