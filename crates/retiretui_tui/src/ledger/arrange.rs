//! How the Ledger's page is split: the year table over the cursor year in
//! full, or the table alone; and how the year is laid out under it, by the
//! shape of the terminal.

use bevy_app::{App, Update};
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{
    Commands, Component, Entity, IntoScheduleConfigs, Local, Query, Res, ResMut, Resource, With,
};
use bevy_ecs::system::SystemParam;
use bevy_ui::{FlexDirection, Node, Val};
use plurimus::core::TerminalSize;

use super::funds::MONEY_PANES;
use super::years::{LedgerTable, YearsPane};
use super::{LedgerSystems, open_run_on_its_year, say};
use crate::command::{LEDGER_COLUMNS, LEDGER_TABLE};
use crate::focus::PageFocus;
use crate::hints::{CommandHint, CommandHints};
use crate::layout::{ChromeRows, growing, set_display};
use crate::nav::FocusStop;
use crate::pane::FrameRows;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Shape>();
    app.add_systems(
        Update,
        (measure.before(open_run_on_its_year), arrange.after(say))
            .chain()
            .in_set(LedgerSystems::Say),
    );
}

/// How the year is laid out under the table, by which the terminal has
/// more of.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) enum Shape {
    /// Wider than tall: the money panes stand in a column beside the rest.
    #[default]
    Landscape,
    /// Taller than wide: the money panes are a row under the rest.
    Portrait,
}

/// A cell is about this many times as tall as it is wide.
const CELL_ASPECT: u16 = 2;
/// The part of the page the table takes over the year: one row in this
/// many.
const LANDSCAPE_TABLE: u16 = 3;
const PORTRAIT_TABLE: u16 = 2;
/// The share of a landscape page's width the year takes beside the money.
const ACTIONS_SHARE: f32 = 2.0;

impl Shape {
    fn of(size: TerminalSize) -> Self {
        if size.cols < size.rows.saturating_mul(CELL_ASPECT) {
            Self::Portrait
        } else {
            Self::Landscape
        }
    }

    /// The rows the table takes over the year on a page `page` rows tall:
    /// whole rows, since a share that splits one leaves the panes under it
    /// a row out.
    const fn table_rows(self, page: u16) -> u16 {
        let part = match self {
            Self::Landscape => LANDSCAPE_TABLE,
            Self::Portrait => PORTRAIT_TABLE,
        };
        page / part
    }

    /// What a money pane of `lines` lines starts from along the way the
    /// three are laid: its own height down a column, in a frame of
    /// `frame` rows, and nothing across a row.
    pub(super) fn money_basis(self, lines: usize, frame: FrameRows) -> Val {
        match self {
            Self::Landscape => {
                let rows = u16::try_from(lines).unwrap_or(u16::MAX);
                Val::Rem(f32::from(rows.saturating_add(frame.0)))
            }
            Self::Portrait => Val::ZERO,
        }
    }
}

/// The lines the money panes show between them at least, under a table.
const MONEY_LEAST_LINES: u16 = 15;

/// The rows of a terminal of `size` its pages are laid out in.
fn page_rows(size: TerminalSize, chrome: ChromeRows) -> u16 {
    size.rows.saturating_sub(chrome.0)
}

/// Whether a page `page` rows tall opens on the year under the table: what
/// a landscape table leaves holds the money panes at their least, each in
/// its frame. A shorter one opens on the table alone.
fn has_room_for_year(page: u16, frame: FrameRows) -> bool {
    let left = page - Shape::Landscape.table_rows(page);
    let frames = MONEY_PANES * frame.0;
    left >= MONEY_LEAST_LINES + frames
}

/// Settles the shape as the terminal is resized, and the view a terminal
/// of its height opens on whenever it comes to have, or to lack, the room
/// for the year; a run opened in the same frame is still shown by its
/// year.
fn measure(
    (size, chrome, frame): (Res<TerminalSize>, Res<ChromeRows>, Res<FrameRows>),
    mut shape: ResMut<Shape>,
    mut view: ResMut<LedgerView>,
    mut was_split: Local<Option<bool>>,
) {
    if !size.is_changed() {
        return;
    }
    shape.set_if_neq(Shape::of(*size));
    let is_split = has_room_for_year(page_rows(*size, *chrome), *frame);
    if was_split.replace(is_split) != Some(is_split) {
        view.set_if_neq(if is_split {
            LedgerView::Year
        } else {
            LedgerView::Table
        });
    }
}

