use std::path::PathBuf;

use crate::support::typed;
use bevy_app::App;

use super::*;
use crate::command::Outcome;
use crate::compare::Compared;
use crate::support::{
    Headless, SIZE, answer_back, commit_edit, composed_frame, headless_app_at, is_asking,
    press_ctrl, redrawn, said, scratch_workspace, show, type_text,
};

/// One earner whose salary, deferral and retirement travel hang on one
/// event, run through fifty markets.
const EARNER: &str =
    include_str!("../../../../retiretui_engine/tests/fixtures/retirement-plan.toml");

/// A workspace holding `plan` as plan.toml, opened on the Retirement Date
/// page with its search answered.
fn workspace_app(plan: &str) -> (PathBuf, Headless) {
    let dir = scratch_workspace(plan);
    let mut app = headless_app_at(dir.join("plan.toml"), SIZE);
    show(&mut app, Page::RetirementDate);
    settle(&mut app);
    (dir, app)
}

fn settle(app: &mut App) {
    super::super::settle::<Ages>(app);
}

fn ages(app: &App) -> &Ages {
    app.world().resource::<Retirement>().found().unwrap()
}

/// The age the retirement event is set to in the draft.
fn retiring_at(app: &App) -> Option<u8> {
    let plan = &app.world().resource::<Draft>().plan;
    let event = plan.events.iter().find(|it| it.id == "retire")?;
    event.trigger.age
}

/// The Ages table's rows under its header, each with whether the bar marks
/// it and what it leads with: the plan's own row first.
fn table_rows(frame: &str) -> Vec<(bool, String)> {
    frame
        .lines()
        .skip_while(|line| !line.contains(" Unfunded "))
        .skip(1)
        .take_while(|line| !line.contains('╰'))
        .filter_map(|line| {
            let (_, pane) = line.split_once("││")?;
            let first = pane.trim_matches(['▌', '▏', ' ', '│']);
            let first = first.split("  ").next().unwrap_or_default();
            Some((pane.starts_with(['▌', '▏']), first.to_owned()))
        })
        .collect()
}

#[test]
fn the_page_lists_every_age_and_starts_on_the_earliest_at_the_target() {
    let (_, app) = workspace_app(EARNER);
    let frame = composed_frame(&app);
    let found = ages(&app);
    let title = format!("╭ Ages · {} ", found.headline());
    assert!(frame.contains(&title), "{frame}");
    let rows = table_rows(&frame);
    assert_eq!(rows[0].1, "50", "scrolled to the cursor: {frame}");
    let leading = found.search.ages[found.leading()].age.to_string();
    let barred: Vec<&str> = (rows.iter())
        .filter(|(is_barred, _)| *is_barred)
        .map(|(_, first)| first.as_str())
        .collect();
    assert_eq!(barred, [leading.as_str()], "{frame}");
    assert!(
        frame.contains("Who retires     First with a salary"),
        "{frame}"
    );
    assert!(
        frame.contains("Target success  90%, the default"),
        "{frame}"
    );
    assert!(
        frame.contains("w write") && frame.contains("t take"),
        "{frame}"
    );
    assert!(frame.contains(ON_OPTIONS), "{frame}");
    assert!(said(&app).is_empty(), "{:?}", said(&app));
    assert!(!app.world().resource::<Draft>().is_dirty());
}

#[test]
fn t_asks_then_takes_the_chosen_age_as_one_step() {
    let (_, mut app) = workspace_app(EARNER);
    let found = ages(&app);
    let chosen = found.search.ages[found.leading()].age;
    let adopt = app.world_mut().run_system_cached(adopt).unwrap();
    assert_eq!(adopt, Outcome::Done);
    app.update();
    let frame = composed_frame(&app);
    assert!(
        frame.contains(&format!("Retire me at {chosen}?")),
        "the question names the age: {frame}"
    );
    assert!(is_asking(&app), "nothing asked");
    answer_back(&mut app, 0);
    app.update();
    assert_eq!(retiring_at(&app), Some(chosen));
    assert!(app.world().resource::<Draft>().is_dirty());
    assert_eq!(
        said(&app).last().cloned(),
        Some(format!("me now retires at {chosen}"))
    );
    press_ctrl(&mut app, typed('z'));
    assert_eq!(
        retiring_at(&app),
        Some(60),
        "one step back is the plan's own"
    );
}

