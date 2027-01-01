//! Where your playing comes from: any number of MIDI keyboards, the typing
//! keyboard, or the mouse on the on-screen keys — all arrive as the same
//! little events, so the practice engine cannot tell them apart.
//!
//! MIDI says which control is which: 64 is the sustain pedal, 66 the one in
//! the middle, 67 the soft one. That is all most pianos need. For the others,
//! and for buttons and knobs, anything can be given another part to play.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use macroquad::prelude::KeyCode;
use serde::{Deserialize, Serialize};

use crate::i18n::say;
use crate::audio::Fingers;
use crate::midi::{SOFTLY, SOFT_PEDAL, SOSTENUTO_PEDAL, SUSTAIN_PEDAL};
use crate::wire::same_piano;

/// one key going down or coming up, from any source
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputNote {
    pub pitch: u8,
    /// 1-127 how hard; note-offs carry the release velocity or zero
    pub vel: u8,
    pub on: bool,
}

/// what you play on or turn, 0 up to 127 unless it says otherwise
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Key(InputNote),
    /// the sustain pedal
    Pedal(u8),
    /// the one that holds only what is down already
    Sostenuto(bool),
    /// The soft one. The keys struck under it are softer already
    Soft(u8),
    Dial(Dial, u8),
    /// how loud the app is altogether
    Volume(u8),
    /// the wheel that bends the pitch, -8192 up to 8191
    Bend(i16),
    Do(Act),
}

/// something that changes how the piano sounds while you play
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dial {
    Expression,
    Modulation,
}

impl Dial {
    /// its number in MIDI
    pub fn number(self) -> u8 {
        match self {
            Dial::Modulation => 1,
            Dial::Expression => 11,
        }
    }
}

/// what the buttons of a keyboard can do in the app
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    PlayPause,
    Play,
    Stop,
    Record,
    /// the piano after this one, and the one before
    Next,
    Previous,
}

/// the part a pedal, knob or button plays
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Role {
    Nothing,
    Sustain,
    Sostenuto,
    Soft,
    Expression,
    Volume,
    Modulation,
    PlayPause,
    Record,
    NextPiano,
    PreviousPiano,
}

impl Role {
    pub const ALL: [Role; 11] = [
        Role::Nothing,
        Role::Sustain,
        Role::Sostenuto,
        Role::Soft,
        Role::Expression,
        Role::Volume,
        Role::Modulation,
        Role::PlayPause,
        Role::Record,
        Role::NextPiano,
        Role::PreviousPiano,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Role::Nothing => say("Does nothing"),
            Role::Sustain => say("Sustain pedal"),
            Role::Sostenuto => say("Middle pedal"),
            Role::Soft => say("Soft pedal"),
            Role::Expression => say("Swell"),
            Role::Volume => say("Volume"),
            Role::Modulation => say("Vibrato"),
            Role::PlayPause => say("Play and pause"),
            Role::Record => say("Record"),
            Role::NextPiano => say("Next piano"),
            Role::PreviousPiano => say("Previous piano"),
        }
    }

    /// what this control is on every keyboard, as MIDI has it
    pub fn usual(control: u8) -> Role {
        match control {
            1 => Role::Modulation,
            7 => Role::Volume,
            11 => Role::Expression,
            SUSTAIN_PEDAL => Role::Sustain,
            SOSTENUTO_PEDAL => Role::Sostenuto,
            SOFT_PEDAL => Role::Soft,
            _ => Role::Nothing,
        }
    }
}

/// How your touch is taken. Keyboards differ, and so do hands
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Touch {
    /// loud with little force
    Light,
    Normal,
    Heavy,
    /// every key as loud as the next, like an organ
    Even,
}

impl Touch {
    pub const ALL: [Touch; 4] = [Touch::Light, Touch::Normal, Touch::Heavy, Touch::Even];

    pub fn name(self) -> &'static str {
        match self {
            Touch::Light => crate::say_ctx!("touch", "Light"),
            Touch::Normal => say("Normal"),
            Touch::Heavy => say("Heavy"),
            Touch::Even => say("Even"),
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Touch::Light => say("Loud with little force"),
            Touch::Normal => say("As your keyboard sends it"),
            Touch::Heavy => say("Loud takes more force"),
            Touch::Even => say("Every key equally loud"),
        }
    }

    fn feel(self, vel: u8) -> u8 {
        let bent = |by: f32| ((vel as f32 / 127.0).powf(by) * 127.0).round().clamp(1.0, 127.0) as u8;
        match self {
            _ if vel == 0 => 0,
            Touch::Light => bent(0.6),
            Touch::Normal => vel,
            Touch::Heavy => bent(1.6),
            Touch::Even => 90,
        }
    }
}

