use crate::support::typed;
use bevy_app::App;
use bevy_input::keyboard::Key;
use retiretui_engine::market::Progress;
use retiretui_engine::optimize::{is_ladder, optimize_conversions, sweep_brackets};
use toml::Value;

use super::*;
use crate::command::Keymap;
use crate::compare::Compared;
use crate::confirm::Confirm;
use crate::edit::tests::{open, tab_to_field};
use crate::support::{
    Headless, ROOMY, SIZE, commit_edit, composed_frame, headless_app, headless_app_at, is_asking,
    press_ctrl, press_key, press_shift, redrawn, said, scratch_full_plan, scratch_scenario,
    scratch_workspace, show, type_text,
};
use crate::tools::hold;
use retiretui_client::files::OVERLAY_SAVE_FIRST as SAVE_FIRST;
use retiretui_engine::params::TaxTables;
use retiretui_engine::plan::Scenario;

fn tool(app: &App) -> toml::Table {
    app.world().resource::<Draft>().answers::<Constraints>()
}

fn constrain(app: &mut App, key: &str, value: Value) {
    let mut held = tool(app);
    held.insert(key.to_owned(), value);
    hold_answers(app, held);
}

fn hold_answers(app: &mut App, answers: toml::Table) {
    app.world_mut()
        .resource_mut::<Draft>()
        .set_answers::<Constraints>(answers);
}

fn settle(app: &mut App) {
    super::super::settle::<Swept>(app);
}

/// Hands the keyboard to the options, from the constraints the page
/// opens on: back past the sidebar and the conversions.
fn to_options(app: &mut App) {
    for _ in 0..3 {
        press_shift(app, Key::Tab);
    }
}

/// Answers the question on show with the answer the keyboard opens on.
fn answer_yes(app: &mut App) {
    assert!(app.world().resource::<Confirm>().is_open(), "nothing asked");
    press_key(app, Key::Enter);
    app.update();
}

fn highlighted_rate(app: &App) -> String {
    let ladders = app.world().resource::<Ladders>();
    rate_label(ladders.highlighted_bracket().unwrap().rate)
}

/// The options pane's rows as drawn, each with whether the cursor marks
/// it: the right-hand column's lines from under its header to its foot.
pub(crate) fn table_rows(frame: &str) -> Vec<(bool, Vec<String>)> {
    const CHROME: [char; 8] = ['│', '▌', '▏', '▲', '▼', '█', '░', '║'];
    frame
        .lines()
        .skip_while(|line| !line.contains(" Unfunded "))
        .skip(1)
        .take_while(|line| !line.contains('╰'))
        .map_while(|line| line.rsplit_once("││").map(|(_, pane)| pane))
        .map(|pane| {
            let is_marked = pane.starts_with(['▌', '▏']);
            let cells = pane.replace(CHROME, " ");
            let cells = cells.split_whitespace().map(str::to_owned).collect();
            (is_marked, cells)
        })
        .collect()
}

fn type_start_year(app: &mut App) {
    open(app, Page::RothConversions);
    tab_to_field(app, 3);
    type_text(app, "2030");
    press_key(app, Key::Enter);
}

#[test]
fn applying_the_form_stores_the_constraints_and_leaves_the_draft_clean() {
    let mut app = headless_app(SIZE);
    show(&mut app, Page::RothConversions);
    let frame = composed_frame(&app);
    for text in [
        "Constraints",
        "Convert from",
        "Fill bracket",
        "MAGI cap",
        "Gains rate",
        "Ladder Options",
        "Ranked here once",
        "Conversions",
    ] {
        assert!(frame.contains(text), "{text}: {frame}");
    }
    type_start_year(&mut app);
    assert_eq!(tool(&app).get("start_year"), Some(&Value::Integer(2030)));
    assert!(!app.world().resource::<Draft>().is_dirty());
    let read_out = redrawn(&mut app);
    assert!(read_out.contains("First year    2030"), "{read_out}");
    press_ctrl(&mut app, typed('z'));
    assert_eq!(
        said(&app).last().map(String::as_str),
        Some("nothing to undo")
    );
    press_key(&mut app, typed('r'));
    assert_eq!(
        tool(&app).get("start_year"),
        Some(&Value::Integer(2030)),
        "kept across a reload"
    );
}