/// What the Ledger's page is given over to.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum LedgerView {
    /// Every year in a table, over the cursor year in full.
    #[default]
    Year,
    /// The table alone.
    Table,
}

/// A node of the page the view and the shape lay out.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Part {
    /// The pane of the year table.
    Table,
    /// The cursor year in full, under the table.
    Year,
    /// What the year does: what to do in it, how far the plan has come
    /// and its flows.
    Actions,
    /// The year's money and its tax.
    Money,
}

/// A pane of the year's detail the keyboard walks while it is on show.
#[derive(Component)]
pub(super) struct DetailStop;

const TO_TABLE: &[CommandHint] = &[
    CommandHint {
        commands: &[LEDGER_TABLE],
        key: 0,
        word: "table",
    },
    COLUMNS,
];
const FROM_TABLE: &[CommandHint] = &[
    COLUMNS,
    CommandHint {
        commands: &[LEDGER_TABLE],
        key: 0,
        word: "the year",
    },
];
const COLUMNS: CommandHint = CommandHint {
    commands: &[LEDGER_COLUMNS],
    key: 0,
    word: "columns",
};

/// The year under the table, and within it the node what the year does is
/// stacked down; the money is spawned into the year after it.
pub(super) fn spawn_year(commands: &mut Commands, page: Entity) -> (Entity, Entity) {
    let hints = CommandHints(TO_TABLE);
    let year = Node {
        flex_basis: Val::ZERO,
        ..growing()
    };
    let year = commands
        .spawn((year, Part::Year, hints, ChildOf(page)))
        .id();
    let actions = Node {
        flex_direction: FlexDirection::Column,
        min_width: Val::ZERO,
        min_height: Val::ZERO,
        ..Node::default()
    };
    let actions = commands.spawn((actions, Part::Actions, ChildOf(year))).id();
    (year, actions)
}

/// What the view shows, hides and hands the keyboard between.
#[derive(SystemParam)]
struct Laid<'w, 's> {
    parts: Query<'w, 's, (&'static Part, &'static mut Node)>,
    hints: Query<'w, 's, &'static mut CommandHints, With<YearsPane>>,
    tables: Query<'w, 's, Entity, With<LedgerTable>>,
    detail_stops: Query<'w, 's, Entity, With<DetailStop>>,
}

impl Laid<'_, '_> {
    /// Sizes and turns each part of the page: the table to its share over
    /// the year or to the whole page, and the year's two sides beside each
    /// other on a landscape page and one over the other on a portrait one.
    fn lay(&mut self, is_table: bool, shape: Shape, page: u16) {
        let table = if is_table {
            Val::Percent(100.0)
        } else {
            Val::Rem(f32::from(shape.table_rows(page)))
        };
        let (across, down) = (FlexDirection::Row, FlexDirection::Column);
        let (year_way, money_way, actions) = match shape {
            Shape::Landscape => (across, down, (ACTIONS_SHARE, Val::ZERO)),
            Shape::Portrait => (down, across, (0.0, Val::Auto)),
        };
        for (part, mut node) in &mut self.parts {
            match part {
                Part::Table => node.flex_basis = table,
                Part::Year => {
                    set_display(&mut node, !is_table);
                    node.flex_direction = year_way;
                }
                Part::Actions => (node.flex_grow, node.flex_basis) = actions,
                Part::Money => node.flex_direction = money_way,
            }
        }
    }
}

/// Lays the page out for the view and the terminal as either changes:
/// under the table alone the year's panes take no room and are not walked
/// to, and the keyboard one of them held goes to the table.
fn arrange(
    (view, shape, size, chrome): (
        Res<LedgerView>,
        Res<Shape>,
        Res<TerminalSize>,
        Res<ChromeRows>,
    ),
    mut laid: Laid,
    mut focus: PageFocus,
    mut commands: Commands,
) {
    if !view.is_changed() && !size.is_changed() {
        return;
    }
    let is_table = *view == LedgerView::Table;
    laid.lay(is_table, *shape, page_rows(*size, *chrome));
    if !view.is_changed() {
        return;
    }
    for mut hints in &mut laid.hints {
        hints.0 = if is_table { FROM_TABLE } else { TO_TABLE };
    }
    let holder = focus.holder();
    let mut is_left = false;
    for stop in &laid.detail_stops {
        if is_table {
            commands.entity(stop).remove::<FocusStop>();
            is_left |= holder == Some(stop);
        } else {
            commands.entity(stop).insert(FocusStop);
        }
    }
    if is_left {
        focus.set(laid.tables.iter().next());
    }
}
