//! What a window says to the desktop on Linux, in the words of X11. A desktop
//! that has moved on from X11 still understands them.
//!
//! The graphics library made the window and has a line to the desktop, but
//! doesn't lend it. The driver that draws knows it as well, and is asked. It has
//! to be that line: while a button of the mouse is down, only who heard it go
//! down can let the desktop have the mouse.

use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void, CStr};
use std::ptr::null_mut;
use std::time::{Duration, Instant};

/// an open line to the desktop
pub type Line = *mut c_void;
/// the number of a window, a word, a cursor
pub type Id = c_ulong;
/// turns what came over the line into a message; 0 if there is none to be heard
pub type MessageMaker = unsafe extern "C" fn(Line, *mut c_void, *mut c_void) -> c_int;
type Complaint = unsafe extern "C" fn(Line, *mut c_void) -> c_int;

/// The functions of a library, looked up by their names. It is there already,
/// or there would be no window.
macro_rules! library {
    ($($name:ident($($given:ty),*) -> $back:ty;)*) => {
        #[allow(non_snake_case)]
        pub struct X11 {
            $(pub $name: unsafe extern "C" fn($($given),*) -> $back,)*
        }

        impl X11 {
            pub fn open() -> Option<X11> {
                Some(X11 {
                    // SAFETY: that is what the functions of this name take and give
                    $($name: unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($given),*) -> $back>(find(c"libX11.so.6", concat!(stringify!($name), "\0"))?) },)*
                })
            }
        }
    };
}

library! {
    XDefaultRootWindow(Line) -> Id;
    XCreateFontCursor(Line, c_uint) -> Id;
    XFreeCursor(Line, Id) -> c_int;
    XInternAtom(Line, *const c_char, c_int) -> Id;
    XGetWindowProperty(Line, Id, Id, c_long, c_long, c_int, Id, *mut Id, *mut c_int, *mut c_ulong, *mut c_ulong, *mut *mut u8) -> c_int;
    XChangeProperty(Line, Id, Id, Id, c_int, c_int, *const u8, c_int) -> c_int;
    XSendEvent(Line, Id, c_int, c_long, *mut c_void) -> c_int;
    XQueryPointer(Line, Id, *mut Id, *mut Id, *mut c_int, *mut c_int, *mut c_int, *mut c_int, *mut c_uint) -> c_int;
    XUngrabPointer(Line, c_ulong) -> c_int;
    XDefaultScreen(Line) -> c_int;
    XWithdrawWindow(Line, Id, c_int) -> c_int;
    XQueryTree(Line, Id, *mut Id, *mut Id, *mut *mut Id, *mut c_uint) -> c_int;
    XResizeWindow(Line, Id, c_uint, c_uint) -> c_int;
    XMapWindow(Line, Id) -> c_int;
    XESetWireToEvent(Line, c_int, MessageMaker) -> MessageMaker;
    XConvertSelection(Line, Id, Id, Id, Id, c_ulong) -> c_int;
    XSetErrorHandler(Option<Complaint>) -> Option<Complaint>;
    XSync(Line, c_int) -> c_int;
    XFree(*mut c_void) -> c_int;
    XFlush(Line) -> c_int;
}

/// `name` ends in 0
fn find(library: &CStr, name: &str) -> Option<*mut c_void> {
    // SAFETY: both texts end in 0. The library is never closed.
    let found = unsafe {
        let library = libc::dlopen(library.as_ptr(), libc::RTLD_LAZY);
        if library.is_null() { null_mut() } else { libc::dlsym(library, name.as_ptr().cast()) }
    };
    (!found.is_null()).then_some(found)
}

// numbers that X11 has for some words
/// how long a desktop may take to let go of a window
const LETS_GO: Duration = Duration::from_secs(1);
pub const ATOM: Id = 4;
const WINDOW: Id = 33;
const NORMAL_HINTS: Id = 40;
const SIZE_HINTS: Id = 41;

const LEFT_IS_DOWN: c_uint = 1 << 8;
/// a desktop listens for these at the root of all windows
const TO_THE_DESKTOP: c_long = 1 << 19 | 1 << 20;