#[derive(Clone, Debug)]
pub struct MidiDeviceInfo {
    pub index: usize,
    pub name: String,
}

/// something played, and when
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrived {
    pub input: Input,
    pub at: Instant,
    /// it was sounded the moment it came
    pub sounded: bool,
}

/// the control that was moved last
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moved {
    pub control: u8,
    pub value: u8,
}

/// What every keyboard has in common. The MIDI threads are in a hurry, so
/// nobody holds the lock for long.
struct Common {
    queue: Mutex<VecDeque<Arrived>>,
    /// your sustain pedal says it is up when it is down
    contrary: AtomicBool,
    /// how far the soft pedal is down. It may be on another keyboard than the
    /// keys, or on none
    soft: AtomicU8,
    touch: AtomicU8,
    /// the part each control plays, as its place in `Role::ALL`
    roles: [AtomicU8; 128],
    /// what is played is to be heard, and where it goes for that
    aloud: AtomicBool,
    fingers: Option<Fingers>,
    moved: Mutex<Option<Moved>>,
}

impl Common {
    fn new(fingers: Option<Fingers>) -> Self {
        let roles = std::array::from_fn(|control| AtomicU8::new(Role::usual(control as u8) as u8));
        Common { queue: Default::default(), contrary: false.into(), soft: 0.into(), touch: (Touch::Normal as u8).into(), roles, aloud: false.into(), fingers, moved: Default::default() }
    }

    fn role(&self, control: u8) -> Role {
        Role::ALL[self.roles[control as usize & 127].load(Ordering::Relaxed) as usize]
    }

    /// a key struck this hard, with the soft pedal as it is
    fn softened(&self, vel: u8) -> u8 {
        let down = self.soft.load(Ordering::Relaxed) as f32 / 127.0;
        if vel == 0 { 0 } else { ((vel as f32 * (1.0 - (1.0 - SOFTLY) * down)).round() as u8).max(1) }
    }

    fn queue(&self, input: Input, sounded: bool) {
        if let Ok(mut queue) = self.queue.lock() {
            queue.push_back(Arrived { input, at: Instant::now(), sounded });
        }
    }
}

/// what one keyboard has down, to let go of when it is unplugged
struct Keyboard {
    /// It is the piano the music is sent to: it sounds its own keys, and would
    /// strike them twice if they came back to it
    itself: bool,
    keys: u128,
    /// those of them that were sounded from here
    aloud: u128,
    values: [u8; 128],
    /// the controls it has said anything about
    known: u128,
    pressed: Option<Instant>,
}

impl Default for Keyboard {
    fn default() -> Self {
        Keyboard { itself: false, keys: 0, aloud: 0, values: [0; 128], known: 0, pressed: None }
    }
}

impl Keyboard {
    /// a message as it comes from the cable
    fn hear(&mut self, message: &[u8], common: &Common) {
        for input in self.read(message, common).into_iter().flatten() {
            self.pass_on(input, common);
        }
    }

    fn pass_on(&mut self, input: Input, common: &Common) {
        let mut aloud = common.aloud.load(Ordering::Relaxed);
        if let Input::Key(note) = input {
            let key = 1u128 << (note.pitch & 127);
            // what began to sound here ends here, whatever is open by now
            aloud |= !note.on && self.aloud & key != 0;
            self.keys = if note.on { self.keys | key } else { self.keys & !key };
            self.aloud = if note.on && aloud { self.aloud | key } else { self.aloud & !key };
        }
        let sounded = self.itself || aloud && common.fingers.as_ref().is_some_and(|fingers| fingers.play(input));
        common.queue(input, sounded);
    }

