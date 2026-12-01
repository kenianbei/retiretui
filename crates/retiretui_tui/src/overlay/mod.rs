//! What stands over the shell: who holds the keyboard while it does, the
//! order it is painted in, and the box it is laid out in.

mod band;
mod focus;
mod standing;

use bevy_app::{App, PostUpdate, Update};
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Commands, Entity};
use bevy_ecs::schedule::SystemSet;
use bevy_input::keyboard::Key;
use plurimus::core::ratatui_core::layout::Size;
use plurimus::ui::{KeyBinding, ModalOpen, ScrollArea};
use plurimus::widgets::listbox;

use super::hints::Hints;
use super::layout::{filling, list_cursor, placed};
use super::motion::Leaves;
use super::pane::Framed;
use super::theme::Repainted;
use bevy_ecs::change_detection::{DetectChanges, Ref};
use bevy_ecs::prelude::{Component, IntoScheduleConfigs, Mut, Query, Res, With};
use bevy_ui::{ComputedNode, FlexDirection, Node, Overflow, PositionType, UiRect, UiSystems, Val};

#[cfg(feature = "desktop")]
pub(crate) use band::BAND_STEP;
pub use band::Band;
pub use focus::Focus;
pub use standing::Standing;

use super::layout::{self, Body};
use crate::pane::FrameRows;

/// The overlays a choice can close opening and closing. An overlay a
/// choice may open is drawn after them, so that it takes the keyboard from
/// the page rather than from a list about to be despawned.
#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Settles;

pub fn plugin(app: &mut App) {
    app.configure_sets(Update, Settles.in_set(Repainted));
    app.init_resource::<Focus>();
    app.add_plugins(band::plugin);
    app.add_systems(PostUpdate, centre_boxes.before(UiSystems::Layout));
}

/// Cells a centred box's frame takes across either axis: one on each side.
pub const CHROME: u16 = 2;

/// The share of the body a panel drawn up from its bottom covers, per
/// cent.
const BOTTOM_SHARE: f32 = 40.0;

pub const CLOSE_KEYS: &[(KeyBinding, ())] = &[(KeyBinding::new(Key::Escape), ())];

/// A box centred over the body, by its outer size in cells.
#[derive(Component, Clone, Copy, Debug)]
pub struct Centred {
    pub(crate) cols: u16,
    pub(crate) rows: u16,
}

impl Centred {
    /// The rows the box takes with a frame of `frame` rows in place of
    /// the terminal's.
    #[must_use]
    pub fn tall(self, frame: FrameRows) -> u16 {
        self.rows.saturating_add(frame.0.saturating_sub(CHROME))
    }
}

/// Makes a centred box as tall as the `rows` it holds inside its frame.
pub fn hold(centred: &mut Mut<Centred>, rows: u16) {
    let rows = rows.saturating_add(CHROME);
    if centred.rows != rows {
        centred.rows = rows;
    }
}

/// The box a centred overlay is laid out in: `cols` cells across and as
/// tall as the `rows` it holds inside its frame, clipped where the body
/// gives it less.
#[must_use]
pub fn centred(cols: u16, rows: u16) -> (Node, Centred) {
    let rows = rows.saturating_add(CHROME);
    let node = Node {
        position_type: PositionType::Absolute,
        width: Val::Em(f32::from(cols)),
        max_height: Val::Percent(100.0),
        padding: UiRect::axes(Val::Em(1.0), Val::Rem(1.0)),
        flex_direction: FlexDirection::Column,
        overflow: Overflow::clip(),
        ..Node::default()
    };
    (node, Centred { cols, rows })
}

/// Lays a standing `root` out as a panel up from the bottom of the body:
/// framed and titled, holding the keys, hinting `hints`, and answering
/// with the list it holds.
pub fn bottom_panel(commands: &mut Commands, root: Entity, title: &str, hints: Hints) -> Entity {
    commands.entity(root).insert((
        Node {
            position_type: PositionType::Absolute,
            left: Val::ZERO,
            right: Val::ZERO,
            bottom: Val::ZERO,
            height: Val::Percent(BOTTOM_SHARE),
            padding: UiRect::axes(Val::Em(1.0), Val::Rem(1.0)),
            flex_direction: FlexDirection::Column,
            ..Node::default()
        },
        Framed::over(title),
        ModalOpen,
        Leaves::Slide,
        hints,
    ));
    commands
        .spawn((
            listbox(),
            list_cursor(),
            ScrollArea::new(Size::default()),
            filling(),
            placed(),
            ChildOf(root),
        ))
        .id()
}

/// Places each centred box on whole cells, as tall as it holds - the one
/// writer of its height and place. Left to the layout, a box an
/// odd number of cells narrower than the body starts on half a cell, and
/// what it holds is then rounded a cell past its border.
fn centre_boxes(
    bodies: Query<Ref<ComputedNode>, With<Body>>,
    mut boxes: Query<(Ref<Centred>, &mut Node)>,
    frame: Res<FrameRows>,
) {
    let Ok(body) = bodies.single() else {
        return;
    };
    let room = (layout::node_cols(&body), layout::node_rows(&body));
    for (centred, mut node) in &mut boxes {
        if !body.is_changed() && !centred.is_changed() {
            continue;
        }
        let tall = centred.tall(*frame);
        let rows = tall.min(room.1);
        let placed = (
            Val::Rem(f32::from(tall)),
            Val::Em(f32::from(room.0.saturating_sub(centred.cols) / 2)),
            Val::Rem(f32::from(room.1.saturating_sub(rows).div_ceil(2))),
        );
        if (node.height, node.left, node.top) != placed {
            (node.height, node.left, node.top) = placed;
        }
    }
}
