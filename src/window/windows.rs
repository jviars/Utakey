//! The window on Windows. It has no title bar: the page reaches the top edge,
//! and what the bar did is done here. Windows still draws the shadow and the
//! round corners, and still pulls at the edges, since the frame at the other
//! three sides is left as it is.
//!
//! Whatever happens to the window is told to a function of the graphics
//! library. `hear` comes before it, keeps what is about the top row and passes
//! the rest on. It runs between two frames. What makes the window change size
//! must not be done within one, so that is posted, which is a note to be read
//! afterwards.

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::null_mut;

use macroquad::miniquad;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, MonitorFromWindow, ScreenToClient, WindowFromDC, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::Graphics::OpenGL::wglGetCurrentDC;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetDoubleClickTime, GetKeyState, ReleaseCapture, VK_LBUTTON};
use windows_sys::Win32::UI::Shell::{DragFinish, DragQueryFileW, SHAppBarMessage, HDROP, ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{Button, Buttons};
use crate::menubar::{Command, Menu};

/// the least the page can be made
const LEAST: (f32, f32) = (760.0, 520.0);
/// how far down the top edge can be taken hold of to make the window taller
const EDGE: f32 = 5.0;

/// a note to ourselves, and what may be in it
const NOTE: u32 = WM_APP + 0x75;
const DRESS: WPARAM = 0;
const FILL: WPARAM = 1;
const LEAVE: WPARAM = 2;

thread_local! {
    static WINDOW: Cell<HWND> = const { Cell::new(null_mut()) };
    /// who is told after `hear`
    static NEXT: Cell<WNDPROC> = const { Cell::new(None) };
    static DRESSED: Cell<bool> = const { Cell::new(false) };
    /// where the window was before it filled the screen, while it does
    static FILLED: Cell<Option<WINDOWPLACEMENT>> = const { Cell::new(None) };
    /// pixels for every point of ours
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    /// how tall the top row is, whether the mouse is on something in it, and
    /// how much of it there is to see
    static TOP: Cell<f32> = const { Cell::new(0.0) };
    static HELD: Cell<bool> = const { Cell::new(true) };
    static SHOWN: Cell<f32> = const { Cell::new(1.0) };
    static PRESSED: Cell<Option<Button>> = const { Cell::new(None) };
    /// when and where the free part of the row was last pressed
    static LAST: Cell<Option<(i32, i32, i32)>> = const { Cell::new(None) };
    static DARK: Cell<Option<bool>> = const { Cell::new(None) };
    /// what was let go over the window, until somebody asks
    static DROPPED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

pub fn dress(_row: f32) {
    SCALE.set(miniquad::window::dpi_scale());
    // SAFETY: this runs while the window is drawn on, by the thread that made
    // it, and a function of this kind may take the place of another there
    unsafe {
        let window = WindowFromDC(wglGetCurrentDC());
        if window.is_null() {
            return;
        }
        WINDOW.set(window);
        let ours: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT = hear;
        let next = SetWindowLongPtrW(window, GWLP_WNDPROC, ours as *const () as isize);
        // the number is that of a function, or none
        NEXT.set(std::mem::transmute::<isize, WNDPROC>(next));
        PostMessageW(window, NOTE, DRESS, 0);
    }
}

/// is there no title bar right now, and the row at the top does its work?
fn bare() -> bool {
    DRESSED.get() && FILLED.get().is_none()
}

/// what it is told in a note: a point, as pixels one after the other
fn point(at: LPARAM) -> POINT {
    POINT { x: at as i16 as i32, y: (at >> 16) as i16 as i32 }
}

fn note_of(at: POINT) -> LPARAM {
    ((at.y as u16 as u32) << 16 | at.x as u16 as u32) as LPARAM
}

fn wide(window: HWND) -> f32 {
    let mut page = RECT::default();
    // SAFETY: a question about a window that is there
    unsafe { GetClientRect(window, &mut page) };
    page.right as f32 / SCALE.get()
}

/// the button at this place on the page, in pixels
fn button_at(window: HWND, at: POINT) -> Option<Button> {
    let scale = SCALE.get();
    let there = SHOWN.get() > 0.5;
    Button::at(at.x as f32 / scale, at.y as f32 / scale, wide(window), TOP.get()).filter(|_| there && at.y >= 0)
}

/// is this place on the page the free part of the top row?
fn is_free(window: HWND, at: POINT) -> bool {
    bare() && !HELD.get() && (at.y as f32) < TOP.get() * SCALE.get() && button_at(window, at).is_none()
}

/// SAFETY: only Windows calls it, for the window it was given to
unsafe extern "system" fn hear(window: HWND, what: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let on = |at: &mut POINT| _ = ScreenToClient(window, at);
    let pressed = || Button::ALL.into_iter().find(|button| place_of(*button) as WPARAM == w);
    match what {
        NOTE => {
            match w {
                DRESS => put_on(window),
                FILL => fill(window),
                _ => leave(window),
            }
            return 0;
        }
        // how much of the window is page
        WM_NCCALCSIZE if bare() => {
            let page = &mut *(l as *mut RECT);
            let whole = *page;
            let said = DefWindowProcW(window, what, w, l);
            let border = page.left - whole.left;
            page.top = whole.top;
            if IsZoomed(window) != 0 {
                // it is larger than the screen then, by as much as its borders
                page.top += border;
                make_way(window, page);
            }
            return said;
        }
        // what is at this place?
        WM_NCHITTEST if bare() => {
            let said = DefWindowProcW(window, what, w, l);
            if said != HTCLIENT as LRESULT {
                return said;
            }
            let mut at = point(l);
            on(&mut at);
            let (x, edge) = (at.x as f32 / SCALE.get(), EDGE * SCALE.get());
            if (at.y as f32) < edge && IsZoomed(window) == 0 {
                let corner = EDGE * 2.0;
                return if x < corner { HTTOPLEFT } else if x > wide(window) - corner { HTTOPRIGHT } else { HTTOP } as LRESULT;
            }
            // said to be a button of the system's, the middle one offers
            // places for the window
            return button_at(window, at).map_or(said, |button| place_of(button) as LRESULT);
        }
        WM_NCMOUSEMOVE if bare() && pressed().is_some() => {
            // whatever the mouse was on before must hear that it has gone
            let mut at = point(l);
            on(&mut at);
            CallWindowProcW(NEXT.get(), window, WM_MOUSEMOVE, 0, note_of(at));
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if bare() && pressed().is_some() => {
            PRESSED.set(pressed());
            return 0;
        }
        WM_NCLBUTTONUP if bare() && pressed().is_some() => {
            if PRESSED.take() == pressed() {
                let does = match pressed() {
                    Some(Button::Minimise) => SC_MINIMIZE,
                    Some(Button::Maximise) => larger(window),
                    _ => SC_CLOSE,
                };
                PostMessageW(window, WM_SYSCOMMAND, does as WPARAM, 0);
            }
            return 0;
        }
        WM_LBUTTONDOWN if is_free(window, point(l)) => {
            let mut at = point(l);
            ClientToScreen(window, &mut at);
            let now = GetMessageTime();
            let near = |a: i32, b: i32, by| (a - b).abs() <= GetSystemMetrics(by);
            let twice = LAST.take().is_some_and(|(then, x, y)| now.wrapping_sub(then) as u32 <= GetDoubleClickTime() && near(x, at.x, SM_CXDOUBLECLK) && near(y, at.y, SM_CYDOUBLECLK));
            if twice {
                PostMessageW(window, WM_SYSCOMMAND, larger(window) as WPARAM, 0);
            } else {
                LAST.set(Some((now, at.x, at.y)));
                // from here on it is moved as by its title bar
                ReleaseCapture();
                SendMessageW(window, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, note_of(at));
            }
            return 0;
        }
        WM_RBUTTONDOWN if is_free(window, point(l)) => return 0,
        WM_RBUTTONUP if is_free(window, point(l)) => {
            let mut at = point(l);
            ClientToScreen(window, &mut at);
            show_menu(window, at);
            return 0;
        }
        // Not passed on: the library would read every file from end to end, tell
        // nobody, and fall over a folder.
        WM_DROPFILES => {
            let files = let_go(w as HDROP);
            DROPPED.with_borrow_mut(|dropped| dropped.extend(files));
            return 0;
        }
        WM_GETMINMAXINFO if bare() => {
            let said = DefWindowProcW(window, what, w, l);
            let (mut whole, mut page) = (RECT::default(), RECT::default());
            GetWindowRect(window, &mut whole);
            GetClientRect(window, &mut page);
            let least = &mut (*(l as *mut MINMAXINFO)).ptMinTrackSize;
            least.x = (LEAST.0 * SCALE.get()) as i32 + (whole.right - whole.left - page.right).max(0);
            least.y = (LEAST.1 * SCALE.get()) as i32 + (whole.bottom - whole.top - page.bottom).max(0);
            return said;
        }
        _ => {}
    }
    CallWindowProcW(NEXT.get(), window, what, w, l)
}

/// what somebody dragged here, however long its path is
unsafe fn let_go(hand: HDROP) -> Vec<PathBuf> {
    const HOW_MANY: u32 = u32::MAX;
    let path = |i| {
        let long = DragQueryFileW(hand, i, null_mut(), 0) as usize;
        // it writes a 0 behind it
        let mut path = vec![0; long + 1];
        let long = DragQueryFileW(hand, i, path.as_mut_ptr(), path.len() as u32) as usize;
        PathBuf::from(OsString::from_wide(&path[..long]))
    };
    let files = (0..DragQueryFileW(hand, HOW_MANY, null_mut(), 0)).map(path).filter(|path| !path.as_os_str().is_empty()).collect();
    DragFinish(hand);
    files
}

pub fn dropped() -> Vec<PathBuf> {
    DROPPED.take()
}

/// what Windows calls the place of a button
fn place_of(button: Button) -> u32 {
    match button {
        Button::Minimise => HTMINBUTTON,
        Button::Maximise => HTMAXBUTTON,
        Button::Close => HTCLOSE,
    }
}

/// to have the whole screen, or to be as it was before
fn larger(window: HWND) -> u32 {
    // SAFETY: a question about a window that is there
    if unsafe { IsZoomed(window) } != 0 { SC_RESTORE } else { SC_MAXIMIZE }
}

/// the screen the window is on, and how much of it is free for windows
unsafe fn screen(window: HWND) -> (RECT, RECT) {
    let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut about);
    (about.rcMonitor, about.rcWork)
}

unsafe fn put_on(window: HWND) {
    let (mut whole, mut page) = (RECT::default(), POINT::default());
    GetWindowRect(window, &mut whole);
    ClientToScreen(window, &mut page);
    DRESSED.set(true);
    // The page is as large as before, now with no bar on top. It may have been
    // larger the last time, on another screen.
    let room = screen(window).1;
    let (x, w) = super::along(whole.left, whole.right - whole.left, room.left, room.right - room.left);
    let (y, h) = super::along(whole.top, whole.bottom - page.y, room.top, room.bottom - room.top);
    SetWindowPos(window, null_mut(), x, y, w, h, SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE);
}

/// A taskbar that hides comes back when the mouse is at the edge of the screen,
/// which it would never get to: a hair of that edge stays free.
unsafe fn make_way(window: HWND, page: &mut RECT) {
    let whole = screen(window).0;
    let hides = |edge: u32| {
        let mut about = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, uEdge: edge, rc: whole, ..Default::default() };
        SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut about) != 0
    };
    page.bottom -= 2 * hides(ABE_BOTTOM) as i32;
    page.top += 2 * hides(ABE_TOP) as i32;
    page.left += 2 * hides(ABE_LEFT) as i32;
    page.right -= 2 * hides(ABE_RIGHT) as i32;
}