    /// what a message means. A note-on with velocity zero is a note-off, the
    /// oldest trick in the book
    fn read(&mut self, message: &[u8], common: &Common) -> [Option<Input>; 2] {
        let one = |input| [Some(input), None];
        match *message {
            // the buttons of the machine rather than of the keyboard
            [0xFA | 0xFB] => one(Input::Do(Act::Play)),
            [0xFC] => one(Input::Do(Act::Stop)),
            [0xF0, 0x7F, _, 0x06, what, ..] => match what {
                1 => one(Input::Do(Act::Stop)),
                2 | 3 => one(Input::Do(Act::Play)),
                6 => one(Input::Do(Act::Record)),
                9 => one(Input::Do(Act::PlayPause)),
                _ => [None; 2],
            },
            [status, a, b, ..] => {
                let (a, b) = (a & 0x7F, b & 0x7F);
                match status & 0xF0 {
                    0x90 => {
                        let touch = Touch::ALL[common.touch.load(Ordering::Relaxed) as usize & 3];
                        one(Input::Key(InputNote { pitch: a, vel: common.softened(touch.feel(b)), on: b > 0 }))
                    }
                    0x80 => one(Input::Key(InputNote { pitch: a, vel: b, on: false })),
                    0xB0 => self.control(a, b, common),
                    0xE0 => one(Input::Bend(((b as i16) << 7 | a as i16) - 8192)),
                    _ => [None; 2],
                }
            }
            _ => [None; 2],
        }
    }

    fn control(&mut self, control: u8, value: u8, common: &Common) -> [Option<Input>; 2] {
        // the last eight are orders, not controls: stop everything, or put
        // everything back
        if control >= 120 {
            if matches!(control, 120 | 121 | 123) {
                self.let_go(control != 121, common);
            }
            return [None; 2];
        }
        let before = std::mem::replace(&mut self.values[control as usize], value);
        self.known |= 1 << control;
        // 88 comes with every key of some pianos, and 6, 38 and 96 to 101 are
        // how machines set each other up. What is sent twice, once coarse and
        // once fine, is the coarse one
        let fine = (32..64).contains(&control) && common.moved.lock().is_ok_and(|moved| moved.is_some_and(|m| m.control == control - 32));
        if !matches!(control, 6 | 38 | 88 | 96..=101) && !fine {
            if let Ok(mut moved) = common.moved.lock() {
                *moved = Some(Moved { control, value });
            }
        }
        let one = |input| [Some(input), None];
        match common.role(control) {
            Role::Nothing => [None; 2],
            Role::Sustain => one(Input::Pedal(if common.contrary.load(Ordering::Relaxed) { 127 - value } else { value })),
            Role::Sostenuto => one(Input::Sostenuto(value >= 64)),
            Role::Soft => {
                common.soft.store(value, Ordering::Relaxed);
                one(Input::Soft(value))
            }
            Role::Expression => one(Input::Dial(Dial::Expression, value)),
            Role::Modulation => one(Input::Dial(Dial::Modulation, value)),
            Role::Volume => one(Input::Volume(value)),
            // a button counts as it goes down. Some never say that they are up
            role => {
                let now = Instant::now();
                let again = before < 64 || self.pressed.is_none_or(|at| now - at > Duration::from_millis(250));
                if value < 64 || !again {
                    return [None; 2];
                }
                self.pressed = Some(now);
                one(Input::Do(match role {
                    Role::PlayPause => Act::PlayPause,
                    Role::Record => Act::Record,
                    Role::NextPiano => Act::Next,
                    _ => Act::Previous,
                }))
            }
        }
    }

    /// the keys, if they too, and every pedal
    fn let_go(&mut self, keys: bool, common: &Common) {
        if keys {
            for pitch in (0..128).filter(|p| self.keys >> p & 1 == 1).collect::<Vec<u8>>() {
                self.pass_on(Input::Key(InputNote { pitch, vel: 0, on: false }), common);
            }
        }
        for control in 0..120u8 {
            let role = common.role(control);
            let known = self.known >> control & 1 == 1;
            // up is where a pedal is without anyone's foot on it, and full is
            // where a swell is
            let rest = if role == Role::Expression { 127 } else { 0 };
            self.values[control as usize] = 0;
            let up = match role {
                _ if !known => continue,
                Role::Sustain => Input::Pedal(0),
                Role::Sostenuto => Input::Sostenuto(false),
                Role::Soft => {
                    common.soft.store(0, Ordering::Relaxed);
                    Input::Soft(0)
                }
                Role::Expression => Input::Dial(Dial::Expression, rest),
                Role::Modulation => Input::Dial(Dial::Modulation, rest),
                _ => continue,
            };
            self.pass_on(up, common);
        }
        self.known = 0;
        self.pass_on(Input::Bend(0), common);
    }
}

