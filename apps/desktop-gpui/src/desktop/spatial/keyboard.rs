//! A keyboard on screen for the gamepad, in the page itself, after NuvioDeck's `InAppOsk.kt`
//! (GPL-3.0, <https://github.com/kllakm/NuvioDeck>).
//!
//! The one of Windows opens when it likes and takes the window's focus, and with it the gamepad.
//! This one never has the focus: that stays with the text field, and the buttons come here while
//! the keyboard is open.
use super::{hints::Glyph, *};
use crate::{
    desktop::controller_sounds::{Sound, play},
    locale::tr,
};
use gpui::{EntityInputHandler, FontWeight, MouseButton, Role, div, prelude::*, rgba};
use unicode_segmentation::UnicodeSegmentation;

const LETTERS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm,.-"];
const SYMBOLS: [&str; 4] = ["!@#$%^&*()", "-_=+[]{}\\/", ":;\"'<>?,.@", "~`|€£¥°¿¡…"];
/// The keys under the letters, with how many letters wide each is.
const BOTTOM: [(Key, usize); 7] = [
    (Key::Shift, 1),
    (Key::Symbols, 1),
    (Key::Left, 1),
    (Key::Space, 3),
    (Key::Right, 1),
    (Key::Backspace, 1),
    (Key::Submit, 2),
];
const COLUMNS: usize = 10;
const ROWS: usize = LETTERS.len() + 1;
const GAP: f32 = 7.;
/// How much of a long text is shown before the caret.
const SHOWN: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Letter(char),
    Shift,
    Symbols,
    Left,
    Right,
    Space,
    Backspace,
    Submit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Shift {
    #[default]
    Off,
    /// For one letter.
    Once,
    Lock,
}

struct Open {
    field: Field,
    row: usize,
    /// Counted in letters, also on the bottom row, so that up and down go straight.
    column: usize,
    shift: Shift,
    symbols: bool,
}
impl Open {
    fn new(field: Field) -> Self {
        Self {
            field,
            row: 1,
            column: 4,
            shift: Shift::Off,
            symbols: false,
        }
    }

    fn letter(&self, row: usize, column: usize) -> Key {
        let rows = if self.symbols { SYMBOLS } else { LETTERS };
        let letter = rows[row].chars().nth(column).unwrap_or(' ');
        let upper = !self.symbols && self.shift != Shift::Off;
        Key::Letter(if upper {
            letter.to_ascii_uppercase()
        } else {
            letter
        })
    }

    /// Which of the bottom keys is at this column, and where that one begins and ends.
    fn bottom(column: usize) -> (Key, std::ops::Range<usize>) {
        let mut from = 0;
        for (key, width) in BOTTOM {
            if column < from + width {
                return (key, from..from + width);
            }
            from += width;
        }
        (Key::Submit, COLUMNS - 2..COLUMNS)
    }

    fn selected(&self) -> Key {
        if self.row < LETTERS.len() {
            self.letter(self.row, self.column)
        } else {
            Self::bottom(self.column).0
        }
    }

    /// Sideways it goes round. Returns whether another key is chosen.
    fn step(&mut self, way: Direction) -> bool {
        let wide = if self.row < LETTERS.len() {
            self.column..self.column + 1
        } else {
            Self::bottom(self.column).1
        };
        match way {
            Direction::Up if self.row == 0 => return false,
            Direction::Up => self.row -= 1,
            Direction::Down if self.row + 1 == ROWS => return false,
            Direction::Down => self.row += 1,
            Direction::Left => self.column = wide.start.checked_sub(1).unwrap_or(COLUMNS - 1),
            Direction::Right => self.column = wide.end % COLUMNS,
        }
        true
    }

    fn turn_shift(&mut self) {
        self.shift = match self.shift {
            Shift::Off => Shift::Once,
            Shift::Once => Shift::Lock,
            Shift::Lock => Shift::Off,
        };
    }
}

#[derive(Default)]
pub(in crate::desktop) struct Keyboard(Option<Open>);
impl Keyboard {
    /// Returns whether it was open.
    pub(in crate::desktop) fn close(&mut self) -> bool {
        self.0.take().is_some()
    }
    /// The focus went from this field.
    pub(in crate::desktop) fn left(&mut self, field: Field) {
        self.0.take_if(|open| open.field == field);
    }
}

