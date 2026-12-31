//! The strings nobody struck. With the pedal down every damper is off, and what
//! is played makes the others hum along, those most that share a tone with it.
//! Each string here is a line of sound that feeds itself, as long as one turn of
//! its tone, and loses what is high in it first.

use crate::reverb::NOTHING;

/// the keys that have a string, and from where on it has no damper
const LOWEST: u8 = 21;
const HIGHEST: u8 = 108;
const UNDAMPED: u8 = 90;
/// how much of what is played gets into a string
const LEVEL: f32 = 0.0013;
/// how long it takes the felt to stop a string, in seconds
const FELT: f32 = 0.18;
/// what is as high as this, in cycles a second, is gone after so many seconds
const HIGH: (f32, f32) = (3000.0, 0.9);

struct One {
    key: u8,
    line: Vec<f32>,
    at: usize,
    /// how far between two samples it is read
    part: f32,
    dull: f32,
    /// how much of its brightness is lost each turn, and how much of it comes
    /// back: with the damper on it, and off
    loss: f32,
    back: (f32, f32),
    /// How much of what is played it hears now, and at most: a heavy string
    /// is harder to move but takes longer turns
    hears: f32,
    most: f32,
    /// nothing below its own tone moves it
    slow: f32,
    low: f32,
    sides: (f32, f32),
    still: bool,
}

/// what is left of a tone after one turn, for it to be gone after so long
fn turn(pitch: f32, seconds: f32) -> f32 {
    10f32.powf(-3.0 / (pitch * seconds))
}

impl One {
    fn new(key: u8, rate: f32) -> One {
        let pitch = 440.0 * 2f32.powf((key as f32 - 69.0) / 12.0);
        let around = |tone: f32| std::f32::consts::TAU * (tone / rate).min(0.45);
        let passes = |loss: f32, tone: f32| (1.0 - loss) / (1.0 - 2.0 * loss * around(tone).cos() + loss * loss).sqrt();
        // the loss that takes the high part away in time
        let high = HIGH.0.max(pitch * 2.0);
        let (mut less, mut more) = (0.0, 0.95);
        for _ in 0..24 {
            let middle = (less + more) / 2.0;
            if passes(middle, high) > turn(pitch, HIGH.1) { less = middle } else { more = middle }
        }
        let loss = less;
        // that takes a moment itself, which would make the string flat
        let w = around(pitch);
        let takes = (loss * w.sin()).atan2(1.0 - loss * w.cos()) / w;
        let long = (rate / pitch - takes).max(2.0);
        let line = long.ceil() as usize;
        let rings = 9.0 * 2f32.powf(-((key - LOWEST) as f32) / 34.0);
        let back = |seconds: f32| (turn(pitch, seconds) / passes(loss, pitch)).min(0.9995);
        // low strings on the left, high ones on the right
        let side = 0.3 + 0.4 * (key - LOWEST) as f32 / (HIGHEST - LOWEST) as f32;
        One {
            key,
            line: vec![0.0; line],
            at: 0,
            part: line as f32 - long,
            dull: 0.0,
            loss,
            back: (back(FELT), back(rings)),
            hears: 0.0,
            most: (262.0 / pitch).powf(0.6),
            slow: 1.0 - (-around(pitch * 0.8)).exp(),
            low: 0.0,
            sides: ((1.0 - side).sqrt(), side.sqrt()),
            still: true,
        }
    }

    fn hush(&mut self) {
        self.line.fill(0.0);
        (self.dull, self.hears, self.low, self.still) = (0.0, 0.0, 0.0, true);
    }

    /// one stretch of sound: what is played goes in, and what it hums comes out
    fn hum(&mut self, played: &[f32], lifted: f32, struck: bool, amount: f32, left: &mut [f32], right: &mut [f32]) {
        let lifted = if self.key >= UNDAMPED { 1.0 } else { lifted };
        // one that is struck sounds already
        let wanted = if struck { 0.0 } else { lifted * self.most };
        if self.still && wanted == 0.0 {
            return;
        }
        self.still = false;
        let back = self.back.0 + (self.back.1 - self.back.0) * lifted.powf(0.25);
        let (a, b) = (self.sides.0 * amount, self.sides.1 * amount);
        let mut most = 0f32;
        let long = self.line.len();
        for ((played, l), r) in played.iter().zip(left).zip(right) {
            self.hears += (wanted - self.hears) * 0.004;
            let next = if self.at + 1 == long { 0 } else { self.at + 1 };
            let out = self.line[self.at] + (self.line[next] - self.line[self.at]) * self.part;
            self.dull = out + (self.dull - out) * self.loss;
            if self.dull.abs() < NOTHING {
                self.dull = 0.0;
            }
            self.low += (played - self.low) * self.slow;
            self.line[self.at] = (played - self.low) * self.hears + self.dull * back;
            self.at = next;
            (*l, *r) = (*l + out * a, *r + out * b);
            most = most.max(out.abs());
        }
        if self.low.abs() < NOTHING {
            self.low = 0.0;
        }
        // a whole turn of it without a sound
        if wanted == 0.0 && self.hears < 0.001 && most * LEVEL < 1e-6 && played.len() >= long.min(256) {
            self.hush();
        }
    }
}

pub struct Strings {
    all: Vec<One>,
    /// what is played, without what is too low to be a tone
    played: Vec<f32>,
    slow: f32,
    low: f32,
    amount: f32,
    wanted: f32,
    lifted: f32,
    struck: u128,
}

