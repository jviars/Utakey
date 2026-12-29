//! Where your playing comes from: a real MIDI keyboard, the typing
//! keyboard, or the mouse on the on-screen keys — all three arrive as
//! the same little events, so the practice engine cannot tell them apart.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// one key going down or coming up, from any source
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputNote {
    pub pitch: u8,
    /// 1-127 how hard; note-offs carry the release velocity or zero
    pub vel: u8,
    pub on: bool,
}

#[derive(Clone, Debug)]
pub struct MidiDeviceInfo {
    pub index: usize,
    pub name: String,
}

/// raw events wait in a thread-safe queue; the audio callback and the MIDI
/// thread are both in a hurry, so nobody locks for long
type Queue = Arc<Mutex<VecDeque<InputNote>>>;

pub struct InputHub {
    queue: Queue,
    connection: Option<midir::MidiInputConnection<()>>,
    /// the device we are listening to, if any — kept as a name so the
    /// settings can remember it across runs
    pub connected_name: Option<String>,
}

impl InputHub {
    pub fn new() -> Self {
        InputHub { queue: Arc::new(Mutex::new(VecDeque::new())), connection: None, connected_name: None }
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
                    if let Some(note) = parse_message(message) {
                        if let Ok(mut q) = queue.lock() {
                            q.push_back(note);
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
        if let Ok(mut q) = self.queue.lock() {
            q.push_back(note);
        }
    }

    /// everything that arrived since the last drain
    pub fn drain(&self) -> Vec<InputNote> {
        match self.queue.lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(_) => Vec::new(),
        }
    }
}

/// midi bytes to a note event; note-on with velocity zero is a note-off,
/// the oldest trick in the book
fn parse_message(message: &[u8]) -> Option<InputNote> {
    if message.len() < 3 {
        return None;
    }
    let kind = message[0] & 0xF0;
    match kind {
        0x90 => Some(InputNote {
            pitch: message[1],
            vel: message[2],
            on: message[2] > 0,
        }),
        0x80 => Some(InputNote { pitch: message[1], vel: message[2], on: false }),
        _ => None,
    }
}

/// the typing keyboard as two octaves of piano: the upper row starts at C,
/// the lower row an octave below — the layout every virtual piano uses
pub fn typing_key_to_pitch(key: macroquad::prelude::KeyCode, base_octave: i32) -> Option<u8> {
    use macroquad::prelude::KeyCode::*;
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

/// the keys that make notes, for "is this keypress music or a command"
pub fn is_typing_note_key(key: macroquad::prelude::KeyCode) -> bool {
    typing_key_to_pitch(key, 4).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_on_zero_velocity_is_off() {
        let on = parse_message(&[0x90, 60, 100]).unwrap();
        assert!(on.on && on.pitch == 60 && on.vel == 100);
        let off = parse_message(&[0x90, 60, 0]).unwrap();
        assert!(!off.on);
        let real_off = parse_message(&[0x80, 60, 64]).unwrap();
        assert!(!real_off.on);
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
