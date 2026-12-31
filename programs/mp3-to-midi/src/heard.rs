//! What was heard: keys and pedals, by the clock.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    pub on: f32,
    pub off: f32,
    pub pitch: u8,
    /// how hard the key was struck, 1 to 127
    pub loud: u8,
}

#[derive(Clone, Default, Debug)]
pub struct Heard {
    pub notes: Vec<Note>,
    /// from when to when the pedal on the right was down
    pub sustain: Vec<(f32, f32)>,
    /// and the one on the left
    pub soft: Vec<(f32, f32)>,
}

/// told how far it has got, 0 to 1; false to stop
pub type Tell<'a> = &'a mut dyn FnMut(f32) -> bool;

impl Heard {
    pub fn sorted(mut self) -> Heard {
        self.notes.sort_by(|a, b| a.on.total_cmp(&b.on).then(a.pitch.cmp(&b.pitch)));
        self.sustain.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.soft.sort_by(|a, b| a.0.total_cmp(&b.0));
        self
    }
}
