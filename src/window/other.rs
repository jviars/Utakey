//! Windows and Linux: a frame of the system's own, and no menu bar.

use crate::menubar::{Command, Menu};

pub fn dress(_row: f32) {}

pub fn shade(_dark: bool) {}

pub fn lights() -> f32 {
    0.0
}

pub fn keep(_top: f32, _held: bool, _shown: f32) {}

pub fn fills_screen() -> Option<bool> {
    None
}

pub fn picked() -> Vec<Command> {
    Vec::new()
}

pub fn show_menus(_menus: &[Menu]) {}
