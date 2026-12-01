//! A tool's search over the plan: the one under way, what the last one
//! found, and the result row highlighted.

use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::prelude::Resource;
use retiretui_client::searches::page_refusal;
use retiretui_engine::market::{Progress, RunError};
use retiretui_engine::plan::Plan;

use super::{Found, Keyed, running_text};
use crate::edit::Draft;

pub(super) struct Running<R> {
    /// What the search found over the plan it is keyed by.
    pub(super) search: Keyed<Arc<Plan>, Result<R, RunError>>,
    /// How many steps the search takes, where it counts them.
    pub(super) total: Option<usize>,
}

/// A tool's state: the search under way, what the last one found, and the
/// result row highlighted.
#[derive(Resource)]
pub struct Tool<R: Found> {
    pub(super) running: Option<Running<R>>,
    /// What was found, and how long the search took where it ran here.
    pub(super) found: Option<(R, Option<Duration>)>,
    /// Why the last search found nothing, which the pane says in its place.
    pub(super) refused: Option<String>,
    /// Zero is the plan's own row.
    pub(super) highlighted: usize,
    /// A test's hold on the answer, so what shows while a search runs can
    /// be looked at however fast it answers.
    #[cfg(test)]
    pub(super) is_held: bool,
}

impl<R: Found> Default for Tool<R> {
    fn default() -> Self {
        Self {
            running: None,
            found: None,
            refused: None,
            highlighted: 0,
            #[cfg(test)]
            is_held: false,
        }
    }
}

/// Whether a tool's search by itself is due over a valid draft: what it
/// would search differs from the last `searched`, as `is_same` compares
/// them.
pub(super) fn is_due<K>(
    draft: &Draft,
    searched: Option<&K>,
    is_same: impl FnOnce(&K) -> bool,
) -> bool {
    draft.issues().is_empty() && !searched.is_some_and(is_same)
}

impl<R: Found> Tool<R> {
    /// Runs `work` over `plan` beside the frames, dropping what the
    /// last search found.
    pub(super) fn start(
        &mut self,
        plan: Plan,
        work: impl FnOnce(&Plan, &Progress) -> Result<R, RunError> + Send + 'static,
    ) {
        self.spawn(plan, None, work);
        self.show(None);
    }

    /// Takes what another search already found over the plan, in place of
    /// searching it again.
    pub(super) fn take(&mut self, found: R) {
        self.running = None;
        self.show(Some((found, None)));
    }

    /// Shows `found` from its first row, dropping any refusal.
    pub(super) fn show(&mut self, found: Option<(R, Option<Duration>)>) {
        self.found = found;
        self.refused = None;
        self.highlighted = 0;
    }

    /// Starts `work` over `plan` by itself in place of any search under
    /// way; what the last one found stays on show until this one answers,
    /// and the note counts its `total` steps.
    pub(super) fn restart(
        &mut self,
        plan: Plan,
        total: usize,
        work: impl FnOnce(&Plan, &Progress) -> Result<R, RunError> + Send + 'static,
    ) {
        self.spawn(plan, Some(total), work);
    }

    pub(super) fn spawn(
        &mut self,
        plan: Plan,
        total: Option<usize>,
        work: impl FnOnce(&Plan, &Progress) -> Result<R, RunError> + Send + 'static,
    ) {
        let plan = Arc::new(plan);
        let searched = Arc::clone(&plan);
        let search = Keyed::spawn(plan, move |progress| work(&searched, progress));
        self.running = Some(Running { search, total });
    }

    pub(super) fn has_answered(&self) -> bool {
        #[cfg(test)]
        if self.is_held {
            return false;
        }
        let running = self.running.as_ref();
        running.is_some_and(|running| running.search.is_finished())
    }

    /// Takes the answer: one describing a plan the draft has since left
    /// behind is dropped, and the engine's refusal is kept for the pane.
    pub(super) fn receive(&mut self, draft: &Draft) {
        let Some(running) = self.running.take() else {
            return;
        };
        let (plan, found, took) = running.search.join();
        let Some(found) = found else {
            return;
        };
        if *plan != draft.plan {
            return;
        }
        match found {
            Ok(found) => self.found = Some((found, Some(took))),
            Err(RunError::Cancelled) => self.refused = None,
            Err(refusal) => self.refused = Some(page_refusal(refusal)),
        }
    }

    pub fn found(&self) -> Option<&R> {
        self.found.as_ref().map(|(found, _)| found)
    }

    /// The highlighted result's place among them, where a result row is.
    pub(super) fn highlighted(&self) -> Option<usize> {
        self.highlighted.checked_sub(1)
    }

    /// What the result pane's title says: how long the search has run, or
    /// took.
    pub(super) fn note(&self) -> String {
        match (&self.running, &self.found) {
            (Some(running), _) => match running.total {
                Some(total) => running_text(running.search.progress().done(), total),
                None => format!("searching… {}s", running.search.elapsed().as_secs()),
            },
            (None, Some(_)) if R::IS_COUNTED => String::new(),
            (None, Some((_, Some(took)))) => format!("{:.1}s", took.as_secs_f32()),
            (None, _) => String::new(),
        }
    }

    /// What a pane says in place of results: why the last search found
    /// nothing, or that none has run.
    pub(super) fn said(&self) -> String {
        self.refused
            .clone()
            .unwrap_or_else(|| R::NOTHING_SEARCHED.to_owned())
    }

    pub(crate) fn is_running(&self) -> bool {
        self.running.is_some()
    }
}
