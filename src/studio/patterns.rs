//! Playing patterns: a few bars that say how to play, over a chord of their
//! own. Put somewhere else they play the chords that are there. The left hand
//! goes with the root; what the right hand holds moves to the nearest notes of
//! the new chord, as a hand would.
//!
//! A pattern is a small song, so yours, those of the app and those of an
//! extension are all the same.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use crate::audio::Manner;
use crate::chords::{follow, Chord, Key};
use crate::extension::config_dir;
use crate::midi::{read_midi, Hand, MidiOptions};
use crate::store;
use crate::studio::song::{Bar, Metre, Note, Song, Tick, QUARTER};
use crate::studio::written::{written, Written};
use crate::studio::{Seen, Sung};

/// the group of those you saved yourself
pub const YOURS: &str = "Yours";
/// the foot changes the pedal this long after the chord
const LAG: Tick = QUARTER / 8;
/// a piece of a held note shorter than this isn't struck again
const CRUMB: Tick = QUARTER / 8;
/// from here on up the chords of the left hand are held like those of the right
const MIDDLE: u8 = 48;
/// a pattern of an extension has no more bars than this
const LONGEST: usize = 16;
/// so many taps say something about a rhythm
pub const TAPS: usize = 4;

pub struct Pattern {
    pub id: String,
    pub name: String,
    pub group: String,
    /// "builtin", "user", or the extension that brought it
    pub origin: String,
    /// all its chords are written in it
    pub song: Song,
}

/// which hands play it
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Hands {
    #[default]
    Both,
    Left,
    Right,
}

impl Hands {
    pub fn has(&self, hand: Hand) -> bool {
        match self {
            Hands::Both => true,
            Hands::Left => hand == Hand::L,
            Hands::Right => hand == Hand::R,
        }
    }
}

/// a pattern as it is played at a place in a song
#[derive(Default, Debug)]
pub struct Laid {
    pub notes: Vec<Note>,
    pub pedal: Vec<(Tick, Tick)>,
    /// what it was played to
    pub chords: Vec<(Tick, Tick, Chord)>,
}

// ---- reading what is written ----

fn pitch_of(word: &str) -> Option<u8> {
    let mut letters = word.chars();
    let step = [9, 11, 0, 2, 4, 5, 7][(letters.next()? as usize).checked_sub('a' as usize).filter(|i| *i < 7)?];
    let rest = letters.as_str();
    let (by, octave) = match rest.chars().next()? {
        'b' => (-1, &rest[1..]),
        '#' => (1, &rest[1..]),
        _ => (0, rest),
    };
    u8::try_from((octave.parse::<i32>().ok()? + 1) * 12 + step + by).ok()
}

fn read_hand(song: &mut Song, text: &str, hand: Hand) -> Option<()> {
    let bar = song.bar_at(0);
    for (i, words) in text.split('|').enumerate() {
        let words: Vec<&str> = words.split_whitespace().collect();
        let mut struck: Vec<u32> = Vec::new();
        for (k, word) in words.iter().enumerate() {
            let place = |k: usize| bar.length * (i as Tick * words.len() as Tick + k as Tick) / words.len() as Tick;
            let (at, until) = (place(k), place(k + 1));
            match *word {
                "." => struck.clear(),
                "-" => song.notes.iter_mut().filter(|n| struck.contains(&n.id)).for_each(|n| n.length = until - n.at),
                _ => {
                    let plain = word.trim_end_matches(['!', ',']);
                    let into = at % bar.length;
                    let place = if into == 0 { 5 } else if into % (bar.length / bar.beats()) == 0 { 0 } else { -5 };
                    let force = if word.ends_with('!') { 14 } else if word.ends_with(',') { -14 } else { 0 };
                    let velocity = if hand == Hand::R { 70 } else { 64 } + place + force;
                    struck.clear();
                    for name in plain.split('+') {
                        struck.push(song.add(at, until - at, pitch_of(name)?, velocity as u8, hand));
                    }
                }
            }
        }
        song.end = song.end.max(bar.length * (i as Tick + 1));
    }
    Some(())
}

impl Pattern {
    /// what people read where it is offered. Yours and extensions keep the names they were given.
    pub fn display_name(&self) -> &str {
        if self.origin == "builtin" { crate::i18n::say(&self.name) } else { &self.name }
    }

