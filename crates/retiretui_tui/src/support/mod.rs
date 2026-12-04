//! Headless test helpers: a terminal-less app, key injection, and
//! composed-frame snapshots read from the render sub-app. Mirrors
//! plurimus's own unpublished test crate.

mod fixtures;
mod frame;
mod input;
mod year;

pub use fixtures::*;
pub use frame::*;
pub use input::*;
pub use year::*;

use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::system::RunSystemOnce;
use bevy_input::keyboard::Key;
use plurimus::core::{CorePlugin, TerminalSize};
use plurimus::term::InputCapabilities;
use retiretui_engine::params::TaxTables;
use retiretui_engine::plan::Plan;
use tracing::subscriber::DefaultGuard;
use tracing_subscriber::layer::SubscriberExt as _;

use crate::confirm::Confirm;
use crate::documents::Browsing;
use crate::edit::DraftEditor;
use crate::journal::{self, Inbox, Journal};
use crate::nav::{self, ActivePage, Page};
use crate::session::{Session, Today};
use crate::settings::Settings;
use crate::store::{DiskStore, Store};
use crate::theme::Theme;
use crate::tools::Searches;
use crate::watch;

pub const SIZE: TerminalSize = TerminalSize::new(128, 32);

/// A terminal filling a modern screen, which is what most of the shell is
/// actually seen at, and wide enough for a form to dock beside its table.
pub const ROOMY: TerminalSize = TerminalSize::new(200, 55);

/// A terminal on a screen stood on its end: taller than it is wide, a
/// cell being about twice as tall as wide.
pub const TALL: TerminalSize = TerminalSize::new(128, 70);

/// The year the test plans start in, so the year cursor opens on their
/// first row whenever the suite runs.
pub const TODAY: Today = Today(2026);

/// Applies `edit` to the draft, as an applied item would.
pub fn commit_edit(app: &mut App, edit: impl Fn(&mut Plan) + Send + Sync + 'static) {
    app.world_mut()
        .run_system_once(move |mut editor: DraftEditor| {
            edit(&mut editor.draft.plan);
            editor.commit();
        })
        .unwrap();
}

pub fn is_asking(app: &App) -> bool {
    app.world().resource::<Confirm>().is_open()
}

/// Each row the picker lists, beside what it says at its right.
pub fn picker_rows(app: &mut App) -> Vec<(String, String)> {
    let mut rows = app.world_mut().query_filtered::<(
        &plurimus::ui::UiLabel,
        Option<&plurimus::widgets::ListItemTrailing>,
    ), bevy_ecs::prelude::With<plurimus::widgets::ListItem>>();
    rows.iter(app.world())
        .map(|(label, trailing)| {
            let badge = trailing.map(|trailing| trailing.0.to_string());
            (label.0.to_string(), badge.unwrap_or_default())
        })
        .collect()
}

pub fn is_browsing(app: &App) -> bool {
    app.world().resource::<Browsing>().is_open()
}

/// Answers the question standing: it opens on its last answer, and `back`
/// steps toward the first.
pub fn answer_back(app: &mut App, back: usize) {
    for _ in 0..back {
        press_shift(app, Key::Tab);
    }
    press_key(app, Key::Enter);
}

/// A headless app, and the subscriber that carries what it says to its
/// journal. `tracing`'s default is per thread, so each test hears only
/// itself however many run at once.
pub struct Headless {
    app: App,
    _listening: DefaultGuard,
}

impl Deref for Headless {
    type Target = App;

    fn deref(&self) -> &App {
        &self.app
    }
}

