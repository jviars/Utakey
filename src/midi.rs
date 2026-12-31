//! MIDI file reading, ported from midi_notes.py and extended with the
//! engraving data the sheet music view needs (ticks, key and time signatures).
//!
//! The picture and the sound are both made from this one note list,
//! so they cannot drift apart.

use serde::{Deserialize, Serialize};

use std::collections::HashMap;

use crate::pedal::{rings_until, Foot};
use crate::reverb::Room;
use crate::studio::song::{Song, QUARTER};

pub const DRUM_CHANNEL: u8 = 9;
pub const SUSTAIN_PEDAL: u8 = 64;
/// the pedal in the middle, and the one on the left
pub const SOSTENUTO_PEDAL: u8 = 66;
pub const SOFT_PEDAL: u8 = 67;
/// how hard a key still strikes with the left one down
pub const SOFTLY: f32 = 0.7;
const REVERB: u8 = 91;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Hand {
    L,
    R,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Note {
    /// start time in seconds
    pub t: f32,
    /// how long the key is held, seconds
    pub d: f32,
    /// how long the note sounds, seconds (the pedal can stretch this past d)
    pub s: f32,
    /// pitch 0-127
    pub p: u8,
    /// loudness 0-1
    pub v: f32,
    pub hand: Hand,
    pub track: usize,
    /// tick positions, for the sheet music engraver
    pub tick_on: u64,
    pub tick_off: u64,
    /// which finger the piece suggests, 1 thumb … 5 little finger, when
    /// the file carries the hint as a small text event beside the note
    #[serde(default)]
    pub finger: Option<u8>,
    /// How it is spelled, where the file says: 1 for a sharp, -1 for a flat.
    /// Otherwise the key decides
    #[serde(default)]
    pub alter: Option<i8>,
    /// struck with the soft pedal down. `v` is how hard the finger was
    #[serde(default)]
    pub soft: bool,
    /// how long it sounds where a pedal that is only partly down counts as
    /// that. Nothing where it makes no difference to `s`
    #[serde(default)]
    pub half: Option<f32>,
}

/// What a file says about the room it wants to be heard in, if anything
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Asks {
    pub room: Option<Room>,
    /// how much of it, 0..1
    pub reverb: Option<f32>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Score {
    pub notes: Vec<Note>,
    /// ticks per quarter note
    pub division: u16,
    /// (tick, microseconds per quarter) in order
    pub tempo_map: Vec<(u64, u32)>,
    /// key signature: number of sharps (positive) or flats (negative), -7..=7
    pub key_sig: i8,
    /// time signature: beats per bar, and the beat unit as a power of two (2 = quarter)
    pub time_sig: (u8, u8),
    /// where each bar begins, in ticks, and its own time signature. Empty where
    /// they all are as long as the first
    #[serde(default)]
    pub bars: Vec<(u64, (u8, u8))>,
    /// the tracks written in the bass clef or the treble, where the file says
    #[serde(default)]
    pub bass: Vec<(usize, bool)>,
    /// names of the tracks that hold notes
    pub track_names: Vec<String>,
    /// seconds until the last note stops sounding
    pub duration: f32,
    #[serde(default)]
    pub asks: Asks,
    /// where the sustain pedal goes, as deep as it is written, on any channel
    #[serde(default)]
    pub pedal: Foot,
}

/// a bar as it lies in the music
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bar {
    pub tick: u64,
    pub length: u64,
    pub time_sig: (u8, u8),
}

/// ticks in one full measure
fn full_bar((beats, unit_power): (u8, u8), division: u16) -> u64 {
    // a whole note is 4 quarters; one beat is 4/2^unit_power quarters
    let quarters_per_beat = 4.0 / 2f64.powi(unit_power as i32);
    ((beats as f64 * quarters_per_beat * division as f64).round() as u64).max(1)
}

/// Where the bars begin when the time signature changes on the way: a change
/// starts a new bar, wherever it comes. Nothing if it never does.
fn uneven_bars(changes: &[(u64, (u8, u8))], end: u64, division: u16) -> Vec<(u64, (u8, u8))> {
    let first = changes.first().map_or((4, 2), |c| c.1);
    if changes.iter().all(|c| c.1 == first) {
        return Vec::new();
    }
    let (mut bars, mut at, mut now, mut ahead) = (Vec::new(), 0, first, changes.iter().peekable());
    while at < end {
        while let Some((_, metre)) = ahead.next_if(|c| c.0 <= at) {
            now = *metre;
        }
        bars.push((at, now));
        let full = at + full_bar(now, division);
        at = ahead.peek().map_or(full, |c| full.min(c.0));
    }
    bars
}

impl Score {
    /// Every bar up to the end of the last note, and two more. There is always
    /// one to begin with.
    pub fn all_bars(&self) -> Vec<Bar> {
        // a note that ends on a bar line doesn't open another bar
        let end = self.notes.iter().map(|n| n.tick_off).max().unwrap_or(0).max(1);
        let mut bars: Vec<Bar> = Vec::new();
        for (i, (tick, time_sig)) in self.bars.iter().enumerate().take_while(|(_, (tick, _))| *tick < end) {
            let full = full_bar(*time_sig, self.division);
            let length = self.bars.get(i + 1).map_or(full, |next| (next.0.saturating_sub(*tick)).max(1));
            bars.push(Bar { tick: *tick, length, time_sig: *time_sig });
        }
        let mut next = bars.last().copied().map_or(Bar { tick: 0, length: 0, time_sig: self.time_sig }, |b| b);
        let mut spare = 2;
        loop {
            next = Bar { tick: next.tick + next.length, length: full_bar(next.time_sig, self.division), time_sig: next.time_sig };
            if next.tick >= end {
                if spare == 0 {
                    return bars;
                }
                spare -= 1;
            }
            bars.push(next);
        }
    }

    /// seconds for a tick position, following every tempo change
    pub fn tick_seconds(&self, tick: u64) -> f32 {
        tick_seconds(&self.tempo_map, self.division, tick)
    }

    /// the tick a moment falls on, the other way round
    pub fn tick_at(&self, seconds: f32) -> u64 {
        let (mut at, mut tick, mut tempo) = (0.0f64, 0u64, 500_000u32);
        for (next, new) in &self.tempo_map {
            let then = at + (next - tick) as f64 / self.division as f64 * tempo as f64 / 1e6;
            if then > seconds as f64 {
                break;
            }
            (at, tick, tempo) = (then, *next, *new);
        }
        tick + ((seconds as f64 - at).max(0.0) * 1e6 / tempo as f64 * self.division as f64).round() as u64
    }

    /// the beat of what is left without the beginning; the notes stay as they are
    pub fn cut_before(mut self, tick: u64) -> Score {
        let tempo = self.tempo_map.iter().rev().find(|t| t.0 <= tick).map_or(500_000, |t| t.1);
        self.tempo_map = std::iter::once((0, tempo)).chain(self.tempo_map.iter().filter(|t| t.0 > tick).map(|t| (t.0 - tick, t.1))).collect();
        if let Some(bar) = self.bars.iter().rev().find(|b| b.0 <= tick) {
            self.time_sig = bar.1;
        }
        self.bars = self.bars.iter().filter(|b| b.0 >= tick).map(|b| (b.0 - tick, b.1)).collect();
        self
    }

    /// The same music `by` half steps higher. Refused where it would run off
    /// the piano.
    pub fn transposed(mut self, by: i8) -> Result<Score, String> {
        if by == 0 {
            return Ok(self);
        }
        let (low, high) = self.range();
        if (low as i16 + by as i16) < 21 || high as i16 + by as i16 > 108 {
            return Err("There aren't enough keys on a piano for that".into());
        }
        for n in &mut self.notes {
            n.p = n.p.saturating_add_signed(by);
            // a finger that suited the old keys may not suit the new ones
            n.finger = None;
            n.alter = None;
        }
        self.key_sig = shifted_key(self.key_sig, by);
        Ok(self)
    }

    /// the lowest and the highest note
    pub fn range(&self) -> (u8, u8) {
        let pitches = || self.notes.iter().map(|n| n.p);
        (pitches().min().unwrap_or(60), pitches().max().unwrap_or(60))
    }

    /// how many half steps from here most of the notes fall on white keys, no
    /// further away than half an octave
    pub fn easiest_shift(&self, already: i8) -> i8 {
        let (low, high) = self.range();
        let at = |p: u8, by: i8| p as i16 + by as i16 - already as i16;
        let blacks = |by: i8| self.notes.iter().filter(|n| matches!(at(n.p, by).rem_euclid(12), 1 | 3 | 6 | 8 | 10)).count();
        let near = (-6..=6i8).filter(|by| at(low, *by) >= 21 && at(high, *by) <= 108);
        near.min_by_key(|by| (blacks(*by), by.unsigned_abs())).unwrap_or(already)
    }

    /// ticks in a whole bar of this time signature
    pub fn full_bar(&self, time_sig: (u8, u8)) -> u64 {
        full_bar(time_sig, self.division)
    }
}

/// a key signature `by` half steps higher, spelled with as few signs as it can be
pub fn shifted_key(key_sig: i8, by: i8) -> i8 {
    // up a half step is up seven fifths; twelve fifths are the same key again
    let fifths = (key_sig as i32 + by as i32 * 7).rem_euclid(12) as i8;
    if fifths > 6 { fifths - 12 } else { fifths }
}

pub(crate) fn tick_seconds(tempo_map: &[(u64, u32)], division: u16, tick: u64) -> f32 {
    // walk the tempo changes, integrating time as we go
    let mut seconds = 0.0f64;
    let mut last_tick = 0u64;
    let mut rate = 500_000u32; // default 120 bpm until the file says otherwise
    for &(t, micros) in tempo_map.iter() {
        if t >= tick {
            break;
        }
        seconds += (t - last_tick) as f64 * rate as f64 / division as f64 / 1e6;
        last_tick = t;
        rate = micros;
    }
    (seconds + (tick - last_tick) as f64 * rate as f64 / division as f64 / 1e6) as f32
}

/// reads one track's bytes and never past its end: a damaged file gives
/// `None`, and the track keeps whatever was read before the damage
struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Option<u8> {
        let (&first, rest) = self.data.split_first()?;
        self.data = rest;
        Some(first)
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.data.len() {
            return None;
        }
        let (taken, rest) = self.data.split_at(n);
        self.data = rest;
        Some(taken)
    }
    /// at most four bytes, says the format
    fn varlen(&mut self) -> Option<u64> {
        let mut value = 0u64;
        for _ in 0..4 {
            let byte = self.byte()?;
            value = value << 7 | (byte & 0x7F) as u64;
            if byte < 0x80 {
                return Some(value);
            }
        }
        None
    }
}

enum Ev {
    Note { tick: u64, ch: u8, on: bool, pitch: u8, vel: u8 },
    /// any of the three, by its number
    Pedal { tick: u64, ch: u8, which: u8, down: u8 },
    Reverb { tick: u64, ch: u8, amount: u8 },
    Room(Room),
    Tempo { tick: u64, micros: u32 },
    KeySig { tick: u64, sharps: i8 },
    TimeSig { tick: u64, beats: u8, unit: u8 },
    /// a small text event holding a digit — some editors write fingerings
    /// this way: 1 for the thumb, 5 for the little finger
    FingerHint { tick: u64, finger: u8 },
}

/// Read one track's events. Tempo/key/time come back too; everything else is skipped.
fn track_events(data: &[u8]) -> (Vec<Ev>, Option<String>) {
    let mut out = Vec::new();
    let mut name = None;
    let mut r = Reader { data };
    let mut tick = 0u64;
    let mut running = 0u8;
    while next_event(&mut r, &mut tick, &mut running, &mut out, &mut name).is_some() {}
    (out, name)
}

/// `running` is the last note-style status byte. Later messages may leave
/// theirs out, and text or system messages in between don't change it.
fn next_event(
    r: &mut Reader,
    tick: &mut u64,
    running: &mut u8,
    out: &mut Vec<Ev>,
    name: &mut Option<String>,
) -> Option<()> {
    *tick += r.varlen()?;
    let tick = *tick;
    let status = if *r.data.first()? >= 0x80 { r.byte()? } else { *running };
    match status {
        0xFF => {
            let kind = r.byte()?;
            let size = r.varlen()? as usize;
            let payload = r.take(size)?;
            match (kind, payload) {
                (0x2F, _) => return None, // end of track
                (0x51, &[a, b, c, ..]) => {
                    let micros = u32::from_be_bytes([0, a, b, c]);
                    if micros > 0 {
                        out.push(Ev::Tempo { tick, micros });
                    }
                }
                (0x59, &[sharps, ..]) if (-7..=7).contains(&(sharps as i8)) => {
                    out.push(Ev::KeySig { tick, sharps: sharps as i8 });
                }
                (0x58, &[beats, unit, ..]) if (1..=32).contains(&beats) && unit <= 5 => {
                    out.push(Ev::TimeSig { tick, beats, unit });
                }
                (0x03, _) if name.is_none() => {
                    *name = Some(String::from_utf8_lossy(payload).trim().to_string());
                }
                (0x01 | 0x05, _) => {
                    let text = String::from_utf8_lossy(payload);
                    let text = text.trim();
                    let digit = text.strip_prefix("fh:").or_else(|| text.strip_prefix("finger:")).unwrap_or(text);
                    if let Some(finger) = digit.trim().parse::<u8>().ok().filter(|f| (1..=5).contains(f)) {
                        out.push(Ev::FingerHint { tick, finger });
                    }
                }
                _ => {}
            }
        }
        0xF0 | 0xF7 => {
            let size = r.varlen()? as usize;
            out.extend(room_named(r.take(size)?).map(Ev::Room));
        }
        0x80..=0xEF => {
            *running = status;
            let ch = status & 0xF;
            let first = r.byte()? & 0x7F;
            let second = if matches!(status >> 4, 0xC | 0xD) { 0 } else { r.byte()? & 0x7F };
            match status >> 4 {
                0x9 if second > 0 => out.push(Ev::Note { tick, ch, on: true, pitch: first, vel: second }),
                0x8 | 0x9 => out.push(Ev::Note { tick, ch, on: false, pitch: first, vel: 0 }),
                0xB if matches!(first, SUSTAIN_PEDAL | SOSTENUTO_PEDAL | SOFT_PEDAL) => {
                    out.push(Ev::Pedal { tick, ch, which: first, down: second });
                }
                0xB if first == REVERB => out.push(Ev::Reverb { tick, ch, amount: second }),
                _ => {}
            }
        }
        // data with no message to belong to, or a message files can't hold
        _ => return None,
    }
    Some(())
}

/// The kind of room a file picks for the instrument that plays it. There are
/// three ways to say it: General MIDI 2, Roland's (GS) and Yamaha's (XG).
fn room_named(message: &[u8]) -> Option<Room> {
    match *message {
        [0x7F, _, 0x04, 0x05, 1, 1, 1, 1, 1, 0, kind, ..] | [0x41, _, 0x42, 0x12, 0x40, 0x01, 0x30, kind, ..] => match kind {
            0..=2 => Some(Room::Room),
            // halls, and in the one a plate where the other has an echo
            3..=5 | 8 => Some(Room::Hall),
            _ => None,
        },
        [0x43, _, 0x4C, 0x02, 0x01, 0x00, kind, ..] => match kind {
            0 => Some(Room::None),
            1 | 3 | 4 => Some(Room::Hall),
            2 | 0x10 | 0x13 => Some(Room::Room),
            // a tunnel, a canyon
            0x11 | 0x12 => Some(Room::Church),
            _ => None,
        },
        _ => None,
    }
}

/// From when to when a pedal is down on each channel. All the tracks that play
/// on a channel share its pedals, wherever they are written.
fn pedalled<'a>(events: impl Iterator<Item = &'a Ev>, pedal: u8, end: u64) -> HashMap<u8, Vec<(u64, u64)>> {
    let mut moves: Vec<(u64, u8, bool)> = events
        .filter_map(|e| match *e {
            Ev::Pedal { tick, ch, which, down } if which == pedal => Some((tick, ch, down >= 64)),
            _ => None,
        })
        .collect();
    moves.sort_by_key(|m| m.0);
    let mut since: HashMap<u8, u64> = HashMap::new();
    let mut spans: HashMap<u8, Vec<(u64, u64)>> = HashMap::new();
    for (tick, ch, down) in moves {
        if down {
            since.entry(ch).or_insert(tick);
        } else if let Some(start) = since.remove(&ch) {
            spans.entry(ch).or_default().push((start, tick));
        }
    }
    for (ch, start) in since {
        spans.entry(ch).or_default().push((start, end));
    }
    spans
}