/// Secrets are left to a real keyboard. The ones over the player have keys of their own.
fn takes(field: Field) -> bool {
    let over_player = matches!(
        field,
        Field::PlaybackPartyMessage | Field::SegmentStart | Field::SegmentEnd
    );
    !over_player && !Fields::protected(field)
}

/// What Enter does there is what somebody wants who is ready. Elsewhere the page has a button for it.
fn submits(field: Field) -> bool {
    matches!(field, Field::Search | Field::PartyMessage)
}

/// What a button of the gamepad stands for while the keyboard is open.
fn button(pad: Pad) -> Option<Key> {
    Some(match pad {
        Pad::Menu => Key::Backspace,
        Pad::Search => Key::Space,
        Pad::Tab { forward: false } => Key::Left,
        Pad::Tab { forward: true } => Key::Right,
        Pad::Page { up: true } => Key::Symbols,
        Pad::Shift => Key::Shift,
        Pad::Navigation => Key::Submit,
        _ => return None,
    })
}

impl Desktop {
    fn open_keyboard(&self) -> Option<&Open> {
        let open = self.keyboard.0.as_ref();
        open.filter(|open| self.fields.focus == Some(open.field))
    }
    pub(in crate::desktop) fn has_keyboard(&self) -> bool {
        self.open_keyboard().is_some()
    }
    /// For the field that is written in. Returns whether it is open now.
    pub(super) fn show_keyboard(&mut self) -> bool {
        let Some(field) = self.fields.focus.filter(|field| takes(*field)) else {
            return false;
        };
        if !self.has_keyboard() {
            self.keyboard.0 = Some(Open::new(field));
        }
        true
    }
    pub(super) fn can_show_keyboard(&self) -> bool {
        self.fields.focus.is_some_and(takes)
    }
}

impl Player {
    /// A button of the gamepad while the keyboard is open, which takes all of them.
    pub(super) fn keyboard_pad(&mut self, pad: Pad, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.app().keyboard.0.as_mut() else {
            return;
        };
        match pad {
            Pad::Move(way) => {
                if open.step(way) {
                    play(Sound::Navigate, cx);
                }
            }
            Pad::Accept => {
                let key = open.selected();
                self.press_screen_key(key, window, cx);
            }
            Pad::Back => {
                play(Sound::Back, cx);
                self.app().keyboard.close();
            }
            _ => {
                if let Some(key) = button(pad) {
                    self.press_screen_key(key, window, cx);
                }
            }
        }
        cx.notify();
    }

    fn press_screen_key(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        let sound = match key {
            Key::Letter(_) | Key::Space | Key::Submit => Sound::Select,
            Key::Backspace => Sound::Back,
            _ => Sound::Navigate,
        };
        play(sound, cx);
        let a = self.app();
        let Some(field) = a.open_keyboard().map(|open| open.field) else {
            return;
        };
        let Some(open) = a.keyboard.0.as_mut() else { return };
        match key {
            Key::Shift => open.turn_shift(),
            Key::Symbols => open.symbols = !open.symbols,
            Key::Letter(letter) => {
                if open.shift == Shift::Once {
                    open.shift = Shift::Off;
                }
                self.replace_text_in_range(None, letter.encode_utf8(&mut [0; 4]), window, cx);
            }
            Key::Space => self.replace_text_in_range(None, " ", window, cx),
            Key::Left => self.edit_key(field, "left", cx),
            Key::Right => self.edit_key(field, "right", cx),
            Key::Backspace => self.edit_key(field, "backspace", cx),
            Key::Submit => {
                a.keyboard.close();
                if submits(field) {
                    // The key goes through the window, which is busy with this view now.
                    window.defer(cx, |window, cx| {
                        input::press("enter", window, cx);
                    });
                }
            }
        }
        cx.notify();
    }

    fn edit_key(&mut self, field: Field, key: &str, cx: &mut Context<Self>) {
        let fields = &mut self.app().fields;
        let before = fields.get(field).to_owned();
        fields.command(field, key, false, false, cx);
        if before != self.app().fields.get(field) {
            self.text_edited(field, cx);
        }
    }
}