#[test]
fn w_writes_the_highlighted_age_and_compares_it() {
    let (dir, mut app) = workspace_app(EARNER);
    let found = ages(&app);
    let chosen = found.search.ages[found.leading()].age;
    let plan = &app.world().resource::<Draft>().plan;
    let expected = overlay_of("plan.toml", plan, |plan| {
        apply_retirement(plan, "retire", "me", chosen);
    })
    .unwrap();
    let write = app.world_mut().run_system_cached(write_picker).unwrap();
    assert_eq!(write, Outcome::Done);
    assert!(redrawn(&mut app).contains("Write overlay"));
    type_text(&mut app, "retire-later");
    crate::support::press_key(&mut app, bevy_input::keyboard::Key::Enter);
    app.update();
    let written = dir.join("retire-later.toml");
    assert_eq!(std::fs::read_to_string(&written).unwrap(), expected);
    assert!(expected.contains("id = \"retire\""), "{expected}");
    assert!(app.world().resource::<Compared>().has(&written));
    assert_eq!(
        said(&app).last().map(String::as_str),
        Some("wrote retire-later.toml, compared")
    );
}

#[test]
fn an_age_searched_before_an_edit_is_not_taken_or_written() {
    let (_, mut app) = workspace_app(EARNER);
    crate::tools::hold::<Ages>(&mut app, true);
    commit_edit(&mut app, |plan| plan.plan.name = Some("changed".to_owned()));
    app.update();
    let refused = Outcome::Refused(crate::tools::SEARCHED_ANOTHER_PLAN.to_owned());
    assert_eq!(app.world_mut().run_system_cached(adopt).unwrap(), refused);
    assert_eq!(
        app.world_mut().run_system_cached(write_picker).unwrap(),
        refused
    );
    crate::tools::hold::<Ages>(&mut app, false);
    settle(&mut app);
    assert_eq!(
        app.world_mut().run_system_cached(adopt).unwrap(),
        Outcome::Done
    );
}

#[test]
fn the_pane_says_why_a_salary_on_no_event_cannot_be_moved() {
    let by_age = EARNER.replace(
        "amount = 110000\nend = { event = \"retire\", offset = -1 }",
        "amount = 110000\nend = { age = 60, owner = \"me\" }",
    );
    let (_, app) = workspace_app(&by_age);
    let frame = composed_frame(&app);
    assert!(
        frame.contains("Me's salary ends on no event; end it on one for the search to"),
        "{frame}"
    );
}

#[test]
fn a_new_target_alone_reads_the_ages_again_without_searching() {
    let (_, mut app) = workspace_app(EARNER);
    let before = ages(&app).search.clone();
    let mut answers = toml::Table::new();
    answers.insert("success".into(), toml::Value::Float(0.5));
    app.world_mut()
        .resource_mut::<Draft>()
        .set_answers::<Answers>(answers);
    app.update();
    let tool = app.world().resource::<Retirement>();
    assert!(!tool.is_running(), "nothing is searched again");
    let found = tool.found().unwrap();
    assert_eq!(found.search, before);
    assert!((found.target - 0.5).abs() < f64::EPSILON);
    let frame = redrawn(&mut app);
    assert!(frame.contains("in 50% of markets"), "{frame}");
}

#[test]
fn a_new_target_over_ages_of_an_older_plan_waits_for_the_search_under_way() {
    let (_, mut app) = workspace_app(EARNER);
    crate::tools::hold::<Ages>(&mut app, true);
    commit_edit(&mut app, |plan| plan.plan.name = Some("changed".to_owned()));
    app.update();
    let mut answers = toml::Table::new();
    answers.insert("success".into(), toml::Value::Float(0.5));
    app.world_mut()
        .resource_mut::<Draft>()
        .set_answers::<Answers>(answers);
    app.update();
    assert!(app.world().resource::<Retirement>().is_running());
    let refused = Outcome::Refused(crate::tools::SEARCHED_ANOTHER_PLAN.to_owned());
    assert_eq!(app.world_mut().run_system_cached(adopt).unwrap(), refused);
    crate::tools::hold::<Ages>(&mut app, false);
    settle(&mut app);
    assert!((ages(&app).target - 0.5).abs() < f64::EPSILON);
}