/// How deep the sustain pedal is on each channel that plays, in seconds, and on the one
/// where it is deepest: the strings of a piano are all under the same dampers.
fn feet<'a>(events: impl Iterator<Item = &'a Ev>, plays: impl Fn(u8) -> bool, seconds: impl Fn(u64) -> f32) -> (HashMap<u8, Foot>, Foot) {
    let mut moves: Vec<(u64, u8, u8)> = events
        .filter_map(|e| match *e {
            Ev::Pedal { tick, ch, which: SUSTAIN_PEDAL, down } if plays(ch) => Some((tick, ch, down)),
            _ => None,
        })
        .collect();
    moves.sort_by_key(|m| m.0);
    let (mut each, mut all): (HashMap<u8, Foot>, Foot) = Default::default();
    for (tick, ch, down) in moves {
        let at = seconds(tick);
        each.entry(ch).or_default().push((at, down));
        let deepest = each.values().filter_map(|foot| foot.last()).map(|m| m.1).max().unwrap_or(0);
        if all.last().map_or(0, |last| last.1) != deepest {
            all.push((at, deepest));
        }
    }
    (each, all)
}

#[derive(Default)]
pub struct MidiOptions {
    /// a pitch that divides the hands, for files that hold both hands in one part
    pub split: Option<u8>,
}

