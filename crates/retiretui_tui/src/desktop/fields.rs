//! Text fields in the window: upstream's text input, which bevy edits and
//! draws itself, its caret and selection in the accent; a form's dressed
//! as a box ringed in the accent while it holds the keyboard, the brackets
//! the terminal draws around it giving it their cells. Ctrl+V elsewhere -
//! a picker's query - pastes the system clipboard as a terminal does.

use bevy_app::{App, PreUpdate, Update};
use bevy_clipboard::{Clipboard, ClipboardRead};
use bevy_ecs::change_detection::{DetectChanges, Ref};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Add, Commands, Entity, IntoScheduleConfigs, On, Query, Res, ResMut, With};
use bevy_input::InputSystems;
use bevy_input::keyboard::{Key, KeyCode, KeyboardInput};
use bevy_input_focus::{InputFocus, InputFocusSystems};
use bevy_ui::{BorderColor, Node, Overflow, Val};
use plurimus::bui::bevy_text::TextCursorStyle;
use plurimus::bui::bevy_ui_widgets::TextInput as FieldInput;
use plurimus::term::{HeldModifiers, KeyModifiers, PasteMessage};

use bevy_text::LineHeight;

use super::CELL;
use super::chrome::{HAIRLINE_PX, box_in};
use crate::edit::{Bracket, TextField};
use crate::theme::{Repainted, Theme};

pub fn plugin(app: &mut App) {
    app.add_observer(box_the_form_s_field);
    app.add_observer(blank_the_bracket);
    app.add_systems(Update, (paint_carets, ring_fields).in_set(Repainted));
    app.add_systems(
        PreUpdate,
        paste_beside_fields
            .after(InputSystems)
            .before(InputFocusSystems::Dispatch),
    );
}

/// What a paste is asked for with: the command key and V, as upstream's
/// field reads them.
const PASTE_HELD: KeyModifiers = if cfg!(target_os = "macos") {
    KeyModifiers::none().with_super_key(true)
} else {
    KeyModifiers::none().with_ctrl(true)
};

/// Whether `input` asks for a paste: V by its character, or by its key on
/// a layout whose V types none.
fn is_paste(input: &KeyboardInput, held: KeyModifiers) -> bool {
    let is_v = match &input.logical_key {
        Key::Character(typed) if typed.is_ascii() => typed.eq_ignore_ascii_case("v"),
        Key::Character(_) => input.key_code == KeyCode::KeyV,
        _ => false,
    };
    is_v && held == PASTE_HELD && input.state.is_pressed()
}

/// A paste asked for where no upstream field holds the keyboard - a
/// picker's query - takes the system clipboard as the terminal's bracketed
/// paste arrives, for plurimus to hand the focused widget this frame. A
/// field pastes for itself, and would take a message too.
fn paste_beside_fields(
    mut keys: MessageReader<KeyboardInput>,
    held: HeldModifiers,
    (focus, fields): (Res<InputFocus>, Query<(), With<FieldInput>>),
    mut clipboard: ResMut<Clipboard>,
    mut pastes: MessageWriter<PasteMessage>,
) {
    let held = held.get();
    let is_asked = keys
        .read()
        .fold(false, |is_asked, input| is_asked | is_paste(input, held));
    if !is_asked || !is_beside_fields(&focus, &fields) {
        return;
    }
    if let ClipboardRead::Ready(Ok(text)) = clipboard.fetch_text() {
        pastes.write(PasteMessage(text));
    }
}

fn is_beside_fields(focus: &InputFocus, fields: &Query<(), With<FieldInput>>) -> bool {
    focus.get().is_some_and(|held| !fields.contains(held))
}

/// A bracket keeps no cells in the window: its input, which shares the
/// row, grows into them. A word of a sentence stays.
fn blank_the_bracket(added: On<Add<Bracket>>, mut brackets: Query<(&Bracket, &mut Node)>) {
    if let Ok((bracket, mut node)) = brackets.get_mut(added.entity)
        && bracket.is_bracket()
    {
        node.width = Val::ZERO;
        node.overflow = Overflow::clip();
    }
}

/// A field's border: the accent while it holds the keyboard.
fn ring_fields(
    focus: Res<InputFocus>,
    theme: Res<Theme>,
    fields: Query<(Entity, Ref<TextField>)>,
    mut commands: Commands,
) {
    for (field, dressed) in &fields {
        if !focus.is_changed() && !theme.is_changed() && !dressed.is_added() {
            continue;
        }
        let is_held = focus.get() == Some(field);
        let ring = theme.ink(theme.edge(is_held));
        commands.entity(field).insert(BorderColor::all(ring));
    }
}

