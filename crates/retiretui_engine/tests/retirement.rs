//! Retirement search tests over one earner, whose salary, deferral and
//! retirement travel all hang on one event.

mod common;

use retiretui_engine::market::{History, Progress, RunError};
use retiretui_engine::optimize::{
    LATEST_RETIREMENT_AGE, Measure, RetirementSearch, ages_to_retire_at, apply_retirement,
    default_retiree, retirement_ages,
};
use retiretui_engine::params::TaxTables;
use retiretui_engine::plan::{Issue, Plan, Scenario, overlay_of};
use retiretui_engine::project::project;

use common::{assert_issue, plan_from};

const EARNER: &str = include_str!("fixtures/retirement-plan.toml");
/// The trials the fixture runs each age through.
const TRIALS: usize = 50;

fn search(plan: &Plan, person: &str) -> Result<RetirementSearch, RunError> {
    retirement_ages(
        plan,
        &TaxTables::embedded(),
        History::embedded(),
        person,
        &Progress::default(),
    )
}

fn refusal(text: &str, person: &str) -> Vec<Issue> {
    match search(&plan_from(text), person).unwrap_err() {
        RunError::Refused(issues) => issues,
        RunError::Cancelled => panic!("nothing cancels it"),
    }
}

/// `plan` retiring `me` at `age`.
fn retiring_at(plan: &Plan, age: u8) -> Plan {
    let mut moved = plan.clone();
    apply_retirement(&mut moved, "retire", "me", age);
    moved
}

#[test]
fn every_age_from_now_through_seventy_five_is_tried_youngest_first() {
    let plan = plan_from(EARNER);
    let found = search(&plan, "me").unwrap();
    let ages: Vec<u8> = found.ages.iter().map(|it| it.age).collect();
    let expected: Vec<u8> = (50..=75).collect();
    assert_eq!(ages, expected);
    assert_eq!(ages, ages_to_retire_at(&plan, "me"));
    assert_eq!(LATEST_RETIREMENT_AGE, 75);
    assert_eq!(
        (found.event.as_str(), found.owner.as_str()),
        ("retire", "me")
    );
    assert_eq!(found.current, Some(60));
    assert_eq!(found.others, [] as [String; 0]);
    let tables = TaxTables::embedded();
    for tried in [&found.ages[0], &found.ages[10], &found.ages[25]] {
        let moved = retiring_at(&plan, tried.age);
        assert_eq!(tried.projection, project(&moved, &tables), "{}", tried.age);
    }
}

#[test]
fn the_ages_stop_at_the_horizon() {
    let short = EARNER.replace("horizon_age = 95", "horizon_age = 70");
    assert_eq!(
        ages_to_retire_at(&plan_from(&short), "me"),
        (50..=70).collect::<Vec<u8>>()
    );
    assert_eq!(
        ages_to_retire_at(&plan_from(EARNER), "nobody"),
        [] as [u8; 0]
    );
}

#[test]
fn everything_hung_on_the_event_moves_with_the_age() {
    let found = search(&plan_from(EARNER), "me").unwrap();
    let at_55 = found.ages.iter().find(|it| it.age == 55).unwrap();
    let row = |year| at_55.projection.row(year).unwrap();
    assert!(row(2030).income["pay"] > 0, "the last year paid");
    assert_eq!(row(2031).income.get("pay").copied().unwrap_or(0), 0);
    assert!(row(2030).contributions_employee > 0);
    assert_eq!(row(2031).contributions_employee, 0);
    assert_eq!(row(2030).spending.get("travel").copied().unwrap_or(0), 0);
    assert!(row(2031).spending["travel"] > 0, "travel starts retired");
}

#[test]
fn the_earliest_age_meeting_a_measure_is_the_first_that_does() {
    let found = search(&plan_from(EARNER), "me").unwrap();
    let lasting = found.earliest(Measure::Planned).expect("some age lasts");
    let before = found.ages.iter().take_while(|it| it.age < lasting.age);
    assert!(before.clone().all(|it| !it.is_lasting));
    assert!(lasting.is_lasting);
    let rate = |it: &&retiretui_engine::optimize::RetirementAge| it.success_rate;
    let sure = found.earliest(Measure::Success(0.5)).expect("some age is");
    assert!(sure.success_rate >= 0.5);
    let below = found.ages.iter().take_while(|it| it.age < sure.age);
    assert!(below.map(|it| rate(&it)).all(|share| share < 0.5));
    assert_eq!(found.earliest(Measure::Success(1.01)), None);
}

#[test]
fn a_search_runs_every_age_through_the_markets() {
    let plan = plan_from(EARNER);
    let progress = Progress::default();
    let found = retirement_ages(
        &plan,
        &TaxTables::embedded(),
        History::embedded(),
        "me",
        &progress,
    )
    .unwrap();
    assert_eq!(progress.done(), found.ages.len() * TRIALS);
}

#[test]
fn a_cancelled_search_answers_cancelled() {
    let progress = Progress::default();
    progress.cancel();
    let found = retirement_ages(
        &plan_from(EARNER),
        &TaxTables::embedded(),
        History::embedded(),
        "me",
        &progress,
    );
    assert_eq!(found.unwrap_err(), RunError::Cancelled);
}

