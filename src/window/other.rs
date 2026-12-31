//! Windows and Linux: a frame of the system's own, and no menu bar.

use crate::menubar::{Command, Menu};

pub fn dress(_row: f32) {}

pub fn shade(_dark: bool) {}

/// Are the windows of other apps dark?
#[cfg(windows)]
pub fn dark_outside() -> bool {
    use std::ffi::c_void;
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(key: isize, path: *const u16, name: *const u16, flags: u32, kind: *mut u32, value: *mut c_void, size: *mut u32) -> i32;
    }
    const CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    const NUMBER: u32 = 0x10;
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let path = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let name = wide("AppsUseLightTheme");
    let (mut light, mut size) = (1u32, 4u32);
    // SAFETY: both texts end in 0, and `size` is that of `light`
    let found = unsafe { RegGetValueW(CURRENT_USER, path.as_ptr(), name.as_ptr(), NUMBER, std::ptr::null_mut(), (&raw mut light).cast(), &mut size) };
    found == 0 && light == 0
}

/// The same of a Linux desktop. To ask is to run a program, so that is done on
/// the side, and the answer is there the next time.
#[cfg(not(windows))]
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

pub fn keep(_top: f32, _held: bool, _shown: f32) {}

/// not asked, since a window behind others isn't slowed down there
pub fn in_front() -> bool {
    true
}

pub fn fills_screen() -> Option<bool> {
    None
}

#[cfg(windows)]
pub fn stay_awake(on: bool) {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetThreadExecutionState(what: u32) -> u32;
    }
    const FROM_NOW_ON: u32 = 0x8000_0000;
    const SYSTEM: u32 = 1;
    const SCREEN: u32 = 2;
    // SAFETY: it takes a number and gives one
    unsafe {
        SetThreadExecutionState(if on { FROM_NOW_ON | SYSTEM | SCREEN } else { FROM_NOW_ON });
    }
}

/// A Linux desktop is asked through a program that holds the screen for as long
/// as the one it runs. That one waits for words from here, and there are none:
/// it ends when it is let go of, or with this app.
#[cfg(not(windows))]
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
