//! The window itself, beyond what macroquad gives. On a Mac the app draws
//! right up to the top edge, with the three coloured buttons in line with its
//! own, and has a menu bar; elsewhere the system's frame is left as it is.

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as system;

#[cfg(not(target_os = "macos"))]
mod other;
#[cfg(not(target_os = "macos"))]
use other as system;

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use crate::menubar::{Command, Menu};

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

/// Once a frame. `held` says that pressing where the mouse is now is for the
/// app; on the rest of the top row it moves the window. `shown` is how much
/// of the coloured buttons there is to see, 0..1.
pub fn keep(top: f32, held: bool, shown: f32) {
    if !crate::harness::is_running() {
        system::keep(top, held, shown);
    }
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

/// the screen doesn't go dark by itself while this is on
pub fn stay_awake(on: bool) {
    static IS_ON: AtomicBool = AtomicBool::new(false);
    if !crate::harness::is_running() && IS_ON.swap(on, Relaxed) != on {
        system::stay_awake(on);
    }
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