#[test]
fn a_scenario_session_takes_constraints_too() {
    let scenario = scratch_scenario();
    let mut app = headless_app_at(scenario, SIZE);
    type_start_year(&mut app);
    assert_eq!(tool(&app).get("start_year"), Some(&Value::Integer(2030)));
}

#[test]
fn the_one_roth_account_is_the_destination_and_the_help_follows_the_keyboard() {
    let mut app = headless_app_at(scratch_full_plan(), SIZE);
    show(&mut app, Page::RothConversions);
    let frame = composed_frame(&app);
    assert!(
        frame.contains("Convert to"),
        "the constraints to read: {frame}"
    );
    assert_eq!(
        tool(&app).get("to").and_then(Value::as_str),
        Some("roth-ira"),
        "the plan's one Roth account, named on a first look"
    );
    settle(&mut app);
    assert!(
        app.world().resource::<Ladders>().found().is_some(),
        "{:?} {:?} {}",
        said(&app),
        tool(&app),
        redrawn(&mut app)
    );
    assert!(redrawn(&mut app).contains(retiretui_client::searches::ladders::ABOUT));
    to_options(&mut app);
    let frame = redrawn(&mut app);
    assert!(frame.contains("⏎ takes the highlighted ladder"), "{frame}");
    assert_eq!(table_rows(&frame)[0].1[0], "Current", "{frame}");
}

#[test]
fn without_a_destination_applying_searches_nothing() {
    let mut app = headless_app(SIZE);
    open(&mut app, Page::RothConversions);
    press_key(&mut app, Key::Enter);
    app.update();
    assert!(app.world().resource::<Ladders>().running.is_none());
    assert!(app.world().resource::<Ladders>().found().is_none());
}

#[test]
fn a_search_needs_a_destination_and_a_valid_draft() {
    let mut app = headless_app(SIZE);
    show(&mut app, Page::RothConversions);
    assert!(!app.world().resource::<Ladders>().is_running());
    constrain(&mut app, "to", Value::String("k".to_owned()));
    settle(&mut app);
    assert_eq!(
        app.world().resource::<Ladders>().refused.as_deref(),
        Some("Must be a Roth account."),
        "a destination is searched, and the engine answers"
    );
    commit_edit(&mut app, |plan| plan.plan.start_year = 1000);
    app.update();
    assert!(
        !app.world().resource::<Ladders>().is_running(),
        "an invalid draft is not searched"
    );
}

#[test]
fn constraints_that_hold_nothing_leave_the_last_search_standing() {
    let mut app = headless_app_at(scratch_full_plan(), SIZE);
    show(&mut app, Page::RothConversions);
    constrain(&mut app, "to", Value::String("roth-ira".to_owned()));
    settle(&mut app);
    assert!(app.world().resource::<Ladders>().found().is_some());
    let mut held = tool(&app);
    held.remove("to");
    hold_answers(&mut app, held);
    app.update();
    assert!(!app.world().resource::<Ladders>().is_running());
    constrain(&mut app, "to", Value::String("roth-ira".to_owned()));
    app.update();
    let ladders = app.world().resource::<Ladders>();
    assert!(!ladders.is_running(), "the constraints searched last");
    assert!(ladders.found().is_some());
}

/// Each bracket's label, as a search of the draft ranks them.
fn searched_labels(draft: &Draft) -> Vec<String> {
    let (options, rate) = held(draft).unwrap();
    search(
        &draft.plan,
        &TaxTables::embedded(),
        &options,
        rate,
        &Progress::default(),
    )
    .unwrap()
    .brackets
    .iter()
    .map(|bracket| rate_label(bracket.rate))
    .collect()
}