    /// the group its name is shown under
    pub fn display_group(&self) -> &str {
        if self.origin == "builtin" || self.origin == "user" && self.group == YOURS { crate::i18n::say(&self.group) } else { &self.group }
    }

    fn read((group, name, metre, chord, pedal, right, left): &Written) -> Option<Pattern> {
        // the written English name makes the id; what people read is translated later
        let id = format!("builtin.{}", name.to_lowercase().replace(' ', "-").replace(',', ""));
        let mut song = Song::new(name, 100.0, *metre, 1);
        read_hand(&mut song, right, Hand::R)?;
        read_hand(&mut song, left, Hand::L)?;
        if *pedal {
            let bar = song.bar_at(0).length;
            song.pedal = (0..song.end / bar).map(|i| (i * bar + LAG, (i + 1) * bar)).collect();
        }
        song.name_chord(0, song.end, Chord::read(chord)?);
        song.tidy();
        Some(Pattern { id, name: name.to_string(), group: group.to_string(), origin: "builtin".into(), song })
    }

    pub fn built_in() -> Vec<Rc<Pattern>> {
        written().into_iter().filter_map(|line| Pattern::read(&line)).map(Rc::new).collect()
    }

    /// Some bars of a song, with the chords they were played to.
    pub fn of(song: &Song, sung: &[Sung], from: Tick, to: Tick, name: &str) -> Pattern {
        let mut clip = song.copy(from, to);
        clip.nameless();
        let mut own = Song::new(name, song.bpm_at(from), song.metre_at(from), 1);
        own.key = sung.iter().find(|s| s.until > from).map_or(song.key, |s| s.key);
        own.lay(0, &clip);
        own.end = to - from;
        for (at, until, chord) in under(song, sung, from, to) {
            own.name_chord(at - from, until - from, chord);
        }
        own.tidy();
        Pattern { id: String::new(), name: name.into(), group: YOURS.into(), origin: "user".into(), song: own }
    }

    /// from a MIDI file, as a pack brings them
    pub fn of_midi(bytes: &[u8], name: &str, chord: Option<&str>) -> Result<Pattern, String> {
        let problem = |why: &str| match why {
            "not a MIDI file" => crate::say!("the pattern “{name}” isn't a MIDI file", name = name),
            "uses film timecode timing, which is not supported" => crate::say!("the pattern “{name}” uses film timecode timing, which is not supported", name = name),
            "has no timing in it" => crate::say!("the pattern “{name}” has no timing in it", name = name),
            "has no piano notes in it" => crate::say!("the pattern “{name}” has no piano notes in it", name = name),
            _ => crate::say!("the pattern “{name}” isn't music this app can read", name = name),
        };
        let score = read_midi(bytes, &MidiOptions::default()).map_err(|why| problem(&why))?;
        let mut song = Song::of_score(&score, name, &Manner::WRITTEN.lift);
        song.from = None;
        if song.notes.is_empty() || song.bars().len() > LONGEST {
            return Err(crate::say!("the pattern “{name}” must have notes, and no more than {longest} bars", name = name, longest = LONGEST));
        }
        let end = song.end;
        match chord.map(Chord::read) {
            Some(Some(chord)) => song.name_chord(0, end, chord),
            Some(None) => return Err(crate::say!("the pattern “{name}”: that isn't a chord this version knows", name = name)),
            None => {
                let seen = Seen::of(&song);
                under(&song, &seen.chords, 0, end).into_iter().for_each(|(at, until, chord)| song.name_chord(at, until, chord));
            }
        }
        Ok(Pattern { id: String::new(), name: name.into(), group: String::new(), origin: String::new(), song })
    }

    pub fn metre(&self) -> Metre {
        self.song.metre_at(0)
    }

    fn chord_at(&self, at: Tick) -> Chord {
        let chords = &self.song.chords;
        chords.iter().rev().find(|c| c.at <= at).or(chords.first()).map_or(Chord::new(self.song.key.tonic, self.song.key.minor as u8), |c| c.chord)
    }

    // ---- playing it ----