/// a keyboard that is listened to
struct Listening {
    /// what the system knows it by, since two may have the same name
    id: String,
    name: String,
    keyboard: Arc<Mutex<Keyboard>>,
    _connection: midir::MidiInputConnection<()>,
}

/// what became of the keyboards since the last look
#[derive(Default, Debug, PartialEq)]
pub struct Plugged {
    pub came: Vec<String>,
    pub went: Vec<String>,
    /// it is there, but doesn't answer
    pub mute: Vec<String>,
}

pub struct InputHub {
    common: Arc<Common>,
    /// kept, since asking the system who is there takes one
    asker: Option<midir::MidiInput>,
    listening: Vec<Listening>,
    /// didn't answer, by id. Asked again once they were gone
    refused: Vec<String>,
    /// the piano the music is sent to, if there is one
    outside: Option<String>,
    /// the pitch each typing key is sounding. Shifting the octave while a key
    /// is down must not change which note its release lets go
    typing: HashMap<KeyCode, u8>,
}

/// what the app calls itself to the system
const NAME: &str = "utakey";

impl InputHub {
    /// what is played goes through `fingers` to be heard, if there are any
    pub fn new(fingers: Option<Fingers>) -> Self {
        InputHub { common: Arc::new(Common::new(fingers)), asker: None, listening: Vec::new(), refused: Vec::new(), outside: None, typing: HashMap::new() }
    }

    /// every keyboard the system can see right now, by its id
    fn ports(&mut self) -> Vec<(midir::MidiInputPort, String)> {
        if self.asker.is_none() {
            self.asker = midir::MidiInput::new(NAME).ok();
        }
        let Some(asker) = &self.asker else { return Vec::new() };
        let named = |port: midir::MidiInputPort| {
            let name = asker.port_name(&port).unwrap_or_else(|_| say("Unknown keyboard").into());
            (port, name)
        };
        // on Linux our own ways out are among them, and one that leads nowhere
        asker.ports().into_iter().map(named).filter(|(_, name)| !name.contains(NAME) && !name.starts_with("Midi Through")).collect()
    }

    pub fn devices(&mut self) -> Vec<MidiDeviceInfo> {
        self.ports().into_iter().enumerate().map(|(index, (_, name))| MidiDeviceInfo { index, name }).collect()
    }

    /// Listen to the keyboards that are there: all of them, or only the one you
    /// chose as long as it is plugged in.
    pub fn follow(&mut self, chosen: Option<&str>) -> Plugged {
        let there = self.ports();
        let only = chosen.filter(|chosen| there.iter().any(|(_, name)| name == chosen));
        let wanted: Vec<_> = there.into_iter().filter(|(_, name)| only.is_none_or(|only| only == name)).collect();
        let mut news = Plugged::default();
        let common = &self.common;
        self.listening.retain(|heard| {
            let stays = wanted.iter().any(|(port, _)| port.id() == heard.id);
            if !stays {
                if let Ok(mut keyboard) = heard.keyboard.lock() {
                    keyboard.let_go(true, common);
                }
                news.went.push(heard.name.clone());
            }
            stays
        });
        self.refused.retain(|id| wanted.iter().any(|(port, _)| port.id() == *id));
        for (port, name) in wanted {
            let id = port.id();
            if self.refused.contains(&id) || self.listening.iter().any(|heard| heard.id == id) {
                continue;
            }
            match self.listen(&port, &name) {
                Some(heard) => {
                    self.listening.push(heard);
                    news.came.push(name);
                }
                None => {
                    self.refused.push(id);
                    news.mute.push(name);
                }
            }
        }
        news
    }

    fn listen(&self, port: &midir::MidiInputPort, name: &str) -> Option<Listening> {
        let itself = self.outside.as_ref().is_some_and(|outside| same_piano(outside, name));
        let keyboard = Arc::new(Mutex::new(Keyboard { itself, ..Default::default() }));
        let (heard, common) = (keyboard.clone(), self.common.clone());
        let hears = move |_: u64, message: &[u8], _: &mut ()| {
            if let Ok(mut keyboard) = heard.lock() {
                keyboard.hear(message, &common);
            }
        };
        let connection = midir::MidiInput::new(NAME).ok()?.connect(port, "utakey-in", hears, ()).ok()?;
        Some(Listening { id: port.id(), name: name.to_string(), keyboard, _connection: connection })
    }