/// The text with the caret, which the keyboard may cover in its field.
fn written(field: Field, a: &Desktop) -> Div {
    let text = a.fields.get(field);
    let (caret, _) = super::super::edit::normalized(text, a.fields.selection.clone());
    // One line, also of a text with several.
    let line = |part: &str| part.replace(char::is_control, " ");
    let (before, after) = (&text[..caret.end], &text[caret.end..]);
    let cut = before.grapheme_indices(true).rev().nth(SHOWN - 1);
    let before = cut.map_or_else(|| line(before), |(at, _)| format!("…{}", line(&before[at..])));
    let after: String = after.graphemes(true).take(SHOWN).collect();
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .items_center()
        .whitespace_nowrap()
        .text_size(px(16.))
        .line_height(px(22.))
        .child(before)
        .child(div().flex_none().w(px(2.)).h(px(20.)).bg(rgb(0x4da3ff)))
        .child(line(&after))
}

fn face(key: Key, field: Field, open: &Open, cx: &App) -> (gpui::SharedString, Option<Glyph>) {
    match key {
        Key::Letter(letter) => (letter.to_string().into(), None),
        Key::Shift => ("Shift".into(), Some(Glyph::Stick)),
        Key::Symbols => {
            let label = if open.symbols { "ABC" } else { "#+=" };
            (label.into(), Some(Glyph::Trigger))
        }
        Key::Left => ("<".into(), Some(Glyph::LeftBumper)),
        Key::Right => (">".into(), Some(Glyph::RightBumper)),
        Key::Space => ("Space".into(), Some(Glyph::Y)),
        Key::Backspace => ("Del".into(), Some(Glyph::X)),
        Key::Submit => (done(field, cx).into(), Some(Glyph::Menu)),
    }
}
fn done(field: Field, cx: &App) -> &'static str {
    match field {
        Field::Search => tr(cx, "compose_nav_search", "Search"),
        Field::PartyMessage => tr(cx, "party_chat_send", "Send"),
        _ => tr(cx, "action_done", "Done"),
    }
}
fn spoken(key: Key, face: &gpui::SharedString) -> gpui::SharedString {
    match key {
        Key::Left => "Move the caret left".into(),
        Key::Right => "Move the caret right".into(),
        Key::Backspace => "Backspace".into(),
        Key::Symbols => "Symbols".into(),
        _ => face.clone(),
    }
}