/// what a right click on a title bar shows
unsafe fn show_menu(window: HWND, at: POINT) {
    let menu = GetSystemMenu(window, 0);
    let large = IsZoomed(window) != 0;
    for (line, can) in [(SC_RESTORE, large), (SC_MOVE, !large), (SC_SIZE, !large), (SC_MAXIMIZE, !large)] {
        EnableMenuItem(menu, line, MF_BYCOMMAND | if can { MF_ENABLED } else { MF_GRAYED });
    }
    let does = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, 0, window, std::ptr::null());
    if does != 0 {
        PostMessageW(window, WM_SYSCOMMAND, does as WPARAM, 0);
    }
}

// ---- the whole screen ----

/// None: only the app itself knows
pub fn fills_screen() -> Option<bool> {
    None
}

pub fn fill_screen(on: bool) {
    if DRESSED.get() {
        // SAFETY: a note to a window that is there
        unsafe { PostMessageW(WINDOW.get(), NOTE, if on { FILL } else { LEAVE }, 0) };
    } else {
        miniquad::window::set_fullscreen(on);
    }
}

unsafe fn fill(window: HWND) {
    if FILLED.get().is_some() {
        return;
    }
    let mut was = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    GetWindowPlacement(window, &mut was);
    FILLED.set(Some(was));
    let whole = screen(window).0;
    SetWindowLongPtrW(window, GWL_STYLE, GetWindowLongPtrW(window, GWL_STYLE) & !(WS_OVERLAPPEDWINDOW as isize));
    SetWindowPos(window, HWND_TOP, whole.left, whole.top, whole.right - whole.left, whole.bottom - whole.top, SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
}

unsafe fn leave(window: HWND) {
    let Some(was) = FILLED.take() else { return };
    SetWindowLongPtrW(window, GWL_STYLE, GetWindowLongPtrW(window, GWL_STYLE) | WS_OVERLAPPEDWINDOW as isize);
    SetWindowPlacement(window, &was);
    SetWindowPos(window, null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
}

// ---- once a frame ----

/// the line around the window goes with the page
pub fn shade(dark: bool) {
    let window = WINDOW.get();
    if !window.is_null() && DARK.replace(Some(dark)) != Some(dark) {
        let on = dark as i32;
        // SAFETY: it reads four bytes, which are there
        unsafe { DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, (&raw const on).cast(), 4) };
    }
}

pub fn lights() -> f32 {
    0.0
}

pub fn buttons() -> Option<Buttons> {
    if !bare() {
        return None;
    }
    let window = WINDOW.get();
    let mut at = POINT::default();
    // SAFETY: questions about the mouse and about a window that is there
    unsafe {
        // let go of somewhere else
        if GetKeyState(VK_LBUTTON as i32) >= 0 {
            PRESSED.set(None);
        }
        GetCursorPos(&mut at);
        let ours = WindowFromPoint(at) == window;
        ScreenToClient(window, &mut at);
        let over = button_at(window, at).filter(|_| ours);
        Some(Buttons { over, held: over.is_some() && PRESSED.get() == over, large: IsZoomed(window) != 0 })
    }
}

pub fn keep(top: f32, held: bool, shown: f32) {
    SCALE.set(miniquad::window::dpi_scale());
    TOP.set(top);
    HELD.set(held);
    SHOWN.set(shown);
}

/// the system does all that is done before the page hears of it
pub fn has_hold() -> bool {
    false
}

pub fn edge() -> Option<miniquad::CursorIcon> {
    None
}

pub fn outlined() -> bool {
    false
}

/// not asked, since a window behind others isn't slowed down there
pub fn in_front() -> bool {
    true
}

/// Are the windows of other apps dark?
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

/// there is no menu bar
pub fn picked() -> Vec<Command> {
    Vec::new()
}

pub fn show_menus(_menus: &[Menu]) {}