impl Strings {
    pub fn new(rate: u32) -> Strings {
        Strings {
            all: (LOWEST..=HIGHEST).map(|key| One::new(key, rate as f32)).collect(),
            played: vec![0.0; 1024],
            slow: 1.0 - (-std::f32::consts::TAU * 50.0 / rate as f32).exp(),
            low: 0.0,
            amount: 0.0,
            wanted: 0.0,
            lifted: 0.0,
            struck: 0,
        }
    }

    /// how much of them is heard, 0 to 1
    pub fn set(&mut self, amount: f32) {
        self.wanted = amount.clamp(0.0, 1.0);
    }

    /// how far the dampers are off, and the keys that sound themselves
    pub fn follow(&mut self, lifted: f32, struck: u128) {
        (self.lifted, self.struck) = (lifted, struck);
    }

    pub fn hush(&mut self) {
        self.all.iter_mut().filter(|one| !one.still).for_each(One::hush);
        self.low = 0.0;
    }

    /// add what they hum to what is played
    pub fn add(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.wanted == 0.0 && self.amount < 0.0001 {
            self.amount = 0.0;
            return self.hush();
        }
        for (left, right) in left.chunks_mut(1024).zip(right.chunks_mut(1024)) {
            // slowly enough not to be heard doing it
            let before = self.amount;
            self.amount += (self.wanted - self.amount) * (left.len() as f32 * 0.002).min(1.0);
            let played = &mut self.played[..left.len()];
            for ((played, l), r) in played.iter_mut().zip(left.iter()).zip(right.iter()) {
                let both = (l + r) * LEVEL;
                self.low += (both - self.low) * self.slow;
                *played = both - self.low;
            }
            let amount = (before + self.amount) / 2.0;
            for one in &mut self.all {
                one.hum(played, self.lifted, self.struck >> one.key & 1 == 1, amount, left, right);
            }
        }
        if self.low.abs() < NOTHING {
            self.low = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: usize = 48_000;

    /// A tone of this pitch with a few above it, struck and dying away. Gives
    /// what the strings add to it, second by second
    fn hums(key: u8, amount: f32, lifted: impl Fn(usize) -> f32, seconds: usize) -> Vec<Vec<f32>> {
        let mut strings = Strings::new(RATE as u32);
        strings.set(amount);
        let pitch = 440.0 * 2f32.powf((key as f32 - 69.0) / 12.0);
        let tone = |i: usize| {
            let t = i as f32 / RATE as f32;
            (1..8).map(|n| (std::f32::consts::TAU * pitch * n as f32 * t).sin() / n as f32).sum::<f32>() * 0.2 * (-3.0 * t).exp()
        };
        (0..seconds)
            .map(|second| {
                strings.follow(lifted(second), 1 << key);
                let dry: Vec<f32> = (0..RATE).map(|i| tone(second * RATE + i)).collect();
                let (mut l, mut r) = (dry.clone(), dry.clone());
                strings.add(&mut l, &mut r);
                l.iter().zip(&dry).map(|(l, dry)| l - dry).collect()
            })
            .collect()
    }

    fn loud(of: &[f32]) -> f32 {
        of.iter().map(|s| s * s).sum::<f32>().sqrt()
    }

    #[test]
    fn with_the_pedal_up_the_other_strings_are_silent() {
        let (up, down) = (hums(48, 1.0, |_| 0.0, 1), hums(48, 1.0, |_| 1.0, 1));
        // but for the highest, which have no dampers
        assert!(loud(&up[0]) < loud(&down[0]) * 0.1, "{} of {}", loud(&up[0]), loud(&down[0]));
        assert!(loud(&hums(48, 0.0, |_| 1.0, 1)[0]) == 0.0, "and it can be left out");
    }

    #[test]
    fn they_ring_on_under_the_pedal_and_stop_with_it() {
        let held = hums(48, 1.0, |_| 1.0, 6);
        let let_go = hums(48, 1.0, |second| if second < 2 { 1.0 } else { 0.0 }, 6);
        assert!(loud(&held[3]) > loud(&held[1]) * 0.05, "it is a while before they are still");
        assert!(loud(&held[5]) < loud(&held[1]), "but they never sing on for ever");
        assert!(loud(&let_go[3]) < loud(&held[3]) * 0.05, "{} of {}", loud(&let_go[3]), loud(&held[3]));
    }

    #[test]
    fn a_string_hums_at_its_own_pitch() {
        for key in [33u8, 57, 76, 88] {
            let mut one = One::new(key, RATE as f32);
            // a tap on it, and then only itself
            let mut tap = vec![0.0; RATE];
            tap[2000] = 1.0;
            one.hears = 1.0;
            let (mut l, mut r) = (vec![0.0; RATE], vec![0.0; RATE]);
            for ((tap, l), r) in tap.chunks(1000).zip(l.chunks_mut(1000)).zip(r.chunks_mut(1000)) {
                one.hum(tap, 1.0, false, 1.0, l, r);
            }
            // how much of a tone is in the second half of it
            let heard = |cents: f32| {
                let pitch = 440.0 * 2f32.powf((key as f32 - 69.0 + cents / 100.0) / 12.0);
                let turn = |i: usize| std::f64::consts::TAU * pitch as f64 * i as f64 / RATE as f64;
                let (a, b) = l[RATE / 4..].iter().enumerate().fold((0.0, 0.0), |(a, b), (i, s)| (a + *s as f64 * turn(i).cos(), b + *s as f64 * turn(i).sin()));
                a.hypot(b)
            };
            let best = (-12..=12).map(|c| c as f32 * 5.0).max_by(|a, b| heard(*a).total_cmp(&heard(*b))).unwrap();
            assert!(best.abs() <= 5.0, "{key} is {best} cents off");
        }
    }
}
