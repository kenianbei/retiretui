//! The SSA Benefits page's People table: each person's earnings record,
//! their Social Security income and what it comes to claimed at 62, full
//! retirement age and 70. It holds the keyboard for the page, and its
//! cursor is the person the page's commands act on.

use std::collections::BTreeSet;
use std::sync::Arc;

use bevy_app::{App, Last, Update};
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::prelude::{
    Changed, Commands, Component, Entity, IntoScheduleConfigs, Local, Query, Res, ResMut, Resource,
    With,
};
use plurimus::widgets::ActiveDescendant;
use retiretui_client::searches::claims::{PEOPLE_COLUMNS, person_row};
use retiretui_engine::optimize::benefit_estimates;
use retiretui_engine::plan::{Dollars, Person, Plan};

use super::super::{EnterRuns, Keyed, handle_enter, redraw_while};
use super::guide;
use crate::edit::Draft;
use crate::grid::{self, Grid};
use crate::hints::Hints;
use crate::layout;
use crate::nav::{self, FocusStop, Page, ShownSurface};
use crate::pane::Pane;
use crate::session::Session;
use crate::tabulate;
use crate::theme::Repainted;

pub fn plugin(app: &mut App) {
    app.init_resource::<PersonCursor>()
        .init_resource::<Estimates>()
        .init_resource::<HeldClaims>()
        .add_systems(
            Update,
            (
                estimate.run_if(nav::shows(Page::SsaBenefits)),
                refresh_people.run_if(nav::shows(Page::SsaBenefits)),
                follow_cursor,
            )
                .chain()
                .before(Repainted),
        )
        .add_systems(
            Last,
            redraw_while(Estimates::is_running).run_if(nav::shows(Page::SsaBenefits)),
        );
}

const TITLE: &str = "People";
/// The cells between columns, past the one the table leaves: none, so a
/// narrow pane still holds every estimate.
const GAP: u16 = 0;

/// The person the page's commands act on, by place in the household.
#[derive(Resource, Default, PartialEq, Eq, Debug)]
pub struct PersonCursor(usize);

impl PersonCursor {
    /// The cursor's place, held inside a household that may have shrunk
    /// under it.
    pub(super) fn index(&self, plan: &Plan) -> Option<usize> {
        let people = plan.household.people.len();
        (people > 0).then(|| self.0.min(people - 1))
    }

    pub(super) fn person<'a>(&self, plan: &'a Plan) -> Option<&'a Person> {
        plan.household.people.get(self.index(plan)?)
    }
}

/// The people whose claims the search leaves as the plan states them.
#[derive(Resource, Default, Debug)]
pub struct HeldClaims(pub BTreeSet<String>);

/// A person's estimates at 62, full retirement age and 70.
type Estimate = [Option<Dollars>; 3];

/// Each person's estimates, by place in the household, from the last
/// valid draft the page was shown over, and the next beside the frames.
#[derive(Resource, Default)]
struct Estimates {
    shown: Vec<Estimate>,
    running: Option<Keyed<(), Vec<Estimate>>>,
}

impl Estimates {
    fn is_running(&self) -> bool {
        self.running.is_some()
    }
}

#[cfg(test)]
pub(crate) fn is_estimating(app: &bevy_app::App) -> bool {
    app.world().resource::<Estimates>().is_running()
}

/// The table, which holds the keyboard for the page.
#[derive(Component)]
pub(super) struct PeopleTable;

/// A person's row, by place in the household.
#[derive(Component)]
struct PersonRow(usize);

/// The pane, sharing the row with the claim options.
pub fn spawn_pane(commands: &mut Commands, row: Entity) {
    let pane = Pane::new(TITLE).sharing(1.0).spawn(commands, row);
    let table = grid::spawn(commands, pane);
    commands
        .entity(table)
        .insert((
            PeopleTable,
            FocusStop,
            EnterRuns(guide::PERSON_ACTIONS),
            Hints(&[("↑↓", "person"), ("⏎", "actions")]),
            layout::Rests,
        ))
        .observe(handle_enter);
}

/// Takes the estimates once they have answered, and re-estimates beside
/// the frames once the draft has moved to a plan not yet
/// estimated and the page is on show: three projections a person are too
/// many for every applied item elsewhere. A draft with issues keeps the
/// last estimates.
fn estimate(
    draft: Res<Draft>,
    session: Res<Session>,
    shown: ShownSurface,
    mut last_plan: Local<Option<Arc<Plan>>>,
    mut estimates: ResMut<Estimates>,
) {
    if estimates.running.as_ref().is_some_and(Keyed::is_finished)
        && let Some(running) = estimates.running.take()
        && let ((), Some(found), _) = running.join()
    {
        estimates.shown = found;
    }
    let is_moved = draft.is_changed() || shown.is_changed();
    if !is_moved || !draft.issues().is_empty() {
        return;
    }
    if last_plan.as_deref() == Some(&draft.plan) {
        return;
    }
    let plan = Arc::new(draft.plan.clone());
    *last_plan = Some(Arc::clone(&plan));
    let tables = session.tables.clone();
    estimates.bypass_change_detection().running = Some(Keyed::spawn((), move |progress| {
        let people = &plan.household.people;
        people
            .iter()
            .take_while(|_| !progress.is_cancelled())
            .map(|person| benefit_estimates(&plan, &tables, &person.id))
            .collect()
    }));
}

/// Respawns a row per person, the cursor kept on the person it was on,
/// while the page is on show; turned to, it catches up with what changed
/// while it was not.
fn refresh_people(
    state: (Res<Draft>, Res<Estimates>, Res<HeldClaims>),
    cursor: Res<PersonCursor>,
    tables: Query<&Grid, With<PeopleTable>>,
    mut commands: Commands,
) {
    let (draft, estimates, held) = state;
    if !draft.is_changed() && !estimates.is_changed() && !held.is_changed() {
        return;
    }
    let header: Vec<String> = PEOPLE_COLUMNS.map(str::to_owned).to_vec();
    let rows = people_rows(&draft.plan, &estimates, &held);
    let at = cursor.index(&draft.plan);
    for grid in &tables {
        let spawned = tabulate::fill(&mut commands, grid, (&header, &rows), (GAP, u16::MAX));
        for (index, &row) in spawned.iter().enumerate() {
            commands.entity(row).insert(PersonRow(index));
        }
        let on = at.and_then(|at| spawned.get(at)).copied();
        commands.entity(grid.root).insert(ActiveDescendant(on));
    }
}

fn people_rows(plan: &Plan, estimates: &Estimates, held: &HeldClaims) -> Vec<Vec<String>> {
    let people = plan.household.people.iter().enumerate();
    people
        .map(|(at, person)| {
            let figures = estimates.shown.get(at).copied().unwrap_or_default();
            person_row(plan, person, held.0.contains(&person.id), figures)
        })
        .collect()
}

/// The person the table's cursor rests on is the one the commands act on.
fn follow_cursor(
    tables: Query<&ActiveDescendant, (With<PeopleTable>, Changed<ActiveDescendant>)>,
    rows: Query<&PersonRow>,
    mut cursor: ResMut<PersonCursor>,
) {
    for on in &tables {
        if let Some(&PersonRow(index)) = on.0.and_then(|row| rows.get(row).ok()) {
            cursor.set_if_neq(PersonCursor(index));
        }
    }
}