    /// How it is played from here to there.
    pub fn laid(&self, song: &Song, sung: &[Sung], from: Tick, to: Tick, hands: Hands) -> Laid {
        let chords = under(song, sung, from, to);
        let mut out = Laid { chords: chords.clone(), ..Laid::default() };
        let (whole, own) = (self.song.end, self.song.bar_at(0).length);
        let key_at = |at: Tick| sung.iter().find(|s| (s.at..s.until).contains(&at)).map_or(song.key, |s| s.key);
        let voices = Voices::of(self);
        // where in the pattern the bar begins
        let mut into = 0;
        let mut at = song.bar_at(from).at;
        while at < to {
            let bar = song.bar_at(at);
            // how the notes of a hand come round in a stretch of this bar
            let round = |n_at: Tick, begins: Tick, long: Tick| {
                let first = (n_at - begins).rem_euclid(whole);
                (0..).map(move |i| first + i * whole).take_while(move |at| *at < long)
            };
            for n in self.song.notes.iter().filter(|n| hands.has(n.hand)) {
                let struck = |out: &mut Laid, at: Tick, limit: Tick| {
                    let end = (at + n.length).min(limit).min(to);
                    if at < from || at >= to {
                        return;
                    }
                    // held into another chord it is struck again there
                    for (begins, until, chord) in chords.iter().filter(|c| c.0 < end && c.1 > at) {
                        let (on, off) = (at.max(*begins), end.min(*until));
                        if on == at || off - on > CRUMB {
                            let pitch = voices.pitch(self, n, chord, &key_at(on));
                            out.notes.push(Note { at: on, length: off - on, pitch, ..*n });
                        }
                    }
                };
                if n.hand == Hand::R {
                    round(n.at, into, bar.length).for_each(|t| struck(&mut out, bar.at + t, Tick::MAX));
                    continue;
                }
                // the left hand begins again where the chord changes, so that
                // each has its root at the bottom
                let mut starts: Vec<Tick> = vec![bar.at];
                starts.extend(chords.iter().map(|c| c.0).filter(|at| *at > bar.at && *at < bar.end()));
                for (i, start) in starts.iter().enumerate() {
                    let begins = if i == 0 { into } else { into - into % own };
                    let next = starts.get(i + 1).copied();
                    round(n.at, begins, next.unwrap_or(bar.end()) - start).for_each(|t| struck(&mut out, start + t, next.unwrap_or(Tick::MAX)));
                }
            }
            for (down, up) in &self.song.pedal {
                for t in round(*down, into, bar.length) {
                    let (down, up) = (bar.at + t, (bar.at + t + up - down).min(to));
                    for (begins, until, _) in chords.iter().filter(|c| c.0 < up && c.1 > down) {
                        let span = (if *begins > down { begins + LAG } else { down }, up.min(*until));
                        if span.0 >= from && span.1 > span.0 {
                            out.pedal.push(span);
                        }
                    }
                }
            }
            into = (into + if own % bar.length == 0 { bar.length } else { (bar.length + own - 1) / own * own }) % whole;
            at = bar.end();
        }
        out.notes.sort_by_key(|n| (n.at, n.pitch));
        out
    }

    // ---- finding one by its rhythm ----

    /// How far a rhythm that was tapped is from this one, however fast it was
    /// tapped and wherever in the bar it began. Taps are in seconds.
    pub fn unlike(&self, taps: &[f32], bpm: f32) -> f32 {
        let ways: [&dyn Fn(&Note) -> bool; 3] = [&|_| true, &|n| n.hand == Hand::R, &|n| n.hand == Hand::L];
        ways.into_iter().map(|way| self.unlike_these(way, taps, bpm)).fold(f32::MAX, f32::min)
    }

    fn unlike_these(&self, which: &dyn Fn(&Note) -> bool, taps: &[f32], bpm: f32) -> f32 {
        let starts: BTreeSet<Tick> = self.song.notes.iter().filter(|n| which(n)).map(|n| n.at).collect();
        let starts: Vec<Tick> = starts.into_iter().collect();
        let (n, tapped) = (starts.len(), taps[taps.len() - 1] - taps[0]);
        if n < 2 || tapped <= 0.0 {
            return f32::MAX;
        }
        let place = |i: usize| (starts[i % n] + self.song.end * (i / n) as Tick) as f32;
        let mut best = f32::MAX;
        for (first, start) in starts.iter().enumerate() {
            let long = place(first + taps.len() - 1) - place(first);
            // how far each tap is off, by how far they are apart
            let off = |(i, tap): (usize, &f32)| ((tap - taps[0]) / tapped - (place(first + i) - place(first)) / long).abs();
            let off = taps.iter().enumerate().map(off).sum::<f32>() * (taps.len() - 1) as f32 / taps.len() as f32;
            let tempo = long / QUARTER as f32 / tapped * 60.0;
            let begins = if start % self.song.bar_at(0).length == 0 { 0.0 } else { 0.02 };
            best = best.min(off + (tempo / bpm).ln().abs() * 0.04 + begins);
        }
        best
    }
}

