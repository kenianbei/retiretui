//! The Retirement Date tool: each age one person could retire at, with
//! everything the plan hangs on their retirement moved with it, in the
//! plan's own market and in random ones, beside who retires and the target
//! share.

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use bevy_app::{App, Update};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{
    Commands, Entity, In, IntoScheduleConfigs, Local, Query, Res, ResMut, With, World,
};
use bevy_input_focus::InputFocus;
use retiretui_client::searches::retirement::{
    self, ABOUT, Answers, FIELDS, answers_in, search, taken, total,
};
use retiretui_engine::optimize::{RetirementAge, apply_retirement};
use retiretui_engine::plan::{Plan, overlay_of};

use super::markets::MarketHistory;
use super::options::{Laid, OptionsTable, spawn_table};
use super::{Found, Help, NOTHING_SEARCHED_YET, ResultPane, Tool, ToolPage, write, writes_it};
use crate::command::{Keymap, Outcome, TAKE_RETIREMENT, WRITE_RETIREMENT};
use crate::confirm::{Answer, Confirm};
use crate::documents::{Browsing, Pickers};
use crate::edit::{self, Draft, DraftEditor, Ops};
use crate::hints::Hints;
use crate::journal;
use crate::nav::{self, FocusStop, Page, ShownSurface};
use crate::pane::{Framed, Pane};
use crate::present::MoneyForm;
use crate::session::Session;
use crate::theme::Repainted;

/// What a search found: every age tried, beside the plan as it stands.
pub use retiretui_client::searches::retirement::Found as Ages;

pub type Retirement = Tool<Ages>;

const OPTIONS_TITLE: &str = "Ages";
/// The form's width, borders included.
const FORM_COLS: f32 = 40.0;
const ON_OPTIONS: &str = "⏎ takes retiring at the highlighted age into the plan, after asking";

pub fn plugin(app: &mut App) {
    super::install::<Ages>(app, &PAGE);
    super::options::plugin::<Ages>(app);
    app.add_systems(
        Update,
        (
            search_by_itself.before(super::poll_search::<Ages>),
            say_help.before(Repainted),
            title_ages
                .after(super::poll_search::<Ages>)
                .before(Repainted),
        )
            .run_if(nav::shows(Page::RetirementDate)),
    );
}

const OPS: Ops = Ops::tool::<Answers>(Some(Page::RetirementDate), "Search", FIELDS);
const _: () = assert!(
    edit::help_fits(OPS.form.fields),
    "a field's help is missing or too long"
);
const PAGE: ToolPage = ToolPage {
    surface: Page::RetirementDate,
    panes: spawn_panes,
};

/// The ages, beside who retires and the target.
fn spawn_panes(commands: &mut Commands, row: Entity) {
    let framed = Pane::new(OPTIONS_TITLE).sharing(1.0).spawn(commands, row);
    let hints = Hints(&[("↑↓", "age"), ("⏎", "take")]);
    let table = spawn_table::<Ages>(commands, framed, TAKE_RETIREMENT, hints);
    commands.entity(table).insert(FocusStop);
    let form = Pane::new(OPS.title).wide(FORM_COLS).spawn(commands, row);
    edit::spawn_details(commands, form, OPS);
}

impl Found for Ages {
    type Key = (Plan, toml::Table);
    const NOTHING_SEARCHED: &'static str = retirement::NOTHING_SEARCHED;
    const IS_COUNTED: bool = true;

    fn leading(&self) -> usize {
        Ages::leading(self)
    }

    fn laid(&self, _plan: &Plan, is_nominal: bool) -> Laid {
        let deflated = !is_nominal;
        let header = retirement::option_columns();
        let row = |first: String, cells: Vec<String>| std::iter::once(first).chain(cells).collect();
        let current = self.plan_cells(deflated, MoneyForm::Compact);
        let options = self.search.ages.iter().map(|tried| {
            let cells = self.cells(tried, deflated, MoneyForm::Compact);
            row(self.age_label(tried), cells)
        });
        Laid {
            header: header.into_iter().map(str::to_owned).collect(),
            current: row(self.current_label(), current),
            options: options.collect(),
        }
    }
}

impl Tool<Ages> {
    /// The age chosen of what was found: the highlighted one, or where a
    /// highlight starts.
    fn chosen(&self) -> Option<(&Ages, &RetirementAge)> {
        let found = self.found()?;
        Some((found, found.search.ages.get(self.chosen_at()?)?))
    }
}

/// Searches whenever the page shows a valid draft whose plan or answers
/// differ from the last searched, stopping a search under way; a new
/// target share alone reads the ages already found again, since only the
/// earliest at it moves.
fn search_by_itself(
    (draft, session, history): (Res<Draft>, Res<Session>, Res<MarketHistory>),
    shown: ShownSurface,
    mut tool: ResMut<Retirement>,
) {
    if !(draft.is_changed() || shown.is_changed() || tool.is_changed()) {
        return;
    }
    if !super::is_due(&draft, tool.searched.as_ref(), is_drafted(&draft)) {
        return;
    }
    let answers = draft.answers::<Answers>();
    let (person, target) = answers_in(&draft.plan, answers.clone());
    let key = (draft.plan.clone(), answers);
    let is_same_plan = |(plan, _): &(Plan, toml::Table)| *plan == draft.plan;
    let is_same_search = tool.refuse_if_stale(is_same_plan).is_none();
    let held = tool
        .found()
        .filter(|found| is_same_search && found.search.owner == person);
    if let Some(found) = held {
        let retargeted = Ages {
            target,
            ..found.clone()
        };
        tool.take(key, retargeted);
        return;
    }
    let (tables, history) = (session.tables.clone(), history.0.clone());
    let total = total(&draft.plan, &person);
    tool.restart(key, draft.plan.clone(), total, move |plan, progress| {
        search(plan, &tables, &history, (&person, target), progress)
    });
}

