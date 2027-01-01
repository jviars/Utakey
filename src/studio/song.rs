//! A song as you work on it. It lies on bars and beats, not on seconds, and
//! everything else is worked out from it: what is heard, the sheet music, the
//! chords. Every change goes through here, whether it comes from the mouse, a
//! recording or an extension, so none of them can leave it in disorder.

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::i18n::say;
use crate::chords::{follow, Chord, Key};
use crate::lift::Lift;
use crate::midi::{self, Asks, Hand, Score, SOFTLY};
use crate::pedal::steps;
use crate::render::piano::{HIGHEST, LOWEST};

/// where something is, or how long
pub type Tick = i64;
/// of them there are this many in a quarter note
pub const QUARTER: Tick = 480;
/// how many beats a bar has, and what a beat is, as a power of two
pub type Metre = (u8, u8);
/// no song goes on for longer: ten thousand bars
pub const LAST: Tick = QUARTER * 40_000;
/// a pedal lets go before the next one takes hold
const LIFTS: Tick = 1;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(from = "KeptNote", into = "KeptNote")]
pub struct Note {
    pub id: u32,
    pub at: Tick,
    pub length: Tick,
    pub pitch: u8,
    /// how hard it is struck, 1 to 127
    pub velocity: u8,
    pub hand: Hand,
}

/// there are thousands of them, so they are kept short
type KeptNote = (u32, Tick, Tick, u8, u8, bool);

impl From<KeptNote> for Note {
    fn from((id, at, length, pitch, velocity, left): KeptNote) -> Note {
        Note { id, at, length, pitch, velocity, hand: if left { Hand::L } else { Hand::R } }
    }
}

impl From<Note> for KeptNote {
    fn from(n: Note) -> KeptNote {
        (n.id, n.at, n.length, n.pitch, n.velocity, n.hand == Hand::L)
    }
}

impl Note {
    pub fn end(&self) -> Tick {
        self.at + self.length
    }
}

/// a chord that you chose, and where it holds
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Span {
    pub at: Tick,
    pub until: Tick,
    pub chord: Chord,
}

