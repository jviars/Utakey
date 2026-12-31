//! Files dropped on the window on Linux, in the words of X11.
//!
//! The graphics library answers a drag as well, but only knows the names of
//! files as plain text, which hardly any file manager offers, and never says
//! when it is done. So its messages are taken before it sees them: X11 has a
//! function that turns what comes over the line into a message, and lets others
//! put theirs in its place.
//!
//! A drag goes like this: it enters, tells again and again where it is, and
//! wants to hear each time whether it may drop here. Once it has, we ask for what
//! it holds, that comes in a message of its own, and we say thank you.

use std::ffi::{c_int, c_long, c_ulong, c_void, CStr};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use super::addresses::files;
use super::x11::{line, read, Id, Line, Message, MessageMaker, X11, ATOM};

/// kinds of messages
const CHOSEN: c_int = 31;
const TOLD: c_int = 33;

/// what a drag says, and what it is told
struct Words {
    enters: Id,
    is_at: Id,
    leaves: Id,
    drops: Id,
    status: Id,
    finished: Id,
    kinds: Id,
    copy: Id,
    /// where what it holds is handed over
    hand: Id,
    addresses: Id,
    text: Id,
}

static WORDS: OnceLock<Words> = OnceLock::new();
/// who made messages before us: those one program tells another, and those that
/// say something is ready to be read
static BEFORE: [OnceLock<MessageMaker>; 2] = [OnceLock::new(), OnceLock::new()];
static HEARD: Mutex<Vec<Message>> = Mutex::new(Vec::new());

/// Told that something asked for is ready
#[repr(C)]
struct Chosen {
    kind: c_int,
    serial: c_ulong,
    sent: c_int,
    line: Line,
    window: Id,
    hand: Id,
    wanted: Id,
    /// where to read it, 0 if there is nothing
    place: Id,
}

/// It runs while X11 has its line locked, so it only takes note.
///
/// SAFETY: only X11 calls it, for one of the two kinds of messages
unsafe extern "C" fn overhear(on: Line, message: *mut c_void, wire: *mut c_void) -> c_int {
    // the first byte says what it is, and its highest bit who sent it
    let kind = (*wire.cast::<u8>() & 0x7f) as c_int;
    let Some(before) = BEFORE[(kind == CHOSEN) as usize].get() else { return 0 };
    let made = before(on, message, wire);
    let Some(words) = WORDS.get().filter(|_| made != 0) else { return made };
    let ours = match kind {
        CHOSEN => (*message.cast::<Chosen>()).hand == words.hand,
        _ => [words.enters, words.is_at, words.leaves, words.drops].contains(&(*message.cast::<Message>()).about),
    };
    if ours {
        // there is room for the largest of all messages behind the pointer
        HEARD.lock().unwrap_or_else(|e| e.into_inner()).push(*message.cast::<Message>());
        // the library never hears of it
        return 0;
    }
    made
}

/// SAFETY: only X11 calls it
unsafe extern "C" fn never_mind(_: Line, _: *mut c_void) -> c_int {
    0
}

/// the window something is dragged from
struct Source {
    window: Id,
    /// how it says what it holds, if in a way we understand
    holds: Option<Id>,
}

pub struct Drops {
    x11: X11,
    line: Line,
    source: Option<Source>,
}

