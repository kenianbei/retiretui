//! A tool's search over the plan: the one under way, what the last one
//! found, and the result row highlighted.

use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::prelude::Resource;
use retiretui_client::searches::page_refusal;
use retiretui_engine::market::{Progress, RunError};
use retiretui_engine::plan::Plan;

use super::{Found, Keyed, NOTHING_SEARCHED_YET, SEARCHED_ANOTHER_PLAN, running_text};
use crate::edit::Draft;

pub(super) struct Running<R> {
    /// What the search found over the plan it is keyed by.
    pub(super) search: Keyed<Arc<Plan>, Result<R, RunError>>,
    /// How many steps the search takes, where it counts them.
    pub(super) total: Option<usize>,
}

/// What a search found, on show.
pub(super) struct Shown<R: Found> {
    pub(super) found: R,
    /// How long the search took, where it ran here.
    pub(super) took: Option<Duration>,
    /// What was searched, as its tool keys it.
    pub(super) key: R::Key,
}

/// A tool's state: the search under way, what the last one found, and the
/// result row highlighted.
#[derive(Resource)]
pub struct Tool<R: Found> {
    pub(super) running: Option<Running<R>>,
    /// The key last started or taken, which a search by itself is due on
    /// leaving: while one runs, the key it searches.
    pub(super) searched: Option<R::Key>,
    pub(super) found: Option<Shown<R>>,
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
            searched: None,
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
    /// Runs `work` over `plan`, searching `key`, beside the frames,
    /// dropping what the last search found.
    pub(super) fn start(
        &mut self,
        key: R::Key,
        plan: Plan,
        work: impl FnOnce(&Plan, &Progress) -> Result<R, RunError> + Send + 'static,
    ) {
        self.spawn(key, plan, None, work);
        self.show(None);
    }

    /// Takes what another search already found over `key`, in place of
    /// searching it again.
    pub(super) fn take(&mut self, key: R::Key, found: R) {
        self.running = None;
        self.searched = Some(key.clone());
        let took = None;
        self.show(Some(Shown { found, took, key }));
    }

    /// Shows `found` from its first row, dropping any refusal.
    fn show(&mut self, found: Option<Shown<R>>) {
        self.found = found;
        self.refused = None;
        self.highlighted = 0;
    }

    /// Starts `work` over `plan` by itself in place of any search under
    /// way; what the last one found stays on show until this one answers,
    /// and the note counts its `total` steps.
    pub(super) fn restart(
        &mut self,
        key: R::Key,
        plan: Plan,
        total: usize,
        work: impl FnOnce(&Plan, &Progress) -> Result<R, RunError> + Send + 'static,
    ) {
        self.spawn(key, plan, Some(total), work);
    }

    fn spawn(
        &mut self,
        key: R::Key,
        plan: Plan,
        total: Option<usize>,
        work: impl FnOnce(&Plan, &Progress) -> Result<R, RunError> + Send + 'static,
    ) {
        let plan = Arc::new(plan);
        let searched = Arc::clone(&plan);
        let search = Keyed::spawn(plan, move |progress| work(&searched, progress));
        self.searched = Some(key);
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
        let (Some(found), Some(key)) = (found, self.searched.clone()) else {
            return;
        };
        if *plan != draft.plan {
            return;
        }
        match found {
            Ok(found) => {
                let took = Some(took);
                self.found = Some(Shown { found, took, key });
            }
            Err(RunError::Cancelled) => self.refused = None,
            Err(refusal) => self.refused = Some(page_refusal(refusal)),
        }
    }

    pub fn found(&self) -> Option<&R> {
        self.found.as_ref().map(|shown| &shown.found)
    }

    /// Why the answer on show is not to be taken or written: nothing has
    /// been searched, or it was searched over another key than
    /// `is_drafted` holds the draft's now.
    pub(super) fn refuse_if_stale(
        &self,
        is_drafted: impl FnOnce(&R::Key) -> bool,
    ) -> Option<String> {
        match &self.found {
            None => Some(NOTHING_SEARCHED_YET.to_owned()),
            Some(shown) if !is_drafted(&shown.key) => Some(SEARCHED_ANOTHER_PLAN.to_owned()),
            Some(_) => None,
        }
    }

    /// The highlighted result's place among them, where a result row is.
    pub(super) fn highlighted(&self) -> Option<usize> {
        self.highlighted.checked_sub(1)
    }

    /// The chosen result's place among them: the highlighted one, or the
    /// one a highlight starts on.
    pub(super) fn chosen_at(&self) -> Option<usize> {
        let found = self.found()?;
        Some(self.highlighted().unwrap_or_else(|| found.leading()))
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
            (
                None,
                Some(Shown {
                    took: Some(took), ..
                }),
            ) => format!("{:.1}s", took.as_secs_f32()),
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
