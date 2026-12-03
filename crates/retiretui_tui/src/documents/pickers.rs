//! The pickers over the filesystem: the file to open, to save as, to
//! start, to compare with, to write an overlay to, or to record a
//! statement from.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy_ecs::prelude::{Commands, In, Res, ResMut, Resource, World};
use bevy_ecs::system::{IntoSystem, SystemParam};
use plurimus::core::ratatui_core::style::Style;
use plurimus::core::ratatui_core::text::Line;
use plurimus_filepicker::{FilePickerDecorator, RowDecoration};
use retiretui_engine::plan::{Plan, Scenario};

use super::browse::{Badges, Browsing, FilePick};
use crate::command::{Outcome, Pending};
use crate::compare::Compared;
use crate::confirm::Confirm;
use crate::edit::{self, Draft};
use crate::journal;
use crate::session::{self, Session};
use crate::setup;
use crate::store::Store;
use crate::tools;
use crate::watch::Watch;

const PLAN_EXTENSION: &str = "toml";
const STATEMENT_EXTENSION: &str = "xml";
const SAVE_OVER: &str = "Overwrite {}?";
const COMPARED: &str = "compared";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Plan,
    Scenario,
    Invalid,
}

impl Kind {
    fn of(store: &dyn Store, path: &Path) -> Self {
        let Ok(text) = store.read(path) else {
            return Self::Invalid;
        };
        match Scenario::from_toml_str(&text) {
            Ok(Some(_)) => Self::Scenario,
            Ok(None) if Plan::from_toml_str(&text).is_ok() => Self::Plan,
            _ => Self::Invalid,
        }
    }

    const fn badge(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Scenario => "scenario",
            Self::Invalid => "invalid",
        }
    }
}

/// What a picker's rows say beside each file: its kind, dimmed where
/// invalid, and `compared` over that on a file the Compare page holds as
/// the picker opens.
// ponytail: every file is read and parsed per directory read; cache by
// mtime if a workspace grows large.
pub(super) fn decorate(
    badges: Badges,
    dim: Style,
    compared: &Compared,
    store: Arc<dyn Store>,
) -> Option<FilePickerDecorator> {
    let compared: Vec<PathBuf> = match badges {
        Badges::None => return None,
        Badges::Kind => Vec::new(),
        Badges::Compared => compared.paths().map(Path::to_path_buf).collect(),
    };
    Some(FilePickerDecorator(Box::new(move |path| {
        if path.extension() != Some(OsStr::new(PLAN_EXTENSION)) {
            return RowDecoration::default();
        }
        if compared.iter().any(|held| held == path) {
            return RowDecoration::default().with_trailing(Line::styled(COMPARED, dim));
        }
        let kind = Kind::of(store.as_ref(), path);
        let row = RowDecoration::default().with_trailing(Line::styled(kind.badge(), dim));
        if kind == Kind::Invalid {
            row.with_style(dim)
        } else {
            row
        }
    })))
}

#[derive(Resource, Clone, Copy)]
pub struct Pickers {
    pub open: FilePick,
    save_as: FilePick,
    compare: FilePick,
    /// Where a tool writes its highlighted result as a scenario.
    pub ladder: FilePick,
    pub claims: FilePick,
    pub order: FilePick,
    pub spending: FilePick,
    pub retirement: FilePick,
    new_plan: FilePick,
    /// The Social Security statement to record on a person.
    pub earnings: FilePick,
    /// A bank's export to estimate spending from.
    pub export: FilePick,
    pub estimate: FilePick,
}

pub fn register(world: &mut World) {
    let pickers = Pickers {
        open: FilePick {
            title: "Open",
            extensions: &[PLAN_EXTENSION],
            accepts_new: false,
            badges: Badges::Kind,
            chosen: world.register_system(open_chosen),
        },
        save_as: FilePick {
            title: "Save as",
            extensions: &[PLAN_EXTENSION],
            accepts_new: true,
            badges: Badges::Kind,
            chosen: world.register_system(save_as_chosen),
        },
        compare: FilePick {
            title: "Compare with",
            extensions: &[PLAN_EXTENSION],
            accepts_new: false,
            badges: Badges::Compared,
            chosen: world.register_system(compare_chosen),
        },
        ladder: overlay(world, tools::ladders::write_overlay),
        claims: overlay(world, tools::claims::write_overlay),
        order: overlay(world, tools::orders::write_overlay),
        spending: overlay(world, tools::spending::write_overlay),
        retirement: overlay(world, tools::retirement::write_overlay),
        new_plan: writing(world, "New plan as", setup::write_new, SAVE_OVER),
        earnings: FilePick {
            title: "Import earnings from",
            extensions: &[STATEMENT_EXTENSION],
            accepts_new: false,
            badges: Badges::None,
            chosen: world.register_system(edit::record_statement),
        },
        export: FilePick {
            title: "Add export",
            extensions: &retiretui_client::estimate::EXTENSIONS,
            accepts_new: false,
            badges: Badges::None,
            chosen: world.register_system(tools::estimate::add_export),
        },
        estimate: overlay(world, tools::estimate::write_overlay),
    };
    world.insert_resource(pickers);
}

