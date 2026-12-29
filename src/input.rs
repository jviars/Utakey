//! Where your playing comes from: a real MIDI keyboard, the typing
//! keyboard, or the mouse on the on-screen keys — all three arrive as
//! the same little events, so the practice engine cannot tell them apart.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use macroquad::prelude::KeyCode;

use crate::midi::SUSTAIN_PEDAL;

/// one key going down or coming up, from any source
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputNote {
    pub pitch: u8,
    /// 1-127 how hard; note-offs carry the release velocity or zero
    pub vel: u8,
    pub on: bool,
}

/// what comes from a keyboard: keys, and the sustain pedal, 0 up to 127
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Key(InputNote),
    Pedal(u8),
}

#[derive(Clone, Debug)]
pub struct MidiDeviceInfo {
    pub index: usize,
    pub name: String,
}

/// raw events wait in a thread-safe queue; the audio callback and the MIDI
/// thread are both in a hurry, so nobody locks for long
type Queue = Arc<Mutex<VecDeque<Input>>>;

pub struct InputHub {
    queue: Queue,
    connection: Option<midir::MidiInputConnection<()>>,
    /// the device we are listening to, if any — kept as a name so the
    /// settings can remember it across runs
    pub connected_name: Option<String>,
    /// the pitch each typing key is sounding. Shifting the octave while a key
    /// is down must not change which note its release lets go
    typing: HashMap<KeyCode, u8>,
}

impl Default for InputHub {
    fn default() -> Self {
        Self::new()
    }
}

impl InputHub {
    pub fn new() -> Self {
        InputHub { queue: Arc::new(Mutex::new(VecDeque::new())), connection: None, connected_name: None, typing: HashMap::new() }
    }

    /// every input device the system can see right now
    pub fn devices() -> Vec<MidiDeviceInfo> {
        let Ok(input) = midir::MidiInput::new("subarashi") else { return Vec::new() };
        input
            .ports()
            .iter()
            .enumerate()
            .map(|(index, p)| MidiDeviceInfo {
                index,
                name: input.port_name(p).unwrap_or_else(|_| "Unknown device".into()),
            })
            .collect()
    }

    /// listen to a device by index; pass None to go quiet.
    /// returns the name it connected to, or why not
    pub fn connect(&mut self, index: Option<usize>) -> Result<Option<String>, String> {
        self.connection = None;
        self.connected_name = None;
        let Some(index) = index else { return Ok(None) };
        let input = midir::MidiInput::new("subarashi").map_err(|e| e.to_string())?;
        let ports = input.ports();
        let port = ports.get(index).ok_or_else(|| "device went away".to_string())?;
        let name = input.port_name(port).unwrap_or_else(|_| "Unknown device".into());
        let queue = self.queue.clone();
        let conn = input
            .connect(
                port,
                "subarashi-in",
                move |_stamp, message, _| {
                    if let Some(input) = parse_message(message) {
                        if let Ok(mut q) = queue.lock() {
                            q.push_back(input);
                        }
                    }
                },
                (),
            )
            .map_err(|e| e.to_string())?;
        self.connection = Some(conn);
        self.connected_name = Some(name.clone());
        Ok(Some(name))
    }

    /// typing-keyboard and mouse notes join the queue too — same river
    pub fn push_local(&self, note: InputNote) {
        self.push(Input::Key(note));
    }

    pub fn push(&self, input: Input) {
        if let Ok(mut q) = self.queue.lock() {
            q.push_back(input);
        }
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
    pub fn drain(&self) -> Vec<Input> {
        match self.queue.lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(_) => Vec::new(),
        }
    }
}

/// midi bytes to something played; note-on with velocity zero is a note-off,
/// the oldest trick in the book
fn parse_message(message: &[u8]) -> Option<Input> {
    let &[status, a, b, ..] = message else { return None };
    let (a, b) = (a & 0x7F, b & 0x7F);
    match status & 0xF0 {
        0x90 => Some(Input::Key(InputNote { pitch: a, vel: b, on: b > 0 })),
        0x80 => Some(Input::Key(InputNote { pitch: a, vel: b, on: false })),
        0xB0 if a == SUSTAIN_PEDAL => Some(Input::Pedal(b)),
        _ => None,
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

    #[test]
    fn note_on_zero_velocity_is_off() {
        let key = |vel, on| Some(Input::Key(InputNote { pitch: 60, vel, on }));
        assert_eq!(parse_message(&[0x90, 60, 100]), key(100, true));
        assert_eq!(parse_message(&[0x90, 60, 0]), key(0, false));
        assert_eq!(parse_message(&[0x83, 60, 64]), key(64, false));
    }

    #[test]
    fn the_sustain_pedal_is_heard_and_other_controls_are_not() {
        assert_eq!(parse_message(&[0xB0, 64, 127]), Some(Input::Pedal(127)));
        assert_eq!(parse_message(&[0xB2, 64, 0]), Some(Input::Pedal(0)));
        assert_eq!(parse_message(&[0xB0, 1, 90]), None);
        assert_eq!(parse_message(&[0xFE]), None);
    }

    #[test]
    fn shifting_the_octave_does_not_strand_a_note() {
        let mut hub = InputHub::new();
        hub.typing_key(KeyCode::Q, true, 4);
        hub.typing_key(KeyCode::Q, false, 5);
        let got: Vec<_> = hub.drain();
        let key = |vel, on| Input::Key(InputNote { pitch: 60, vel, on });
        assert_eq!(got, vec![key(92, true), key(0, false)]);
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
