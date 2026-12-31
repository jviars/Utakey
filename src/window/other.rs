//! The window on Linux, and no menu bar. The desktop is asked to leave its title
//! bar off, and the top row does the work of one. A window without a frame has
//! no edges to pull at either, so those are here as well. Where the desktop
//! doesn't know how to help with that, it keeps its frame, and all of this is idle.

use std::cell::{Cell, RefCell};

use macroquad::miniquad::{self, CursorIcon};
use macroquad::prelude::{get_time, is_mouse_button_down, is_mouse_button_pressed, is_mouse_button_released, mouse_position, screen_height, screen_width, vec2, MouseButton, Vec2};

use super::edges::Edge;
use super::x11::{Desktop, State};
use super::{Button, Buttons};
use crate::menubar::{Command, Menu};

/// the least the page can be made
const LEAST: (f32, f32) = (760.0, 520.0);
/// for this many frames the desktop may still be taking the window in
const PATIENCE: u32 = 600;
/// the tallest title bar there is, in points, and for how many seconds after it
/// is gone the window may still become taller by it
const BAR: f32 = 80.0;
const GROWS: f64 = 2.0;
/// how long, in seconds, until the state of the window is looked up again, and
/// until it is what was asked for
const LOOK: f64 = 0.25;
const SOON: f64 = 1.0;
/// two presses within this time are a double click
const TWICE: f64 = 0.4;
/// how far the mouse goes before the window goes with it
const LOOSE: f32 = 3.0;

/// what the button of the mouse went down on
#[derive(Clone, Copy, PartialEq)]
enum Hold {
    Button(Button),
    Edge(Edge),
    /// the free part of the top row
    Row(Vec2),
}

thread_local! {
    static DESKTOP: RefCell<Option<Desktop>> = const { RefCell::new(None) };
    /// how many times it may still be looked for
    static LEFT: Cell<u32> = const { Cell::new(0) };
    static STATE: Cell<State> = const { Cell::new(State { large: false, full: false }) };
    /// when that was looked up, and how large the window was
    static LOOKED: Cell<(f64, f32, f32)> = const { Cell::new((-1.0, 0.0, 0.0)) };
    /// how large the page was before the title bar was taken off, and when
    static WAS: Cell<Option<(Vec2, f64)>> = const { Cell::new(None) };
    /// full screen or not, as it was asked for, and when
    static ASKED: Cell<Option<(bool, f64)>> = const { Cell::new(None) };
    /// how tall the top row is, and how much of it there is to see
    static TOP: Cell<f32> = const { Cell::new(0.0) };
    static SHOWN: Cell<f32> = const { Cell::new(1.0) };
    static OVER: Cell<Option<Button>> = const { Cell::new(None) };
    static HOLD: Cell<Option<Hold>> = const { Cell::new(None) };
    static LAST: Cell<(f64, Vec2)> = const { Cell::new((-1.0, Vec2::ZERO)) };
}

/// with the desktop, if it helps
fn with<T>(what: impl FnOnce(&Desktop) -> T) -> Option<T> {
    DESKTOP.with_borrow(|desktop| desktop.as_ref().map(what))
}

/// is there no title bar right now, and the row at the top does its work?
fn bare() -> bool {
    with(|_| ()).is_some() && !STATE.get().full
}

pub fn dress(_row: f32) {
    LEFT.set(PATIENCE);
}

fn look_for_desktop() {
    if LEFT.get() == 0 {
        return;
    }
    LEFT.set(LEFT.get() - 1);
    if let Some(desktop) = Desktop::find() {
        LEFT.set(0);
        let scale = miniquad::window::dpi_scale();
        desktop.take_frame_off();
        desktop.keep_larger_than((LEAST.0 * scale) as i32, (LEAST.1 * scale) as i32);
        WAS.set(Some((vec2(screen_width(), screen_height()), get_time())));
        DESKTOP.set(Some(desktop));
    }
}

fn look_at_window() {
    let (now, size) = (get_time(), (screen_width(), screen_height()));
    let (then, wide, tall) = LOOKED.get();
    if now - then > LOOK || (wide, tall) != size {
        LOOKED.set((now, size.0, size.1));
        STATE.set(with(Desktop::state).unwrap_or_default());
    }
    // Some desktops give the room of the bar to the page. It is as large as
    // before, or it would be a bar taller every time the app is opened.
    if let Some((was, when)) = WAS.get().filter(|_| !is_whole()) {
        let more = vec2(size.0, size.1) - was;
        if more.y > 0.5 && more.y < BAR && more.x.abs() < BAR / 2.0 {
            let whole = was * miniquad::window::dpi_scale();
            with(|desktop| desktop.resize(whole.x.round() as u32, whole.y.round() as u32));
            WAS.set(None);
        } else if now - when > GROWS {
            WAS.set(None);
        }
    }
}