/// a part of the song, up to where the next one begins
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Part {
    pub at: Tick,
    pub name: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bar {
    pub at: Tick,
    pub length: Tick,
    pub metre: Metre,
}

impl Bar {
    pub fn end(&self) -> Tick {
        self.at + self.length
    }

    /// in 6/8 there are two beats to a bar, not six
    pub fn beats(&self) -> Tick {
        let (top, bottom) = (self.metre.0.max(1) as Tick, self.metre.1);
        if bottom >= 3 && top % 3 == 0 { top / 3 } else { top }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Song {
    pub title: String,
    /// the piece it was made from
    #[serde(default)]
    pub from: Option<String>,
    /// microseconds for a quarter note, from here on. The first is at 0
    pub tempo: Vec<(Tick, u32)>,
    /// a new metre begins a new bar, wherever it comes. The first is at 0
    pub metres: Vec<(Tick, Metre)>,
    pub key: Key,
    pub notes: Vec<Note>,
    /// the sustain pedal, down and up again
    #[serde(default)]
    pub pedal: Vec<(Tick, Tick)>,
    /// only those that you chose; the others are heard in the notes
    #[serde(default)]
    pub chords: Vec<Span>,
    #[serde(default)]
    pub parts: Vec<Part>,
    /// where the last bar ends
    pub end: Tick,
    /// what the next note will be called
    next: u32,
}

/// Some of a song, to be put somewhere else. Everything in it counts from its
/// own beginning.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Clip {
    pub length: Tick,
    pub notes: Vec<Note>,
    pub pedal: Vec<(Tick, Tick)>,
    chords: Vec<Span>,
    parts: Vec<Part>,
    tempo: Vec<(Tick, u32)>,
    metres: Vec<(Tick, Metre)>,
}

impl Clip {
    /// notes and nothing else, and only these
    pub fn only(&mut self, which: &dyn Fn(u32) -> bool) {
        self.notes.retain(|n| which(n.id));
        *self = Clip { length: self.length, notes: std::mem::take(&mut self.notes), ..Clip::default() };
    }

    /// its time runs as that of this song does there
    pub fn goes_like(&mut self, song: &Song, at: Tick) {
        (self.tempo, self.metres) = (vec![(0, holds(&song.tempo, at))], vec![(0, holds(&song.metres, at))]);
    }

    /// what you called its chords holds there too
    pub fn name_chords(&self, song: &mut Song, at: Tick) {
        self.chords.iter().for_each(|c| song.name_chord(at + c.at, at + c.until, c.chord));
    }

    /// bars, but no part of a song that has a name
    pub fn nameless(&mut self) {
        self.parts.clear();
    }

    /// is there anything in it but notes?
    pub fn is_music(&self) -> bool {
        !self.metres.is_empty()
    }
}

/// how the time of a song runs, to go back and forth between ticks and seconds
pub struct Times(Vec<(Tick, f64, f64)>);

impl Times {
    fn new(tempo: &[(Tick, u32)]) -> Times {
        let mut out: Vec<(Tick, f64, f64)> = Vec::with_capacity(tempo.len());
        for (at, micros) in tempo {
            let begins = out.last().map_or(0.0, |(from, seconds, each)| seconds + (at - from) as f64 * each);
            out.push((*at, begins, *micros as f64 / 1e6 / QUARTER as f64));
        }
        Times(out)
    }

    pub fn seconds(&self, at: Tick) -> f32 {
        let i = self.0.partition_point(|t| t.0 <= at).max(1) - 1;
        let (from, begins, each) = self.0[i];
        (begins + (at - from) as f64 * each) as f32
    }

    pub fn tick(&self, seconds: f32) -> Tick {
        let i = self.0.partition_point(|t| t.1 <= seconds as f64).max(1) - 1;
        let (from, begins, each) = self.0[i];
        from + ((seconds as f64 - begins) / each).round() as Tick
    }
}

/// what holds at a place, of things that hold until the next
fn holds<T: Copy>(list: &[(Tick, T)], at: Tick) -> T {
    list[list.partition_point(|(from, _)| *from <= at).max(1) - 1].1
}

/// in order, and no two at one place: the later one counts
fn in_order<T: Copy + PartialEq>(list: &mut Vec<(Tick, T)>, repeats: bool) {
    list.sort_by_key(|(at, _)| *at);
    let mut out: Vec<(Tick, T)> = Vec::with_capacity(list.len());
    for (at, what) in list.drain(..) {
        if out.last().is_some_and(|last| last.0 == at) {
            out.pop();
        }
        if repeats || out.last().is_none_or(|last| last.1 != what) {
            out.push((at, what));
        }
    }
    *list = out;
}

fn whole_bar(metre: Metre) -> Tick {
    ((metre.0.max(1) as Tick * QUARTER * 4) >> metre.1.min(6)).max(1)
}

/// a number that looks like chance and is the same every time
fn chance(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    (x % 20001) as f32 / 10000.0 - 1.0
}

impl Default for Song {
    fn default() -> Song {
        Song::new(say("New song"), 100.0, (4, 2), 8)
    }
}

impl Song {
    pub fn new(title: &str, bpm: f32, metre: Metre, bars: Tick) -> Song {
        Song {
            title: title.into(),
            from: None,
            tempo: vec![(0, (60e6 / bpm) as u32)],
            metres: vec![(0, metre)],
            key: Key::C,
            notes: Vec::new(),
            pedal: Vec::new(),
            chords: Vec::new(),
            parts: Vec::new(),
            end: whole_bar(metre) * bars,
            next: 1,
        }
    }

    /// A copy of a piece. How loud it is played becomes how loud it is written.
    pub fn of_score(score: &Score, title: &str, lift: &Lift) -> Song {
        let scale = |tick: u64| (tick as f64 * QUARTER as f64 / score.division.max(1) as f64).round() as Tick;
        let mut song = Song::new(title, 120.0, score.time_sig, 1);
        song.from = Some(title.into());
        song.tempo = score.tempo_map.iter().map(|(at, micros)| (scale(*at), *micros)).collect();
        let mut expected = None;
        for bar in score.all_bars() {
            // a bar of another length than its metre has is one of its own
            if expected != Some((bar.tick, bar.time_sig)) {
                song.metres.push((scale(bar.tick), bar.time_sig));
            }
            expected = Some((bar.tick + bar.length, bar.time_sig));
        }
        let mut rings: Vec<(Tick, Tick)> = Vec::new();
        for n in &score.notes {
            let velocity = lift.apply(n.v * if n.soft { SOFTLY } else { 1.0 });
            let (at, end) = (scale(n.tick_on), scale(n.tick_off));
            song.add(at, (end - at).max(1), n.p, (velocity * 127.0).round().clamp(1.0, 127.0) as u8, n.hand);
            // a note that sounds longer than its key is held says when the
            // pedal was down
            if n.s > n.d + 0.01 {
                rings.push((end, scale(score.tick_at(n.t + n.s))));
            }
        }
        song.pedal = rings;
        song.key = Key::of(&song.sounding(), score.key_sig);
        song.end = 1;
        song.tidy();
        song
    }

    /// as it was kept in a file, which somebody may have written in
    pub fn read(mut self) -> Song {
        let mut seen = BTreeSet::new();
        self.next = self.notes.iter().map(|n| n.id).max().unwrap_or(0).max(self.next).saturating_add(1);
        for n in &mut self.notes {
            if !seen.insert(n.id) {
                n.id = self.next;
                self.next += 1;
            }
        }
        self.tidy();
        self
    }

    // ---- keeping it in order ----

    pub fn tidy(&mut self) {
        self.tempo.retain(|t| t.0 < LAST);
        self.metres.retain(|m| m.0 < LAST);
        self.notes.retain(|n| n.at < LAST);
        self.pedal.retain(|p| p.0 < LAST);
        self.end = self.end.min(LAST);
        for (at, micros) in &mut self.tempo {
            (*at, *micros) = ((*at).max(0), (*micros).clamp(150_000, 4_000_000));
        }
        self.metres.iter_mut().for_each(|(at, metre)| (*at, *metre) = ((*at).max(0), (metre.0.clamp(1, 32), metre.1.min(5))));
        in_order(&mut self.tempo, false);
        in_order(&mut self.metres, true);
        if self.tempo.first().is_none_or(|t| t.0 > 0) {
            let first = self.tempo.first().map_or(500_000, |t| t.1);
            self.tempo.insert(0, (0, first));
        }
        if self.metres.first().is_none_or(|m| m.0 > 0) {
            let first = self.metres.first().map_or((4, 2), |m| m.1);
            self.metres.insert(0, (0, first));
        }
        // a metre that only repeats what would come anyway says nothing
        let metres = std::mem::take(&mut self.metres);
        for (at, metre) in metres {
            let needless = self.metres.last().is_some_and(|(from, last)| *last == metre && (at - from) % whole_bar(metre) == 0);
            if !needless {
                self.metres.push((at, metre));
            }
        }

        for n in &mut self.notes {
            if n.at < 0 {
                (n.length, n.at) = (n.length + n.at, 0);
            }
            n.length = n.length.clamp(1, LAST);
            n.velocity = n.velocity.clamp(1, 127);
            while n.pitch < LOWEST {
                n.pitch += 12;
            }
            while n.pitch > HIGHEST {
                n.pitch -= 12;
            }
        }
        // one key can only do one thing at a time
        self.notes.sort_by_key(|n| (n.at, n.pitch, n.id));
        let mut latest: HashMap<u8, usize> = HashMap::new();
        let mut kept: Vec<Note> = Vec::with_capacity(self.notes.len());
        for n in self.notes.drain(..) {
            if let Some(before) = latest.get(&n.pitch).map(|i| &mut kept[*i]) {
                if before.at == n.at {
                    (before.length, before.velocity) = (before.length.max(n.length), before.velocity.max(n.velocity));
                    continue;
                }
                before.length = before.length.min(n.at - before.at);
            }
            latest.insert(n.pitch, kept.len());
            kept.push(n);
        }
        self.notes = kept;

        self.pedal.retain(|(down, up)| up > down && *up > 0);
        self.pedal.sort_unstable();
        let mut feet: Vec<(Tick, Tick)> = Vec::with_capacity(self.pedal.len());
        for (down, up) in self.pedal.drain(..) {
            match feet.last_mut() {
                Some(last) if down < last.1 => last.1 = last.1.max(up),
                _ => feet.push((down.max(0), up)),
            }
        }
        self.pedal = feet;

        let last = self.notes.iter().map(Note::end).max().unwrap_or(0).max(self.end).max(1);
        self.end = Tick::MAX;
        self.end = self.bar_at(last - 1).end();
        self.chords.retain(|c| c.until > c.at && c.at < self.end);
        self.chords.sort_by_key(|c| c.at);
        self.parts.retain(|p| p.at < self.end);
        self.parts.sort_by_key(|p| p.at);
        // the later one, which is the one that was just put there
        self.parts.reverse();
        self.parts.dedup_by_key(|p| p.at);
        self.parts.reverse();
        if let Some(first) = self.parts.first_mut() {
            first.at = 0;
        }
    }

    // ---- time ----

    pub fn times(&self) -> Times {
        Times::new(&self.tempo)
    }

    pub fn bpm_at(&self, at: Tick) -> f32 {
        60e6 / holds(&self.tempo, at) as f32
    }

    pub fn metre_at(&self, at: Tick) -> Metre {
        holds(&self.metres, at)
    }

    /// the bar that is there; before the song the first, after it as it would
    /// go on
    pub fn bar_at(&self, at: Tick) -> Bar {
        let i = self.metres.partition_point(|m| m.0 <= at.max(0)) - 1;
        let (from, metre) = self.metres[i];
        let whole = whole_bar(metre);
        let begins = from + (at.max(0) - from) / whole * whole;
        // the next metre may cut it short
        let ends = self.metres.get(i + 1).map_or(Tick::MAX, |m| m.0).min(begins + whole);
        Bar { at: begins, length: ends - begins, metre }
    }

    pub fn bars(&self) -> Vec<Bar> {
        let mut out = vec![self.bar_at(0)];
        while out[out.len() - 1].end() < self.end {
            out.push(self.bar_at(out[out.len() - 1].end()));
        }
        out
    }

    /// the nearest place on a grid that starts anew with each bar
    pub fn snapped(&self, at: Tick, grid: Tick) -> Tick {
        let bar = self.bar_at(at);
        let into = (at.max(0) - bar.at) as f64 / grid.max(1) as f64;
        bar.at + (into.round() as Tick * grid).min(bar.length)
    }

    /// the last place on the grid before this
    pub fn before(&self, at: Tick, grid: Tick) -> Tick {
        let bar = self.bar_at(at);
        bar.at + (at.max(0) - bar.at) / grid.max(1) * grid
    }

    /// Faster or slower as a whole: this is how fast it is where `at` is.
    pub fn set_bpm(&mut self, at: Tick, bpm: f32) {
        let factor = self.bpm_at(at) as f64 / bpm.clamp(20.0, 400.0) as f64;
        self.tempo.iter_mut().for_each(|(_, micros)| *micros = (*micros as f64 * factor).round() as u32);
    }

    /// Other bars under the same playing: all of it sounds as it did, but this
    /// is how fast it counts, and the first bar begins `from` seconds in.
    pub fn count_anew(&mut self, bpm: f32, from: f32) {
        let old = self.times();
        self.tempo = vec![(0, (60e6 / bpm.clamp(20.0, 400.0)) as u32)];
        let new = self.times();
        let place = |at: Tick| new.tick((old.seconds(at) - from).max(0.0));
        self.notes.iter_mut().for_each(|n| (n.at, n.length) = (place(n.at), place(n.end()) - place(n.at)));
        self.pedal.iter_mut().for_each(|p| *p = (place(p.0), place(p.1)));
        self.chords.clear();
        self.parts.clear();
        self.metres.truncate(1);
        self.end = 1;
    }

    // ---- notes ----

    pub fn add(&mut self, at: Tick, length: Tick, pitch: u8, velocity: u8, hand: Hand) -> u32 {
        let id = self.next;
        self.next += 1;
        self.notes.push(Note { id, at, length, pitch, velocity, hand });
        id
    }

    pub fn note(&self, id: u32) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    /// all of them if none are named
    fn each<'a>(&'a mut self, ids: &'a BTreeSet<u32>) -> impl Iterator<Item = &'a mut Note> + 'a {
        self.notes.iter_mut().filter(|n| ids.is_empty() || ids.contains(&n.id))
    }

    /// Move them. They keep together, so none goes further than the first of
    /// them that comes to the edge.
    pub fn shift(&mut self, ids: &BTreeSet<u32>, by: Tick, up: i32) {
        let first = self.each(ids).map(|n| n.at).min().unwrap_or(0);
        let (low, high) = self.each(ids).fold((HIGHEST, LOWEST), |(low, high), n| (low.min(n.pitch), high.max(n.pitch)));
        let (by, up) = (by.max(-first), up.clamp((LOWEST as i32 - low as i32).min(0), (HIGHEST as i32 - high as i32).max(0)));
        self.each(ids).for_each(|n| (n.at, n.pitch) = (n.at + by, (n.pitch as i32 + up) as u8));
    }

    pub fn stretch(&mut self, ids: &BTreeSet<u32>, by: Tick) {
        self.each(ids).for_each(|n| n.length = (n.length + by).max(QUARTER / 16));
    }

    pub fn louder(&mut self, ids: &BTreeSet<u32>, by: i32) {
        self.each(ids).for_each(|n| n.velocity = (n.velocity as i32 + by).clamp(1, 127) as u8);
    }

    pub fn remove(&mut self, ids: &BTreeSet<u32>) {
        self.notes.retain(|n| !ids.contains(&n.id));
    }

    pub fn give_to(&mut self, ids: &BTreeSet<u32>, hand: Hand) {
        self.each(ids).for_each(|n| n.hand = hand);
    }

    /// Onto the beat, or as far there as `strength` says, 0..1. With `swing`
    /// every second place on the grid comes later, up to a triplet's.
    pub fn straighten(&mut self, ids: &BTreeSet<u32>, grid: Tick, strength: f32, swing: f32) {
        let places: HashMap<u32, Tick> = self
            .notes
            .iter()
            .map(|n| {
                let to = self.snapped(n.at, grid);
                let second = (to - self.bar_at(to).at) / grid % 2 == 1;
                (n.id, to + if second { (grid as f32 * swing / 3.0).round() as Tick } else { 0 })
            })
            .collect();
        self.each(ids).for_each(|n| n.at += ((places[&n.id] - n.at) as f32 * strength).round() as Tick);
    }

    /// As people play: never quite on the beat, and no two alike. `by` is how
    /// far off, in ticks, and the same notes always go the same way.
    pub fn loosen(&mut self, ids: &BTreeSet<u32>, by: Tick) {
        self.each(ids).for_each(|n| {
            // what is struck together stays together, but for a hair
            let (together, own) = (chance(n.at as u32 ^ 0x5555), chance(n.id));
            n.at += ((together * 0.7 + own * 0.3) * by as f32).round() as Tick;
            n.velocity = (n.velocity as f32 + own * by as f32 * 0.4).clamp(1.0, 127.0) as u8;
        });
    }

    /// Up or down as a whole, chords and key and all.
    pub fn transpose(&mut self, by: i32) {
        self.shift(&BTreeSet::new(), 0, by);
        let up = |note: u8| (note as i32 + by).rem_euclid(12) as u8;
        self.key.tonic = up(self.key.tonic);
        self.chords.iter_mut().for_each(|c| (c.chord.root, c.chord.bass) = (up(c.chord.root), c.chord.bass.map(up)));
    }

    // ---- stretches of time ----

    /// What is there between two places. A note that is held over the end of it
    /// ends there.
    pub fn copy(&self, from: Tick, to: Tick) -> Clip {
        let within = |at: Tick| (from..to).contains(&at);
        let cut = |(at, until): (Tick, Tick)| (at.max(from) - from, until.min(to) - from);
        let since = |at: Tick| at - from;
        Clip {
            length: to - from,
            notes: self.notes.iter().filter(|n| within(n.at)).map(|n| Note { at: since(n.at), length: n.length.min(to - n.at), ..*n }).collect(),
            pedal: self.pedal.iter().map(|span| cut(*span)).filter(|(down, up)| up > down).collect(),
            chords: self.chords.iter().map(|c| (cut((c.at, c.until)), c.chord)).filter(|((at, until), _)| until > at).map(|((at, until), chord)| Span { at, until, chord }).collect(),
            parts: self.parts.iter().filter(|p| within(p.at)).map(|p| Part { at: since(p.at), name: p.name.clone() }).collect(),
            tempo: std::iter::once((0, holds(&self.tempo, from))).chain(self.tempo.iter().filter(|t| within(t.0)).map(|t| (since(t.0), t.1))).collect(),
            metres: std::iter::once((0, holds(&self.metres, from))).chain(self.metres.iter().filter(|m| within(m.0)).map(|m| (since(m.0), m.1))).collect(),
        }
    }

    /// Take a stretch out, and close the gap.
    pub fn cut(&mut self, from: Tick, to: Tick) {
        let (from, to) = (from.max(0), to.min(self.end));
        if to <= from {
            return;
        }
        let by = to - from;
        let moved = |at: Tick| if at <= from { at } else { (at - by).max(from) };
        // what holds after it goes on holding
        self.tempo.push((from, holds(&self.tempo, to)));
        self.metres.push((from, holds(&self.metres, to)));
        self.tempo.retain(|t| !(from + 1..=to).contains(&t.0));
        self.metres.retain(|m| !(from + 1..=to).contains(&m.0));
        self.tempo.iter_mut().for_each(|t| t.0 = moved(t.0));
        self.metres.iter_mut().for_each(|m| m.0 = moved(m.0));
        self.notes.retain(|n| !(from..to).contains(&n.at));
        self.notes.iter_mut().for_each(|n| (n.at, n.length) = (moved(n.at), moved(n.end()) - moved(n.at)));
        self.pedal.iter_mut().for_each(|p| *p = (moved(p.0), moved(p.1)));
        self.chords.iter_mut().for_each(|c| (c.at, c.until) = (moved(c.at), moved(c.until)));
        self.parts.retain(|p| !(from..to).contains(&p.at));
        self.parts.iter_mut().for_each(|p| p.at = moved(p.at));
        self.end = (self.end - by).max(1);
        self.tidy();
    }

    /// Make room at a place and put this there.
    pub fn insert(&mut self, at: Tick, clip: &Clip) {
        let at = at.clamp(0, self.end);
        let moved = |t: Tick| if t < at { t } else { t + clip.length };
        let (tempo, metre) = (holds(&self.tempo, at), holds(&self.metres, at));
        let amid = self.parts.iter().rev().find(|p| p.at <= at).filter(|p| p.at < at && !clip.parts.is_empty() && at < self.end).map(|p| p.name.clone());
        self.notes.iter_mut().for_each(|n| {
            // one held across the place ends there
            n.length = if n.at < at { n.length.min(at - n.at) } else { n.length };
            n.at = moved(n.at);
        });
        let split = |(from, to): (Tick, Tick)| if from < at { (from, to.min(at)) } else { (moved(from), to + clip.length) };
        self.pedal.iter_mut().for_each(|p| *p = split(*p));
        let mut chords: Vec<Span> = Vec::new();
        for c in &self.chords {
            let (from, until) = split((c.at, c.until));
            chords.push(Span { at: from, until, ..*c });
            if c.at < at && c.until > at {
                chords.push(Span { at: at + clip.length, until: c.until + clip.length, ..*c });
            }
        }
        self.chords = chords;
        self.tempo.iter_mut().for_each(|t| t.0 = moved(t.0));
        self.metres.iter_mut().for_each(|m| m.0 = moved(m.0));
        self.parts.iter_mut().for_each(|p| p.at = moved(p.at));
        let after = at + clip.length;
        if at < self.end {
            self.tempo.insert(0, (after, tempo));
            self.metres.insert(0, (after, metre));
        }
        self.end += clip.length;
        self.tempo.extend(clip.tempo.iter().map(|t| (at + t.0, t.1)));
        self.metres.extend(clip.metres.iter().map(|m| (at + m.0, m.1)));
        self.chords.extend(clip.chords.iter().map(|c| Span { at: at + c.at, until: at + c.until, ..*c }));
        self.parts.extend(clip.parts.iter().map(|p| Part { at: at + p.at, name: p.name.clone() }));
        self.parts.extend(amid.map(|name| Part { at: after, name }));
        self.lay(at, clip);
        self.tidy();
    }

    /// Put its notes there on top of what there is. Says which they are now.
    pub fn lay(&mut self, at: Tick, clip: &Clip) -> BTreeSet<u32> {
        self.pedal.extend(clip.pedal.iter().map(|(down, up)| (at + down, at + up)));
        clip.notes.iter().map(|n| self.add(at + n.at, n.length, n.pitch, n.velocity, n.hand)).collect()
    }

    /// Nothing sounds there any more, but the time stays.
    pub fn clear(&mut self, from: Tick, to: Tick) {
        self.notes.retain(|n| !(from..to).contains(&n.at));
        self.notes.iter_mut().filter(|n| n.at < from).for_each(|n| n.length = n.length.min(from - n.at));
        self.lift_pedal(from, to);
    }

    /// the foot is off the pedal there
    pub fn lift_pedal(&mut self, from: Tick, to: Tick) {
        let pedal = std::mem::take(&mut self.pedal);
        self.pedal = pedal.into_iter().flat_map(|(down, up)| [(down, up.min(from)), (down.max(to), up)]).filter(|(down, up)| up > down).collect();
    }

    // ---- parts ----

    /// where a part begins and ends
    pub fn part(&self, i: usize) -> Option<(Tick, Tick)> {
        let at = self.parts.get(i)?.at;
        Some((at, self.parts.get(i + 1).map_or(self.end, |p| p.at)))
    }

    /// What lies between these two places is a part of its own from now on.
    pub fn make_part(&mut self, from: Tick, to: Tick, name: &str) {
        let part = |at: Tick, name: &str| Part { at, name: name.into() };
        let around = self.parts.iter().rev().find(|p| p.at <= to).map_or(say("Part"), |p| p.name.as_str()).to_string();
        if self.parts.is_empty() && from > 0 {
            self.parts.push(part(0, say("Part")));
        }
        if to < self.end && !self.parts.iter().any(|p| p.at == to) {
            self.parts.push(part(to, &around));
        }
        self.parts.retain(|p| !(from..to).contains(&p.at));
        self.parts.push(part(from, name));
        self.tidy();
    }

    /// Play a part once more, right after itself.
    pub fn repeat_part(&mut self, i: usize) {
        if let Some((from, to)) = self.part(i) {
            self.insert(to, &self.copy(from, to));
        }
    }

    pub fn remove_part(&mut self, i: usize) {
        if let Some((from, to)) = self.part(i).filter(|_| self.parts.len() > 1) {
            self.cut(from, to);
        }
    }

    /// `to` is what number it has afterwards
    pub fn move_part(&mut self, i: usize, to: usize) {
        let Some((from, until)) = self.part(i).filter(|_| i != to) else { return };
        let part = self.copy(from, until);
        self.cut(from, until);
        let at = self.parts.get(to).map_or(self.end, |p| p.at);
        self.insert(at, &part);
    }

    // ---- chords ----

    /// This chord holds there now, whatever the notes say.
    pub fn name_chord(&mut self, at: Tick, until: Tick, chord: Chord) {
        self.forget_chords(at, until);
        self.chords.push(Span { at, until, chord });
        self.chords.sort_by_key(|c| c.at);
    }

    /// The chords there are heard in the notes again.
    pub fn forget_chords(&mut self, at: Tick, until: Tick) {
        let chords = std::mem::take(&mut self.chords);
        let outside = |c: Span| [Span { until: c.until.min(at), ..c }, Span { at: c.at.max(until), ..c }];
        self.chords = chords.into_iter().flat_map(outside).filter(|c| c.until > c.at).collect();
    }

    /// Another chord, and the notes go along with it: the rhythm stays, and so
    /// does how it is played.
    pub fn change_chord(&mut self, at: Tick, until: Tick, from: &Chord, to: Chord, key: &Key, hand: Option<Hand>) {
        let mut lowest: Option<(Tick, u8)> = None;
        for n in self.notes.iter_mut().filter(|n| (at..until).contains(&n.at) && hand.is_none_or(|h| h == n.hand)) {
            let (was, bottom) = (n.pitch, from.bass.unwrap_or(from.root));
            n.pitch = follow(n.pitch, from, &to, key);
            // the first note at the bottom is the bass, if there is to be one
            if n.hand == Hand::L && was % 12 == bottom && lowest.is_none_or(|(when, pitch)| when == n.at && was < pitch) && (to.bass.is_some() || from.bass.is_some()) {
                let bass = to.bass.unwrap_or(to.root) as i32;
                let away = (bass - was as i32 + 6).rem_euclid(12) - 6;
                n.pitch = (was as i32 + away).clamp(LOWEST as i32, HIGHEST as i32) as u8;
                lowest = Some((n.at, was));
            }
        }
        self.name_chord(at, until, to);
    }

    // ---- what is worked out from it ----

    /// the notes in seconds, as long as they sound
    pub fn sounding(&self) -> Vec<crate::chords::Sounding> {
        let score = self.score();
        score.notes.iter().map(|n| crate::chords::Sounding { at: n.t, length: n.d, pitch: n.p, velocity: n.v }).collect()
    }

    /// as the rest of the app knows music
    pub fn score(&self) -> Score {
        let times = self.times();
        let notes: Vec<midi::Note> = self
            .notes
            .iter()
            .map(|n| {
                let (t, end) = (times.seconds(n.at), n.end());
                // the pedal goes on holding what the finger lets go
                let foot = self.pedal.partition_point(|p| p.0 <= end).checked_sub(1).map(|i| self.pedal[i].1).filter(|up| *up > end);
                let d = times.seconds(end) - t;
                midi::Note {
                    t,
                    d,
                    s: foot.map_or(d, |up| times.seconds(up) - t),
                    p: n.pitch,
                    v: n.velocity as f32 / 127.0,
                    hand: n.hand,
                    track: (n.hand == Hand::L) as usize,
                    tick_on: n.at as u64,
                    tick_off: end as u64,
                    finger: None,
                    alter: None,
                    soft: false,
                    half: None,
                }
            })
            .collect();
        let bars = if self.metres.len() > 1 { self.bars().iter().map(|b| (b.at as u64, b.metre)).collect() } else { Vec::new() };
        Score {
            notes: midi::one_key_at_a_time(notes),
            division: QUARTER as u16,
            tempo_map: self.tempo.iter().map(|(at, micros)| (*at as u64, *micros)).collect(),
            key_sig: self.key.signature(),
            time_sig: self.metres[0].1,
            bars,
            bass: Vec::new(),
            track_names: vec![say("Right hand").into(), say("Left hand").into()],
            duration: times.seconds(self.end),
            asks: Asks::default(),
            pedal: steps(self.pedal.iter().map(|(down, up)| (times.seconds(*down), times.seconds(*up))).collect(), 127),
        }
    }

    /// As a file that any other program can open: notes as long as they are
    /// held, the pedal beside them, and the names of the parts.
    pub fn midi(&self) -> Vec<u8> {
        midi::write_song(self)
    }
}

/// what people do with hands and feet, made into notes. `ticks` says where a
/// moment lies, in seconds
#[derive(Default)]
pub struct Taken {
    pub notes: Vec<(Tick, Tick, u8, u8)>,
    pub pedal: Vec<(Tick, Tick)>,
    down: HashMap<u8, (Tick, u8)>,
    foot: Option<Tick>,
}

/// this far down a pedal holds the notes
const DOWN: u8 = 48;

impl Taken {
    pub fn hear(&mut self, input: crate::input::Input, at: Tick) {
        use crate::input::Input;
        match input {
            Input::Key(key) => {
                if let Some((began, velocity)) = self.down.remove(&key.pitch) {
                    self.notes.push((began, (at - began).max(QUARTER / 32), key.pitch, velocity));
                }
                if key.on {
                    self.down.insert(key.pitch, (at, key.vel));
                }
            }
            Input::Pedal(value) => match self.foot {
                None if value >= DOWN => self.foot = Some(at),
                Some(from) if value < DOWN => {
                    self.pedal.push((from, (at - LIFTS).max(from + 1)));
                    self.foot = None;
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// the keys that are down now, and since when
    pub fn held(&self) -> impl Iterator<Item = (u8, Tick)> + '_ {
        self.down.iter().map(|(pitch, (at, _))| (*pitch, *at))
    }

    /// whatever is still down is let go here
    pub fn end(&mut self, at: Tick) {
        for (pitch, (began, velocity)) in self.down.drain() {
            self.notes.push((began, (at - began).max(QUARTER / 32), pitch, velocity));
        }
        self.pedal.extend(self.foot.take().map(|from| (from, at.max(from + 1))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{Input, InputNote};

    const BAR: Tick = QUARTER * 4;

    fn ids(ids: &[u32]) -> BTreeSet<u32> {
        ids.iter().copied().collect()
    }

    /// four bars with a note on each beat, C D E F…, and a part to every two
    fn song() -> Song {
        let mut song = Song::new("Test", 120.0, (4, 2), 4);
        for i in 0..16 {
            song.add(i * QUARTER, QUARTER, 60 + i as u8, 80, Hand::R);
        }
        song.parts = vec![Part { at: 0, name: "A".into() }, Part { at: BAR * 2, name: "B".into() }];
        song.tidy();
        song
    }

    fn pitches(song: &Song) -> Vec<u8> {
        song.notes.iter().map(|n| n.pitch).collect()
    }

    #[test]
    fn time_goes_both_ways() {
        let mut song = Song::new("", 120.0, (3, 2), 4);
        song.tempo.push((QUARTER * 2, 1_000_000));
        let times = song.times();
        assert_eq!([0, 1, 2, 3].map(|q| times.seconds(q * QUARTER)), [0.0, 0.5, 1.0, 2.0]);
        for tick in [0, 100, 959, 960, 961, 5000] {
            assert_eq!(times.tick(times.seconds(tick)), tick);
        }
        song.set_bpm(0, 60.0);
        assert_eq!((song.bpm_at(0), song.bpm_at(QUARTER * 2)), (60.0, 30.0), "all of it, in proportion");
    }

    #[test]
    fn bars_follow_the_metre() {
        let mut song = Song::new("", 120.0, (4, 2), 2);
        // a short bar, then 3/4
        song.metres.push((BAR + QUARTER, (3, 2)));
        song.end = BAR + QUARTER * 5;
        song.tidy();
        let bars: Vec<(Tick, Tick)> = song.bars().iter().map(|b| (b.at / QUARTER, b.length / QUARTER)).collect();
        assert_eq!(bars, [(0, 4), (4, 1), (5, 3), (8, 3)], "and the last one is whole");
        assert_eq!(song.snapped(QUARTER * 5 + 130, QUARTER / 2), QUARTER * 5 + 240);
        assert_eq!(song.before(QUARTER * 5 + 470, QUARTER / 2), QUARTER * 5 + 240);
        assert_eq!(Bar { at: 0, length: 0, metre: (6, 3) }.beats(), 2);
    }

    #[test]
    fn a_key_does_one_thing_at_a_time() {
        let mut song = Song::new("", 120.0, (4, 2), 1);
        song.add(0, BAR, 60, 80, Hand::R);
        song.add(QUARTER, QUARTER, 60, 80, Hand::R);
        song.add(QUARTER, 10, 60, 90, Hand::L);
        song.add(-10, 100, 200, 0, Hand::L);
        song.tidy();
        let notes: Vec<_> = song.notes.iter().map(|n| (n.at, n.length, n.pitch, n.velocity)).collect();
        assert_eq!(notes, [(0, QUARTER, 60, 80), (0, 90, 104, 1), (QUARTER, QUARTER, 60, 90)]);
    }

    #[test]
    fn notes_move_together() {
        let mut song = song();
        song.shift(&ids(&[1, 2]), -QUARTER, 0);
        assert_eq!(song.note(2).unwrap().at, QUARTER, "the first of them is at the edge");
        song.shift(&ids(&[16]), QUARTER * 2, 100);
        song.tidy();
        assert_eq!((song.note(16).unwrap().pitch, song.end), (108, BAR * 5), "and the song grows");
        song.stretch(&ids(&[16]), -BAR);
        assert_eq!(song.note(16).unwrap().length, QUARTER / 16);
    }

    #[test]
    fn a_stretch_is_cut_and_put_back() {
        let before = song();
        let mut song = before.clone();
        let clip = song.copy(BAR, BAR * 2);
        song.cut(BAR, BAR * 2);
        assert_eq!((song.end, song.parts[1].at), (BAR * 3, BAR));
        assert_eq!(pitches(&song), [60, 61, 62, 63, 68, 69, 70, 71, 72, 73, 74, 75]);
        song.insert(BAR, &clip);
        assert_eq!((pitches(&song), song.end), (pitches(&before), before.end));
        // held across the cut, a note is as much shorter
        let mut song = Song::new("", 120.0, (4, 2), 4);
        song.add(0, BAR * 3, 60, 80, Hand::R);
        song.pedal.push((0, BAR * 4));
        song.cut(BAR, BAR * 2);
        assert_eq!((song.notes[0].length, song.pedal[0].1, song.end), (BAR * 2, BAR * 3, BAR * 3));
    }

    #[test]
    fn tempo_and_metre_go_with_their_bars() {
        let mut song = Song::new("", 120.0, (4, 2), 2);
        song.metres.push((BAR, (3, 2)));
        song.tempo.push((BAR, 1_000_000));
        song.tidy();
        let clip = song.copy(BAR, BAR + QUARTER * 3);
        let mut other = Song::new("", 120.0, (4, 2), 2);
        other.insert(BAR, &clip);
        assert_eq!(other.metres, [(0, (4, 2)), (BAR, (3, 2)), (BAR + QUARTER * 3, (4, 2))]);
        assert_eq!(other.tempo, [(0, 500_000), (BAR, 1_000_000), (BAR + QUARTER * 3, 500_000)]);
        other.cut(BAR, BAR + QUARTER * 3);
        assert_eq!((other.metres.len(), other.tempo.len(), other.end), (1, 1, BAR * 2), "and nothing is left of it");
    }

    #[test]
    fn parts_are_repeated_moved_and_removed() {
        let mut song = song();
        let names = |song: &Song| song.parts.iter().map(|p| (p.at / BAR, p.name.clone())).collect::<Vec<_>>();
        song.repeat_part(0);
        assert_eq!(names(&song), [(0, "A".into()), (2, "A".into()), (4, "B".into())]);
        assert_eq!(pitches(&song)[8..12], [60, 61, 62, 63]);
        song.move_part(2, 0);
        assert_eq!(names(&song), [(0, "B".into()), (2, "A".into()), (4, "A".into())]);
        assert_eq!(pitches(&song)[..2], [68, 69]);
        song.move_part(0, 2);
        assert_eq!(names(&song), [(0, "A".into()), (2, "A".into()), (4, "B".into())]);
        song.remove_part(1);
        assert_eq!((names(&song).len(), song.end), (2, BAR * 4));
        song.make_part(BAR, BAR * 2, "Turn");
        assert_eq!(names(&song), [(0, "A".into()), (1, "Turn".into()), (2, "B".into())]);
        song.make_part(BAR * 2, BAR * 3, "C");
        assert_eq!(names(&song)[2..], [(2, "C".into()), (3, "B".into())]);
        let mut bare = Song::new("", 120.0, (4, 2), 4);
        bare.make_part(BAR, BAR * 2, "X");
        assert_eq!(names(&bare), [(0, "Part".into()), (1, "X".into()), (2, "Part".into())]);
    }

    #[test]
    fn notes_go_along_with_their_chord() {
        let mut song = Song::new("", 120.0, (4, 2), 2);
        for (pitch, hand) in [(36, Hand::L), (48, Hand::L), (60, Hand::R), (64, Hand::R), (67, Hand::R)] {
            song.add(0, QUARTER, pitch, 80, hand);
            song.add(BAR, QUARTER, pitch, 80, hand);
        }
        song.tidy();
        let chord = |text: &str| Chord::read(text).unwrap();
        song.change_chord(0, BAR, &chord("C"), chord("F"), &Key::C, None);
        assert_eq!(pitches(&song), [41, 53, 65, 69, 72, 36, 48, 60, 64, 67]);
        assert_eq!(song.chords, [Span { at: 0, until: BAR, chord: chord("F") }]);
        song.change_chord(0, BAR, &chord("F"), chord("C/E"), &Key::C, None);
        assert_eq!(pitches(&song)[..5], [40, 48, 60, 64, 67], "with E at the bottom");
        song.change_chord(0, BAR, &chord("C/E"), chord("C"), &Key::C, None);
        assert_eq!(pitches(&song)[..5], [36, 48, 60, 64, 67], "and back");
        song.name_chord(QUARTER, QUARTER * 2, chord("G"));
        assert_eq!(song.chords.iter().map(|c| c.at / QUARTER).collect::<Vec<_>>(), [0, 1, 2]);
        song.forget_chords(0, BAR);
        assert!(song.chords.is_empty());
    }

    #[test]
    fn straight_and_loose() {
        let mut song = Song::new("", 120.0, (4, 2), 1);
        song.add(20, 100, 60, 80, Hand::R);
        song.add(QUARTER / 2 - 30, 100, 62, 80, Hand::R);
        let none = BTreeSet::new();
        let at = |song: &Song| song.notes.iter().map(|n| n.at).collect::<Vec<_>>();
        let mut half = song.clone();
        half.straighten(&none, QUARTER / 2, 0.5, 0.0);
        assert_eq!(at(&half), [10, 225]);
        song.straighten(&none, QUARTER / 2, 1.0, 0.0);
        assert_eq!(at(&song), [0, 240]);
        song.straighten(&none, QUARTER / 2, 1.0, 1.0);
        assert_eq!(at(&song), [0, 320], "a triplet's place");
        song.loosen(&none, 20);
        song.tidy();
        assert!(song.notes.iter().all(|n| n.at.abs_diff(0).min(n.at.abs_diff(320)) <= 20));
    }

    #[test]
    fn the_same_playing_with_other_bars() {
        let mut song = song();
        song.pedal = vec![(QUARTER, QUARTER * 2)];
        let before = song.score();
        song.count_anew(60.0, 0.0);
        song.tidy();
        let after = song.score();
        assert_eq!((song.bpm_at(0), song.end), (60.0, BAR * 2));
        for (a, b) in before.notes.iter().zip(&after.notes) {
            assert!((a.t - b.t).abs() < 0.002 && (a.d - b.d).abs() < 0.004 && a.p == b.p);
        }
        song.count_anew(60.0, 0.5);
        assert_eq!(song.notes[2].at, QUARTER / 2, "the second note is where the first bar begins now");
    }

    #[test]
    fn nothing_from_outside_breaks_a_song() {
        let text = r#"{"title":"x","tempo":[],"metres":[[5,[0,99]]],"key":{"tonic":3,"minor":false},"notes":[[1,0,9223372036854775807,60,0,false],[1,9223372036854775000,5,60,70,true],[1,480,480,3,200,true]],"pedal":[[-5,-1],[900000000000000,900000000000001]],"end":9000000000000000000,"next":0}"#;
        let song = serde_json::from_str::<Song>(text).unwrap().read();
        assert_eq!((song.notes.len(), song.pedal.len()), (2, 0));
        assert!(song.end <= LAST + BAR && song.notes[0].id != song.notes[1].id);
        assert!(song.bars().len() > 1 && song.score().duration > 1.0);
    }

    #[test]
    fn hands_and_feet_become_notes() {
        let mut taken = Taken::default();
        let key = |pitch, on| Input::Key(InputNote { pitch, vel: 70, on });
        taken.hear(key(60, true), 0);
        taken.hear(Input::Pedal(100), 100);
        taken.hear(key(60, false), 200);
        taken.hear(key(64, true), 300);
        taken.hear(Input::Pedal(10), 400);
        assert_eq!(taken.held().collect::<Vec<_>>(), [(64, 300)]);
        taken.end(500);
        assert_eq!(taken.notes, [(0, 200, 60, 70), (300, 200, 64, 70)]);
        assert_eq!(taken.pedal, [(100, 399)]);
    }

    #[test]
    fn a_piece_becomes_a_song_and_a_file_again() {
        let mut song = song();
        song.pedal = vec![(QUARTER / 2, QUARTER * 3)];
        song.notes[0].length = QUARTER / 2 + 10;
        song.notes[5].hand = Hand::L;
        let score = song.score();
        assert_eq!((score.notes[0].d, score.notes[0].s), (250.0 / 960.0, 1.5));
        let file = song.midi();
        let read = midi::read_midi(&file, &midi::MidiOptions::default()).unwrap();
        assert_eq!(read.notes.len(), 16);
        let again = Song::of_score(&read, "Test", &Lift::NONE);
        let shape = |s: &Song| s.notes.iter().map(|n| (n.at, n.length, n.pitch, n.velocity, n.hand)).collect::<Vec<_>>();
        assert_eq!(shape(&again), shape(&song));
        assert_eq!((again.end, again.tempo.clone(), again.metres.clone()), (song.end, song.tempo.clone(), song.metres.clone()));
        // the pedal is found again in what it did
        let rings = |s: &Song| s.score().notes.iter().map(|n| (n.s * 1000.0).round() as i32).collect::<Vec<_>>();
        assert_eq!(rings(&again), rings(&song));
        // and what is kept is what was there
        let text = serde_json::to_string(&song).unwrap();
        assert_eq!(serde_json::from_str::<Song>(&text).unwrap(), song);
    }
}