pub(in crate::desktop) fn overlay(
    a: &Desktop,
    window: &Window,
    cx: &Context<Player>,
) -> Option<Stateful<Div>> {
    let open = a.open_keyboard()?;
    let view = window.viewport_size();
    let width = (f32::from(view.width) - 32.).min(940.);
    let inner = width - 36.;
    let unit = (inner - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
    // In a low window the field stays in sight.
    let height = (f32::from(view.height) * 0.075).clamp(34., 50.);
    let ring = shell::colors(a).focus_ring.to_rgb_u32();
    let key_view = |key: Key, at: (usize, usize), wide: usize| {
        let (label, sign) = face(key, open.field, open, cx);
        let chosen = open.row == at.0 && (at.1..at.1 + wide).contains(&open.column);
        let on = match key {
            Key::Shift => open.shift != Shift::Off,
            Key::Symbols => open.symbols,
            _ => false,
        };
        let ground = if chosen {
            0xffffff38
        } else if on {
            0xffffff29
        } else {
            0xffffff14
        };
        let size = if matches!(key, Key::Letter(_)) { 17. } else { 13. };
        div()
            .id(("screen-key", at.0 * COLUMNS + at.1))
            .role(Role::Button)
            .aria_label(spoken(key, &label))
            .cursor_pointer()
            .flex_none()
            .w(px(unit * wide as f32 + GAP * (wide - 1) as f32))
            .h(px(height))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .rounded(px(10.))
            .bg(rgba(ground))
            .border_2()
            .border_color(if chosen { rgb(ring) } else { rgba(0) })
            .text_size(px(size))
            .font_weight(FontWeight::SEMIBOLD)
            .when(!chosen, |view| view.hover(|view| view.bg(rgba(0xffffff29))))
            .child(label)
            // Locked, not for one letter.
            .when(key == Key::Shift && open.shift == Shift::Lock, |view| {
                view.underline()
            })
            .children(
                sign.filter(|_| a.spatial.is_pad() && unit > 64.)
                    .map(hints::glyph),
            )
            .on_click(cx.listener(move |v, _, window, cx| v.press_screen_key(key, window, cx)))
    };
    let line = || div().flex().gap(px(GAP));
    let letters = (0..LETTERS.len()).map(|row| {
        line().children((0..COLUMNS).map(|column| key_view(open.letter(row, column), (row, column), 1)))
    });
    let mut from = 0;
    let bottom = line().children(BOTTOM.map(|(key, wide)| {
        let at = (LETTERS.len(), from);
        from += wide;
        key_view(key, at, wide)
    }));
    let legend = |sign, text: &'static str| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(12.))
            .child(hints::glyph(sign))
            .child(text)
    };
    let header = div()
        .flex()
        .items_center()
        .gap(px(14.))
        .h(px(42.))
        .px(px(14.))
        .rounded(px(12.))
        .bg(rgba(0xffffff0f))
        .child(written(open.field, a))
        .when(a.spatial.is_pad(), |header| {
            header
                .child(legend(Glyph::A, "Type"))
                .child(legend(Glyph::B, tr(cx, "action_close", "Close")))
        });
    let panel = div()
        .id("screen-keyboard")
        .occlude()
        .w(px(width))
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(GAP))
        .rounded(px(20.))
        .bg(rgba(0x121318f5))
        .border_1()
        .border_color(rgba(0xffffff24))
        .shadow_lg()
        .text_color(rgb(0xffffff))
        // The field keeps the focus under a pointer, too.
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_mouse_down_out(cx.listener(|v, _, _, cx| {
            if v.app().keyboard.close() {
                cx.notify();
            }
        }))
        .child(header)
        .children(letters)
        .child(bottom);
    Some(
        div()
            .id("screen-keyboard-place")
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(16.))
            .flex()
            .justify_center()
            .child(panel),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_are_whole() {
        for row in LETTERS.iter().chain(&SYMBOLS) {
            assert_eq!(row.chars().count(), COLUMNS, "{row}");
        }
        assert_eq!(BOTTOM.iter().map(|(_, wide)| wide).sum::<usize>(), COLUMNS);
    }

    #[test]
    fn the_arrows_reach_every_key() {
        let mut open = Open::new(Field::Search);
        assert_eq!(open.selected(), Key::Letter('t'));
        open.step(Direction::Down);
        assert_eq!(open.selected(), Key::Letter('g'));
        open.step(Direction::Down);
        open.step(Direction::Down);
        assert_eq!(open.selected(), Key::Space);
        assert!(!open.step(Direction::Down), "it ends there");
        open.step(Direction::Right);
        assert_eq!(open.selected(), Key::Right, "a wide key is one step");
        open.step(Direction::Right);
        open.step(Direction::Right);
        assert_eq!(open.selected(), Key::Submit);
        open.step(Direction::Right);
        assert_eq!(open.selected(), Key::Shift, "it goes round");
        open.step(Direction::Left);
        assert_eq!(open.selected(), Key::Submit);
        for _ in 0..ROWS - 1 {
            assert!(open.step(Direction::Up));
        }
        assert!(!open.step(Direction::Up));
        assert_eq!(open.selected(), Key::Letter('0'));
    }

    #[test]
    fn shift_goes_from_one_letter_to_all_to_none() {
        let mut open = Open::new(Field::Search);
        open.turn_shift();
        assert_eq!((open.shift, open.selected()), (Shift::Once, Key::Letter('T')));
        open.turn_shift();
        assert_eq!(open.shift, Shift::Lock);
        open.symbols = true;
        assert_eq!(open.selected(), Key::Letter('['), "symbols have one case");
        open.turn_shift();
        assert_eq!(open.shift, Shift::Off);
    }

    #[test]
    fn secrets_are_not_shown() {
        for field in [
            Field::Password,
            Field::Pin,
            Field::SettingSecret,
            Field::MetadataKey,
        ] {
            assert!(!takes(field), "{field:?}");
        }
        assert!(takes(Field::Search) && takes(Field::SettingsSearch));
    }
}
