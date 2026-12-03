//! The retirement search as every surface says it: who retires and the
//! target share a person holds the search to, each age tried, the rows the
//! ages are tabled in, and what is asked and said when one is taken into the
//! plan.

use retiretui_engine::market::{History, Progress, RunError, monte_carlo};
use retiretui_engine::optimize::{
    Measure, RetirementAge, RetirementSearch, ages_to_retire_at, retirement_ages,
};
use retiretui_engine::params::TaxTables;
use retiretui_engine::plan::{IncomeKind, Plan};
use retiretui_engine::project::{Projection, Summary, project};
use serde::Deserialize;

use super::markets::{GOOD_ZONE, share};
use super::{AGAINST_PLAN, CURRENT_PLAN, FIGURES, option_cells};
use crate::codec::from_table;
use crate::forms::offers::RefSource;
use crate::forms::{FieldSpec, ToolAnswers};
use crate::present::{self, MoneyForm};
use crate::table::rate;

/// What the options say before anything is searched.
pub const NOTHING_SEARCHED: &str =
    "The ages you could retire at are searched here as soon as the plan is valid.";

/// What the tool is for, in a line.
pub const ABOUT: &str = "Each age you could retire at, with everything the plan starts or stops at retirement moved with it, in the plan's own market and in random ones.";

/// What names an age's columns before [`AGAINST_PLAN`] and the
/// [`FIGURES`].
pub const OPTION_COLUMNS: [&str; 3] = ["Retire at", "Lasts", present::SUCCESS];

const LASTS: &str = "Yes";
const OWN_AGE: &str = "(plan)";

/// The target share where none is stated: the one that reads as
/// comfortable.
pub const DEFAULT_TARGET: f64 = GOOD_ZONE;

/// The tool's settings as its form holds them: who retires, blank taking
/// the first person with a salary, and the target share.
#[derive(Deserialize)]
pub struct Answers {
    person: Option<String>,
    success: Option<f64>,
}

/// The Retirement Date form's fields.
pub const FIELDS: &[FieldSpec] = &[
    FieldSpec::refers("person", "Who retires", RefSource::Person)
        .blank("First with a salary")
        .help("The person whose retirement age is searched."),
    FieldSpec::share("success", "Target success")
        .defaults_to("90%")
        .help("The share of random markets the plan must last in."),
];

impl ToolAnswers for Answers {
    const SLOT: &'static str = "retirement";
}

/// Who retires and the target share `answers`, the form's table, hold over
/// `plan`: a person it does not name taken as the first with a salary, or
/// the first of all.
#[must_use]
pub fn answers_in(plan: &Plan, answers: toml::Table) -> (String, f64) {
    let held = from_table::<Answers>(answers).ok();
    let (person, success) = held.map_or((None, None), |held| (held.person, held.success));
    let named = person.filter(|id| plan.person(id).is_some());
    (
        named.unwrap_or_else(|| first_earner(plan)),
        success.unwrap_or(DEFAULT_TARGET),
    )
}

/// The first person with a salary, or the first person: who retires where
/// no one is named.
#[must_use]
pub fn first_earner(plan: &Plan) -> String {
    let people = &plan.household.people;
    let earns = |id: &str| {
        let salaries = plan.income.iter();
        salaries
            .filter(|income| income.kind == IncomeKind::Salary)
            .any(|income| income.owner == id)
    };
    let first = people.iter().find(|person| earns(&person.id));
    first
        .or_else(|| people.first())
        .map(|person| person.id.clone())
        .unwrap_or_default()
}

/// How many steps a search of `person`'s retirement over `plan` counts: a
/// Monte Carlo search for each age, and one for the plan as it stands.
#[must_use]
pub fn total(plan: &Plan, person: &str) -> usize {
    let trials = usize::try_from(plan.market().trials()).unwrap_or_default();
    (ages_to_retire_at(plan, person).len() + 1) * trials
}

/// What a search found.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// Every age tried.
    pub search: RetirementSearch,
    /// The plan as it stands, in its own market.
    pub baseline: Projection,
    /// Whether the plan as it stands lasts in its own market.
    pub is_lasting: bool,
    /// The share of random markets the plan lasts in as it stands.
    pub success: f64,
    /// The target share.
    pub target: f64,
}

/// Searches each age `person` could retire at over `plan`, and runs the
/// plan as it stands through the same markets.
///
/// # Errors
///
/// As [`retirement_ages`] refuses or is cancelled.
pub fn search(
    plan: &Plan,
    tables: &TaxTables,
    history: &History,
    (person, target): (&str, f64),
    progress: &Progress,
) -> Result<Found, RunError> {
    let search = retirement_ages(plan, tables, history, person, progress)?;
    let runs = monte_carlo(plan, tables, history, progress)?.runs;
    Ok(Found {
        search,
        baseline: project(plan, tables),
        is_lasting: runs.planned.is_success,
        success: runs.success_rate(),
        target,
    })
}

impl Found {
    /// The youngest age lasting in the plan's own market.
    #[must_use]
    pub fn earliest_lasting(&self) -> Option<&RetirementAge> {
        self.search.earliest(Measure::Planned)
    }