impl DerefMut for Headless {
    fn deref_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

/// The shell over `plan_text`, its Monte Carlo cut to [`FEW_TRIALS`],
/// written at `path`: its searches on, and every one answered.
pub fn searched_app(path: PathBuf, plan_text: &str, size: TerminalSize) -> Headless {
    std::fs::write(&path, format!("{plan_text}{FEW_TRIALS}")).unwrap();
    let mut app = headless_app_at(path, size);
    app.insert_resource(Searches(true));
    crate::tools::settle_all(&mut app);
    app
}

pub fn headless_app(size: TerminalSize) -> Headless {
    headless_app_at(scratch_plan(), size)
}

/// The theme the shell wears.
pub fn worn(app: &App) -> &Theme {
    app.world().resource::<Theme>()
}

/// Everything said to the user so far, oldest first.
pub fn said(app: &App) -> Vec<String> {
    app.world()
        .resource::<Journal>()
        .entries()
        .map(|entry| entry.text.clone())
        .collect()
}

pub fn headless_app_at(plan_path: PathBuf, size: TerminalSize) -> Headless {
    headless_app_set(plan_path, size, Settings::still())
}

/// A headless app at `path`: a plan file, or a directory for the empty
/// shell.
pub fn headless_app_set(path: PathBuf, size: TerminalSize, settings: Settings) -> Headless {
    headless_app_on(path, size, settings, TODAY)
}

/// The shell at `path` under the `[tui.keys]` entries `keys` states.
pub fn headless_app_bound(path: PathBuf, size: TerminalSize, keys: &str) -> Headless {
    let mut settings = Settings::still();
    settings.keys = toml::from_str(keys).unwrap();
    headless_app_set(path, size, settings)
}

/// The shell over the plan at `path` in the calendar year `today`.
pub fn headless_app_in(path: PathBuf, size: TerminalSize, today: Today) -> Headless {
    headless_app_on(path, size, Settings::still(), today)
}

/// The shell at `path` in `store` rather than on the disk.
pub fn headless_app_over(store: Arc<dyn Store>, path: PathBuf, size: TerminalSize) -> Headless {
    headless_app_from(store, path, size, Settings::still(), TODAY)
}

fn headless_app_on(
    path: PathBuf,
    size: TerminalSize,
    settings: Settings,
    today: Today,
) -> Headless {
    headless_app_from(Arc::new(DiskStore), path, size, settings, today)
}

/// The shell over the plan at `path`, `dress` adding what a skin lays
/// over the terminal's before anything is spawned.
#[cfg(feature = "desktop")]
pub fn headless_app_dressed(
    path: PathBuf,
    size: TerminalSize,
    dress: impl FnOnce(&mut App),
) -> Headless {
    let mut app = assembled(Arc::new(DiskStore), path, size, Settings::still(), TODAY);
    dress(&mut app);
    started(app)
}

fn headless_app_from(
    store: Arc<dyn Store>,
    path: PathBuf,
    size: TerminalSize,
    settings: Settings,
    today: Today,
) -> Headless {
    started(assembled(store, path, size, settings, today))
}

fn assembled(
    store: Arc<dyn Store>,
    path: PathBuf,
    size: TerminalSize,
    settings: Settings,
    today: Today,
) -> App {
    let session = Session::at(Arc::clone(&store), path, TaxTables::embedded());
    let (projected, files) = watch::load_session(&session, today).unwrap();
    let mut app = App::new();
    app.add_plugins(CorePlugin);
    // No backend refines the capabilities headlessly, and the default
    // claims every one present; a plain terminal is the honest model, so
    // modifier keys are synthesized from each message's own bits.
    app.insert_resource(InputCapabilities::none());
    app.insert_resource(size);
    app.insert_resource(session);
    app.insert_resource(settings);
    app.insert_resource(today);
    app.insert_resource(projected);
    app.insert_resource(watch::Watch::new(store, files));
    crate::add_tui(&mut app, crate::cells::plugin);
    app.insert_resource(Searches(false));
    app
}

/// Starts `app`, its journal listened to for as long as it runs.
fn started(mut app: App) -> Headless {
    let inbox = app.world().resource::<Inbox>().clone();
    let subscriber = tracing_subscriber::registry().with(journal::layer(inbox));
    let listening = tracing::subscriber::set_default(subscriber);
    app.update();
    Headless {
        app,
        _listening: listening,
    }
}
/// Frames a shown page takes to settle: it is laid out on the first, and
/// what it fills in to the room that layout gave is laid out and drawn on
/// the second.
pub const SETTLING_TICKS: usize = 2;

/// The tab the bar has lit.
pub fn lit_tab(app: &mut App) -> Option<usize> {
    let world = app.world_mut();
    let mut items = world
        .query_filtered::<&super::tabbar::BarTab, bevy_ecs::prelude::With<plurimus::ui::Selected>>(
        );
    items.iter(world).map(|tab| tab.0).next()
}

pub fn active_page(app: &App) -> Page {
    app.world().resource::<ActivePage>().page()
}

/// Shows `page`, then ticks until it has settled.
pub fn show(app: &mut App, page: Page) {
    nav::turn_in(app.world_mut(), page);
    for _ in 0..SETTLING_TICKS {
        app.update();
    }
}