/// A form field's line: a cell less the hairline above and below it. A
/// line taller than the box never fits its caret, and upstream's field,
/// revealing the caret every layout, then flips between the line's top and
/// bottom, a frame at each.
const FIELD_LINE: LineHeight = LineHeight::Px(CELL.y - 2.0 * HAIRLINE_PX);

fn box_the_form_s_field(added: On<Add<TextField>>, mut commands: Commands) {
    commands
        .entity(added.entity)
        .insert(FIELD_LINE)
        .entry::<Node>()
        .or_default()
        .and_modify(|mut node| box_in(&mut node, 1.0));
}

/// The caret and the selection in the accent, the selected text in the
/// ground's colour over it.
fn caret(theme: &Theme) -> TextCursorStyle {
    let accent = theme.ink(theme.accented());
    TextCursorStyle {
        color: accent,
        selection_color: accent,
        unfocused_selection_color: accent,
        selected_text_color: Some(theme.ground()),
        ..TextCursorStyle::default()
    }
}

/// Every field's caret, as it comes and as the theme moves.
fn paint_carets(
    theme: Res<Theme>,
    fields: Query<(Entity, Ref<FieldInput>)>,
    mut commands: Commands,
) {
    for (field, spawned) in &fields {
        if theme.is_changed() || spawned.is_added() {
            commands.entity(field).try_insert(caret(&theme));
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy_ui::UiRect;

    use super::*;
    use crate::desktop::chrome::HAIRLINE;
    use bevy_ecs::prelude::With;

    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use bevy_input::ButtonState;

    use crate::support::{SIZE, headless_app, press_ctrl, typed};

    fn pressed(logical_key: Key, key_code: KeyCode) -> KeyboardInput {
        KeyboardInput {
            key_code,
            logical_key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        }
    }

    #[test]
    fn the_command_key_and_v_ask_for_a_paste_on_any_layout() {
        let v = pressed(typed('v'), KeyCode::KeyV);
        assert!(is_paste(&v, PASTE_HELD));
        assert!(is_paste(&pressed(typed('м'), KeyCode::KeyV), PASTE_HELD));
        assert!(!is_paste(&v, KeyModifiers::none()), "a v typed");
        assert!(!is_paste(&v, PASTE_HELD.with_shift(true)));
        assert!(!is_paste(&pressed(typed('c'), KeyCode::KeyC), PASTE_HELD));
        let released = KeyboardInput {
            state: ButtonState::Released,
            ..v
        };
        assert!(!is_paste(&released, PASTE_HELD));
    }

    #[test]
    fn a_paste_is_sent_only_where_no_field_holds_the_keyboard() {
        let mut world = World::new();
        let field = world.spawn(FieldInput).id();
        let pane = world.spawn_empty().id();
        let mut beside = |held: Option<Entity>| {
            world.insert_resource(held.map(InputFocus::from_entity).unwrap_or_default());
            world
                .run_system_once(
                    |focus: Res<InputFocus>, fields: Query<(), With<FieldInput>>| {
                        is_beside_fields(&focus, &fields)
                    },
                )
                .unwrap()
        };
        assert!(!beside(Some(field)), "the field pastes for itself");
        assert!(beside(Some(pane)));
        assert!(!beside(None));
    }

    #[test]
    fn the_new_plan_form_s_text_fields_are_dressed_for_the_window() {
        let mut app = headless_app(SIZE);
        app.init_resource::<Clipboard>();
        app.add_plugins(plugin);
        press_ctrl(&mut app, typed('n'));
        app.update();
        let world = app.world_mut();
        let boxes: Vec<&Node> = world
            .query_filtered::<&Node, With<TextField>>()
            .iter(world)
            .collect();
        assert!(boxes.len() > 1, "the form's text fields stand");
        assert!(
            boxes
                .iter()
                .all(|node| node.border == UiRect::all(HAIRLINE)),
            "each is a box"
        );
        let lines: Vec<&LineHeight> = world
            .query_filtered::<&LineHeight, With<TextField>>()
            .iter(world)
            .collect();
        assert!(
            lines.iter().all(|&&line| line == FIELD_LINE),
            "each line fits inside its box's hairlines: {lines:?}"
        );
        let blanked: Vec<Val> = world
            .query::<(&Bracket, &Node)>()
            .iter(world)
            .filter(|(bracket, _)| bracket.is_bracket())
            .map(|(_, node)| node.width)
            .collect();
        assert!(!blanked.is_empty(), "the fields have brackets");
        assert!(blanked.iter().all(|&width| width == Val::ZERO));
    }
}