/// Parse a MIDI file into a Score: notes sorted by start time, plus engraving data.
pub fn read_midi(data: &[u8], options: &MidiOptions) -> Result<Score, String> {
    if data.len() < 14 || &data[0..4] != b"MThd" {
        return Err("not a MIDI file".into());
    }
    let division = u16::from_be_bytes([data[12], data[13]]);
    if division & 0x8000 != 0 {
        return Err("uses film timecode timing, which is not supported".into());
    }
    if division == 0 {
        return Err("has no timing in it".into());
    }

    let header_size = u32::from_be_bytes([data[4], data[5], data[6], data[7]]) as usize;
    let mut i = 8 + header_size;
    let mut tempos: Vec<(u64, u32)> = Vec::new();
    // the page is engraved in one key: the one the piece opens in
    let mut key_sig: Option<(u64, i8)> = None;
    let mut metres: Vec<(u64, (u8, u8))> = Vec::new();
    let mut tracks: Vec<(Vec<Ev>, String)> = Vec::new();

    while i + 8 <= data.len() {
        let size = u32::from_be_bytes([data[i + 4], data[i + 5], data[i + 6], data[i + 7]]) as usize;
        if &data[i..i + 4] == b"MTrk" {
            let end = (i + 8 + size).min(data.len());
            let (events, name) = track_events(&data[i + 8..end]);
            for ev in &events {
                match ev {
                    Ev::Tempo { tick, micros } => tempos.push((*tick, *micros)),
                    Ev::KeySig { tick, sharps } if key_sig.is_none_or(|(t, _)| *tick < t) => {
                        key_sig = Some((*tick, *sharps));
                    }
                    Ev::TimeSig { tick, beats, unit } => metres.push((*tick, (*beats, *unit))),
                    _ => {}
                }
            }
            tracks.push((events, name.unwrap_or_default()));
        }
        i += 8 + size;
    }
    let everything = || tracks.iter().flat_map(|(events, _)| events);
    let end = everything()
        .map(|e| match *e {
            Ev::Note { tick, .. } | Ev::Pedal { tick, .. } => tick,
            _ => 0,
        })
        .max()
        .unwrap_or(0);
    let [sustain, sostenuto, soft] = [SUSTAIN_PEDAL, SOSTENUTO_PEDAL, SOFT_PEDAL].map(|pedal| pedalled(everything(), pedal, end));
    metres.sort_by_key(|m| m.0);
    metres.dedup_by_key(|m| m.0);
    tempos.sort_by_key(|&(t, _)| t);
    // two tempos at one moment: the later one in the file is the one that holds
    tempos.dedup_by(|later, kept| {
        let same = later.0 == kept.0;
        if same {
            kept.1 = later.1;
        }
        same
    });

    // Turn each track's events into notes, remembering the pedal for each channel.
    struct Raw {
        on: u64,
        off: u64,
        ring: u64,
        pitch: u8,
        vel: f32,
        ch: u8,
        track: usize,
    }
    let mut raw: Vec<Raw> = Vec::new();
    let mut track_names: Vec<String> = Vec::new();
    let mut hints: Vec<(usize, u64, u8)> = Vec::new();

    for (number, (events, name)) in tracks.iter().enumerate() {
        let mut held: HashMap<(u8, u8), (u64, f32)> = HashMap::new();
        let last_tick = events.iter().map(|e| match *e {
            Ev::Note { tick, .. } | Ev::Pedal { tick, .. } => tick,
            Ev::Tempo { tick, .. } | Ev::KeySig { tick, .. } | Ev::TimeSig { tick, .. } | Ev::FingerHint { tick, .. } => tick,
            Ev::Reverb { .. } | Ev::Room(_) => 0,
        }).max().unwrap_or(0);
        let mut track_notes: Vec<Raw> = Vec::new();

        macro_rules! release {
            ($key:expr, $tick:expr) => {
                if let Some((start, velocity)) = held.remove(&$key) {
                    if $tick > start {
                        track_notes.push(Raw {
                            on: start,
                            off: $tick,
                            ring: $tick,
                            pitch: $key.1,
                            vel: velocity,
                            ch: $key.0,
                            track: number,
                        });
                    }
                }
            };
        }

        for ev in events {
            let Ev::Note { tick, ch, on, pitch, vel } = *ev else { continue };
            if ch == DRUM_CHANNEL {
                continue;
            }
            // the same key can be struck again before it was let go
            let key = (ch, pitch);
            if held.contains_key(&key) {
                release!(key, tick);
            }
            if on {
                held.insert(key, (tick, vel as f32 / 127.0));
            }
        }
        for key in held.keys().copied().collect::<Vec<_>>() {
            release!(key, last_tick);
        }
        // the pedal stretches how long a note sounds, but not how long the key is held
        for n in track_notes.iter_mut() {
            let holding = |pedal: &HashMap<u8, Vec<(u64, u64)>>, from: u64| {
                let spans = pedal.get(&n.ch).into_iter().flatten();
                spans.filter(|(down, up)| from <= *down && *down <= n.off && n.off < *up).map(|span| span.1).max()
            };
            // the one in the middle only holds what was down before it
            n.ring = holding(&sustain, 0).max(holding(&sostenuto, n.on)).unwrap_or(n.off);
        }
        for ev in events {
            if let Ev::FingerHint { tick, finger } = *ev {
                hints.push((number, tick, finger));
            }
        }
        if !track_notes.is_empty() {
            track_names.push(name.clone());
            raw.extend(track_notes);
        }
    }

    if raw.is_empty() {
        return Err("has no piano notes in it".into());
    }

    // Hands. The parts (tracks, or channels when there is only one track) are
    // grouped by mean pitch: parts that sit below the middle are the left hand.
    // With two parts this is just "the lower one is the left hand"; with more,
    // a bass line shared across several tracks still lands in the left hand.
    let multi_track = raw.iter().map(|n| n.track).collect::<std::collections::HashSet<_>>().len() > 1;
    let part_of = move |n: &Raw| if multi_track { n.track } else { n.ch as usize };
    let mut counts: std::collections::HashMap<usize, (f64, usize)> = std::collections::HashMap::new();
    for n in &raw {
        let e = counts.entry(part_of(n)).or_insert((0.0, 0));
        e.0 += n.pitch as f64;
        e.1 += 1;
    }
    let means: std::collections::HashMap<usize, f64> =
        counts.iter().map(|(&k, &(s, c))| (k, s / c as f64)).collect();
    // halfway between the lowest part and the highest. Every part counts once,
    // however many notes it has, so a busy accompaniment can't drag the line down
    let lowest = means.values().copied().fold(f64::INFINITY, f64::min);
    let highest = means.values().copied().fold(f64::NEG_INFINITY, f64::max);
    let middle = (lowest + highest) / 2.0;

    // when the whole file is one part it is usually two hands written into
    // the same stream
    let single_split = (means.len() <= 1).then(|| fence(raw.iter().map(|n| n.pitch)));

    let hand_of = |n: &Raw| -> Hand {
        if let Some(split) = options.split {
            return if n.pitch >= split { Hand::R } else { Hand::L };
        }
        if let Some(split) = single_split {
            return if n.pitch >= split { Hand::R } else { Hand::L };
        }
        if means[&part_of(n)] < middle {
            Hand::L
        } else {
            Hand::R
        }
    };

    // ticks to seconds
    let to_seconds = |tick: u64| tick_seconds(&tempos, division, tick);
    let playing: std::collections::HashSet<u8> = raw.iter().map(|n| n.ch).collect();
    let (feet, pedal) = feet(everything(), |ch| playing.contains(&ch), to_seconds);
    let over = to_seconds(end);

    let out: Vec<Note> = raw
        .iter()
        .map(|n| {
            let start = to_seconds(n.on);
            let end = to_seconds(n.off);
            // what the pedal in the middle holds, it holds
            let kept = sostenuto.get(&n.ch).into_iter().flatten().filter(|(down, up)| n.on <= *down && *down <= n.off && n.off < *up).map(|span| to_seconds(span.1)).fold(end, f32::max);
            let half = feet.get(&n.ch).map(|foot| rings_until(foot, end, over).max(kept) - start);
            let s = ((to_seconds(n.ring) - start) * 10000.0).round() / 10000.0;
            Note {
                t: (start * 10000.0).round() / 10000.0,
                d: ((end - start) * 10000.0).round() / 10000.0,
                s,
                p: n.pitch,
                v: (n.vel * 1000.0).round() / 1000.0,
                hand: hand_of(n),
                track: n.track,
                tick_on: n.on,
                tick_off: n.off,
                finger: hints
                    .iter()
                    .filter(|(track, tick, _)| *track == n.track && tick.abs_diff(n.on) <= division as u64)
                    .min_by_key(|(_, tick, _)| tick.abs_diff(n.on))
                    .map(|(_, _, f)| *f),
                alter: None,
                soft: soft.get(&n.ch).is_some_and(|spans| spans.iter().any(|(down, up)| *down <= n.on && n.on < *up)),
                half: half.map(|half| (half * 10000.0).round() / 10000.0).filter(|half| (half - s).abs() > 0.001),
            }
        })
        .collect();

    // How much reverb there is for every note, on the whole. One room holds all
    // the parts. Notation programs write a zero into every file without anybody
    // having asked for it, so that alone says nothing
    let mut levels: Vec<(u8, u64, u8)> = everything()
        .filter_map(|e| match *e {
            Ev::Reverb { tick, ch, amount } => Some((ch, tick, amount)),
            _ => None,
        })
        .collect();
    levels.sort_by_key(|l| l.1);
    let over: Vec<f32> = raw.iter().filter_map(|n| levels.iter().rev().find(|l| l.0 == n.ch && l.1 <= n.on)).map(|l| l.2 as f32 / 127.0).collect();
    let reverb = Some(over.iter().sum::<f32>() / over.len().max(1) as f32).filter(|level| *level > 0.0);
    let room = everything().find_map(|e| if let Ev::Room(room) = *e { Some(room) } else { None });

    let kept = one_key_at_a_time(out);
    let duration = kept.iter().map(|n| n.t + n.s).fold(0f32, f32::max);
    let bars = uneven_bars(&metres, kept.iter().map(|n| n.tick_off).max().unwrap_or(0), division);
    Ok(Score {
        notes: kept,
        division,
        tempo_map: if tempos.is_empty() { vec![(0, 500_000)] } else { tempos },
        key_sig: key_sig.map_or(0, |(_, k)| k),
        time_sig: metres.first().map_or((4, 2), |m| m.1),
        bars,
        bass: Vec::new(),
        track_names,
        duration,
        asks: Asks { room, reverb },
        pedal,
    })
}