/// Whether the workspace holds anything the Open picker could offer, so a
/// first launch in a directory with no plans is not shown a list of files
/// the user does not have.
pub fn workspace_holds_a_plan(session: &Session) -> bool {
    let workspace = session.workspace();
    session
        .store
        .list(workspace)
        .into_iter()
        .flatten()
        .filter(|entry| !entry.is_dir)
        .map(|entry| workspace.join(entry.name))
        .filter(|path| path.extension() == Some(OsStr::new(PLAN_EXTENSION)))
        .any(|path| Kind::of(session.store.as_ref(), &path) != Kind::Invalid)
}

pub fn open(pickers: Res<Pickers>, mut browsing: ResMut<Browsing>) -> Outcome {
    browsing.open(pickers.open);
    Outcome::Done
}

pub fn save_as(
    pickers: Res<Pickers>,
    draft: Res<Draft>,
    mut browsing: ResMut<Browsing>,
) -> Outcome {
    if let Some(refusal) = draft.refuse_if_invalid() {
        return Outcome::Refused(refusal);
    }
    browsing.open(pickers.save_as);
    Outcome::Done
}

/// Names the plan the new plan's form composed, offering `named` where
/// the plan has a name of its own.
pub fn name_new_plan(
    In(named): In<Option<&'static str>>,
    pickers: Res<Pickers>,
    mut browsing: ResMut<Browsing>,
) {
    browsing.open_named(pickers.new_plan, named);
}

pub fn compare_with(pickers: Res<Pickers>, mut browsing: ResMut<Browsing>) -> Outcome {
    browsing.open(pickers.compare);
    Outcome::Done
}

fn open_chosen(In(path): In<PathBuf>, mut pending: ResMut<Pending>) {
    pending.defer_open(path);
}

/// Compares `path`, or stops comparing it; the document itself is refused.
fn compare_chosen(In(path): In<PathBuf>, session: Res<Session>, mut compared: ResMut<Compared>) {
    if is_the_document(&session, &path) {
        journal::warn(format!("{} is the document", session.file_name()));
        return;
    }
    compared.toggle(path, &session);
}

/// Saves the draft as `path`, after asking where the file exists; a
/// scenario's own file is refused before anything is asked.
fn save_as_chosen(In(path): In<PathBuf>, draft: Res<Draft>, mut asking: Asking) {
    let is_its_file = is_the_document(&asking.session, &path);
    if let Some(refusal) = draft.refuse_over_scenario(is_its_file) {
        journal::warn(refusal);
        return;
    }
    asking.write_or_ask(path, write_as, SAVE_OVER);
}

fn is_the_document(session: &Session, path: &Path) -> bool {
    let store = session.store.as_ref();
    let document = session
        .plan_path
        .as_deref()
        .and_then(|document| store.canonical(document).ok());
    document.is_some_and(|document| store.canonical(path).is_ok_and(|path| path == document))
}

/// A picker a tool writes its highlighted result through, as a scenario.
fn overlay<M: 'static>(
    world: &mut World,
    write: impl IntoSystem<In<PathBuf>, (), M> + Copy + Send + Sync + 'static,
) -> FilePick {
    writing(world, "Write overlay", write, tools::OVERLAY_OVER)
}

/// A picker over the documents whose chosen name `write` is run with, after
/// `question` where the file exists.
fn writing<M: 'static>(
    world: &mut World,
    title: &'static str,
    write: impl IntoSystem<In<PathBuf>, (), M> + Copy + Send + Sync + 'static,
    question: &'static str,
) -> FilePick {
    let chosen = move |In(path): In<PathBuf>, mut asking: Asking| {
        asking.write_or_ask(path, write, question);
    };
    FilePick {
        title,
        extensions: &[PLAN_EXTENSION],
        accepts_new: true,
        badges: Badges::Kind,
        chosen: world.register_system(chosen),
    }
}

/// What a write to a chosen name asks first: nothing for a new file, and a
/// question naming the one it would replace.
#[derive(SystemParam)]
struct Asking<'w, 's> {
    session: Res<'w, Session>,
    confirm: ResMut<'w, Confirm>,
    commands: Commands<'w, 's>,
}

impl Asking<'_, '_> {
    fn write_or_ask<Marker: 'static>(
        &mut self,
        path: PathBuf,
        write: impl IntoSystem<In<PathBuf>, (), Marker> + Send + Sync + 'static,
        question: &str,
    ) {
        if !self.session.store.exists(&path) {
            self.commands.run_system_cached_with(write, path);
            return;
        }
        let question = question.replacen("{}", &session::file_name(&path), 1);
        self.confirm.ask(question, "Overwrite", move |commands| {
            commands.run_system_cached_with(write, path);
        });
    }
}

/// Writes the draft under `path` and makes that the document, editable
/// whatever it was: a scenario saved as is a plan.
fn write_as(In(path): In<PathBuf>, world: &mut World) {
    let store = world.resource::<Session>().store.as_ref();
    if let Err(refusal) = edit::write_draft(store, world.resource::<Draft>(), &path) {
        journal::warn(refusal);
        return;
    }
    world.resource_mut::<Draft>().saved_as();
    let store = std::sync::Arc::clone(&world.resource::<Session>().store);
    world.insert_resource(Watch::at(store, path.clone()));
    let mut session = world.resource_mut::<Session>();
    session.plan_path = Some(path);
    journal::say(format!("saved {}", session.file_name()));
}