/// The chords from here to there, with no gaps: where nothing sounds the one
/// before goes on.
fn under(song: &Song, sung: &[Sung], from: Tick, to: Tick) -> Vec<(Tick, Tick, Chord)> {
    let home = Chord::new(song.key.tonic, song.key.minor as u8);
    let known = |s: &&Sung| s.chord.is_some();
    let before = sung.iter().rev().filter(known).find(|s| s.at < from).and_then(|s| s.chord);
    let first = sung.iter().filter(known).find(|s| s.until > from && s.at < to).and_then(|s| s.chord);
    let mut now = first.or(before).unwrap_or(home);
    let mut out: Vec<(Tick, Tick, Chord)> = Vec::new();
    let mut add = |at: Tick, until: Tick, chord: Chord| match out.last_mut() {
        Some(last) if last.2 == chord => last.1 = until,
        _ => out.push((at, until, chord)),
    };
    let mut at = from;
    for s in sung.iter().filter(|s| s.until > from && s.at < to) {
        if s.at > at {
            add(at, s.at, now);
        }
        now = s.chord.unwrap_or(now);
        add(s.at.max(from), s.until.min(to), now);
        at = s.until.min(to);
    }
    if at < to {
        add(at, to, now);
    }
    out
}

// ---- which key each finger goes to ----

/// Three notes that say what a chord is, for a hand that doesn't have to play
/// the root when there are more: the other one does.
fn upper(chord: &Chord) -> [i32; 3] {
    let steps = chord.kind().steps;
    let mut notes = match steps.len() {
        3 => [steps[0], steps[1], steps[2]],
        4 => [steps[1], steps[2], steps[3]],
        _ => [steps[1], steps[3], steps[4]],
    }
    .map(|s| (chord.root + s) as i32 % 12);
    notes.sort_unstable();
    notes
}

/// the notes of `upper` all along the keyboard, counted from the bottom
fn rung(notes: &[i32; 3], i: i32) -> i32 {
    i.div_euclid(3) * 12 + notes[i.rem_euclid(3) as usize]
}

/// the last of them that isn't higher
fn rung_below(notes: &[i32; 3], pitch: i32) -> i32 {
    let octave = pitch.div_euclid(12);
    (octave * 3 - 1..octave * 3 + 3).rev().find(|i| rung(notes, *i) <= pitch).unwrap_or(octave * 3 - 1)
}

struct Voices {
    /// notes that are part of a held chord, by number
    held: BTreeSet<u32>,
    /// the lowest of the left hand, which are the bass
    bass: BTreeSet<u32>,
}

impl Voices {
    fn of(pattern: &Pattern) -> Voices {
        let notes = &pattern.song.notes;
        let with = |n: &Note| notes.iter().filter(|o| o.at == n.at && o.hand == Hand::L).map(|o| o.pitch).collect::<Vec<_>>();
        let lowest = notes.iter().filter(|n| n.hand == Hand::L).map(|n| n.pitch).min();
        let is_held = |n: &Note| n.hand == Hand::R || {
            let hand = with(n);
            hand.len() > 1 && hand.iter().all(|p| *p >= MIDDLE)
        };
        let is_bass = |n: &Note| n.hand == Hand::L && lowest.is_some_and(|low| n.pitch == low || n.pitch == low + 12 && with(n).contains(&low));
        Voices { held: notes.iter().filter(|n| is_held(n)).map(|n| n.id).collect(), bass: notes.iter().filter(|n| is_bass(n)).map(|n| n.id).collect() }
    }

    fn pitch(&self, pattern: &Pattern, note: &Note, to: &Chord, key: &Key) -> u8 {
        let from = pattern.chord_at(note.at);
        let pitch = if from == *to {
            note.pitch as i32
        } else if self.held.contains(&note.id) {
            self.nearest(pattern, note.pitch as i32, &from, to, key)
        } else {
            rooted(note.pitch, &from, to, key, self.bass.contains(&note.id))
        };
        // the song sees to it that it is on the keyboard
        pitch.clamp(0, 127) as u8
    }