    /// The youngest age lasting in the target share of random markets.
    #[must_use]
    pub fn earliest_at_target(&self) -> Option<&RetirementAge> {
        self.search.earliest(Measure::Success(self.target))
    }

    /// The place among [`Found::search`]'s ages a highlight starts on: the
    /// earliest at the target, else the earliest lasting, else the first.
    #[must_use]
    pub fn leading(&self) -> usize {
        let earliest = self
            .earliest_at_target()
            .or_else(|| self.earliest_lasting());
        let at = |age: &RetirementAge| self.search.ages.iter().position(|it| it.age == age.age);
        earliest.and_then(at).unwrap_or_default()
    }

    /// The earliest ages, in a line: `Earliest: 58 in its own market, 61 in
    /// 90% of markets`.
    #[must_use]
    pub fn headline(&self) -> String {
        let last = self.search.ages.last().map_or(0, |it| it.age);
        let in_share = format!("in {} of markets", rate(self.target));
        let own = "in its own market";
        match (self.earliest_lasting(), self.earliest_at_target()) {
            (Some(lasting), Some(sure)) => {
                format!("Earliest: {} {own}, {} {in_share}", lasting.age, sure.age)
            }
            (Some(lasting), None) => format!(
                "Earliest: {} {own}; no age through {last} lasts {in_share}",
                lasting.age
            ),
            (None, Some(sure)) => format!(
                "Earliest: {} {in_share}; no age through {last} lasts {own}",
                sure.age
            ),
            (None, None) => format!("No age through {last} lasts {own}"),
        }
    }

    /// Who retires with the person searched, where anyone does, in a line.
    #[must_use]
    pub fn note(&self, plan: &Plan) -> Option<String> {
        let others = &self.search.others;
        (!others.is_empty()).then(|| {
            let names: Vec<&str> = others.iter().map(|id| plan.person_name(id)).collect();
            let retire = if names.len() == 1 {
                "retires"
            } else {
                "retire"
            };
            format!(
                "{} {retire} with {}: their salaries end on the same event.",
                names.join(" and "),
                plan.person_name(&self.search.owner)
            )
        })
    }

    /// The plan's own row, in `form`: `Current (62)` - the age it retires
    /// them at - whether it lasts, its success, and its figures.
    #[must_use]
    pub fn plan_cells(&self, deflated: bool, form: MoneyForm) -> Vec<String> {
        let summary = self.baseline.summary(deflated);
        let age = self.search.current.map_or_else(
            || CURRENT_PLAN.to_owned(),
            |age| format!("{CURRENT_PLAN} ({age})"),
        );
        let leading = [age, lasts(self.is_lasting, &summary), share(self.success)];
        leading
            .into_iter()
            .chain(option_cells(&summary, None, form))
            .collect()
    }

    /// One age's row, in `form`: the age, whether it lasts, its success,
    /// what it ends with against the plan, and its figures.
    #[must_use]
    pub fn cells(&self, tried: &RetirementAge, deflated: bool, form: MoneyForm) -> Vec<String> {
        let summary = tried.projection.summary(deflated);
        let plan = self.baseline.summary(deflated);
        let age = if self.search.current == Some(tried.age) {
            format!("{} {OWN_AGE}", tried.age)
        } else {
            tried.age.to_string()
        };
        let leading = [
            age,
            lasts(tried.is_lasting, &summary),
            share(tried.success_rate),
        ];
        leading
            .into_iter()
            .chain(option_cells(&summary, Some(&plan), form))
            .collect()
    }

    /// What is asked before retiring at `tried` is taken into `plan`.
    #[must_use]
    pub fn take_question(&self, tried: &RetirementAge, plan: &Plan) -> String {
        let name = plan.person_name(&self.search.owner);
        let summary = tried.projection.summary(true);
        let own = match summary.first_unfunded_year {
            Some(year) if !tried.is_lasting => format!("runs short from {year}"),
            _ => "lasts".to_owned(),
        };
        format!(
            "Retire {name} at {}? In its own market the plan {own}, and it lasts in {} of random \
             markets.",
            tried.age,
            share(tried.success_rate)
        )
    }
}

/// "Yes", or the year a plan whose `summary` this is first runs short.
fn lasts(is_lasting: bool, summary: &Summary) -> String {
    match summary.first_unfunded_year {
        Some(year) if !is_lasting => format!("Short from {year}"),
        _ if !is_lasting => "Leaves too little".to_owned(),
        _ => LASTS.to_owned(),
    }
}

/// What is said once retiring `name` at `age` is taken into the plan.
#[must_use]
pub fn taken(name: &str, age: u8) -> String {
    format!("{name} now retires at {age}")
}