/// does it take up the screen, one way or the other?
fn is_whole() -> bool {
    let State { large, full } = STATE.get();
    large || full
}

/// Is the mouse busy with the window itself, and nothing for the page? Asked
/// at the beginning of a frame, before anything else hears of a press.
pub fn has_hold() -> bool {
    OVER.set(None);
    if !bare() {
        HOLD.set(None);
        return false;
    }
    let at: Vec2 = mouse_position().into();
    if SHOWN.get() > 0.5 && Button::at(at.x, at.y, screen_width(), TOP.get()).is_some() {
        // it may have left the window without a word
        let scale = miniquad::window::dpi_scale();
        let there = with(|desktop| desktop.mouse()).flatten().map(|mouse| (mouse.at.0 as f32 / scale, mouse.at.1 as f32 / scale));
        OVER.set(there.filter(|(x, y)| *x >= 0.0 && *y >= 0.0).and_then(|(x, y)| Button::at(x, y, screen_width(), TOP.get())));
    }
    if is_mouse_button_pressed(MouseButton::Left) {
        HOLD.set(edge_at(at).map(Hold::Edge).or(OVER.get().map(Hold::Button)));
    }
    matches!(HOLD.get(), Some(Hold::Edge(_) | Hold::Button(_)))
}

fn edge_at(at: Vec2) -> Option<Edge> {
    Edge::at(at.x, at.y, screen_width(), screen_height()).filter(|_| bare() && !STATE.get().large)
}

/// what the mouse looks like on an edge
pub fn edge() -> Option<CursorIcon> {
    edge_at(mouse_position().into()).filter(|_| !is_mouse_button_down(MouseButton::Left)).map(Edge::cursor)
}

/// the desktop draws no line around the window, so one is wanted
pub fn outlined() -> bool {
    bare() && !STATE.get().large
}

/// there is no frame to go with the page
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
    let over = OVER.get();
    bare().then(|| Buttons { over, held: over.is_some() && HOLD.get() == over.map(Hold::Button), large: STATE.get().large })
}

pub fn keep(top: f32, held: bool, shown: f32) {
    look_for_desktop();
    look_at_window();
    TOP.set(top);
    SHOWN.set(shown);
    if !bare() {
        return;
    }
    let at: Vec2 = mouse_position().into();
    let free = !held && at.y < top && edge_at(at).is_none() && Button::at(at.x, at.y, screen_width(), top).is_none();
    if is_mouse_button_pressed(MouseButton::Left) {
        if let Some(Hold::Edge(edge)) = HOLD.get() {
            // held on to until the button is up, or the page would get the rest
            with(|desktop| desktop.pull(Some(edge), (0, 0)));
        } else if free {
            let (now, (then, there)) = (get_time(), LAST.get());
            if now - then < TWICE && there.distance(at) < LOOSE * 2.0 {
                LAST.set((-1.0, at));
                make_larger();
            } else {
                LAST.set((now, at));
                HOLD.set(Some(Hold::Row(at)));
            }
        }
    }
    if is_mouse_button_pressed(MouseButton::Right) && free {
        with(Desktop::show_menu);
    }
    match HOLD.get() {
        Some(Hold::Row(from)) if is_mouse_button_down(MouseButton::Left) && from.distance(at) > LOOSE => {
            HOLD.set(None);
            let gone = (at - from) * miniquad::window::dpi_scale();
            with(|desktop| desktop.pull(None, (gone.x as i32, gone.y as i32)));
        }
        Some(Hold::Button(button)) if is_mouse_button_released(MouseButton::Left) && OVER.get() == Some(button) => match button {
            Button::Minimise => _ = with(Desktop::put_away),
            Button::Maximise => make_larger(),
            Button::Close => _ = with(Desktop::close),
        },
        _ => {}
    }
    // gone by the next frame, so that nothing but the window hears of the release
    if !is_mouse_button_down(MouseButton::Left) {
        HOLD.set(None);
    }
}

/// to have the whole screen but for the bars, or to be as it was before
fn make_larger() {
    with(|desktop| desktop.make_large(!STATE.get().large));
}

/// not asked, since a window behind others isn't slowed down there
pub fn in_front() -> bool {
    true
}

/// The desktop takes a moment, and so long the answer is what was asked for
pub fn fills_screen() -> Option<bool> {
    let full = with(|_| STATE.get().full)?;
    let asked = ASKED.get().filter(|(on, when)| *on != full && get_time() - when < SOON);
    ASKED.set(asked);
    Some(asked.map_or(full, |(on, _)| on))
}

pub fn fill_screen(on: bool) {
    if with(|desktop| desktop.fill_screen(on)).is_some() {
        ASKED.set(Some((on, get_time())));
    } else {
        miniquad::window::set_fullscreen(on);
    }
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