    /// The hand moves as little as it can, and keeps its shape.
    fn nearest(&self, pattern: &Pattern, pitch: i32, from: &Chord, to: &Chord, key: &Key) -> i32 {
        let (old, new) = (upper(from), upper(to));
        let mine = pattern.song.notes.iter().filter(|n| self.held.contains(&n.id) && pattern.chord_at(n.at) == *from).map(|n| n.pitch as i32);
        let rungs: Vec<(i32, i32)> = mine.map(|p| (rung_below(&old, p), p)).filter(|(i, p)| rung(&old, *i) == *p).collect();
        let far = |by: i32| rungs.iter().map(|(i, p)| (rung(&new, i + by) - p).abs()).sum::<i32>();
        let by = (-3..=3).min_by_key(|by| (far(*by), by.abs())).unwrap_or(0);
        let below = rung_below(&old, pitch);
        let (low, high) = (rung(&new, below + by), rung(&new, below + by + 1));
        if rung(&old, below) == pitch {
            return low;
        }
        // between two of them: a note of the scale about as far along
        let along = (pitch - rung(&old, below)) as f32 / (rung(&old, below + 1) - rung(&old, below)) as f32;
        let there = low as f32 + along * (high - low) as f32;
        let fits = (low + 1..high).filter(|p| key.scale() >> p.rem_euclid(12) & 1 == 1);
        fits.min_by(|a, b| (*a as f32 - there).abs().total_cmp(&(*b as f32 - there).abs())).unwrap_or(low)
    }
}

/// with the root, as the left hand does
fn rooted(pitch: u8, from: &Chord, to: &Chord, key: &Key, is_bass: bool) -> i32 {
    let there = follow(pitch, from, to, key) as i32;
    let step = (pitch + 12 - from.root % 12) % 12;
    let fourth = |chord: &Chord| chord.kind().steps.get(3).copied();
    if is_bass && step == 0 {
        let bass = to.bass.unwrap_or(to.root) as i32;
        return there + (bass - there + 6).rem_euclid(12) - 6;
    }
    // a seventh where the other chord has none is the root again
    if fourth(from) == Some(step) {
        return there - (there - to.root as i32).rem_euclid(12) + fourth(to).unwrap_or(12) as i32;
    }
    there
}

impl Song {
    /// Play this there, in place of what those hands did.
    pub fn play(&mut self, laid: &Laid, from: Tick, to: Tick, hands: Hands) {
        self.end = self.end.max(to);
        self.notes.retain(|n| !(hands.has(n.hand) && (from..to).contains(&n.at)));
        self.notes.iter_mut().filter(|n| hands.has(n.hand) && n.at < from).for_each(|n| n.length = n.length.min(from - n.at));
        if hands == Hands::Both || !laid.pedal.is_empty() {
            self.lift_pedal(from, to);
            self.pedal.extend(&laid.pedal);
        }
        laid.notes.iter().for_each(|n| _ = self.add(n.at, n.length, n.pitch, n.velocity, n.hand));
        laid.chords.iter().for_each(|(at, until, chord)| self.name_chord(*at, *until, *chord));
    }
}

/// the bars of a song that a stretch touches, all of them whole
pub fn whole_bars(song: &Song, from: Tick, to: Tick) -> (Bar, Bar) {
    (song.bar_at(from), song.bar_at((to - 1).max(from)))
}

// ---- yours ----

#[derive(Serialize, Deserialize)]
struct Kept {
    name: String,
    song: Song,
}

fn folder() -> PathBuf {
    config_dir().join("patterns")
}

