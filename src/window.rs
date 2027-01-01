//! The window itself, beyond what macroquad gives. The app draws right up to
//! the top edge, and there is no title bar. On a Mac the three coloured buttons
//! are in line with its own, and there is a menu bar; on Windows and Linux it
//! draws three quiet buttons itself.

mod buttons;
#[cfg(any(test, not(any(target_os = "macos", windows))))]
mod edges;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as system;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as system;

#[cfg(not(any(target_os = "macos", windows)))]
mod other;
#[cfg(not(any(target_os = "macos", windows)))]
use other as system;
#[cfg(not(any(target_os = "macos", windows)))]
mod x11;
#[cfg(not(any(target_os = "macos", windows)))]
mod drops;
#[cfg(any(all(test, unix), not(any(target_os = "macos", windows))))]
mod addresses;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use crate::menubar::{Command, Menu};
pub use buttons::{Button, Buttons, TAKE};

/// Do this once, when the first picture is on the way. `row` is how far down
/// the middle of the coloured buttons goes.
pub fn dress(row: f32) {
    if !crate::harness::is_running() {
        system::dress(row);
    }
}

/// is this the app you are using right now?
pub fn in_front() -> bool {
    crate::harness::is_running() || system::in_front()
}

/// what the system draws of the window goes with a page this dark
pub fn shade(dark: bool) {
    if !crate::harness::is_running() {
        system::shade(dark);
    }
}

/// is the computer itself set to dark?
pub fn dark_outside() -> bool {
    if crate::harness::is_running() {
        return std::env::var_os("UTAKEY_DARK").is_some();
    }
    system::dark_outside()
}

/// how much of the left end of the top row the coloured buttons take, or 0
pub fn lights() -> f32 {
    if crate::harness::is_running() {
        return std::env::var("UTAKEY_LIGHTS").ok().and_then(|w| w.parse().ok()).unwrap_or(0.0);
    }
    system::lights()
}

/// The buttons to draw at the right end of the top row, where the system has
/// none of its own
pub fn buttons() -> Option<Buttons> {
    if crate::harness::is_running() {
        // which of them the mouse is on, or none of them
        let over = std::env::var("UTAKEY_BUTTONS").ok()?;
        let over = Button::ALL.into_iter().find(|button| format!("{button:?}").eq_ignore_ascii_case(&over));
        return Some(Buttons { over, held: false, large: false });
    }
    system::buttons()
}

/// how much of the right end of the top row they take, or 0
pub fn taken() -> f32 {
    if buttons().is_some() { TAKE } else { 0.0 }
}

/// Once a frame. `held` says that pressing where the mouse is now is for the
/// app; on the rest of the top row it moves the window. `shown` is how much
/// of the coloured buttons there is to see, 0..1.
pub fn keep(top: f32, held: bool, shown: f32) {
    if !crate::harness::is_running() {
        system::keep(top, held, shown);
    }
}

/// Was the mouse pressed on something of the window itself, a button or an
/// edge? Then it is not for the page.
pub fn has_hold() -> bool {
    !crate::harness::is_running() && system::has_hold()
}

/// what the mouse looks like where it is, if that is an edge to pull at
pub fn edge() -> Option<macroquad::miniquad::CursorIcon> {
    if crate::harness::is_running() { None } else { system::edge() }
}

/// does the window need a line around it, since the system draws nothing there?
pub fn outlined() -> bool {
    !crate::harness::is_running() && system::outlined()
}

/// how large it is, as the system counts when it makes the next one
pub fn size() -> (i32, i32) {
    // only a Mac makes windows in points; the others count pixels
    let scale = if cfg!(target_os = "macos") { 1.0 } else { macroquad::prelude::screen_dpi_scale() };
    let of = |points: f32| (points * scale).round() as i32;
    (of(macroquad::prelude::screen_width()), of(macroquad::prelude::screen_height()))
}

/// could a window have been this large, and be used?
pub fn fits((w, h): (i32, i32)) -> bool {
    (500..=16000).contains(&w) && (400..=10000).contains(&h)
}

/// does the window fill the screen? None where only the app itself knows
pub fn fills_screen() -> Option<bool> {
    if crate::harness::is_running() { None } else { system::fills_screen() }
}

/// the whole screen for the window, or the window as it was
pub fn fill_screen(on: bool) {
    // a picture is taken in a window of a certain size
    if !crate::harness::is_running() {
        system::fill_screen(on);
    }
}

/// Where a window begins and how long it is, one way or the other, in a screen
/// that begins and is as long as this: as asked, or as near to that as there is
/// room.
#[cfg(any(target_os = "macos", windows, test))]
fn along<T: Copy + PartialOrd + std::ops::Add<Output = T> + std::ops::Sub<Output = T>>(at: T, long: T, from: T, whole: T) -> (T, T) {
    let long = if long > whole { whole } else { long };
    let last = from + whole - long;
    (if at < from { from } else if at > last { last } else { at }, long)
}

/// the screen doesn't go dark by itself while this is on
pub fn stay_awake(on: bool) {
    static IS_ON: AtomicBool = AtomicBool::new(false);
    if !crate::harness::is_running() && IS_ON.swap(on, Relaxed) != on {
        system::stay_awake(on);
    }
}

/// The files and folders that were let go over the window since the last
/// frame. The graphics library has a way to hear of them as well, but on Windows
/// it never says so, on Linux few file managers speak its words, and nowhere does
/// it know what to do with a folder.
pub fn dropped() -> Vec<PathBuf> {
    if crate::harness::is_running() { Vec::new() } else { system::dropped() }
}

/// what was picked in the menu bar since the last frame
pub fn picked() -> Vec<Command> {
    system::picked()
}

pub fn show_menus(menus: &[Menu]) {
    if !crate::harness::is_running() {
        system::show_menus(menus);
    }
}

#[cfg(target_os = "macos")]
pub fn feign_ime_marked(text: &str) {
    system::feign_ime_marked(text);
}

#[cfg(target_os = "macos")]
pub fn feign_ime_commit(text: &str) {
    system::feign_ime_commit(text);
}

#[cfg(target_os = "macos")]
pub fn feign_ime_cancel() {
    system::feign_ime_cancel();
}

#[cfg(target_os = "macos")]
pub fn feign_key(code: u16, modifiers: u8) {
    system::feign_key(code, modifiers);
}

#[cfg(target_os = "macos")]
pub fn select_input_source(id: &str) -> bool {
    system::select_input_source(id)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_window_stays_on_the_screen() {
        assert_eq!(super::along(100, 800, 0, 1920), (100, 800));
        assert_eq!(super::along(1500, 800, 0, 1920), (1120, 800));
        assert_eq!(super::along(-50, 3000, 20, 1000), (20, 1000));
    }
}
