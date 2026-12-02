//! The SSA Benefits tool: every computed Social Security benefit tried at
//! each whole age it can still be claimed at, jointly for the household,
//! ranked by what the household ends with.

mod commands;
mod guide;
#[cfg(test)]
mod guide_tests;
mod options;
mod people;
#[cfg(test)]
mod people_tests;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::PathBuf;

use bevy_app::{App, Update};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{In, IntoScheduleConfigs, Res, ResMut, World};
use retiretui_engine::optimize::{
    Claim, ClaimCandidate, ClaimSearch, apply_claims, optimize_claims,
};
use retiretui_engine::plan::{Income, Plan, overlay_of};

use super::options::{CURRENT_PLAN, Laid};
use super::{Found, NOTHING_SEARCHED_YET, Tool, ToolPage, write};
use crate::command::Outcome;
use crate::confirm::{Answer, Confirm};
use crate::documents::{Browsing, Pickers};
use crate::edit::{Draft, DraftEditor};
use crate::journal;
use crate::nav::{self, Page, ShownSurface};
use crate::overview::Better;
use crate::present::MoneyForm;
use crate::session::Session;
pub(crate) use people::HeldClaims;
#[cfg(test)]
pub(crate) use people::is_estimating;
use retiretui_client::searches::{claims, option_cells};

pub type Claims = Tool<ClaimSearch>;

pub use commands::{
    clear_record, compute_benefit, fill_career, hold_claim, import_statement, remove_benefit,
};
pub use guide::offer_actions;

pub fn plugin(app: &mut App) {
    super::install::<ClaimSearch>(app, &PAGE);
    app.add_systems(
        Update,
        search_by_itself
            .run_if(nav::shows(Page::SsaBenefits))
            .before(super::poll_search::<ClaimSearch>),
    );
    people::plugin(app);
    super::options::plugin::<ClaimSearch>(app);
    guide::plugin(app);
}

const PAGE: ToolPage = ToolPage {
    surface: Page::SsaBenefits,
    panes: |commands, row| {
        people::spawn_pane(commands, row);
        options::spawn_pane(commands, row);
    },
};

impl Found for ClaimSearch {
    type Key = (Plan, BTreeSet<String>);
    const NOTHING_SEARCHED: &'static str = claims::NOTHING_SEARCHED;

    /// The header names each person, then what an option ends with against
    /// the plan, then the figures; the plan's own row gives each claim age
    /// the plan states, and each option the ages tried.
    fn laid(&self, plan: &Plan, is_nominal: bool) -> Laid {
        let deflated = !is_nominal;
        let header = std::iter::once(String::new())
            .chain(claims::option_columns(plan, self))
            .collect();
        let baseline = self.baseline.summary(deflated);
        let ages = self.current.iter().copied().map(claims::age_cell);
        let current = std::iter::once(CURRENT_PLAN.to_owned())
            .chain(ages)
            .chain(option_cells(&baseline, None, MoneyForm::Compact))
            .collect();
        let options = self
            .candidates
            .iter()
            .map(|candidate| {
                let ages = candidate.claims.iter().map(|claim| claim.age.to_string());
                std::iter::once(String::new())
                    .chain(ages)
                    .chain(option_cells(
                        &candidate.projection.summary(deflated),
                        Some(&baseline),
                        MoneyForm::Compact,
                    ))
                    .collect()
            })
            .collect();
        Laid {
            header,
            current,
            options,
        }
    }
}

impl Tool<ClaimSearch> {
    /// What was found and the candidate chosen of it: the highlighted one,
    /// or the best while the baseline is highlighted.
    fn chosen(&self) -> Option<(&ClaimSearch, &ClaimCandidate)> {
        let found = self.found()?;
        let highlighted = self.highlighted().and_then(|at| found.candidates.get(at));
        Some((found, highlighted.unwrap_or_else(|| found.best())))
    }
}