#[test]
fn a_search_arrives_ranked_best_first_and_arrows_step_over_the_plan_s_own_row() {
    let mut app = headless_app_at(scratch_full_plan(), SIZE);
    show(&mut app, Page::RothConversions);
    constrain(&mut app, "to", Value::String("roth-ira".to_owned()));
    hold::<Swept>(&mut app, true);
    app.update();
    app.update();
    let frame = composed_frame(&app);
    assert!(frame.contains("Ladder Options · searching… "), "{frame}");
    hold::<Swept>(&mut app, false);
    settle(&mut app);
    let frame = redrawn(&mut app);
    assert!(frame.contains("s ─"), "the title says how long: {frame}");
    let expected = searched_labels(app.world().resource::<Draft>());
    assert!(expected.len() > 1, "a sweep");
    let rows = table_rows(&frame);
    let labels: Vec<&str> = rows[1..]
        .iter()
        .map(|(_, cells)| cells[0].as_str())
        .collect();
    assert_eq!(labels, expected, "best first: {frame}");

    assert_eq!(highlighted_rate(&app), expected[0]);
    to_options(&mut app);
    press_key(&mut app, Key::ArrowDown);
    assert_eq!(highlighted_rate(&app), expected[1]);
    let rows = table_rows(&redrawn(&mut app));
    assert!(
        rows[2].0 && !rows[1].0 && !rows[0].0,
        "one row is marked: {rows:?}"
    );
    press_key(&mut app, Key::ArrowUp);
    press_key(&mut app, Key::ArrowUp);
    app.update();
    assert_eq!(
        highlighted_rate(&app),
        expected[0],
        "the plan's own row is passed over"
    );
}

#[test]
fn one_bracket_gives_one_row_and_an_engine_refusal_is_shown() {
    let mut app = headless_app_at(scratch_full_plan(), SIZE);
    show(&mut app, Page::RothConversions);
    constrain(&mut app, "to", Value::String("roth-ira".to_owned()));
    constrain(&mut app, "bracket", Value::Integer(22));
    settle(&mut app);
    let sweep = app
        .world()
        .resource::<Ladders>()
        .found()
        .map(|swept| &swept.sweep)
        .unwrap();
    assert_eq!(sweep.brackets.len(), 1);

    constrain(&mut app, "bracket", Value::Integer(99));
    settle(&mut app);
    let ladders = app.world().resource::<Ladders>();
    assert!(ladders.found().is_none());
    assert_eq!(ladders.said(), "The tax tables have no 99% bracket.");
    assert!(redrawn(&mut app).contains("The tax tables have no 99% bracket."));
}

#[test]
fn an_edit_during_a_search_drops_the_result() {
    let mut app = headless_app_at(scratch_full_plan(), SIZE);
    constrain(&mut app, "to", Value::String("roth-ira".to_owned()));
    let draft = app.world().resource::<Draft>();
    let (options, _) = held(draft).unwrap();
    let plan = draft.plan.clone();
    let key = (plan.clone(), draft.answers::<Constraints>());
    app.world_mut()
        .resource_mut::<Ladders>()
        .start(key, plan, move |plan, progress| {
            let sweep = sweep_brackets(plan, &TaxTables::embedded(), &options, progress)?;
            Ok(Swept { sweep, options })
        });
    commit_edit(&mut app, |plan| plan.plan.name = Some("changed".to_owned()));
    settle(&mut app);
    let ladders = app.world().resource::<Ladders>();
    assert!(ladders.found().is_none() && ladders.refused.is_none());
}

/// A workspace holding the full fixture as plan.toml, opened at `size`.
fn workspace_app(size: plurimus::core::TerminalSize) -> (std::path::PathBuf, Headless) {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../retiretui_engine/tests/fixtures/full.toml");
    let dir = scratch_workspace(&std::fs::read_to_string(fixture).unwrap());
    let app = headless_app_at(dir.join("plan.toml"), size);
    (dir, app)
}

