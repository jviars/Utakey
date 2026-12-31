//! The room the piano stands in: Freeverb, by Jezar at Dreampoint, who gave it
//! to everyone. Eight echoes of slightly different lengths feed themselves on
//! each side, and four more smear them until no single one can be told.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Room {
    /// the bare recording of the piano
    None,
    #[default]
    Room,
    Hall,
    Church,
}

impl Room {
    pub const ALL: [Room; 4] = [Room::None, Room::Room, Room::Hall, Room::Church];

    pub fn name(self) -> &'static str {
        match self {
            Room::None => "None",
            Room::Room => "Room",
            Room::Hall => "Hall",
            Room::Church => "Church",
        }
    }

    /// how much of an echo comes back each time, and how much of its brightness
    /// is lost on the way
    fn walls(self) -> (f32, f32) {
        match self {
            Room::None | Room::Room => (0.84, 0.2),
            Room::Hall => (0.93, 0.2),
            Room::Church => (0.965, 0.25),
        }
    }

    /// the longer it rings the more of it there is at any moment. This makes
    /// up for it, so that another room isn't louder, only larger
    fn level(self) -> f32 {
        let power = |back: f32| 1.0 - back * back;
        0.015 * (power(self.walls().0) / power(Room::Room.walls().0)).sqrt()
    }
}

/// How bright the piano is: what is low is told from what is high, and one
/// gets a little louder as the other gets softer.
pub struct Tone {
    /// how much of what is new gets through to the low part
    slow: f32,
    low: [f32; 2],
    /// where the two are going, and where they are
    wanted: (f32, f32),
    now: (f32, f32),
}

impl Tone {
    /// where low ends and high begins, in cycles a second
    const MIDDLE: f32 = 900.0;

    pub fn new(rate: u32) -> Self {
        Tone { slow: 1.0 - (-std::f32::consts::TAU * Self::MIDDLE / rate as f32).exp(), low: [0.0; 2], wanted: (1.0, 1.0), now: (1.0, 1.0) }
    }

    /// -1 dark, 0 as it is, 1 bright
    pub fn set(&mut self, tone: f32) {
        let louder = |decibels: f32| 10f32.powf(tone * decibels / 20.0);
        self.wanted = (louder(-3.0), louder(8.0));
    }

    pub fn change(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.wanted == (1.0, 1.0) && self.now == (1.0, 1.0) {
            return;
        }
        for (l, r) in left.iter_mut().zip(right) {
            // gradually, or it would crackle
            self.now.0 += (self.wanted.0 - self.now.0) * 0.001;
            self.now.1 += (self.wanted.1 - self.now.1) * 0.001;
            for (sample, low) in [l, r].into_iter().zip(&mut self.low) {
                *low += (*sample - *low) * self.slow;
                if low.abs() < NOTHING {
                    *low = 0.0;
                }
                *sample = *low * self.now.0 + (*sample - *low) * self.now.1;
            }
        }
        if (self.now.0 - self.wanted.0).abs() + (self.now.1 - self.wanted.1).abs() < 0.0005 {
            self.now = self.wanted;
        }
    }
}

/// in samples, at 44100 a second
const ECHOES: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const SMEARS: [usize; 4] = [556, 441, 341, 225];
/// how much later everything is on the right, which makes it wide
const APART: usize = 23;
/// numbers smaller than this take a processor far longer, and can't be heard
const NOTHING: f32 = 1e-12;

struct Echo {
    line: Vec<f32>,
    at: usize,
    dull: f32,
}

impl Echo {
    fn new(length: usize) -> Self {
        Echo { line: vec![0.0; length], at: 0, dull: 0.0 }
    }

    fn turn(&mut self) {
        self.at = (self.at + 1) % self.line.len();
    }

    fn echo(&mut self, input: f32, back: f32, loss: f32) -> f32 {
        let out = self.line[self.at];
        self.dull = out + (self.dull - out) * loss;
        if self.dull.abs() < NOTHING {
            self.dull = 0.0;
        }
        self.line[self.at] = input + self.dull * back;
        self.turn();
        out
    }

    fn smear(&mut self, input: f32) -> f32 {
        let before = self.line[self.at];
        let kept = input + before * 0.5;
        self.line[self.at] = if kept.abs() < NOTHING { 0.0 } else { kept };
        self.turn();
        before - input
    }
}