/// Where the right hand begins when nothing says so: in the middle of the
/// widest silent gap in the piano's middle region. Without a real gap the music
/// is a single voice, and middle C is as good a fence as any.
pub fn fence(pitches: impl Iterator<Item = u8>) -> u8 {
    let mut present = [false; 128];
    pitches.for_each(|p| present[p as usize & 127] = true);
    let (mut best_gap, mut best_at, mut run) = (0usize, 60u8, 0usize);
    for (p, here) in present.iter().enumerate().take(73).skip(48) {
        if *here {
            if run > best_gap {
                (best_gap, best_at) = (run, (p - run / 2) as u8);
            }
            run = 0;
        } else {
            run += 1;
        }
    }
    best_at
}

/// One key can only do one thing at a time: a new strike ends whatever that
/// key was still doing. Both hands on the same key at the same moment become
/// one note, as long as the longer one. In the order they begin.
pub fn one_key_at_a_time(mut out: Vec<Note>) -> Vec<Note> {
    out.sort_by(|a, b| (a.t, a.p).partial_cmp(&(b.t, b.p)).unwrap());
    let mut kept: Vec<Note> = Vec::with_capacity(out.len());
    let mut latest: std::collections::HashMap<u8, usize> = std::collections::HashMap::new();
    for n in out {
        if let Some(before) = latest.get(&n.p).map(|&i| &mut kept[i]) {
            if before.t == n.t {
                before.d = before.d.max(n.d);
                before.half = (before.half.is_some() || n.half.is_some()).then(|| before.half.unwrap_or(before.s).max(n.half.unwrap_or(n.s)));
                before.s = before.s.max(n.s);
                before.v = before.v.max(n.v);
                before.tick_off = before.tick_off.max(n.tick_off);
                before.finger = before.finger.or(n.finger);
                continue;
            }
            let gap = ((n.t - before.t) * 10000.0).round() / 10000.0;
            before.d = before.d.min(gap);
            before.s = before.s.min(gap);
            before.half = before.half.map(|half| half.min(gap));
            before.tick_off = before.tick_off.min(n.tick_on);
        }
        latest.insert(n.p, kept.len());
        kept.push(n);
    }

    kept
}