/// those you saved, by name
pub fn yours() -> Vec<Rc<Pattern>> {
    let files = std::fs::read_dir(folder()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json"));
    let read = |path: PathBuf| {
        let kept: Kept = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
        let id = format!("user.{}", path.file_stem()?.to_str()?);
        Some(Rc::new(Pattern { id, name: kept.name, group: YOURS.into(), origin: "user".into(), song: kept.song.read() }))
    };
    let mut all: Vec<_> = files.filter_map(read).collect();
    all.sort_by_key(|p| (p.name.to_lowercase(), p.id.clone()));
    all
}

fn file_of(id: &str) -> PathBuf {
    folder().join(format!("{}.json", id.trim_start_matches("user.")))
}

/// Write one of yours down. One without an id gets it.
pub fn keep(mut pattern: Pattern) -> Rc<Pattern> {
    let _ = std::fs::create_dir_all(folder());
    if pattern.id.is_empty() {
        pattern.id = (1..).map(|n| format!("user.{n}")).find(|id| !file_of(id).exists()).unwrap_or_default();
    }
    store::save_small(&file_of(&pattern.id), &Kept { name: pattern.name.clone(), song: pattern.song.clone() });
    Rc::new(pattern)
}

pub fn remove(id: &str) {
    if id.starts_with("user.") {
        let _ = std::fs::remove_file(file_of(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::piano::{HIGHEST, LOWEST};

    const BAR: Tick = QUARTER * 4;

    fn sung(chords: &[(Tick, Tick, &str)]) -> Vec<Sung> {
        chords.iter().map(|(at, until, name)| Sung { at: *at, until: *until, chord: Chord::read(name), yours: true, key: Key::C }).collect()
    }

    fn named(name: &str) -> Rc<Pattern> {
        Pattern::built_in().into_iter().find(|p| p.name == name).unwrap()
    }

    fn at(laid: &Laid, tick: Tick, hand: Hand) -> Vec<u8> {
        laid.notes.iter().filter(|n| n.at == tick && n.hand == hand).map(|n| n.pitch).collect()
    }

    #[test]
    fn every_pattern_can_be_read() {
        let all = Pattern::built_in();
        assert_eq!(all.len(), written().len());
        let ids: BTreeSet<&str> = all.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids.len(), all.len());
        for p in &all {
            let bar = p.song.bar_at(0).length;
            assert!(p.song.end % bar == 0 && p.song.end / bar <= 2, "{}", p.name);
            for hand in [Hand::L, Hand::R] {
                assert!(p.song.notes.iter().any(|n| n.hand == hand), "{}", p.name);
            }
            // both hands go through the same bars
            let bars = |hand| p.song.notes.iter().filter(|n| n.hand == hand).map(|n| n.at / bar).max();
            assert_eq!(bars(Hand::L), bars(Hand::R), "{}", p.name);
        }
    }

    #[test]
    fn each_can_be_played_to_any_chord() {
        for p in Pattern::built_in() {
            for root in 0..12 {
                for kind in 0..crate::chords::KINDS.len() as u8 {
                    let chord = Chord::new(root, kind);
                    let song = Song::new("", 100.0, p.metre(), 4);
                    let sung = [Sung { at: 0, until: song.end, chord: Some(chord), yours: true, key: Key::C }];
                    let laid = p.laid(&song, &sung, 0, song.end, Hands::Both);
                    assert!(!laid.notes.is_empty());
                    for n in &laid.notes {
                        assert!((LOWEST..=HIGHEST).contains(&n.pitch) && n.at + n.length <= song.end && n.length > 0, "{} {}", p.name, n.pitch);
                    }
                    // the first thing at the bottom is the root
                    let low = laid.notes.iter().filter(|n| n.hand == Hand::L).min_by_key(|n| (n.at, n.pitch)).unwrap();
                    assert_eq!(low.pitch % 12, root, "{}", p.name);
                }
            }
        }
    }

    #[test]
    fn the_right_hand_hardly_moves() {
        let song = Song::new("", 100.0, (4, 2), 4);
        let chords = sung(&[(0, BAR, "C"), (BAR, BAR * 2, "G"), (BAR * 2, BAR * 3, "Am"), (BAR * 3, BAR * 4, "Fmaj7")]);
        let laid = named("Slow chords").laid(&song, &chords, 0, song.end, Hands::Both);
        assert_eq!(at(&laid, 0, Hand::R), [60, 64, 67]);
        assert_eq!(at(&laid, BAR, Hand::R), [59, 62, 67]);
        assert_eq!(at(&laid, BAR * 2, Hand::R), [60, 64, 69]);
        // the left hand has the root, so the right one plays the seventh
        assert_eq!(at(&laid, BAR * 3, Hand::R), [60, 64, 69]);
        assert_eq!(at(&laid, BAR * 3, Hand::L), [41, 53]);
        assert_eq!(laid.pedal.len(), 4);
    }

    #[test]
    fn a_chord_in_the_middle_of_a_bar_has_its_own_root() {
        let song = Song::new("", 100.0, (4, 2), 1);
        let chords = sung(&[(0, BAR / 2, "C"), (BAR / 2, BAR, "F/A")]);
        let laid = named("Slow chords").laid(&song, &chords, 0, BAR, Hands::Both);
        assert_eq!((at(&laid, 0, Hand::L), at(&laid, BAR / 2, Hand::L)), (vec![36, 48], vec![45, 57]));
        assert!(laid.notes.iter().filter(|n| n.at < BAR / 2).all(|n| n.at + n.length <= BAR / 2));
        // one that goes along has the root first, not whatever came round
        let laid = named("Broken chords").laid(&song, &chords, 0, BAR, Hands::Left);
        assert_eq!(at(&laid, BAR / 2, Hand::L), [45]);
        assert!(laid.notes.iter().all(|n| n.hand == Hand::L));
        // held over a chord that comes on an odd beat, it is struck again
        let chords = sung(&[(0, QUARTER, "C"), (QUARTER, BAR, "G")]);
        let laid = named("Heartbeat").laid(&song, &chords, 0, BAR, Hands::Right);
        assert_eq!((at(&laid, 0, Hand::R), at(&laid, QUARTER, Hand::R)), (vec![60, 64, 67], vec![59, 62, 67]));
    }

    #[test]
    fn one_of_your_own_sounds_as_it_was_and_goes_along() {
        let mut song = Song::new("", 100.0, (4, 2), 2);
        let chords = sung(&[(0, BAR, "Am"), (BAR, BAR * 2, "Dm")]);
        for (when, pitch, hand) in [(0, 45, Hand::L), (240, 64, Hand::R), (480, 69, Hand::R), (BAR, 38, Hand::L), (BAR + 240, 65, Hand::R)] {
            song.add(when, 200, pitch, 80, hand);
        }
        let own = Pattern::of(&song, &chords, 0, BAR * 2, "Mine");
        let same = own.laid(&song, &chords, 0, BAR * 2, Hands::Both);
        assert_eq!(same.notes.iter().map(|n| n.pitch).collect::<Vec<_>>(), [45, 64, 69, 38, 65]);
        let other = own.laid(&song, &sung(&[(0, BAR * 2, "C")]), 0, BAR * 2, Hands::Both);
        assert_eq!(other.notes.iter().map(|n| n.pitch).collect::<Vec<_>>(), [48, 64, 67, 36, 64]);
    }

    #[test]
    fn bars_of_another_length() {
        // in 2/4 a pattern in 4/4 goes on in the next bar; in 5/4 it begins again
        let song = Song::new("", 100.0, (2, 2), 2);
        let laid = named("On every beat").laid(&song, &[], 0, song.end, Hands::Right);
        assert_eq!(laid.notes.iter().map(|n| n.at).collect::<BTreeSet<_>>().len(), 4);
        let song = Song::new("", 100.0, (5, 2), 2);
        let laid = named("On every beat").laid(&song, &[], 0, song.end, Hands::Right);
        assert_eq!(laid.notes.iter().filter(|n| n.pitch == 60).map(|n| n.at / QUARTER).collect::<Vec<_>>(), (0..10).collect::<Vec<_>>());
    }

    #[test]
    fn put_into_a_song() {
        let mut song = Song::new("", 100.0, (4, 2), 2);
        let tune = song.add(0, BAR * 2, 79, 90, Hand::R);
        song.add(0, BAR, 40, 90, Hand::L);
        let laid = named("Four to a bar").laid(&song, &[], BAR, BAR * 4, Hands::Left);
        song.play(&laid, BAR, BAR * 4, Hands::Left);
        song.tidy();
        assert_eq!((song.end, song.chords.len(), song.note(tune).unwrap().length), (BAR * 4, 1, BAR * 2));
        assert_eq!(song.notes.iter().filter(|n| n.hand == Hand::L && n.at >= BAR).count(), 9);
    }

    #[test]
    fn a_rhythm_finds_its_pattern() {
        let all = Pattern::built_in();
        let best = |taps: &[f32], bpm: f32| all.iter().min_by(|a, b| a.unlike(taps, bpm).total_cmp(&b.unlike(taps, bpm))).unwrap().name.clone();
        // the pushed one at 90, tapped a little unevenly
        let sixteenth = 60.0 / 90.0 / 4.0;
        let taps: Vec<f32> = [0.0, 3.1, 5.9, 10.0, 13.1, 16.0].iter().map(|t| 3.0 + t * sixteenth).collect();
        assert_eq!(best(&taps, 90.0), "Pushed chords");
        let taps: Vec<f32> = [0.0, 1.5, 4.0, 5.5].iter().map(|t| t * 0.5).collect();
        assert!(["Pop", "Latin", "Jazz and blues"].contains(&all.iter().find(|p| p.name == best(&taps, 120.0)).unwrap().group.as_str()));
    }
}