fn run_write(app: &mut App) -> Outcome {
    app.world_mut().run_system_cached(write_picker).unwrap()
}

#[test]
fn the_highlighted_option_lists_its_ladder_as_the_engine_searched_it() {
    let (_, mut app) = workspace_app(ROOMY);
    show(&mut app, Page::RothConversions);
    constrain(&mut app, "to", Value::String("roth-ira".to_owned()));
    settle(&mut app);
    let frame = redrawn(&mut app);
    assert!(frame.contains("Taxable"), "{frame}");
    let (rate, steps) = {
        let bracket = app
            .world()
            .resource::<Ladders>()
            .highlighted_bracket()
            .unwrap();
        (bracket.rate, bracket.steps.clone())
    };
    let plan = app.world().resource::<Draft>().plan.clone();
    let (options, _) = held(app.world().resource::<Draft>()).unwrap();
    let expected = optimize_conversions(&plan, &TaxTables::embedded(), &options, rate).unwrap();
    assert_eq!(steps, expected.ladder.steps, "what the CLI would search");
    assert!(!steps.is_empty(), "the best ladder converts");
    for step in &expected.ladder.steps {
        assert!(
            frame.contains(&format!(" {} ", step.year)),
            "{}: {frame}",
            step.year
        );
    }
    to_options(&mut app);
    press_key(&mut app, Key::ArrowDown);
    let next = app
        .world()
        .resource::<Ladders>()
        .highlighted_bracket()
        .unwrap()
        .steps
        .clone();
    let frame = redrawn(&mut app);
    let listed = |year: i16| frame.contains(&format!(" {year} "));
    assert!(next.iter().all(|step| listed(step.year)), "{frame}");
}

#[test]
fn w_and_t_are_hinted_once_there_is_a_ladder_and_refuse_in_words_before_and_after() {
    let (_, mut app) = workspace_app(SIZE);
    hold::<Swept>(&mut app, true);
    show(&mut app, Page::RothConversions);
    let frame = redrawn(&mut app);
    assert!(
        !frame.contains("w write") && !frame.contains("t take"),
        "nothing found yet: {frame}"
    );
    press_key(&mut app, typed('w'));
    app.update();
    assert_eq!(
        said(&app).last().map(String::as_str),
        Some(NOTHING_SEARCHED_YET)
    );
    hold::<Swept>(&mut app, false);
    settle(&mut app);
    let frame = redrawn(&mut app);
    assert!(
        frame.contains("w write") && frame.contains("t take"),
        "{frame}"
    );
    commit_edit(&mut app, |plan| plan.plan.start_year = 1000);
    let refused = || Outcome::Refused(crate::tools::SEARCHED_ANOTHER_PLAN.to_owned());
    assert_eq!(
        run_adopt(&mut app),
        refused(),
        "left on show over an invalid draft"
    );
    assert_eq!(run_write(&mut app), refused());
}

fn run_adopt(app: &mut App) -> Outcome {
    app.world_mut().run_system_cached(adopt).unwrap()
}

fn conversions(app: &App) -> usize {
    app.world().resource::<Draft>().plan.conversions.len()
}

fn highlighted_steps(app: &App) -> usize {
    let optimize = app.world().resource::<Ladders>();
    optimize.highlighted_bracket().unwrap().steps.len()
}

