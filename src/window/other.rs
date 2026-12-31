//! Linux: a frame of the system's own, and no menu bar.

use super::Buttons;
use crate::menubar::{Command, Menu};

pub fn dress(_row: f32) {}

pub fn shade(_dark: bool) {}

/// Are the windows of other apps dark? To ask is to run a program, so that is done on
/// the side, and the answer is there the next time.
pub fn dark_outside() -> bool {
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    static DARK: AtomicBool = AtomicBool::new(false);
    static ASKING: AtomicBool = AtomicBool::new(false);
    if !ASKING.swap(true, Relaxed) {
        std::thread::spawn(|| {
            let mut ask = Command::new("gsettings");
            let said = ask.args(["get", "org.gnome.desktop.interface", "color-scheme"]).stdin(Stdio::null()).stderr(Stdio::null()).output();
            // where there is no such program, there is nothing to ask again
            if let Ok(said) = said {
                DARK.store(String::from_utf8_lossy(&said.stdout).contains("dark"), Relaxed);
                ASKING.store(false, Relaxed);
            }
        });
    }
    DARK.load(Relaxed)
}

pub fn lights() -> f32 {
    0.0
}

pub fn buttons() -> Option<Buttons> {
    None
}

pub fn keep(_top: f32, _held: bool, _shown: f32) {}

/// not asked, since a window behind others isn't slowed down there
pub fn in_front() -> bool {
    true
}

pub fn fills_screen() -> Option<bool> {
    None
}

pub fn fill_screen(on: bool) {
    macroquad::miniquad::window::set_fullscreen(on);
}

/// A Linux desktop is asked through a program that holds the screen for as long
/// as the one it runs. That one waits for words from here, and there are none:
/// it ends when it is let go of, or with this app.
pub fn stay_awake(on: bool) {
    use std::process::{Child, Command, Stdio};
    use std::sync::Mutex;
    static HOLDS: Mutex<Option<Child>> = Mutex::new(None);
    let Ok(mut holds) = HOLDS.lock() else { return };
    if let Some(mut held) = holds.take() {
        drop(held.stdin.take());
        let _ = held.wait();
    }
    if on {
        let mut ask = Command::new("systemd-inhibit");
        ask.args(["--what=idle", "--who=Utakey", "--why=Music is playing", "cat"]);
        *holds = ask.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok();
    }
}

pub fn picked() -> Vec<Command> {
    Vec::new()
}

pub fn show_menus(_menus: &[Menu]) {}