/// scores for tests
#[cfg(test)]
pub mod made_up {
    use super::*;

    /// these notes at 120 beats a minute, all as loud as each other: when they
    /// begin and how long they are, 480 to a beat
    pub fn score_of(notes: &[(u64, u64, u8, Hand)]) -> Score {
        let seconds = |tick: u64| tick as f32 / 960.0;
        let note = |(on, long, p, hand): &(u64, u64, u8, Hand)| Note {
            t: seconds(*on),
            d: seconds(*long),
            s: seconds(*long),
            p: *p,
            v: 0.6,
            hand: *hand,
            track: 0,
            tick_on: *on,
            tick_off: on + long,
            finger: None,
            alter: None,
            soft: false,
            half: None,
        };
        let notes = one_key_at_a_time(notes.iter().map(note).collect());
        let duration = notes.iter().map(|n| n.t + n.s).fold(0f32, f32::max);
        Score { notes, division: 480, tempo_map: vec![(0, 500_000)], key_sig: 0, time_sig: (4, 2), bars: vec![], bass: vec![], track_names: vec![], duration, asks: Default::default(), pedal: Vec::new() }
    }
}

/// a number as long as it needs to be
fn number(out: &mut Vec<u8>, n: u64) {
    let mut bytes = vec![(n & 0x7F) as u8];
    let mut rest = n >> 7;
    while rest > 0 {
        bytes.insert(0, (rest & 0x7F) as u8 | 0x80);
        rest >>= 7;
    }
    out.extend(bytes);
}

/// a track, from what happens in it and when; of what comes together, the lower
/// number comes first
fn track(mut events: Vec<(u64, u8, Vec<u8>)>) -> Vec<u8> {
    // where one note ends as another begins, the end comes first
    events.sort_by_key(|(tick, order, _)| (*tick, *order));
    let (mut body, mut last) = (Vec::new(), 0);
    for (tick, _, data) in events {
        number(&mut body, tick - last);
        body.extend(data);
        last = tick;
    }
    body.extend([0, 0xFF, 0x2F, 0]);
    let mut out = b"MTrk".to_vec();
    out.extend((body.len() as u32).to_be_bytes());
    out.extend(body);
    out
}

fn header(tracks: u16, division: u16) -> Vec<u8> {
    let mut out = b"MThd".to_vec();
    out.extend(6u32.to_be_bytes());
    for n in [1u16, tracks, division] {
        out.extend(n.to_be_bytes());
    }
    out
}

/// what a file says in words: 3 is the name of a track, 6 that of a part
fn words(kind: u8, text: &str) -> Vec<u8> {
    let mut out = vec![0xFF, kind];
    number(&mut out, text.len() as u64);
    out.extend(text.as_bytes());
    out
}

/// A song of the Studio as a MIDI file, with everything where it was put: the
/// pedal is a pedal, and the parts have their names.
pub fn write_song(song: &Song) -> Vec<u8> {
    let at = |tick: i64| tick.max(0) as u64;
    let mut first = vec![(0, 0, vec![0xFF, 0x59, 2, song.key.signature() as u8, song.key.minor as u8])];
    first.extend(song.metres.iter().map(|(tick, (beats, unit))| (at(*tick), 0, vec![0xFF, 0x58, 4, *beats, *unit, 24, 8])));
    first.extend(song.tempo.iter().map(|(tick, tempo)| (at(*tick), 0, [&[0xFF, 0x51, 3], &tempo.to_be_bytes()[1..]].concat())));
    first.extend(song.parts.iter().map(|part| (at(part.at), 1, words(6, &part.name))));
    let mut out = header(3, QUARTER as u16);
    out.extend(track(first));
    for (hand, name, channel) in [(Hand::R, "Right hand", 0u8), (Hand::L, "Left hand", 1)] {
        let mut events = vec![(0, 0, words(3, name))];
        for (down, up) in &song.pedal {
            events.push((at(*down), 3, vec![0xB0 | channel, SUSTAIN_PEDAL, 127]));
            events.push((at(*up), 0, vec![0xB0 | channel, SUSTAIN_PEDAL, 0]));
        }
        for n in song.notes.iter().filter(|n| n.hand == hand) {
            events.push((at(n.at), 2, vec![0x90 | channel, n.pitch, n.velocity]));
            events.push((at(n.end()), 1, vec![0x80 | channel, n.pitch, 0]));
        }
        out.extend(track(events));
    }
    out
}