    /// The music is sent to this piano from now on, or to none.
    pub fn set_outside(&mut self, outside: Option<String>) {
        for heard in &self.listening {
            if let Ok(mut keyboard) = heard.keyboard.lock() {
                keyboard.itself = outside.as_ref().is_some_and(|outside| same_piano(outside, &heard.name));
            }
        }
        self.outside = outside;
    }

    /// try the ones that didn't answer once more
    pub fn ask_again(&mut self) {
        self.refused.clear();
    }

    pub fn listening(&self) -> impl Iterator<Item = &str> {
        self.listening.iter().map(|heard| heard.name.as_str())
    }

    /// is what you play to be heard right now?
    pub fn set_aloud(&self, aloud: bool) {
        self.common.aloud.store(aloud, Ordering::Relaxed);
    }

    /// some pedals work the wrong way round on some pianos
    pub fn set_contrary(&self, contrary: bool) {
        self.common.contrary.store(contrary, Ordering::Relaxed);
    }

    pub fn set_touch(&self, touch: Touch) {
        self.common.touch.store(touch as u8, Ordering::Relaxed);
    }

    /// the controls that play another part than they usually do
    pub fn set_roles(&self, changed: &BTreeMap<u8, Role>) {
        for control in 0..120u8 {
            let role = changed.get(&control).copied().unwrap_or(Role::usual(control));
            self.common.roles[control as usize].store(role as u8, Ordering::Relaxed);
        }
    }

    /// the pedal, knob or button that was moved last
    pub fn moved(&self) -> Option<Moved> {
        self.common.moved.lock().ok().and_then(|moved| *moved)
    }

    /// as if it came from a keyboard, for trying things out without one
    pub fn hear(&self, message: &[u8]) {
        Keyboard::default().hear(message, &self.common);
    }

    /// typing-keyboard and mouse notes join the queue too — same river
    pub fn push_local(&self, note: InputNote) {
        self.push(Input::Key(InputNote { vel: self.common.softened(note.vel), ..note }));
    }

    pub fn push(&self, input: Input) {
        if let Input::Soft(down) = input {
            self.common.soft.store(down, Ordering::Relaxed);
        }
        self.common.queue(input, false);
    }

    /// a letter key went down or came up
    pub fn typing_key(&mut self, key: KeyCode, down: bool, base_octave: i32) {
        if down {
            if let Some(pitch) = typing_key_to_pitch(key, base_octave) {
                self.typing.insert(key, pitch);
                self.push_local(InputNote { pitch, vel: 92, on: true });
            }
        } else if let Some(pitch) = self.typing.remove(&key) {
            self.push_local(InputNote { pitch, vel: 0, on: false });
        }
    }

    /// forget everything in flight: queued notes and keys thought to be down
    pub fn clear(&mut self) {
        self.typing.clear();
        self.drain();
    }

    /// everything that arrived since the last drain
    pub fn drain(&self) -> Vec<Arrived> {
        match self.common.queue.lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(_) => Vec::new(),
        }
    }
}

