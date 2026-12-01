//! The Ledger's split in the window, whose frames and margin take rows the
//! terminal's do not.

use bevy_app::App;
use bevy_ecs::prelude::With;
use bevy_ui::{ComputedNode, Node, Val};
use plurimus::core::TerminalSize;
use retiretui_client::ledger::{MONEY_IN, MONEY_OUT, TAX};

use super::{chrome, tabs};
use crate::layout::{TabRow, node_rows};
use crate::ledger::LedgerView;
use crate::nav::Page;
use crate::pane::{FrameRows, Framed};
use crate::support::{
    Headless, ROOMY, headless_app_at, headless_app_dressed, scratch_full_plan, show,
};

/// The shortest window that opens on the year: a 40-row page leaving the
/// money its 27, under 6 rows of tabs, keys and margin.
const WINDOW_SPLIT_ROWS: u16 = 46;

/// The Ledger on a window `rows` tall, in the window's chrome.
fn windowed_ledger(rows: u16) -> Headless {
    let size = TerminalSize::new(ROOMY.cols, rows);
    let mut app = headless_app_dressed(scratch_full_plan(), size, |app| {
        app.add_plugins((chrome::plugin, tabs::plugin));
    });
    show(&mut app, Page::Ledger);
    app
}

fn view(app: &App) -> LedgerView {
    *app.world().resource::<LedgerView>()
}

/// Each money pane's rows inside its frame, and the padding over them.
fn money_rows(app: &mut App) -> [(u16, Val); 3] {
    let frame = app.world().resource::<FrameRows>().0;
    let world = app.world_mut();
    let mut panes = world.query::<(&Framed, &ComputedNode, &Node)>();
    [MONEY_IN, MONEY_OUT, TAX].map(|title| {
        let (_, computed, node) = panes
            .iter(world)
            .find(|(framed, ..)| framed.title == title)
            .unwrap();
        (node_rows(computed).saturating_sub(frame), node.padding.top)
    })
}

#[test]
fn the_shortest_window_split_keeps_the_money_the_terminal_s_keeps() {
    let mut terminal = headless_app_at(scratch_full_plan(), TerminalSize::new(ROOMY.cols, 35));
    show(&mut terminal, Page::Ledger);
    let least = money_rows(&mut terminal).map(|(rows, _)| rows);
    let mut window = windowed_ledger(WINDOW_SPLIT_ROWS);
    assert_eq!(view(&window), LedgerView::Year);
    let money = money_rows(&mut window);
    let dressed = Val::Rem(chrome::FRAME_PADDING.1);
    assert!(money.iter().all(|&(_, top)| top == dressed), "{money:?}");
    let mut tab_rows = window.world_mut().query_filtered::<&Node, With<TabRow>>();
    let tab_row = tab_rows.single(window.world()).unwrap();
    assert_eq!(tab_row.height, Val::Rem(tabs::TAB_ROWS));
    assert_eq!(money.map(|(rows, _)| rows), least);
    window.insert_resource(TerminalSize::new(ROOMY.cols, WINDOW_SPLIT_ROWS - 1));
    window.update();
    assert_eq!(view(&window), LedgerView::Table);
}
