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

/// the text typed since the last frame, without arrows and the like, which
/// macOS sends as letters from a private range
pub fn letters() -> String {
    let real: String = std::iter::from_fn(get_char_pressed).collect();
    let text = SCRIPT.with_borrow_mut(|s| s.as_mut().map(|s| std::mem::take(&mut s.letters))).unwrap_or(real);
    text.chars().filter(|c| !command() && !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(c)).collect()
}
