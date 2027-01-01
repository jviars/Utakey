//! Lighted keyboards: keys that glow so your hands know where to go.
//! The hardware listens for note messages on its midi input, so we
//! simply tell it which notes are coming and un-tell it when they pass.

use std::collections::HashSet;

use crate::i18n::say;
use crate::input::MidiDeviceInfo;

pub struct KeyLights {
    connection: Option<midir::MidiOutputConnection>,
    lit: HashSet<u8>,
    pub connected_name: Option<String>,
}

impl Default for KeyLights {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyLights {
    pub fn new() -> Self {
        KeyLights { connection: None, lit: HashSet::new(), connected_name: None }
    }

    /// every output device the system can see right now
    pub fn devices() -> Vec<MidiDeviceInfo> {
        let Ok(output) = midir::MidiOutput::new("utakey") else { return Vec::new() };
        output
            .ports()
            .iter()
            .enumerate()
            .map(|(index, p)| MidiDeviceInfo {
                index,
                name: output.port_name(p).unwrap_or_else(|_| say("Unknown device").into()),
            })
            .collect()
    }

    pub fn connect(&mut self, index: Option<usize>) -> Result<Option<String>, String> {
        self.all_off();
        self.connection = None;
        self.connected_name = None;
        let Some(index) = index else { return Ok(None) };
        let output = midir::MidiOutput::new("utakey").map_err(|e| e.to_string())?;
        let ports = output.ports();
        let port = ports.get(index).ok_or_else(|| say("device went away").to_string())?;
        let name = output.port_name(port).unwrap_or_else(|_| say("Unknown device").into());
        let conn = output.connect(port, "utakey-lights").map_err(|e| e.to_string())?;
        self.connection = Some(conn);
        self.connected_name = Some(name.clone());
        Ok(Some(name))
    }

    /// the set of keys that should be glowing right now; everything else
    /// is put out — only the differences are ever sent
    pub fn set_desired(&mut self, pitches: &[u8]) {
        let want: HashSet<u8> = pitches.iter().copied().collect();
        let lit = self.lit.clone();
        for pitch in lit.difference(&want) {
            self.send(false, *pitch);
        }
        for pitch in want.difference(&lit) {
            self.send(true, *pitch);
        }
        self.lit = want;
    }

    fn send(&mut self, on: bool, pitch: u8) {
        if let Some(conn) = &mut self.connection {
            // a middle velocity reads as a solid light on the common casio
            // and yamaha lighted ranges
            let message = if on { [0x90, pitch, 64] } else { [0x80, pitch, 0] };
            let _ = conn.send(&message);
        }
    }

    pub fn all_off(&mut self) {
        let lit: Vec<u8> = self.lit.iter().copied().collect();
        for pitch in lit {
            self.send(false, pitch);
        }
        self.lit.clear();
    }
}

impl Drop for KeyLights {
    fn drop(&mut self) {
        self.all_off();
    }
}