/// The score as a MIDI file, one track for each hand. Notes the pedal held are
/// written as long as they sounded.
pub fn write_midi(score: &Score) -> Vec<u8> {
    let mut first: Vec<(u64, u8, Vec<u8>)> = Vec::new();
    let mut standing = None;
    for (tick, (beats, unit)) in std::iter::once(&(0, score.time_sig)).chain(&score.bars) {
        if standing.replace((beats, unit)) != Some((beats, unit)) {
            first.push((*tick, 0, vec![0xFF, 0x58, 4, *beats, *unit, 24, 8]));
        }
    }
    first.push((0, 0, vec![0xFF, 0x59, 2, score.key_sig as u8, 0]));
    for (tick, tempo) in &score.tempo_map {
        first.push((*tick, 0, [&[0xFF, 0x51, 3], &tempo.to_be_bytes()[1..]].concat()));
    }
    let mut out = header(3, score.division);
    out.extend(track(first));
    for (hand, name, channel) in [(Hand::R, "Right hand", 0u8), (Hand::L, "Left hand", 1)] {
        let mut events = vec![(0, 0, [&[0xFF, 0x03, name.len() as u8], name.as_bytes()].concat())];
        events.extend(score.asks.reverb.map(|level| (0, 0, vec![0xB0 | channel, REVERB, (level * 127.0).round() as u8])));
        for n in score.notes.iter().filter(|n| n.hand == hand) {
            let end = score.tick_at(n.t + n.s).max(n.tick_on + 1);
            // the next one on this key cuts it short
            let next = score.notes.iter().filter(|o| o.p == n.p && o.tick_on > n.tick_on).map(|o| o.tick_on).min();
            let end = next.map_or(end, |next| end.min(next));
            let v = n.v * if n.soft { SOFTLY } else { 1.0 };
            events.push((n.tick_on, 2, vec![0x90 | channel, n.p, ((v * 127.0).round() as u8).clamp(1, 127)]));
            events.push((end, 1, vec![0x80 | channel, n.p, 0]));
        }
        out.extend(track(events));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varlen(mut n: u64) -> Vec<u8> {
        let mut out = vec![(n & 0x7F) as u8];
        while {
            n >>= 7;
            n != 0
        } {
            out.insert(0, ((n & 0x7F) as u8) | 0x80);
        }
        out
    }

    fn track(mut events: Vec<(u64, Vec<u8>)>) -> Vec<u8> {
        events.sort_by_key(|e| e.0);
        let mut body = Vec::new();
        let mut last = 0u64;
        for (tick, data) in events {
            body.extend(varlen(tick - last));
            body.extend(&data);
            last = tick;
        }
        body.extend(b"\x00\xff\x2f\x00");
        let mut out = b"MTrk".to_vec();
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(body);
        out
    }

    fn tempo(bpm: f64) -> Vec<u8> {
        let micros = (60e6 / bpm).round() as u32;
        let mut v = vec![0xff, 0x51, 0x03];
        v.extend_from_slice(&micros.to_be_bytes()[1..]);
        v
    }

    fn midi(tracks: Vec<Vec<u8>>, division: u16) -> Vec<u8> {
        let mut out = b"MThd\x00\x00\x00\x06".to_vec();
        out.extend([0x00, 0x01]);
        out.extend((tracks.len() as u16).to_be_bytes());
        out.extend(division.to_be_bytes());
        for t in tracks {
            out.extend(t);
        }
        out
    }

    fn summary(notes: &[Note]) -> Vec<(f32, f32, u8, char)> {
        notes
            .iter()
            .map(|n| (n.t, n.d, n.p, if n.hand == Hand::R { 'R' } else { 'L' }))
            .collect()
    }

    #[test]
    fn tempo_change_midway() {
        // 120 bpm for one beat, then 60 bpm
        let data = midi(
            vec![
                track(vec![(0, tempo(120.0)), (480, tempo(60.0))]),
                track(vec![
                    (0, vec![0x90, 72, 100]),
                    (480, vec![0x80, 72, 0]),
                    (960, vec![0x90, 74, 100]),
                    (1440, vec![0x90, 74, 0]),
                ]),
                track(vec![(480, vec![0x91, 48, 80]), (960, vec![0x81, 48, 0])]),
            ],
            480,
        );
        let score = read_midi(&data, &MidiOptions::default()).unwrap();
        let got = summary(&score.notes);
        assert_eq!(
            got,
            vec![(0.0, 0.5, 72, 'R'), (0.5, 1.0, 48, 'L'), (1.5, 1.0, 74, 'R')],
            "{got:?}"
        );
    }

    #[test]
    fn single_track_splits_into_two_hands() {
        // a piano piece in one track: alberti bass around G2-D3 and a melody
        // above middle C, with a wide silent gap between them
        let mut events = Vec::new();
        for i in 0..8u64 {
            let bass = [43, 50, 47, 50][i as usize % 4];
            events.push((i * 240, vec![0x90, bass, 90]));
            events.push((i * 240 + 240, vec![0x80, bass, 0]));
            let melody = [72, 76, 79, 76][i as usize % 4];
            events.push((i * 240, vec![0x90, melody, 100]));
            events.push((i * 240 + 240, vec![0x80, melody, 0]));
        }
        let data = midi(vec![track(events)], 480);
        let score = read_midi(&data, &MidiOptions::default()).unwrap();
        let low = score.notes.iter().find(|n| n.p == 43).unwrap();
        let high = score.notes.iter().find(|n| n.p == 72).unwrap();
        assert_eq!(low.hand, Hand::L, "bass notes belong to the left hand");
        assert_eq!(high.hand, Hand::R, "melody notes belong to the right hand");
    }

    #[test]
    fn pedal_rings_but_key_is_let_go() {
        let data = midi(
            vec![track(vec![
                (0, vec![0xB0, 64, 127]),
                (0, vec![0x90, 60, 90]),
                (240, vec![0x90, 60, 90]),
                (480, vec![0x80, 60, 0]),
                (960, vec![0xB0, 64, 0]),
            ])],
            480,
        );
        let score = read_midi(&data, &MidiOptions::default()).unwrap();
        let got: Vec<(f32, f32, f32)> = score.notes.iter().map(|n| (n.t, n.d, n.s)).collect();
        assert_eq!(got, vec![(0.0, 0.25, 0.25), (0.25, 0.25, 0.75)], "{got:?}");
    }

    /// a piece of one note on each of two tracks, with `extra` in a third
    fn asking(extra: Vec<(u64, Vec<u8>)>) -> Score {
        let note = |p: u8, on: u64, off: u64| track(vec![(on, vec![0x90, p, 100]), (off, vec![0x80, p, 0])]);
        read_midi(&midi(vec![note(48, 0, 480), note(72, 480, 960), track(extra)], 480), &MidiOptions::default()).unwrap()
    }

    #[test]
    fn a_pedal_holds_its_channel_on_every_track() {
        let score = asking(vec![(100, vec![0xB0, 64, 127]), (1920, vec![0xB0, 64, 0])]);
        assert_eq!(score.notes.iter().map(|n| (n.p, n.d, n.s)).collect::<Vec<_>>(), [(48, 0.5, 2.0), (72, 0.5, 1.5)]);
        // another channel has pedals of its own
        let score = asking(vec![(100, vec![0xB1, 64, 127]), (1920, vec![0xB1, 64, 0])]);
        assert!(score.notes.iter().all(|n| n.s == n.d));
        assert!(score.pedal.is_empty(), "and nobody plays there");
    }

    #[test]
    fn a_pedal_is_kept_as_deep_as_it_is_written() {
        let score = asking(vec![(100, vec![0xB0, 64, 90]), (960, vec![0xB0, 64, 40]), (1920, vec![0xB0, 64, 0])]);
        assert_eq!(score.pedal.iter().map(|(at, down)| ((at * 960.0).round() as u64, *down)).collect::<Vec<_>>(), [(100, 90), (960, 40), (1920, 0)]);
        // up or down, it lets go when it is less than half down. As it is, it
        // still touches the strings only a little then
        let [low, high] = [&score.notes[0], &score.notes[1]];
        assert_eq!((low.s, high.s), (1.0, 0.5));
        let more = crate::pedal::rings_for(40).unwrap();
        assert!((low.half.unwrap() - 1.0 - more).abs() < 0.002 && (high.half.unwrap() - 0.5 - more).abs() < 0.002);
        // where it is only up or down there is nothing to say
        let score = asking(vec![(100, vec![0xB0, 64, 127]), (1920, vec![0xB0, 64, 0])]);
        assert!(score.notes.iter().all(|n| n.half.is_none()));
        // and what the pedal in the middle holds stays held
        let score = asking(vec![(240, vec![0xB0, 66, 127]), (1920, vec![0xB0, 66, 0]), (0, vec![0xB0, 64, 40])]);
        assert_eq!(score.notes[0].half.unwrap_or(score.notes[0].s), 2.0);
    }

    #[test]
    fn the_middle_pedal_and_the_soft_one_are_followed() {
        // the middle one goes down while only the first note is held
        let score = asking(vec![(240, vec![0xB0, 66, 127]), (1920, vec![0xB0, 66, 0]), (400, vec![0xB0, 67, 127])]);
        assert_eq!(score.notes.iter().map(|n| (n.p, n.s, n.soft)).collect::<Vec<_>>(), [(48, 2.0, false), (72, 0.5, true)]);
        let written = read_midi(&write_midi(&score), &MidiOptions::default()).unwrap();
        assert!((written.notes[1].v - 0.551).abs() < 0.005, "{}", written.notes[1].v);
    }

    #[test]
    fn a_file_says_how_much_reverb_it_wants() {
        assert_eq!(asking(vec![]).asks, Asks::default());
        let asks = |extra| asking(extra).asks;
        assert_eq!(asks(vec![(0, vec![0xB0, 91, 30])]).reverb, Some(30.0 / 127.0));
        // for each note what stands when it begins
        let halfway = asks(vec![(0, vec![0xB0, 91, 20]), (480, vec![0xB0, 91, 60])]).reverb.unwrap();
        assert!((halfway - 40.0 / 127.0).abs() < 0.001, "{halfway}");
        assert_eq!(asks(vec![(0, vec![0xB0, 91, 0])]).reverb, None, "nobody chose that");
        assert_eq!(asks(vec![(0, vec![0xB5, 91, 90])]).reverb, None, "nothing plays there");
        // and it stays with a recording that becomes a piece
        let again = read_midi(&write_midi(&asking(vec![(0, vec![0xB0, 91, 30])])), &MidiOptions::default()).unwrap();
        assert_eq!(again.asks.reverb, Some(30.0 / 127.0));
    }

    #[test]
    fn a_file_says_which_room_it_wants() {
        let room = |message: &[u8]| {
            let mut said = vec![0xF0, message.len() as u8 + 1];
            said.extend(message);
            said.push(0xF7);
            asking(vec![(0, said)]).asks.room
        };
        let gm2 = |kind| room(&[0x7F, 0x7F, 0x04, 0x05, 1, 1, 1, 1, 1, 0, kind]);
        assert_eq!([gm2(1), gm2(4), gm2(7)], [Some(Room::Room), Some(Room::Hall), None]);
        assert_eq!(room(&[0x41, 0x10, 0x42, 0x12, 0x40, 0x01, 0x30, 4, 11]), Some(Room::Hall));
        assert_eq!(room(&[0x43, 0x10, 0x4C, 2, 1, 0, 0x12, 0]), Some(Room::Church));
        assert_eq!(room(&[0x43, 0x10, 0x4C, 2, 1, 0, 0, 0]), Some(Room::None));
        // a reset is not a room
        assert_eq!(room(&[0x7E, 0x7F, 0x09, 0x01]), None);
    }

    #[test]
    fn drums_skipped_and_split_works() {
        let data = midi(
            vec![track(vec![
                (0, vec![0x99, 36, 90]),
                (0, vec![0x90, 50, 90]),
                (0, vec![0x90, 70, 90]),
                (480, vec![0x80, 50, 0]),
                (480, vec![0x80, 70, 0]),
            ])],
            480,
        );
        let score = read_midi(&data, &MidiOptions { split: Some(60) }).unwrap();
        let got: Vec<(u8, char)> = score
            .notes
            .iter()
            .map(|n| (n.p, if n.hand == Hand::R { 'R' } else { 'L' }))
            .collect();
        assert_eq!(got, vec![(50, 'L'), (70, 'R')], "{got:?}");
    }

    #[test]
    fn same_key_same_moment_merges() {
        let data = midi(
            vec![
                track(vec![(0, vec![0x90, 60, 90]), (240, vec![0x80, 60, 0])]),
                track(vec![(0, vec![0x91, 60, 50]), (480, vec![0x81, 60, 0])]),
            ],
            480,
        );
        let score = read_midi(&data, &MidiOptions::default()).unwrap();
        let got: Vec<(f32, f32)> = score.notes.iter().map(|n| (n.t, n.d)).collect();
        assert_eq!(got, vec![(0.0, 0.5)], "{got:?}");
    }

    fn hold(pitch: u8, from: u64, to: u64) -> Vec<(u64, Vec<u8>)> {
        vec![(from, vec![0x90, pitch, 90]), (to, vec![0x80, pitch, 0])]
    }

    #[test]
    fn broken_files_are_refused_not_fatal() {
        let whole = midi(vec![track(hold(60, 0, 480)), track(hold(48, 0, 480))], 480);
        for cut in 0..whole.len() {
            let _ = read_midi(&whole[..cut], &MidiOptions::default());
        }
        // every single byte damaged, every way that tends to matter
        for i in 0..whole.len() {
            for bad in [0x00, 0x7F, 0x80, 0xF0, 0xFF] {
                let mut data = whole.clone();
                data[i] = bad;
                if let Ok(score) = read_midi(&data, &MidiOptions::default()) {
                    assert!(score.duration.is_finite());
                    assert!(score.full_bar(score.time_sig) > 0);
                }
            }
        }
        assert!(read_midi(&midi(vec![track(hold(60, 0, 480))], 0), &MidiOptions::default()).is_err());
    }

    #[test]
    fn the_opening_key_and_metre_win() {
        let mut events = hold(60, 0, 480);
        events.push((0, vec![0xff, 0x59, 2, 2, 0]));
        events.push((0, vec![0xff, 0x58, 4, 3, 2, 24, 8]));
        events.push((960, vec![0xff, 0x59, 2, 0xFD, 0]));
        events.push((960, vec![0xff, 0x58, 4, 4, 2, 24, 8]));
        events.extend(hold(62, 960, 1200));
        let score = read_midi(&midi(vec![track(events)], 480), &MidiOptions::default()).unwrap();
        assert_eq!((score.key_sig, score.time_sig), (2, (3, 2)));
        // nonsense is ignored rather than believed
        let mut events = hold(60, 0, 480);
        events.push((0, vec![0xff, 0x59, 2, 99, 0]));
        events.push((0, vec![0xff, 0x58, 4, 0, 200, 24, 8]));
        let score = read_midi(&midi(vec![track(events)], 480), &MidiOptions::default()).unwrap();
        assert_eq!((score.key_sig, score.time_sig), (0, (4, 2)));
    }

    #[test]
    fn the_last_tempo_at_a_moment_counts() {
        let mut events = vec![(0, tempo(120.0)), (0, tempo(60.0))];
        events.extend(hold(60, 0, 480));
        let score = read_midi(&midi(vec![track(events)], 480), &MidiOptions::default()).unwrap();
        assert_eq!(score.notes[0].d, 1.0);
    }

    #[test]
    fn a_text_event_does_not_derail_running_status() {
        let events = vec![
            (0, vec![0x90, 60, 90]),
            (120, vec![0xff, 0x06, 1, b'A']),
            (240, vec![60, 0]), // still the note message from before the marker
            (480, vec![0x90, 62, 90]),
            (720, vec![62, 0]),
        ];
        let score = read_midi(&midi(vec![track(events)], 480), &MidiOptions::default()).unwrap();
        assert_eq!(score.notes.len(), 2);
        assert_eq!(score.notes[0].tick_off, 240);
    }

    #[test]
    fn of_two_parts_the_lower_is_the_left_hand() {
        // close hands, and a left hand with many more notes than the right
        let right = hold(64, 0, 1920);
        let left: Vec<_> = (0..16).flat_map(|i| hold(60 + (i % 3) as u8, i * 120, i * 120 + 100)).collect();
        let score = read_midi(&midi(vec![track(right), track(left)], 480), &MidiOptions::default()).unwrap();
        for n in &score.notes {
            assert_eq!(n.hand, if n.track == 0 { Hand::R } else { Hand::L }, "pitch {}", n.p);
        }
    }

    #[test]
    fn the_page_and_the_keys_agree_on_lengths() {
        // the same key in two parts: one overlaps the next strike, one doubles it
        let a = [hold(60, 0, 960), hold(60, 1920, 2160)].concat();
        let b = [hold(60, 480, 720), hold(60, 1920, 2400)].concat();
        let score = read_midi(&midi(vec![track(a), track(b)], 480), &MidiOptions::default()).unwrap();
        let got: Vec<_> = score.notes.iter().map(|n| (n.tick_on, n.tick_off)).collect();
        assert_eq!(got, vec![(0, 480), (480, 720), (1920, 2400)]);
    }

    #[test]
    fn canon_reads_cleanly() {
        let data = include_bytes!("../assets/canon-mids/canon_per_3_violini_e_basso.mid");
        let score = read_midi(data, &MidiOptions::default()).unwrap();
        assert!(score.notes.len() > 1500, "{} notes", score.notes.len());
        assert!(score.duration > 230.0 && score.duration < 260.0, "{} seconds", score.duration);
        assert_eq!(score.key_sig, 2, "D major");
        assert_eq!(score.time_sig, (4, 2));
        // the cello line is the left hand; it should sit in the bass
        let left: Vec<u8> = score.notes.iter().filter(|n| n.hand == Hand::L).map(|n| n.p).collect();
        let left_mean = left.iter().map(|&p| p as f64).sum::<f64>() / left.len() as f64;
        assert!(left_mean < 52.0, "left hand mean pitch {left_mean}");
    }

    #[test]
    fn transposing_moves_everything_and_finds_the_easiest_key() {
        let note = |p: u8| Note { t: 0.0, d: 1.0, s: 1.0, p, v: 0.6, hand: Hand::R, track: 0, tick_on: 0, tick_off: 1, finger: Some(1), alter: None, soft: false, half: None };
        // D flat major: every note of the scale but two is black
        let notes: Vec<Note> = [61, 63, 65, 66, 68, 70, 72, 73].into_iter().map(note).collect();
        let score = Score { notes, division: 480, tempo_map: vec![(0, 500_000)], key_sig: -5, time_sig: (4, 2), bars: vec![], bass: vec![], track_names: vec![], duration: 1.0, asks: Default::default(), pedal: Vec::new() };
        assert_eq!(score.easiest_shift(0), -1);
        let easy = score.clone().transposed(-1).unwrap();
        assert_eq!((easy.key_sig, easy.notes[0].p, easy.notes[0].finger), (0, 60, None));
        // asked again from there, it is still a half step below what was written
        assert_eq!(easy.easiest_shift(-1), -1);
        assert!(score.clone().transposed(48).is_err());
        assert_eq!((shifted_key(0, 7), shifted_key(2, 1), shifted_key(-3, -3)), (1, -3, 0));
    }

    #[test]
    fn a_written_file_reads_back_the_same() {
        let note = |t: f32, p: u8, hand| Note { t, d: 0.5, s: 0.5, p, v: 0.5, hand, track: 0, tick_on: 0, tick_off: 0, finger: None, alter: None, soft: false, half: None };
        let mut score = Score {
            notes: vec![note(0.0, 48, Hand::L), note(0.0, 64, Hand::R), note(1.0, 64, Hand::R), note(2.5, 67, Hand::R)],
            division: 480,
            // slower after two seconds
            tempo_map: vec![(0, 500_000), (1920, 1_000_000)],
            key_sig: 2,
            time_sig: (3, 2),
            bars: vec![],
            bass: vec![],
            track_names: vec![],
            duration: 3.0,
            asks: Default::default(),
            pedal: Vec::new(),
        };
        for i in 0..score.notes.len() {
            let (on, off) = (score.tick_at(score.notes[i].t), score.tick_at(score.notes[i].t + 0.5));
            (score.notes[i].tick_on, score.notes[i].tick_off) = (on, off);
        }
        assert_eq!((score.tick_at(1.0), score.tick_at(2.5)), (960, 2160));
        let back = read_midi(&write_midi(&score), &MidiOptions::default()).unwrap();
        assert_eq!((back.key_sig, back.time_sig, back.notes.len()), (2, (3, 2), 4));
        for (a, b) in score.notes.iter().zip(&back.notes) {
            assert!((a.t - b.t).abs() < 2e-3 && (a.d - b.d).abs() < 2e-3 && a.p == b.p && a.hand == b.hand, "{} {}", a.t, b.t);
        }
    }

    #[test]
    fn bars_follow_the_time_signature() {
        let note = |on: u64, off: u64| Note { t: 0.0, d: 1.0, s: 1.0, p: 60, v: 0.6, hand: Hand::R, track: 0, tick_on: on, tick_off: off, finger: None, alter: None, soft: false, half: None };
        let mut score = Score { notes: vec![note(0, 40), note(100, 1000)], division: 100, tempo_map: vec![(0, 500_000)], key_sig: 0, time_sig: (4, 2), bars: vec![], bass: vec![], track_names: vec![], duration: 1.0, asks: Default::default(), pedal: Vec::new() };
        let ticks = |score: &Score| score.all_bars().iter().map(|b| b.tick).collect::<Vec<_>>();
        // three to hold the notes, and two to spare
        assert_eq!(ticks(&score), [0, 400, 800, 1200, 1600]);
        assert!(uneven_bars(&[(0, (4, 2)), (400, (4, 2))], 1000, 100).is_empty());
        score.bars = uneven_bars(&[(0, (4, 2)), (400, (3, 2)), (850, (2, 2))], 1000, 100);
        assert_eq!(ticks(&score), [0, 400, 700, 850, 1050, 1250], "a change begins a bar, even within one");
        assert_eq!(score.all_bars()[2], Bar { tick: 700, length: 150, time_sig: (3, 2) });
    }
}