#[test]
fn t_and_enter_ask_then_take_the_ladder_in_place_of_the_last_one() {
    let mut app = headless_app_at(scratch_full_plan(), SIZE);
    hold::<Swept>(&mut app, true);
    show(&mut app, Page::RothConversions);
    assert!(!composed_frame(&app).contains("t take"), "nothing to take");
    press_key(&mut app, typed('t'));
    app.update();
    assert_eq!(
        said(&app).last().map(String::as_str),
        Some(NOTHING_SEARCHED_YET)
    );
    hold::<Swept>(&mut app, false);
    settle(&mut app);
    let own = conversions(&app);
    let best = highlighted_steps(&app);
    assert!(best > 0, "the best bracket has a ladder");
    assert_eq!(run_adopt(&mut app), Outcome::Done);
    let frame = redrawn(&mut app);
    assert!(frame.contains("Take the "), "{frame}");
    assert!(!frame.contains("in place of the"), "no ladder yet: {frame}");
    answer_yes(&mut app);
    assert_eq!(conversions(&app), own + best);
    let draft = app.world().resource::<Draft>();
    assert!(draft.is_dirty());
    assert!(draft.plan.conversions[own..].iter().all(is_ladder));
    assert_eq!(
        said(&app).last().map(String::as_str),
        Some(format!("took {best} conversions into the plan").as_str())
    );
    settle(&mut app);
    assert_eq!(
        highlighted_steps(&app),
        best,
        "searched in place of the ladder taken, not on top of it"
    );
    to_options(&mut app);
    press_key(&mut app, Key::ArrowDown);
    let next = highlighted_steps(&app);
    press_key(&mut app, Key::Enter);
    let frame = redrawn(&mut app);
    assert!(frame.contains("in place of the"), "{frame}");
    answer_yes(&mut app);
    assert_eq!(conversions(&app), own + next, "replaced, not stacked");
    press_ctrl(&mut app, typed('z'));
    assert_eq!(conversions(&app), own + best);
    press_ctrl(&mut app, typed('z'));
    assert_eq!(conversions(&app), own);
}

#[test]
fn write_overlay_refuses_until_searched_on_a_saved_draft() {
    let (dir, mut app) = workspace_app(SIZE);
    show(&mut app, Page::RothConversions);
    assert_eq!(
        run_write(&mut app),
        Outcome::Refused(NOTHING_SEARCHED_YET.to_owned())
    );
    constrain(&mut app, "to", Value::String("roth-ira".to_owned()));
    settle(&mut app);
    commit_edit(&mut app, |plan| plan.plan.name = Some("renamed".to_owned()));
    settle(&mut app);
    assert_eq!(run_write(&mut app), Outcome::Refused(SAVE_FIRST.to_owned()));
    press_ctrl(&mut app, typed('s'));
    assert_eq!(run_write(&mut app), Outcome::Done);
    assert!(redrawn(&mut app).contains("Write overlay"));
    type_text(&mut app, "ladder");
    press_key(&mut app, Key::Enter);
    app.update();
    let written = dir.join("ladder.toml");
    let text = std::fs::read_to_string(&written).unwrap();
    assert!(text.contains("base = \"plan.toml\""), "{text}");
    let scenario = Scenario::from_toml_str(&text).unwrap();
    assert!(scenario.is_some(), "a scenario: {text}");
    assert!(text.contains("[[conversions]]"), "{text}");
    assert!(text.contains("\ndate = "), "a native date: {text}");
    assert!(app.world().resource::<Compared>().has(&written));
    assert_eq!(
        said(&app).last().map(String::as_str),
        Some("wrote ladder.toml, compared")
    );

    assert_eq!(run_write(&mut app), Outcome::Done);
    app.update();
    type_text(&mut app, "ladder");
    press_key(&mut app, Key::Enter);
    assert!(is_asking(&app));
    assert!(composed_frame(&app).contains("Overwrite ladder.toml?"));
    press_key(&mut app, Key::Escape);
    assert!(!is_asking(&app));
}

#[test]
fn the_help_names_the_keys_the_user_gave_taking_and_writing() {
    let under = |keys: &str| Keymap::with(&toml::from_str(keys).unwrap()).0;
    assert_eq!(
        guide::on_conversions(&Keymap::defaults()),
        "t takes this ladder into the plan, after asking; w writes it as a scenario."
    );
    assert_eq!(
        guide::on_conversions(&under("take-ladder = \"T\"\nwrite-ladder = []")),
        "T takes this ladder into the plan, after asking."
    );
    let untaken = guide::on_conversions(&under("take-ladder = []"));
    assert_eq!(untaken, retiretui_client::searches::ladders::ABOUT);
}
