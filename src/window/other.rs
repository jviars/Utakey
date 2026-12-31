//! Windows and Linux: a frame of the system's own, and no menu bar.

use crate::menubar::{Command, Menu};

pub fn dress(_row: f32) {}

pub fn shade(_dark: bool) {}

/// Are the windows of other apps dark? Only Windows is asked: a Linux desktop
/// shows the icon it was given with the app.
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

#[cfg(not(windows))]
pub fn dark_outside() -> bool {
    false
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

pub fn picked() -> Vec<Command> {
    Vec::new()
}

pub fn show_menus(_menus: &[Menu]) {}