/// The options' columns: the age, whether it lasts, its success, then what
/// it ends with against the plan and the figures.
#[must_use]
pub fn option_columns() -> Vec<&'static str> {
    let rest = std::iter::once(AGAINST_PLAN).chain(FIGURES);
    OPTION_COLUMNS.into_iter().chain(rest).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::examples::named;

    fn couple() -> Plan {
        let (_, _, text) = named("mid-career-couple.toml").expect("the example");
        let fewer = format!("{text}\n[market.monte_carlo]\ntrials = 40\n");
        Plan::from_toml_str(&fewer).unwrap()
    }

    /// The couple spending so much that retiring Priya early runs short.
    fn stretched() -> Plan {
        let (_, _, text) = named("mid-career-couple.toml").expect("the example");
        let living = "name = \"Living expenses\"\namount = ";
        let body = text.replace(&format!("{living}50000"), &format!("{living}95000"));
        Plan::from_toml_str(&format!("{body}\n[market.monte_carlo]\ntrials = 40\n")).unwrap()
    }

    fn found(plan: &Plan, person: &str) -> Found {
        search(
            plan,
            &TaxTables::embedded(),
            History::embedded(),
            (person, DEFAULT_TARGET),
            &Progress::default(),
        )
        .unwrap()
    }

    #[test]
    fn blank_answers_take_the_first_earner_at_the_comfortable_share() {
        let plan = couple();
        assert_eq!(
            answers_in(&plan, toml::Table::new()),
            ("priya".to_owned(), 0.9)
        );
        let mut named = toml::Table::new();
        named.insert("person".into(), "marcus".into());
        named.insert("success".into(), 0.75.into());
        assert_eq!(answers_in(&plan, named), ("marcus".to_owned(), 0.75));
        let mut unknown = toml::Table::new();
        unknown.insert("person".into(), "nobody".into());
        assert_eq!(answers_in(&plan, unknown).0, "priya");
    }

    #[test]
    fn a_search_counts_each_age_and_the_plan_through_the_markets() {
        let plan = couple();
        let ages = ages_to_retire_at(&plan, "priya").len();
        assert_eq!(total(&plan, "priya"), (ages + 1) * 40);
        let progress = Progress::default();
        search(
            &plan,
            &TaxTables::embedded(),
            History::embedded(),
            ("priya", DEFAULT_TARGET),
            &progress,
        )
        .unwrap();
        assert_eq!(progress.done(), total(&plan, "priya"));
    }

    #[test]
    fn each_row_says_the_age_whether_it_lasts_and_its_success() {
        let plan = couple();
        let found = found(&plan, "priya");
        assert_eq!(found.search.current, Some(62));
        assert_eq!(
            option_columns().len(),
            found.plan_cells(true, MoneyForm::Full).len()
        );
        let own = found.search.ages.iter().find(|it| it.age == 62).unwrap();
        let cells = found.cells(own, true, MoneyForm::Full);
        assert_eq!(cells[0], "62 (plan)");
        assert_eq!(cells.len(), option_columns().len());
        let other = &found.search.ages[0];
        assert_eq!(
            found.cells(other, true, MoneyForm::Full)[0],
            other.age.to_string()
        );
        let plan_row = found.plan_cells(true, MoneyForm::Full);
        assert_eq!(plan_row[0], "Current (62)");
        assert_eq!(
            plan_row[3], "",
            "the plan's own row sets nothing against itself"
        );
    }

    #[test]
    fn the_headline_names_the_earliest_ages_and_the_highlight_starts_on_one() {
        let found = found(&stretched(), "priya");
        assert_eq!(found.earliest_lasting().map(|it| it.age), Some(60));
        assert_eq!(found.earliest_at_target().map(|it| it.age), Some(62));
        assert_eq!(
            found.headline(),
            "Earliest: 60 in its own market, 62 in 90% of markets"
        );
        assert_eq!(found.search.ages[found.leading()].age, 62);
        let early = found.search.ages.iter().find(|it| it.age == 55).unwrap();
        assert!(found.cells(early, true, MoneyForm::Full)[1].starts_with("Short from "));
        let roomy = super::tests::found(&couple(), "priya");
        assert_eq!(roomy.leading(), 0, "every age lasts, so the first leads");
    }

    #[test]
    fn a_partner_retiring_on_the_same_event_is_said() {
        let mut plan = couple();
        let marcus = plan.income.iter_mut().find(|it| it.owner == "marcus");
        let salary = marcus.expect("marcus's salary");
        salary.end.as_mut().unwrap().event = Some("retire-priya".to_owned());
        let found = found(&plan, "priya");
        assert_eq!(found.search.others, ["marcus"]);
        let said = found.note(&plan).unwrap();
        assert!(
            said.ends_with("their salaries end on the same event."),
            "{said}"
        );
        assert_eq!(
            said,
            "Marcus retires with Priya: their salaries end on the same event."
        );
        let apart = couple();
        assert_eq!(super::tests::found(&apart, "priya").note(&apart), None);
    }

    #[test]
    fn taking_an_age_is_asked_and_said_in_the_person_s_name() {
        let plan = couple();
        let found = found(&plan, "priya");
        let tried = &found.search.ages[0];
        let asked = found.take_question(tried, &plan);
        assert!(
            asked.starts_with(&format!("Retire Priya at {}?", tried.age)),
            "{asked}"
        );
        assert_eq!(taken("Priya", 58), "Priya now retires at 58");
    }
}