#[test]
fn an_event_a_partner_s_salary_ends_on_too_moves_both() {
    let couple = EARNER
        .replace("filing = \"single\"", "filing = \"married-joint\"")
        .replace(
            "[[events]]",
            "[[household.people]]\nid = \"them\"\nbirth = 1978-01-01\n\n[[events]]",
        )
        .replace(
            "[[contributions]]",
            "[[income]]\nid = \"their-pay\"\nkind = \"salary\"\nowner = \"them\"\namount = \
             60000\nend = { event = \"retire\" }\n\n[[contributions]]",
        );
    let found = search(&plan_from(&couple), "them").unwrap();
    assert_eq!(found.owner, "them");
    assert_eq!(found.others, ["me"]);
    assert_eq!(found.ages[0].age, 48);
}

#[test]
fn someone_the_search_cannot_move_is_refused() {
    let none = refusal(EARNER, "nobody");
    assert_issue(&none, "person", "no one in the plan is `nobody`");

    let unpaid = EARNER.replace("kind = \"salary\"", "kind = \"pension\"");
    assert_issue(
        &refusal(&unpaid, "me"),
        "person",
        "me has no salary to retire from",
    );

    let by_age = EARNER.replace(
        "amount = 110000\nend = { event = \"retire\", offset = -1 }",
        "amount = 110000\nend = { age = 60, owner = \"me\" }",
    );
    assert_issue(
        &refusal(&by_age, "me"),
        "person",
        "me's salary ends on no event; end it on one for the search to move",
    );

    let two = EARNER
        .replacen(
            "[[accounts]]",
            "[[events]]\nid = \"slow-down\"\ntrigger = { age = 58, owner = \"me\" }\n\n[[accounts]]",
            1,
        )
        .replace(
            "[[contributions]]",
            "[[income]]\nid = \"side\"\nkind = \"salary\"\nowner = \"me\"\namount = 10000\nend = \
             { event = \"slow-down\" }\n\n[[contributions]]",
        );
    assert_issue(
        &refusal(&two, "me"),
        "person",
        "me's salaries end on different events: retire, slow-down",
    );

    let retired = EARNER.replace(
        "trigger = { age = 60, owner = \"me\" }",
        "trigger = { date = 2020-01-01 }",
    );
    assert_issue(&refusal(&retired, "me"), "person", "me has already retired");

    let late = EARNER
        .replace("birth = 1976-01-01", "birth = 1946-01-01")
        .replace("age = 60, owner", "age = 82, owner")
        .replace("horizon_age = 95", "horizon_age = 100");
    assert_issue(
        &refusal(&late, "me"),
        "person",
        "no age is left to retire at",
    );
}

#[test]
fn a_scenario_states_the_event_alone_and_projects_as_the_age_does() {
    let plan = plan_from(EARNER);
    let found = search(&plan, "me").unwrap();
    let at_57 = found.ages.iter().find(|it| it.age == 57).unwrap();
    let overlay = overlay_of("base.toml", &plan, |plan| {
        apply_retirement(plan, "retire", "me", 57);
    })
    .unwrap();
    let stated = overlay.parse::<toml::Table>().unwrap();
    assert_eq!(
        stated.keys().collect::<Vec<_>>(),
        ["base", "events", "schema"]
    );
    let events = stated["events"].as_array().unwrap();
    let event = events[0].as_table().unwrap();
    assert_eq!(
        event.keys().collect::<Vec<_>>(),
        ["id", "trigger"],
        "{overlay}"
    );
    let trigger = event["trigger"].as_table().unwrap();
    assert_eq!(trigger["age"].as_integer(), Some(57));
    assert_eq!(trigger["owner"].as_str(), Some("me"));
    let scenario = Scenario::from_toml_str(&overlay)
        .unwrap()
        .expect("a scenario");
    let merged = scenario.apply(toml::from_str(EARNER).unwrap()).unwrap();
    let merged_plan = Plan::from_toml_table(merged).unwrap();
    assert_eq!(merged_plan.validate(), []);
    assert_eq!(merged_plan, retiring_at(&plan, 57));
    assert_eq!(
        project(&merged_plan, &TaxTables::embedded()),
        at_57.projection
    );
}

#[test]
fn no_one_named_retires_the_first_person_the_search_can_move() {
    assert_eq!(default_retiree(&plan_from(EARNER)), "me");
    let couple = EARNER
        .replace("filing = \"single\"", "filing = \"married-joint\"")
        .replace(
            "[[household.people]]\nid = \"me\"",
            "[[household.people]]\nid = \"first\"\nbirth = 1970-01-01\n\n[[household.people]]\nid = \"me\"",
        )
        .replace(
            "[[contributions]]",
            "[[income]]\nid = \"first-pay\"\nkind = \"salary\"\nowner = \"first\"\namount = \
             40000\nend = { age = 60, owner = \"first\" }\n\n[[contributions]]",
        );
    assert_eq!(
        default_retiree(&plan_from(&couple)),
        "me",
        "first's salary ends on an age"
    );
    let unpaid = EARNER.replace("kind = \"salary\"", "kind = \"pension\"");
    assert_eq!(
        default_retiree(&plan_from(&unpaid)),
        "me",
        "the first person, refused later"
    );
}