/// the typing keyboard as two octaves of piano: the upper row starts at C,
/// the lower row an octave below — the layout every virtual piano uses
pub fn typing_key_to_pitch(key: KeyCode, base_octave: i32) -> Option<u8> {
    use KeyCode::*;
    // (key, semitones above the row's C)
    let upper = [
        (Q, 0), (W, 2), (E, 4), (R, 5), (T, 7), (Y, 9), (U, 11), (I, 12),
        (O, 14), (P, 16),
    ];
    let upper_black = [
        (Key2, 1), (Key3, 3), (Key5, 6), (Key6, 8), (Key7, 10), (Key9, 13), (Key0, 15),
    ];
    let lower = [
        (Z, 0), (X, 2), (C, 4), (V, 5), (B, 7), (N, 9), (M, 11),
    ];
    let lower_black = [(S, 1), (D, 3), (G, 6), (H, 8), (J, 10)];
    let c4 = 60 + (base_octave - 4) * 12;
    for (k, semi) in upper.iter().chain(upper_black.iter()) {
        if *k == key {
            return Some((c4 + semi).clamp(0, 127) as u8);
        }
    }
    for (k, semi) in lower.iter().chain(lower_black.iter()) {
        if *k == key {
            return Some((c4 - 12 + semi).clamp(0, 127) as u8);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// what a keyboard says, one message after another, and what comes of it
    fn heard_by(common: &Common, messages: &[&[u8]]) -> Vec<Input> {
        let mut keyboard = Keyboard::default();
        messages.iter().for_each(|message| keyboard.hear(message, common));
        std::mem::take(&mut *common.queue.lock().unwrap()).into_iter().map(|arrived| arrived.input).collect()
    }

    fn heard(messages: &[&[u8]]) -> Vec<Input> {
        heard_by(&Common::new(None), messages)
    }

    fn key(pitch: u8, vel: u8, on: bool) -> Input {
        Input::Key(InputNote { pitch, vel, on })
    }

    #[test]
    fn note_on_zero_velocity_is_off() {
        assert_eq!(heard(&[&[0x90, 60, 100], &[0x90, 60, 0], &[0x83, 60, 64]]), [key(60, 100, true), key(60, 0, false), key(60, 64, false)]);
    }

    #[test]
    fn every_control_midi_has_a_name_for_does_its_part() {
        let said = heard(&[&[0xB0, 64, 127], &[0xB2, 64, 40], &[0xB0, 66, 127], &[0xB0, 66, 10], &[0xB0, 67, 90], &[0xB0, 11, 80], &[0xB0, 1, 5], &[0xB0, 7, 100]]);
        let wanted = [Input::Pedal(127), Input::Pedal(40), Input::Sostenuto(true), Input::Sostenuto(false), Input::Soft(90), Input::Dial(Dial::Expression, 80), Input::Dial(Dial::Modulation, 5), Input::Volume(100)];
        assert_eq!(said, wanted);
        assert_eq!(heard(&[&[0xE0, 0, 64], &[0xE0, 127, 127], &[0xE0, 0, 0]]), [Input::Bend(0), Input::Bend(8191), Input::Bend(-8192)]);
        // its clock, its heartbeat, its sounds, and knobs that nothing is on
        assert_eq!(heard(&[&[0xFE], &[0xF8], &[0xC0, 4], &[0xB0, 20, 90], &[0xD0, 50], &[]]), []);
        let buttons = heard(&[&[0xFA], &[0xFC], &[0xF0, 0x7F, 0x7F, 0x06, 0x06, 0xF7], &[0xF0, 0x7F, 0x00, 0x06, 0x02, 0xF7]]);
        assert_eq!(buttons, [Input::Do(Act::Play), Input::Do(Act::Stop), Input::Do(Act::Record), Input::Do(Act::Play)]);
    }

    #[test]
    fn the_piano_that_plays_the_music_gets_none_of_its_own_keys_back() {
        let (sent, played) = std::sync::mpsc::channel();
        let common = Common::new(Some(Fingers::to(sent)));
        common.aloud.store(true, Ordering::Relaxed);
        let mut keyboard = Keyboard { itself: true, ..Default::default() };
        [[0x90, 60, 100], [0xB0, 64, 127], [0x80, 60, 0]].iter().for_each(|message| keyboard.hear(message, &common));
        let arrived = std::mem::take(&mut *common.queue.lock().unwrap());
        assert!(arrived.len() == 3 && arrived.iter().all(|a| a.sounded), "it is heard, and sounds by itself");
        assert_eq!(played.try_iter().count(), 0);
        // while any other keyboard plays on it
        Keyboard::default().hear(&[0x90, 60, 100], &common);
        assert_eq!(played.try_iter().count(), 1);
    }

    #[test]
    fn a_contrary_pedal_is_put_right() {
        let common = Common::new(None);
        common.contrary.store(true, Ordering::Relaxed);
        let said = heard_by(&common, &[&[0xB0, 64, 0], &[0xB0, 64, 127], &[0xB0, 66, 127]]);
        assert_eq!(said, [Input::Pedal(127), Input::Pedal(0), Input::Sostenuto(true)], "only that one");
    }

    #[test]
    fn the_soft_pedal_softens_what_is_struck_under_it() {
        let common = Common::new(None);
        // it may be on another keyboard than the keys
        heard_by(&common, &[&[0xB0, 67, 127]]);
        let said = heard_by(&common, &[&[0x90, 60, 100], &[0x90, 60, 1], &[0x90, 60, 0]]);
        assert_eq!(said, [key(60, 70, true), key(60, 1, true), key(60, 0, false)], "never so soft that it is let go");
        heard_by(&common, &[&[0xB0, 67, 64]]);
        assert_eq!(heard_by(&common, &[&[0x90, 60, 100]]), [key(60, 85, true)], "halfway");
        heard_by(&common, &[&[0xB0, 67, 0]]);
        assert_eq!(heard_by(&common, &[&[0x90, 60, 100]]), [key(60, 100, true)]);
    }

    #[test]
    fn your_touch_can_be_made_lighter_or_heavier() {
        for vel in 1..=127 {
            let [light, normal, heavy, even] = Touch::ALL.map(|touch| touch.feel(vel));
            assert!(light >= normal && normal >= heavy && heavy >= 1 && normal == vel && even == 90, "{vel}");
        }
        assert_eq!(Touch::ALL.map(|touch| touch.feel(127)), [127, 127, 127, 90]);
        assert_eq!(Touch::ALL.map(|touch| touch.feel(0)), [0; 4], "let go is let go");
    }

    #[test]
    fn a_pedal_or_button_can_be_given_another_part() {
        let hub = InputHub::new(None);
        let said = |messages: &[&[u8]]| heard_by(&hub.common, messages);
        // a foot controller that calls itself number 4
        assert_eq!(said(&[&[0xB0, 4, 100]]), []);
        assert_eq!(hub.moved(), Some(Moved { control: 4, value: 100 }));
        hub.set_roles(&[(4, Role::Sustain), (20, Role::PlayPause), (64, Role::Nothing)].into());
        assert_eq!(said(&[&[0xB0, 4, 100], &[0xB0, 64, 127]]), [Input::Pedal(100)]);
        // a button counts once, as it goes down
        assert_eq!(said(&[&[0xB0, 20, 127], &[0xB0, 20, 0]]), [Input::Do(Act::PlayPause)]);
        hub.set_roles(&BTreeMap::new());
        assert_eq!(said(&[&[0xB0, 64, 127]]), [Input::Pedal(127)]);
        assert!((0..=127).all(|control| Role::ALL[Role::usual(control) as usize] == Role::usual(control)));
    }

    #[test]
    fn what_comes_with_a_control_isnt_taken_for_one() {
        let hub = InputHub::new(None);
        // the wheel, finely, and how exactly a key was struck
        heard_by(&hub.common, &[&[0xB0, 1, 50], &[0xB0, 33, 7], &[0xB0, 88, 3]]);
        assert_eq!(hub.moved(), Some(Moved { control: 1, value: 50 }));
        heard_by(&hub.common, &[&[0xB0, 40, 7]]);
        assert_eq!(hub.moved(), Some(Moved { control: 40, value: 7 }));
    }

    #[test]
    fn an_unplugged_keyboard_lets_go_of_everything() {
        let common = Common::new(None);
        let mut keyboard = Keyboard::default();
        for message in [[0x90, 60, 90], [0x90, 64, 90], [0x80, 64, 0], [0xB0, 64, 127], [0xB0, 67, 127], [0xB0, 11, 20]] {
            keyboard.hear(&message, &common);
        }
        common.queue.lock().unwrap().clear();
        keyboard.let_go(true, &common);
        let said: Vec<_> = common.queue.lock().unwrap().iter().map(|a| a.input).collect();
        assert_eq!(said, [key(60, 0, false), Input::Dial(Dial::Expression, 127), Input::Pedal(0), Input::Soft(0), Input::Bend(0)]);
        assert_eq!(common.softened(100), 100);
    }

    #[test]
    fn shifting_the_octave_does_not_strand_a_note() {
        let mut hub = InputHub::new(None);
        hub.typing_key(KeyCode::Q, true, 4);
        hub.typing_key(KeyCode::Q, false, 5);
        let got: Vec<_> = hub.drain().into_iter().map(|a| a.input).collect();
        assert_eq!(got, [key(60, 92, true), key(60, 0, false)]);
    }

    #[test]
    fn typing_rows_span_two_octaves() {
        use macroquad::prelude::KeyCode::*;
        // q is middle c when the base octave is 4
        assert_eq!(typing_key_to_pitch(Q, 4), Some(60));
        // z is the c below that
        assert_eq!(typing_key_to_pitch(Z, 4), Some(48));
        // 2 is c sharp
        assert_eq!(typing_key_to_pitch(Key2, 4), Some(61));
        // shifting the base octave moves everything
        assert_eq!(typing_key_to_pitch(Q, 5), Some(72));
    }
}