/// a message, as X11 lays it out. The room for one is that of the largest.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Message {
    pub kind: c_int,
    serial: c_ulong,
    sent: c_int,
    line: Line,
    pub window: Id,
    pub about: Id,
    format: c_int,
    pub words: [c_long; 5],
    rest: [c_long; 12],
}

// SAFETY: the line in it is only a number to whoever reads a message
unsafe impl Send for Message {}

impl Message {
    pub fn new(line: Line, window: Id, about: Id, words: [c_long; 5]) -> Message {
        Message { kind: 33, serial: 0, sent: 1, line, window, about, format: 32, words, rest: [0; 12] }
    }
}

/// a button of the mouse that came up
#[repr(C)]
struct Release {
    kind: c_int,
    serial: c_ulong,
    sent: c_int,
    line: Line,
    window: Id,
    root: Id,
    child: Id,
    time: c_ulong,
    x: c_int,
    y: c_int,
    root_x: c_int,
    root_y: c_int,
    held: c_uint,
    button: c_uint,
    same_screen: c_int,
    rest: [c_long; 12],
}

/// where the mouse is, in pixels: in the window, and on the desktop
pub struct Mouse {
    pub at: (i32, i32),
    root: (i32, i32),
    down: bool,
}

/// how the window is right now
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct State {
    /// it has the whole screen, but for the bars of the desktop
    pub large: bool,
    /// or all of it
    pub full: bool,
}

pub struct Desktop {
    x11: X11,
    line: Line,
    root: Id,
    window: Id,
    /// what it can be asked for
    knows: Vec<Id>,
}

/// the line of the graphics library, which the driver that draws knows
pub fn line() -> Option<Line> {
    // SAFETY: that is what it takes and gives
    let current: unsafe extern "C" fn() -> Line = unsafe { std::mem::transmute(find(c"libGL.so.1", "glXGetCurrentDisplay\0")?) };
    // SAFETY: it is asked by the thread that draws
    let line = unsafe { current() };
    (!line.is_null()).then_some(line)
}

/// What is written on a window under this name, if it is of this kind, or of any
/// if that is 0, and if it is made of things as large as these: bytes, or
/// numbers like an Id. It can be taken off the window by that.
///
/// Asking about a window that is gone ends the app, so that must be told not
/// to, or the window be ours or the root.
pub fn read<T: Copy>(x11: &X11, line: Line, (window, name): (Id, Id), kind: Id, take: bool) -> Vec<T> {
    // counted in fours of bytes
    const MOST: c_long = 1 << 22;
    let (mut found, mut format, mut count, mut left, mut data) = (0, 0, 0, 0, null_mut());
    let wanted = if size_of::<T>() == size_of::<Id>() { 32 } else { size_of::<T>() as c_int * 8 };
    // SAFETY: what it gives is `count` things, as large as an Id if the format
    // is 32 and as it says otherwise, and ours to free
    unsafe {
        (x11.XGetWindowProperty)(line, window, name, 0, MOST, take as c_int, kind, &mut found, &mut format, &mut count, &mut left, &mut data);
        if data.is_null() {
            return Vec::new();
        }
        let fits = format == wanted && (kind == 0 || found == kind);
        let read = if fits { std::slice::from_raw_parts(data.cast::<T>(), count as usize).to_vec() } else { Vec::new() };
        (x11.XFree)(data.cast());
        read
    }
}

impl Desktop {
    /// The desktop and the window of this app on it. None where the desktop
    /// can't move a window for us, and for a moment at the beginning, until it
    /// has taken the window in.
    pub fn find() -> Option<Desktop> {
        let (x11, line) = (X11::open()?, line()?);
        // SAFETY: the line is open for as long as the app runs, and all this
        // is done by the thread that draws
        let (root, ours) = unsafe {
            // any number that is given to us tells which ones are ours
            let cursor = (x11.XCreateFontCursor)(line, 68);
            (x11.XFreeCursor)(line, cursor);
            ((x11.XDefaultRootWindow)(line), cursor)
        };
        let mut desktop = Desktop { x11, line, root, window: 0, knows: Vec::new() };
        desktop.window = desktop.read(root, desktop.word(c"_NET_CLIENT_LIST"), WINDOW).into_iter().find(|id| (id ^ ours) >> 18 == 0)?;
        desktop.knows = desktop.read(root, desktop.word(c"_NET_SUPPORTED"), ATOM);
        let needed = [c"_NET_WM_MOVERESIZE", c"_NET_WM_STATE", c"_NET_WM_STATE_MAXIMIZED_VERT", c"_NET_WM_STATE_MAXIMIZED_HORZ", c"_NET_WM_STATE_FULLSCREEN"];
        needed.iter().all(|word| desktop.can(word)).then_some(desktop)
    }

