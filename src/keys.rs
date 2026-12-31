//! The computer's own keyboard, or the one `harness.rs` plays while it runs
//! the app by itself. Everything that reads keys reads them here.

use std::cell::RefCell;

use macroquad::prelude::*;

#[derive(Default)]
struct Script {
    down: Vec<KeyCode>,
    before: Vec<KeyCode>,
    letters: String,
}

thread_local! {
    static SCRIPT: RefCell<Option<Script>> = const { RefCell::new(None) };
}

/// Take over from the real keyboard for this frame: the keys that are down,
/// and the text they typed.
pub fn play(down: Vec<KeyCode>, letters: String) {
    SCRIPT.with_borrow_mut(|script| {
        let before = script.take().map(|s| s.down).unwrap_or_default();
        *script = Some(Script { down, before, letters });
    });
}

/// give the keyboard back to whoever sits at it
pub fn let_go() {
    SCRIPT.set(None);
}

fn scripted(ask: impl Fn(&Script) -> bool, real: impl Fn() -> bool) -> bool {
    SCRIPT.with_borrow(|script| script.as_ref().map(ask)).unwrap_or_else(real)
}

pub fn down(key: KeyCode) -> bool {
    scripted(|s| s.down.contains(&key), || is_key_down(key))
}

pub fn pressed(key: KeyCode) -> bool {
    scripted(|s| s.down.contains(&key) && !s.before.contains(&key), || is_key_pressed(key))
}

pub fn released(key: KeyCode) -> bool {
    scripted(|s| !s.down.contains(&key) && s.before.contains(&key), || is_key_released(key))
}

/// Cmd on a Mac, Ctrl elsewhere
pub fn command() -> bool {
    down(KeyCode::LeftSuper) || down(KeyCode::RightSuper) || down(KeyCode::LeftControl)
}

pub fn shift() -> bool {
    down(KeyCode::LeftShift) || down(KeyCode::RightShift)
}

/// a key by its name, or the letter on it
pub fn called(name: &str) -> Option<KeyCode> {
    Some(match name.to_ascii_lowercase().as_str() {
        "space" => KeyCode::Space,
        "tab" => KeyCode::Tab,
        "escape" => KeyCode::Escape,
        "enter" => KeyCode::Enter,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "home" => KeyCode::Home,
        "shift" => KeyCode::LeftShift,
        "backspace" => KeyCode::Backspace,
        "comma" => KeyCode::Comma,
        "period" => KeyCode::Period,
        letter if letter.len() == 1 => return of(letter.chars().next()?.to_ascii_uppercase()),
        _ => return None,
    })
}

/// the key a letter or a digit is on
pub fn of(letter: char) -> Option<KeyCode> {
    const LETTERS: [KeyCode; 26] = [
        KeyCode::A, KeyCode::B, KeyCode::C, KeyCode::D, KeyCode::E, KeyCode::F, KeyCode::G, KeyCode::H, KeyCode::I, KeyCode::J, KeyCode::K, KeyCode::L, KeyCode::M,
        KeyCode::N, KeyCode::O, KeyCode::P, KeyCode::Q, KeyCode::R, KeyCode::S, KeyCode::T, KeyCode::U, KeyCode::V, KeyCode::W, KeyCode::X, KeyCode::Y, KeyCode::Z,
    ];
    const DIGITS: [KeyCode; 10] = [
        KeyCode::Key0, KeyCode::Key1, KeyCode::Key2, KeyCode::Key3, KeyCode::Key4, KeyCode::Key5, KeyCode::Key6, KeyCode::Key7, KeyCode::Key8, KeyCode::Key9,
    ];
    match letter {
        'A'..='Z' => Some(LETTERS[letter as usize - 'A' as usize]),
        '0'..='9' => Some(DIGITS[letter as usize - '0' as usize]),
        _ => None,
    }
}

/// the text typed since the last frame, without arrows and the like, which
/// macOS sends as letters from a private range
pub fn letters() -> String {
    let real: String = std::iter::from_fn(get_char_pressed).collect();
    let text = SCRIPT.with_borrow_mut(|s| s.as_mut().map(|s| std::mem::take(&mut s.letters))).unwrap_or(real);
    text.chars().filter(|c| !command() && !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(c)).collect()
}