impl Drops {
    /// From here on they are heard. None where the window isn't drawn the
    /// usual way.
    pub fn listen() -> Option<Drops> {
        let (x11, line) = (X11::open()?, line()?);
        let word = |text: &CStr| {
            // SAFETY: the text ends in 0
            unsafe { (x11.XInternAtom)(line, text.as_ptr(), 0) }
        };
        WORDS.get_or_init(|| Words {
            enters: word(c"XdndEnter"),
            is_at: word(c"XdndPosition"),
            leaves: word(c"XdndLeave"),
            drops: word(c"XdndDrop"),
            status: word(c"XdndStatus"),
            finished: word(c"XdndFinished"),
            kinds: word(c"XdndTypeList"),
            copy: word(c"XdndActionCopy"),
            hand: word(c"XdndSelection"),
            addresses: word(c"text/uri-list"),
            text: word(c"UTF8_STRING"),
        });
        for (before, kind) in BEFORE.iter().zip([TOLD, CHOSEN]) {
            before.get_or_init(|| {
                // SAFETY: ours takes and gives what the one before it did, which is
                // there for every kind of message; nothing is read off the line
                // meanwhile, since that is done by this thread
                unsafe { (x11.XESetWireToEvent)(line, kind, overhear) }
            });
        }
        Some(Drops { x11, line, source: None })
    }

    /// what was let go over the window since the last time
    pub fn take(&mut self) -> Vec<PathBuf> {
        let heard = std::mem::take(&mut *HEARD.lock().unwrap_or_else(|e| e.into_inner()));
        let Some(words) = WORDS.get().filter(|_| !heard.is_empty()) else { return Vec::new() };
        // The other program may be gone by now. X11 ends whoever asks about a
        // window that isn't there, unless told to never mind.
        // SAFETY: the function has the form that is asked for
        let before = unsafe { (self.x11.XSetErrorHandler)(Some(never_mind)) };
        let dropped = heard.iter().flat_map(|message| self.answer(message, words)).collect();
        // SAFETY: as before. All answers are in once it has caught up
        unsafe {
            (self.x11.XSync)(self.line, 0);
            (self.x11.XSetErrorHandler)(before);
        }
        dropped
    }

    fn answer(&mut self, message: &Message, words: &Words) -> Vec<PathBuf> {
        let (ours, said) = (message.window, message.words);
        if message.kind == CHOSEN {
            // SAFETY: it is one of this kind, and those are shorter
            let place = unsafe { &*(&raw const *message).cast::<Chosen>() }.place;
            let list: Vec<u8> = if place == 0 { Vec::new() } else { read(&self.x11, self.line, (ours, place), 0, true) };
            let dropped = files(&list);
            self.thank(ours, !dropped.is_empty(), words);
            return dropped;
        }
        if message.about == words.enters {
            let window = said[0] as Id;
            // three fit in here; if there are more, they are all with the window
            let kinds = if said[1] & 1 == 0 { said[2..].iter().map(|kind| *kind as Id).collect() } else { read(&self.x11, self.line, (window, words.kinds), ATOM, false) };
            let holds = [words.addresses, words.text].into_iter().find(|kind| kinds.contains(kind));
            self.source = Some(Source { window, holds });
        } else if message.about == words.leaves {
            self.source = None;
        } else if message.about == words.is_at {
            if let Some(source) = &self.source {
                let welcome = source.holds.is_some();
                self.tell(source.window, words.status, [ours as c_long, welcome as c_long, 0, 0, if welcome { words.copy as c_long } else { 0 }]);
            }
        } else if let Some(source) = &self.source {
            match source.holds {
                // SAFETY: a question, answered in a message
                Some(kind) => _ = unsafe { (self.x11.XConvertSelection)(self.line, words.hand, kind, words.hand, ours, said[2] as c_ulong) },
                None => self.thank(ours, false, words),
            }
        }
        Vec::new()
    }

    /// we are done with what it held, and could use it or not
    fn thank(&mut self, ours: Id, used: bool, words: &Words) {
        if let Some(source) = self.source.take() {
            self.tell(source.window, words.finished, [ours as c_long, used as c_long, if used { words.copy as c_long } else { 0 }, 0, 0]);
        }
    }

    fn tell(&self, whom: Id, about: Id, words: [c_long; 5]) {
        let mut message = Message::new(self.line, whom, about, words);
        // SAFETY: it has the layout of a message, and the size of the largest
        unsafe { (self.x11.XSendEvent)(self.line, whom, 0, 0, (&raw mut message).cast()) };
    }
}
