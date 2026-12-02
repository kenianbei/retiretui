//! The picker's query row: the text typed, the keys that edit it, a paste,
//! and the line it is drawn as.

use bevy_ecs::prelude::{Bundle, Component, Entity, On, Query, ResMut, With, World};
use bevy_ecs::system::SystemParam;
use bevy_input::keyboard::KeyboardInput;
use bevy_input_focus::FocusedInput;
use plurimus::core::ratatui_core::text::{Line, Span};
use plurimus::term::{KeyModifiers, PasteMessage};
use plurimus::widgets::{TextInput, TextInputAction, TextInputKeys};

use super::Picking;
use crate::layout::fixed;
use crate::theme::{Theme, say, text};

pub const PROMPT: &str = "> ";
const CARET: &str = "█";

/// The query row: the text typed, held by a field that never takes the
/// keyboard.
#[derive(Component)]
pub(super) struct Field;

/// The query row as it opens, `query` already typed.
pub(super) fn field(query: String) -> impl Bundle {
    (
        Field,
        TextInput::new(query),
        query_keys(),
        fixed(1.0),
        text(),
    )
}

/// The query's keys without the selecting ones: the query row draws no
/// selection.
fn query_keys() -> TextInputKeys {
    let mut keys = TextInputKeys::default();
    keys.0.retain(|(_, action)| {
        !matches!(
            action,
            TextInputAction::SelectLeft
                | TextInputAction::SelectRight
                | TextInputAction::SelectWordLeft
                | TextInputAction::SelectWordRight
                | TextInputAction::SelectHome
                | TextInputAction::SelectEnd
                | TextInputAction::SelectAll
        )
    });
    keys
}

#[derive(SystemParam)]
pub(super) struct QueryRow<'w, 's> {
    fields: Query<'w, 's, (&'static mut TextInput, &'static TextInputKeys), With<Field>>,
}

impl QueryRow<'_, '_> {
    /// Types `input` into the query; answers whether the query took it.
    pub(super) fn type_key(
        &mut self,
        input: &KeyboardInput,
        held: KeyModifiers,
        picking: &mut ResMut<Picking>,
    ) -> bool {
        let Ok((mut field, keys)) = self.fields.single_mut() else {
            return false;
        };
        if !field.handle(keys, input, held) {
            return false;
        }
        follow(picking, &field);
        true
    }
}

/// Takes the field's text as the query where it differs, leaving the
/// picker unchanged where it does not.
fn follow(picking: &mut ResMut<Picking>, field: &TextInput) {
    if field.value() != picking.query {
        field.value().clone_into(&mut picking.query);
        picking.is_stale = true;
    }
}

/// A paste goes into the query, whose field never holds the keyboard.
pub(super) fn handle_paste(
    mut paste: On<FocusedInput<PasteMessage>>,
    mut fields: Query<&mut TextInput, With<Field>>,
    mut picking: ResMut<Picking>,
) {
    let Ok(mut field) = fields.single_mut() else {
        return;
    };
    paste.propagate(false);
    field.paste(&paste.input.0);
    follow(&mut picking, &field);
}

/// The query row says the same line twice: as a paragraph for the
/// terminal, where the covering frame clears what bevy's text would draw
/// beneath it, and as that text for the window.
pub(super) fn draw_query(world: &mut World, query: String, theme: &Theme) {
    let typed = Line::from(vec![
        Span::styled(PROMPT, theme.dimmed()),
        Span::raw(query),
        Span::styled(CARET, theme.accented()),
    ]);
    let Ok(field) = world.query_filtered::<Entity, With<Field>>().single(world) else {
        return;
    };
    say(&mut world.commands(), field, typed, theme);
}