/// Searches again whenever the page is on show over a valid draft whose plan
/// differs from the last it searched, so the ranking is never asked for;
/// what the Overview already found over it is taken instead.
fn search_by_itself(
    (draft, held): (Res<Draft>, Res<HeldClaims>),
    (session, better): (Res<Session>, Res<Better>),
    shown: ShownSurface,
    mut claims: ResMut<Claims>,
) {
    let is_moved =
        draft.is_changed() || shown.is_changed() || claims.is_changed() || held.is_changed();
    let is_ready = is_moved && !claims.is_running();
    if !is_ready || !super::is_due(&draft, claims.searched.as_ref(), is_drafted(&draft, &held)) {
        return;
    }
    let key = (draft.plan.clone(), held.0.clone());
    if let Some(found) = better.claims(&draft.plan, &held.0) {
        claims.take(key, found.clone());
        return;
    }
    let tables = session.tables.clone();
    let held: Vec<String> = held.0.iter().cloned().collect();
    claims.start(key, draft.plan.clone(), move |plan, progress| {
        optimize_claims(plan, &tables, &[], &held, progress)
    });
}

/// Whether a search's key is what the draft would search now: its plan
/// and the people whose claims are held.
fn is_drafted<'a>(
    draft: &'a Draft,
    held: &'a HeldClaims,
) -> impl Fn(&(Plan, BTreeSet<String>)) -> bool + 'a {
    |(plan, ids)| *plan == draft.plan && *ids == held.0
}

/// The `take-claims` command: asks before moving each searched income's
/// `start` to the chosen candidate's claim - the highlighted one, or the
/// best while the baseline is highlighted - adding the incomes the search
/// made up. The answer carries the claims asked about, so a highlight that
/// moves under the question changes nothing.
pub fn adopt(
    (claims, held): (Res<Claims>, Res<HeldClaims>),
    draft: Res<Draft>,
    mut confirm: ResMut<Confirm>,
) -> Outcome {
    let refusal = draft.refuse_if_read_only();
    if let Some(refusal) = refusal.or_else(|| claims.refuse_if_stale(is_drafted(&draft, &held))) {
        return Outcome::Refused(refusal);
    }
    let Some((found, candidate)) = claims.chosen() else {
        return Outcome::Refused(NOTHING_SEARCHED_YET.to_owned());
    };
    let asked = (found.added.clone(), candidate.claims.clone());
    let answers = vec![
        Answer::closing("Cancel"),
        Answer::running("Take", move |commands| {
            commands.run_system_cached_with(take, asked);
        })
        .primary(),
    ];
    confirm.ask_among(
        claims::take_question(&draft.plan, &candidate.claims),
        answers,
    );
    Outcome::Done
}

/// Takes `claims` into the draft, as one step of history.
fn take(
    In((added, claims)): In<(Vec<Income>, Vec<Claim>)>,
    (tool, held): (Res<Claims>, Res<HeldClaims>),
    mut editor: DraftEditor,
) {
    if let Some(refusal) = tool.refuse_if_stale(is_drafted(&editor.draft, &held)) {
        journal::warn(refusal);
        return;
    }
    apply_claims(&mut editor.draft.plan, &added, &claims);
    editor.commit();
    journal::say(claims::taken(&editor.draft.plan, &claims));
}

/// The `write-claims` command: asks where to write the highlighted
/// candidate's claims.
pub fn write_picker(
    pickers: Res<Pickers>,
    (claims, held): (Res<Claims>, Res<HeldClaims>),
    draft: Res<Draft>,
    mut browsing: ResMut<Browsing>,
) -> Outcome {
    if let Some(refusal) = claims.refuse_if_stale(is_drafted(&draft, &held)) {
        return Outcome::Refused(refusal);
    }
    write::open_picker(pickers.claims, &draft, &mut browsing)
}

/// Writes the highlighted claims at `path` as a scenario over the
/// document, and compares the file written.
pub fn write_overlay(In(path): In<PathBuf>, world: &mut World) {
    let text = write::base_of(world, &path).and_then(|base| {
        let claims = world.resource::<Claims>();
        let is_drafted = is_drafted(world.resource::<Draft>(), world.resource::<HeldClaims>());
        if let Some(refusal) = claims.refuse_if_stale(is_drafted) {
            return Err(refusal);
        }
        let (found, candidate) = claims
            .chosen()
            .ok_or_else(|| NOTHING_SEARCHED_YET.to_owned())?;
        let plan = &world.resource::<Draft>().plan;
        overlay_of(&base, plan, |plan| {
            apply_claims(plan, &found.added, &candidate.claims);
        })
        .map_err(|error| format!("not written: {error}"))
    });
    write::write(world, path, text);
}