    fn word(&self, text: &CStr) -> Id {
        // SAFETY: the text ends in 0
        unsafe { (self.x11.XInternAtom)(self.line, text.as_ptr(), 0) }
    }

    fn can(&self, what: &CStr) -> bool {
        self.knows.contains(&self.word(what))
    }

    /// what is written on a window under this name, if it is of this kind.
    /// Only on ours and the root: asking about one that is gone ends the app.
    fn read(&self, window: Id, name: Id, kind: Id) -> Vec<Id> {
        read(&self.x11, self.line, (window, name), kind, false)
    }

    fn write(&self, name: Id, kind: Id, words: &[Id]) {
        const INSTEAD: c_int = 0;
        // SAFETY: as many numbers as it is told
        unsafe { (self.x11.XChangeProperty)(self.line, self.window, name, kind, 32, INSTEAD, words.as_ptr().cast(), words.len() as c_int) };
    }

    fn tell(&self, whom: Id, mask: c_long, about: Id, words: [c_long; 5]) {
        let mut message = Message::new(self.line, self.window, about, words);
        // SAFETY: it has the layout of a message, and the size of the largest
        unsafe {
            (self.x11.XSendEvent)(self.line, whom, 0, mask, (&raw mut message).cast());
            (self.x11.XFlush)(self.line);
        }
    }

    fn ask(&self, about: &CStr, words: [c_long; 5]) {
        self.tell(self.root, TO_THE_DESKTOP, self.word(about), words);
    }

    /// No title bar, and nothing around the window, which is this large, in
    /// pixels. A desktop that takes the bar off a window it shows may give its
    /// room to the page, or go on showing what was there before. So the window is
    /// taken back for a moment, and comes as one that never had a bar.
    pub fn take_frame_off(&self, wide: u32, tall: u32) {
        const ABOUT_THE_FRAME: Id = 2;
        let hints = self.word(c"_MOTIF_WM_HINTS");
        // SAFETY: it is told about our own window
        unsafe { (self.x11.XWithdrawWindow)(self.line, self.window, (self.x11.XDefaultScreen)(self.line)) };
        self.write(hints, hints, &[ABOUT_THE_FRAME, 0, 0, 0, 0]);
        // shown while the desktop still has it, it would never be taken in again
        let since = Instant::now();
        while !self.is_let_go() && since.elapsed() < LETS_GO {
            std::thread::sleep(Duration::from_millis(4));
        }
        // SAFETY: as before
        unsafe {
            (self.x11.XResizeWindow)(self.line, self.window, wide, tall);
            (self.x11.XMapWindow)(self.line, self.window);
            (self.x11.XFlush)(self.line);
        }
    }

    /// has the desktop let go of our window, and taken it out of its frame?
    fn is_let_go(&self) -> bool {
        let (mut root, mut around, mut inside, mut count) = (0, 0, null_mut(), 0);
        // SAFETY: the window is ours, and so is the list of what is inside, to free
        unsafe {
            (self.x11.XQueryTree)(self.line, self.window, &mut root, &mut around, &mut inside, &mut count);
            if !inside.is_null() {
                (self.x11.XFree)(inside.cast());
            }
        }
        around == self.root && !self.read(self.root, self.word(c"_NET_CLIENT_LIST"), WINDOW).contains(&self.window)
    }

    /// it can't be made smaller than this, in pixels
    pub fn keep_larger_than(&self, wide: i32, tall: i32) {
        const LEAST: Id = 1 << 4;
        const GRAVITY: Id = 1 << 9;
        const STAYS: Id = 10;
        let mut hints = [0; 18];
        (hints[0], hints[5], hints[6], hints[17]) = (LEAST | GRAVITY, wide as Id, tall as Id, STAYS);
        self.write(NORMAL_HINTS, SIZE_HINTS, &hints);
    }