/// Whether a search's key is what the draft would search now: its plan
/// and answers.
fn is_drafted(draft: &Draft) -> impl Fn(&(Plan, toml::Table)) -> bool + '_ {
    let answers = draft.answers::<Answers>();
    move |(plan, held)| *plan == draft.plan && *held == answers
}

/// Keeps the ages' title saying the earliest ages.
fn title_ages(tool: Res<Retirement>, mut panes: Query<&mut Framed, With<ResultPane<Ages>>>) {
    if !tool.is_changed() {
        return;
    }
    let title = tool.found().map_or_else(
        || OPTIONS_TITLE.to_owned(),
        |found| format!("{OPTIONS_TITLE} · {}", found.headline()),
    );
    for mut pane in &mut panes {
        Framed::retitle(&mut pane, &title);
    }
}

/// What the help line says with the keyboard on the ages: who retires
/// with the person searched, then what ⏎ does.
fn on_options(tool: &Retirement, plan: &Plan, keymap: &Keymap) -> String {
    let take = format!("{ON_OPTIONS}{}", writes_it(keymap, WRITE_RETIREMENT));
    match tool.found().and_then(|found| found.note(plan)) {
        Some(note) => format!("{note} {take}"),
        None => take,
    }
}

fn say_help(
    (tool, draft, focus): (Res<Retirement>, Res<Draft>, Res<InputFocus>),
    (shown, keymap): (ShownSurface, Res<Keymap>),
    options: Query<(), With<OptionsTable<Ages>>>,
    mut said_of: Local<usize>,
    mut help: Help,
) {
    let is_moved = tool.is_changed() || draft.is_changed() || focus.is_changed();
    if !(is_moved || shown.is_changed() || *said_of != tool.highlighted) {
        return;
    }
    *said_of = tool.highlighted;
    let text = match focus.get() {
        Some(holder) if options.contains(holder) => on_options(&tool, &draft.plan, &keymap),
        _ => ABOUT.to_owned(),
    };
    help.show(Page::RetirementDate, &text);
}

/// The `take-retirement` command: asks before moving the retirement event
/// to the chosen age. The answer carries the age asked about, so a
/// highlight that moves under the question changes nothing.
pub fn adopt(tool: Res<Retirement>, draft: Res<Draft>, mut confirm: ResMut<Confirm>) -> Outcome {
    let refusal = draft.refuse_if_read_only();
    if let Some(refusal) = refusal.or_else(|| tool.refuse_if_stale(is_drafted(&draft))) {
        return Outcome::Refused(refusal);
    }
    let Some((found, tried)) = tool.chosen() else {
        return Outcome::Refused(NOTHING_SEARCHED_YET.to_owned());
    };
    let name = draft.plan.person_name(&found.search.owner);
    let asked = (tried.age, taken(name, tried.age));
    let answers = vec![
        Answer::closing("Cancel"),
        Answer::running("Take", move |commands| {
            commands.run_system_cached_with(take, asked);
        })
        .primary(),
    ];
    confirm.ask_among(found.take_question(tried, &draft.plan), answers);
    Outcome::Done
}

fn take(In((age, said)): In<(u8, String)>, tool: Res<Retirement>, mut editor: DraftEditor) {
    if let Some(refusal) = tool.refuse_if_stale(is_drafted(&editor.draft)) {
        journal::warn(refusal);
        return;
    }
    let Some(found) = tool.found() else {
        return;
    };
    let search = &found.search;
    apply_retirement(&mut editor.draft.plan, &search.event, &search.owner, age);
    editor.commit();
    journal::say(said);
}

/// The `write-retirement` command: asks where to write retiring at the
/// highlighted age.
pub fn write_picker(
    pickers: Res<Pickers>,
    tool: Res<Retirement>,
    draft: Res<Draft>,
    mut browsing: ResMut<Browsing>,
) -> Outcome {
    if let Some(refusal) = tool.refuse_if_stale(is_drafted(&draft)) {
        return Outcome::Refused(refusal);
    }
    write::open_picker(pickers.retirement, &draft, &mut browsing)
}

/// Writes retiring at the highlighted age at `path` as a scenario over the
/// document, and compares the file written.
pub fn write_overlay(In(path): In<PathBuf>, world: &mut World) {
    let text = write::base_of(world, &path).and_then(|base| {
        let tool = world.resource::<Retirement>();
        let draft = world.resource::<Draft>();
        if let Some(refusal) = tool.refuse_if_stale(is_drafted(draft)) {
            return Err(refusal);
        }
        let (found, tried) = tool
            .chosen()
            .ok_or_else(|| NOTHING_SEARCHED_YET.to_owned())?;
        let search = &found.search;
        overlay_of(&base, &draft.plan, |plan| {
            apply_retirement(plan, &search.event, &search.owner, tried.age);
        })
        .map_err(|error| format!("not written: {error}"))
    });
    write::write(world, path, text);
}