struct Side {
    echoes: [Echo; 8],
    smears: [Echo; 4],
}

pub struct Reverb {
    sides: [Side; 2],
    room: Room,
    /// how much is heard now, and how much soon: it slides, which can't be heard
    amount: f32,
    wanted: f32,
    /// has something been played since it was last quite still?
    ringing: bool,
}

impl Reverb {
    pub fn new(rate: u32) -> Self {
        let line = |length: usize| Echo::new((length as f64 * rate as f64 / 44_100.0).round() as usize);
        let side = |later: usize| Side { echoes: ECHOES.map(|l| line(l + later)), smears: SMEARS.map(|l| line(l + later)) };
        Reverb { sides: [side(0), side(APART)], room: Room::None, amount: 0.0, wanted: 0.0, ringing: false }
    }

    pub fn set(&mut self, room: Room, amount: f32) {
        self.wanted = if room == Room::None { 0.0 } else { amount.clamp(0.0, 1.0) };
        if room != Room::None {
            self.room = room;
        }
    }

    /// nothing rings on
    pub fn hush(&mut self) {
        if self.ringing {
            for echo in self.sides.iter_mut().flat_map(|side| side.echoes.iter_mut().chain(&mut side.smears)) {
                echo.line.fill(0.0);
                echo.dull = 0.0;
            }
        }
        self.ringing = false;
    }

    /// add the room to what is played in it
    pub fn add(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.wanted == 0.0 && self.amount < 0.0001 {
            // or what was played long ago would be heard when it comes back
            self.amount = 0.0;
            return self.hush();
        }
        self.ringing = true;
        let ((back, loss), level) = (self.room.walls(), self.room.level());
        for (l, r) in left.iter_mut().zip(right) {
            self.amount += (self.wanted - self.amount) * 0.002;
            let input = (*l + *r) * level;
            for (side, out) in self.sides.iter_mut().zip([l, r]) {
                let echoes: f32 = side.echoes.iter_mut().map(|echo| echo.echo(input, back, loss)).sum();
                *out += side.smears.iter_mut().fold(echoes, |sound, smear| smear.smear(sound)) * self.amount;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// how loud a click still is, a while after it, in stretches of a quarter
    /// of a second
    fn rings(room: Room, amount: f32) -> Vec<f32> {
        let mut reverb = Reverb::new(48_000);
        reverb.set(room, amount);
        reverb.add(&mut [0.0; 9600], &mut [0.0; 9600]);
        let (mut l, mut r) = (vec![0.0; 192_000], vec![0.0; 192_000]);
        (l[0], r[0]) = (1.0, 1.0);
        reverb.add(&mut l, &mut r);
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        (l[0], r[0]) = (0.0, 0.0);
        l.chunks(12_000).zip(r.chunks(12_000)).map(|(l, r)| l.iter().chain(r).map(|s| s * s).sum::<f32>().sqrt()).collect()
    }

    #[test]
    fn a_larger_room_rings_longer() {
        let [none, room, hall, church] = Room::ALL.map(|room| rings(room, 1.0));
        assert!(none.iter().all(|s| *s == 0.0), "nothing is added where there is no room");
        // two seconds later
        assert!(room[8] < hall[8] * 0.2 && hall[8] < church[8] * 0.7, "{} {} {}", room[8], hall[8], church[8]);
        // and none of them goes on for ever
        for ring in [room, hall, church] {
            assert!(ring[0] > 0.0 && ring[15] < ring[0] * 0.1, "{ring:?}");
        }
    }

    #[test]
    fn the_amount_is_how_loud_it_is() {
        let (some, all) = (rings(Room::Hall, 0.25), rings(Room::Hall, 1.0));
        assert!((some[1] * 4.0 / all[1] - 1.0).abs() < 0.02, "{} {}", some[1], all[1]);
    }

    #[test]
    fn hushed_it_says_nothing_more() {
        let mut reverb = Reverb::new(44_100);
        reverb.set(Room::Church, 1.0);
        reverb.add(&mut [0.5; 9000], &mut [0.5; 9000]);
        reverb.hush();
        let (mut l, mut r) = ([0.0; 4000], [0.0; 4000]);
        reverb.add(&mut l, &mut r);
        assert!(l.iter().chain(&r).all(|s| *s == 0.0));
    }
}