    pub fn state(&self) -> State {
        let states = self.read(self.window, self.word(c"_NET_WM_STATE"), ATOM);
        let is = |what| states.contains(&self.word(what));
        State { large: is(c"_NET_WM_STATE_MAXIMIZED_VERT") && is(c"_NET_WM_STATE_MAXIMIZED_HORZ"), full: is(c"_NET_WM_STATE_FULLSCREEN") }
    }

    pub fn make_large(&self, on: bool) {
        self.ask(c"_NET_WM_STATE", [on as c_long, self.word(c"_NET_WM_STATE_MAXIMIZED_VERT") as c_long, self.word(c"_NET_WM_STATE_MAXIMIZED_HORZ") as c_long, 1, 0]);
    }

    pub fn fill_screen(&self, on: bool) {
        self.ask(c"_NET_WM_STATE", [on as c_long, self.word(c"_NET_WM_STATE_FULLSCREEN") as c_long, 0, 1, 0]);
    }

    pub fn put_away(&self) {
        const AN_ICON: c_long = 3;
        self.ask(c"WM_CHANGE_STATE", [AN_ICON, 0, 0, 0, 0]);
    }

    /// as if by the button of a title bar, so that the app closes the way it
    /// always does
    pub fn close(&self) {
        self.tell(self.window, 0, self.word(c"WM_PROTOCOLS"), [self.word(c"WM_DELETE_WINDOW") as c_long, 0, 0, 0, 0]);
    }

    pub fn mouse(&self) -> Option<Mouse> {
        let (mut root, mut child, mut held) = (0, 0, 0);
        let (mut rx, mut ry, mut x, mut y) = (0, 0, 0, 0);
        // SAFETY: places for all it gives
        let here = unsafe { (self.x11.XQueryPointer)(self.line, self.window, &mut root, &mut child, &mut rx, &mut ry, &mut x, &mut y, &mut held) };
        (here != 0).then_some(Mouse { at: (x, y), root: (rx, ry), down: held & LEFT_IS_DOWN != 0 })
    }

    /// From here on the desktop follows the mouse, until its button comes up:
    /// it moves the window, or one of its edges. `gone` is how far the mouse has
    /// come since it was pressed, in pixels, which is made up for.
    pub fn pull(&self, edge: Option<super::edges::Edge>, gone: (i32, i32)) {
        const MOVE: c_long = 8;
        // let go of already, it would stick to the mouse
        let Some(mouse) = self.mouse().filter(|mouse| mouse.down) else { return };
        self.hand_over(&mouse, 1);
        self.ask(c"_NET_WM_MOVERESIZE", [(mouse.root.0 - gone.0) as c_long, (mouse.root.1 - gone.1) as c_long, edge.map_or(MOVE, |edge| edge as c_long), 1, 1]);
    }

    /// what a right click on a title bar shows, where the desktop has that
    pub fn show_menu(&self) {
        if let Some(mouse) = self.mouse().filter(|_| self.can(c"_GTK_SHOW_WINDOW_MENU")) {
            self.hand_over(&mouse, 3);
            self.ask(c"_GTK_SHOW_WINDOW_MENU", [0, mouse.root.0 as c_long, mouse.root.1 as c_long, 0, 0]);
        }
    }

    /// The desktop gets the mouse with a button down, so we won't hear when it
    /// comes up. We say so ourselves, or the app would think it still is.
    fn hand_over(&self, mouse: &Mouse, button: c_uint) {
        let mut release = Release {
            kind: 5,
            serial: 0,
            sent: 1,
            line: self.line,
            window: self.window,
            root: self.root,
            child: 0,
            time: 0,
            x: mouse.at.0,
            y: mouse.at.1,
            root_x: mouse.root.0,
            root_y: mouse.root.1,
            held: 0,
            button,
            same_screen: 1,
            rest: [0; 12],
        };
        // SAFETY: it has the layout of such a message, and the size of the largest
        unsafe {
            (self.x11.XUngrabPointer)(self.line, 0);
            (self.x11.XSendEvent)(self.line, self.window, 0, 0, (&raw mut release).cast());
        }
    }
}
