//! The Ledger's split in the window, whose frames and margin take rows the
//! terminal's do not.

use bevy_app::App;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::prelude::{Entity, With};
use bevy_ui::{ComputedNode, Node, Val};
use plurimus::core::TerminalSize;
use retiretui_client::ledger::{MONEY_IN, MONEY_OUT, TAX};

use super::chrome;
use crate::layout::{Body, node_rows};
use crate::ledger::LedgerView;
use crate::nav::Page;
use crate::pane::{FrameRows, Framed};
use crate::support::{Headless, ROOMY, headless_app_at, scratch_full_plan, show};
use crate::theme::Theme;

/// The Ledger on a window `rows` tall, its frames and body dressed as the
/// window dresses them though the shell was spawned before the chrome.
fn windowed_ledger(rows: u16) -> Headless {
    let mut app = headless_app_at(scratch_full_plan(), TerminalSize::new(ROOMY.cols, rows));
    app.add_plugins(chrome::plugin);
    let world = app.world_mut();
    let frames: Vec<(Entity, Framed)> = world
        .query::<(Entity, &Framed)>()
        .iter(world)
        .map(|(frame, framed)| (frame, framed.clone()))
        .collect();
    for (frame, framed) in frames {
        world.entity_mut(frame).remove::<Framed>().insert(framed);
    }
    let bodies: Vec<Entity> = world
        .query_filtered::<Entity, With<Body>>()
        .iter(world)
        .collect();
    for body in bodies {
        world.entity_mut(body).remove::<Body>().insert(Body);
    }
    world.resource_mut::<Theme>().set_changed();
    world.resource_mut::<TerminalSize>().set_changed();
    show(&mut app, Page::Ledger);
    app
}

fn view(app: &App) -> LedgerView {
    *app.world().resource::<LedgerView>()
}

/// Each money pane's rows inside its frame, and its node.
fn money_rows(app: &mut App) -> Vec<(u16, Node)> {
    let frame = app.world().resource::<FrameRows>().0;
    let world = app.world_mut();
    let mut panes = world.query::<(&Framed, &ComputedNode, &Node)>();
    [MONEY_IN, MONEY_OUT, TAX]
        .map(|title| {
            let (_, computed, node) = panes
                .iter(world)
                .find(|(framed, ..)| framed.title == title)
                .unwrap();
            (node_rows(computed).saturating_sub(frame), node.clone())
        })
        .into()
}

/// The rows of the shortest window that opens on the year: the
/// terminal's 35, and the margin and each frame's taller header.
const WINDOW_SPLIT_ROWS: u16 = 46;

#[test]
fn the_shortest_window_split_keeps_the_money_the_terminal_s_keeps() {
    let mut terminal = headless_app_at(scratch_full_plan(), TerminalSize::new(ROOMY.cols, 35));
    show(&mut terminal, Page::Ledger);
    let least: Vec<u16> = money_rows(&mut terminal)
        .iter()
        .map(|money| money.0)
        .collect();
    let mut window = windowed_ledger(WINDOW_SPLIT_ROWS);
    assert_eq!(view(&window), LedgerView::Year);
    let money = money_rows(&mut window);
    assert!(
        money
            .iter()
            .all(|(_, node)| node.padding.top == Val::Rem(chrome::FRAME_PADDING.1)),
        "dressed as the window's frames"
    );
    let rows: Vec<u16> = money.iter().map(|money| money.0).collect();
    assert_eq!(rows, least);
    let window = windowed_ledger(WINDOW_SPLIT_ROWS - 1);
    assert_eq!(view(&window), LedgerView::Table);
}
