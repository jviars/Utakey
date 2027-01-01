//! Which chords a piece is made of, what they are called, and how notes go
//! from one to another. The Chord names extension works them out the same way
//! (its `theory.py`), so the two always agree.

use serde::{Deserialize, Serialize};

type Names = [&'static str; 12];
const SHARPS: Names = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"];
const FLATS: Names = ["C", "D♭", "D", "E♭", "E", "F", "G♭", "G", "A♭", "A", "B♭", "B"];
/// where neither is called for, the ones people write most
pub const MIXED: Names = ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "G♯", "A", "B♭", "B"];
const INTERVALS: [&str; 12] = [
    "octave", "minor second", "major second", "minor third", "major third", "perfect fourth", "tritone", "perfect fifth", "minor sixth", "major sixth", "minor seventh",
    "major seventh",
];

pub struct Kind {
    /// what is written after the root, and the whole name
    pub written: &'static str,
    pub name: &'static str,
    /// the notes above the root
    pub steps: &'static [u8],
    /// how much more it takes to believe in one than in a plain triad
    doubt: f32,
}

const fn kind(written: &'static str, name: &'static str, steps: &'static [u8], doubt: f32) -> Kind {
    Kind { written, name, steps, doubt }
}

/// The first eleven are what is looked for in a piece. The rest you can
/// choose, but they are easily mistaken for others.
pub const KINDS: [Kind; 17] = [
    kind("", "major", &[0, 4, 7], 0.0),
    kind("m", "minor", &[0, 3, 7], 0.0),
    kind("7", "seventh", &[0, 4, 7, 10], 0.05),
    kind("m7", "minor seventh", &[0, 3, 7, 10], 0.07),
    kind("maj7", "major seventh", &[0, 4, 7, 11], 0.07),
    kind("dim", "diminished", &[0, 3, 6], 0.08),
    kind("dim7", "diminished seventh", &[0, 3, 6, 9], 0.1),
    kind("m7♭5", "half-diminished", &[0, 3, 6, 10], 0.1),
    kind("aug", "augmented", &[0, 4, 8], 0.12),
    kind("sus4", "suspended fourth", &[0, 5, 7], 0.12),
    kind("sus2", "suspended second", &[0, 2, 7], 0.14),
    kind("6", "sixth", &[0, 4, 7, 9], 0.0),
    kind("m6", "minor sixth", &[0, 3, 7, 9], 0.0),
    kind("9", "ninth", &[0, 4, 7, 10, 2], 0.0),
    kind("m9", "minor ninth", &[0, 3, 7, 10, 2], 0.0),
    kind("maj9", "major ninth", &[0, 4, 7, 11, 2], 0.0),
    kind("7sus4", "seventh suspended fourth", &[0, 5, 7, 10], 0.0),
];
const LOOKED_FOR: usize = 11;
const ALL: usize = 12 * LOOKED_FOR;

/// a set of the twelve notes, one bit each
type Notes = u16;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Chord {
    /// 0 is C
    pub root: u8,
    #[serde(with = "written")]
    pub kind: u8,
    /// the note at the bottom, where that isn't the root
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bass: Option<u8>,
}

/// a kind is kept as it is written
mod written {
    use serde::{de::Error, Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(kind: &u8, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(super::KINDS[*kind as usize % super::KINDS.len()].written)
    }

    pub fn deserialize<'d, D: Deserializer<'d>>(from: D) -> Result<u8, D::Error> {
        let text = String::deserialize(from)?;
        super::kind_called(&text).ok_or_else(|| D::Error::custom(format!("there is no chord “{text}”")))
    }
}

fn kind_called(text: &str) -> Option<u8> {
    let plain = text.replace('♭', "b");
    KINDS.iter().position(|k| k.written.replace('♭', "b") == plain).map(|i| i as u8)
}

/// a chord quality for reading, with each English source visible to the
/// translation tables
fn kind_display(name: &'static str) -> &'static str {
    match name {
        "major" => crate::i18n::say("major"),
        "minor" => crate::i18n::say("minor"),
        "seventh" => crate::i18n::say("seventh"),
        "minor seventh" => crate::i18n::say("minor seventh"),
        "major seventh" => crate::i18n::say("major seventh"),
        "diminished" => crate::i18n::say("diminished"),
        "diminished seventh" => crate::i18n::say("diminished seventh"),
        "half-diminished" => crate::i18n::say("half-diminished"),
        "augmented" => crate::i18n::say("augmented"),
        "suspended fourth" => crate::i18n::say("suspended fourth"),
        "suspended second" => crate::i18n::say("suspended second"),
        "sixth" => crate::i18n::say("sixth"),
        "minor sixth" => crate::i18n::say("minor sixth"),
        "ninth" => crate::i18n::say("ninth"),
        "minor ninth" => crate::i18n::say("minor ninth"),
        "major ninth" => crate::i18n::say("major ninth"),
        "seventh suspended fourth" => crate::i18n::say("seventh suspended fourth"),
        other => other,
    }
}

/// an interval in the ordinary English capitalization, apart from chord
/// qualities of the same words
fn interval_display(name: &'static str) -> &'static str {
    match name {
        "octave" => crate::i18n::say("Octave"),
        "minor second" => crate::i18n::say("Minor second"),
        "major second" => crate::i18n::say("Major second"),
        "minor third" => crate::i18n::say("Minor third"),
        "major third" => crate::i18n::say("Major third"),
        "perfect fourth" => crate::i18n::say("Perfect fourth"),
        "tritone" => crate::i18n::say("Tritone"),
        "perfect fifth" => crate::i18n::say("Perfect fifth"),
        "minor sixth" => crate::i18n::say("Minor sixth"),
        "major sixth" => crate::i18n::say("Major sixth"),
        "minor seventh" => crate::i18n::say("Minor seventh"),
        "major seventh" => crate::i18n::say("Major seventh"),
        other => other,
    }
}

impl Chord {
    pub const fn new(root: u8, kind: u8) -> Chord {
        Chord { root, kind, bass: None }
    }

    /// as people write it: "F♯m7", "Bb/D"
    pub fn read(text: &str) -> Option<Chord> {
        let text = text.trim().replace('♯', "#").replace('♭', "b");
        fn note(text: &str) -> Option<(u8, &str)> {
            let root = "C D EF G A B".find(text.chars().next().filter(|c| *c != ' ')?)? as i32;
            let (sharp, flat) = (text[1..].starts_with('#'), text[1..].starts_with('b'));
            Some(((root + sharp as i32 - flat as i32).rem_euclid(12) as u8, &text[1 + (sharp || flat) as usize..]))
        }
        let (upper, bass) = match text.split_once('/') {
            Some((upper, bass)) => (upper, Some(note(bass).filter(|(_, rest)| rest.is_empty())?.0)),
            None => (text.as_str(), None),
        };
        let (root, rest) = note(upper)?;
        let rest = match rest {
            "min" | "-" => "m",
            "maj" | "M" => "",
            "M7" | "Δ" => "maj7",
            "min7" | "-7" => "m7",
            "ø" | "ø7" => "m7b5",
            "°" | "o" => "dim",
            "°7" | "o7" => "dim7",
            "+" => "aug",
            "sus" => "sus4",
            rest => rest,
        };
        Some(Chord { root, kind: kind_called(rest)?, bass: bass.filter(|b| *b != root) })
    }

    pub fn kind(&self) -> &'static Kind {
        &KINDS[self.kind as usize % KINDS.len()]
    }

    fn notes(&self) -> Notes {
        self.kind().steps.iter().fold(0, |set, step| set | 1 << ((self.root + step) % 12))
    }

    pub fn has(&self, pitch: u8) -> bool {
        self.notes() >> (pitch % 12) & 1 == 1
    }

    /// "C/E"
    pub fn short(&self, names: &Names) -> String {
        let bass = self.bass.map(|b| format!("/{}", names[b as usize % 12])).unwrap_or_default();
        format!("{}{}{bass}", names[self.root as usize % 12], self.kind().written)
    }

    /// "C major over E", stable English for files and extensions
    pub fn whole(&self, names: &Names) -> String {
        let bass = self.bass.map(|b| format!(" over {}", names[b as usize % 12])).unwrap_or_default();
        format!("{} {}{bass}", names[self.root as usize % 12], self.kind().name)
    }

    /// the whole chord name as people reading the interface see it
    pub fn display_whole(&self, names: &Names) -> String {
        let root = names[self.root as usize % 12];
        let kind = kind_display(self.kind().name);
        match self.bass {
            Some(bass) => crate::say!("{root} {kind} over {bass}", root = root, kind = kind, bass = names[bass as usize % 12]),
            None => crate::say!("{root} {kind}", root = root, kind = kind),
        }
    }

    /// as one would hold it, around the C below middle C, the bass below it
    pub fn held(&self) -> Vec<u8> {
        let low = 48 + self.root - if self.root > 7 { 12 } else { 0 };
        let mut at = low;
        let mut out: Vec<u8> = self
            .kind()
            .steps
            .iter()
            .map(|step| {
                // a ninth lies above the seventh, not beside the root
                at = low + step + if low + step < at { 12 } else { 0 };
                at
            })
            .collect();
        if let Some(bass) = self.bass {
            out.insert(0, 36 + bass);
        }
        out
    }

    /// The seven notes of the scale over this chord, above its root. Those of
    /// the chord come first, and the key decides about the others.
    fn ladder(&self, key: &Key) -> [i32; 7] {
        let steps = self.kind().steps;
        let has = |step: u8| steps.contains(&step);
        let scale = key.scale();
        // of two that are possible, the one in the key; if neither is, or both
        // are, the first
        let either = |first: u8, other: u8| {
            let fits = |step: u8| scale >> ((self.root + step) % 12) & 1 == 1;
            if fits(other) && !fits(first) { other } else { first }
        };
        let third = steps[1];
        let fifth = steps[2];
        let seventh = steps.get(3).copied().filter(|s| *s >= 9);
        let sixth = if has(9) || fifth == 8 { 9 } else if third == 3 { either(8, 9) } else { either(9, 8) };
        let second = if has(2) { 2 } else { either(2, 1) };
        let ladder = [0, second, third, if fifth == 6 { 5 } else { either(5, 6) }, fifth, sixth, seventh.filter(|s| *s > 9).unwrap_or(either(if third == 3 { 10 } else { 11 }, if third == 3 { 11 } else { 10 }))];
        ladder.map(i32::from)
    }
}

/// Where a note goes when the chord under it becomes another: the third stays
/// the third, and what passes between two notes still does. All of it moves
/// the shorter way, by no more than half an octave.
pub fn follow(pitch: u8, from: &Chord, to: &Chord, key: &Key) -> u8 {
    let above = pitch as i32 - from.root as i32;
    let (octave, step) = (above.div_euclid(12), above.rem_euclid(12));
    let (old, new) = (from.ladder(key), to.ladder(key));
    // a note of the chord is that first, whatever else it could be
    let of_chord = [0, 2, 4, 6].into_iter().find(|rung| old[*rung] == step && from.kind().steps.contains(&(step as u8)));
    let rung = of_chord.or_else(|| old.iter().position(|s| *s == step));
    let step = match rung {
        Some(rung) => new[rung],
        None => {
            // between two of them: as far above the lower one as it was
            let below = old.iter().rposition(|s| *s < step).unwrap_or(0);
            let next = new.get(below + 1).copied().unwrap_or(12);
            (new[below] + step - old[below]).min(next.max(new[below] + 1))
        }
    };
    let way = (to.root as i32 - from.root as i32 + 6).rem_euclid(12) - 6;
    let mut there = from.root as i32 + way + octave * 12 + step;
    while there < crate::render::piano::LOWEST as i32 {
        there += 12;
    }
    while there > crate::render::piano::HIGHEST as i32 {
        there -= 12;
    }
    there as u8
}

// ---- the key ----

/// how much each note of the scale is heard in a piece in that key (Krumhansl)
const MAJOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Key {
    /// 0 is C
    pub tonic: u8,
    pub minor: bool,
}

/// a note of the piece, in seconds, and how hard it is struck, 0..1
#[derive(Clone, Copy, Debug)]
pub struct Sounding {
    pub at: f32,
    pub length: f32,
    pub pitch: u8,
    pub velocity: f32,
}

fn likeness(a: &[f32; 12], b: &[f32; 12]) -> f32 {
    let level = |v: &[f32; 12]| {
        let mean = v.iter().sum::<f32>() / 12.0;
        v.map(|x| x - mean)
    };
    let (a, b) = (level(a), level(b));
    let times = |a: &[f32; 12], b: &[f32; 12]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
    let size = (times(&a, &a) * times(&b, &b)).sqrt();
    if size > 0.0 { times(&a, &b) / size } else { 0.0 }
}

impl Key {
    pub const C: Key = Key { tonic: 0, minor: false };

    /// The key of these notes. `signature` is what the file says, sharps or
    /// flats below zero: a hint only, as most say nothing, which looks the same
    /// as C major.
    pub fn of(notes: &[Sounding], signature: i8) -> Key {
        Key::likely(notes, &|key| if signature != 0 && key.major() as i32 == (signature as i32 * 7).rem_euclid(12) { 0.12 } else { 0.0 })
    }

    /// The same with other hints: how much more a key is to be believed in
    /// than the notes say.
    pub fn likely(notes: &[Sounding], hint: &dyn Fn(&Key) -> f32) -> Key {
        let mut heard = [0f32; 12];
        notes.iter().for_each(|n| heard[n.pitch as usize % 12] += n.length.min(2.0) * (0.3 + n.velocity));
        let mut best = (f32::MIN, Key::C);
        for tonic in 0..12u8 {
            for minor in [false, true] {
                let key = Key { tonic, minor };
                let profile = if minor { &MINOR } else { &MAJOR };
                let score = likeness(&heard, &std::array::from_fn(|p| profile[(p + 12 - tonic as usize) % 12])) + hint(&key);
                if score > best.0 {
                    best = (score, key);
                }
            }
        }
        best.1
    }

    /// are these its own notes, but for one that slips in now and then?
    pub fn holds(&self, notes: &[Sounding]) -> bool {
        let scale = self.scale();
        let weight = |n: &Sounding| n.length.min(2.0) * (0.3 + n.velocity);
        let (mut all, mut outside) = (0.0, 0.0);
        for note in notes {
            all += weight(note);
            if scale >> (note.pitch % 12) & 1 == 0 {
                outside += weight(note);
            }
        }
        outside <= all * 0.02
    }

    /// "D major", "F♯ minor", or as a chord is written: "Bb", "Am"
    pub fn read(text: &str) -> Option<Key> {
        let text = text.trim();
        let (note, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        let chord = Chord::read(note).filter(|c| c.bass.is_none())?;
        let minor = match (chord.kind().written, rest.trim().to_lowercase().as_str()) {
            ("", "" | "major" | "maj") => false,
            ("m", "") | ("", "minor" | "min") => true,
            _ => return None,
        };
        Some(Key { tonic: chord.root, minor })
    }

    /// the major key with the same notes
    fn major(&self) -> u8 {
        if self.minor { (self.tonic + 3) % 12 } else { self.tonic }
    }

    /// how many sharps it is written with, or flats below zero
    pub fn signature(&self) -> i8 {
        let fifths = (self.major() * 7 % 12) as i8;
        if fifths > 6 || fifths == 6 && self.minor { fifths - 12 } else { fifths }
    }

    pub fn names(&self) -> &'static Names {
        match self.signature() {
            0 | 1 => &MIXED,
            fifths if fifths < 0 => &FLATS,
            _ => &SHARPS,
        }
    }

    /// What the notes of a chord are called here. One that isn't of the key is
    /// written the way its step is: ♭VI of C is A♭, ♯iv is F♯.
    pub fn names_for(&self, chord: &Chord) -> &'static Names {
        let numeral = self.numeral(chord);
        if numeral.starts_with('♭') {
            &FLATS
        } else if numeral.starts_with('♯') {
            &SHARPS
        } else {
            self.names()
        }
    }

    /// the stable English name extensions and files use
    pub fn name(&self) -> String {
        format!("{} {}", self.names()[self.tonic as usize % 12], if self.minor { "minor" } else { "major" })
    }

    /// the name as people reading the interface see it
    pub fn display_name(&self) -> String {
        let written = self.names()[self.tonic as usize % 12];
        let tonic = if crate::i18n::current() == crate::i18n::Language::Japanese { crate::labels::japanese_written_name(written) } else { written.to_string() };
        if self.minor { crate::say!("{tonic} minor", tonic = tonic) } else { crate::say!("{tonic} major", tonic = tonic) }
    }

    /// with both sevenths where it is minor
    pub fn scale(&self) -> Notes {
        let steps: &[u8] = if self.minor { &[0, 2, 3, 5, 7, 8, 10, 11] } else { &[0, 2, 4, 5, 7, 9, 11] };
        steps.iter().fold(0, |set, step| set | 1 << ((self.tonic + step) % 12))
    }

    fn steps(&self) -> [u8; 7] {
        if self.minor { [0, 2, 3, 5, 7, 8, 10] } else { [0, 2, 4, 5, 7, 9, 11] }
    }

    /// where a chord stands in the key: I, ii, V7
    pub fn numeral(&self, chord: &Chord) -> String {
        let steps = self.steps();
        let above = (chord.root + 12 - self.tonic) % 12;
        let find = |above: u8| steps.iter().position(|s| *s == above % 12);
        // the raised steps of a minor key, and the tritone, are sharp; the rest
        // are borrowed from below
        let sharp = above == 6 || self.minor && matches!(above, 4 | 9 | 11);
        let (place, sign) = match (find(above), find(above + 1)) {
            (Some(place), _) => (place, ""),
            (None, Some(place)) if !sharp => (place, "♭"),
            _ => (find(above + 11).unwrap_or(0), "♯"),
        };
        let numeral = ["I", "II", "III", "IV", "V", "VI", "VII"][place];
        let numeral = if chord.kind().steps[1] == 3 { numeral.to_lowercase() } else { numeral.into() };
        let rest = match chord.kind().written {
            "m" => "",
            "m7" => "7",
            "m6" => "6",
            "m9" => "9",
            "dim" => "°",
            "dim7" => "°7",
            "m7♭5" => "ø7",
            "aug" => "+",
            other => other,
        };
        format!("{sign}{numeral}{rest}")
    }

    /// the seven chords that belong to it, from the first
    pub fn chords(&self) -> [Chord; 7] {
        let steps = self.steps();
        std::array::from_fn(|i| {
            let up = |by: usize| (steps[(i + by) % 7] + 12 - steps[i]) % 12;
            // in minor the fifth is mostly major
            let kind = match (up(2), up(4)) {
                _ if self.minor && i == 4 => 0,
                (3, 6) => 5,
                (3, _) => 1,
                _ => 0,
            };
            Chord::new((self.tonic + steps[i]) % 12, kind)
        })
    }
}

// ---- the chords of a piece ----

fn chord_at(index: usize) -> Chord {
    Chord::new((index / LOOKED_FOR) as u8, (index % LOOKED_FOR) as u8)
}

/// how much of each of the twelve notes sounds there, and the lowest
fn heard_between(notes: &[Sounding], begins: f32, ends: f32) -> ([f32; 12], Option<u8>) {
    let (mut heard, mut lowest) = ([0f32; 12], None::<u8>);
    for note in notes.iter().take_while(|n| n.at < ends) {
        let together = (note.at + note.length).min(ends) - note.at.max(begins);
        if together <= 0.02 * (ends - begins) {
            continue;
        }
        // what is struck on the beat says more than what passes by
        heard[note.pitch as usize % 12] += together * if (note.at - begins).abs() < 0.06 { 1.4 } else { 1.0 };
        if together > 0.25 * (ends - begins) && lowest.is_none_or(|l| note.pitch < l) {
            lowest = Some(note.pitch);
        }
    }
    if let Some(lowest) = lowest {
        heard[lowest as usize % 12] *= 1.3;
    }
    let whole: f32 = heard.iter().sum();
    (if whole > 0.0 { heard.map(|h| h / whole) } else { heard }, lowest)
}

fn fit(heard: &[f32; 12], lowest: Option<u8>, chord: &Chord, tones: Notes, scale: Notes) -> f32 {
    let of = |f: &dyn Fn(usize) -> f32| (0..12).filter(|t| tones >> t & 1 == 1).map(f).sum::<f32>();
    let inside = of(&|t| heard[t]);
    let missing = of(&|t| (heard[t] < 0.04) as u8 as f32);
    let bottom = match lowest.map(|l| l % 12) {
        None => 0.0,
        Some(l) if l == chord.root => 0.16,
        Some(l) if tones >> l & 1 == 1 => 0.0,
        Some(_) => -0.1,
    };
    // between two that fit as well, the one that belongs to the key
    inside - (1.0 - inside) - 0.16 * missing - chord.kind().doubt + bottom + if tones & !scale == 0 { 0.08 } else { 0.0 }
}

/// The chords of a piece, as the beat each begins on, and none where the music
/// is silent. `beats` are the moments of the beats and whether a bar begins
/// there; `notes` are in order.
pub fn chords_of(notes: &[Sounding], beats: &[(f32, bool)], end: f32, key: &Key) -> Vec<(usize, Option<Chord>)> {
    if notes.is_empty() || beats.is_empty() {
        return Vec::new();
    }
    let longest = notes.iter().map(|n| n.length).fold(0.0, f32::max);
    let chords: Vec<(Chord, Notes)> = (0..ALL).map(chord_at).map(|c| (c, c.notes())).collect();
    let scale = key.scale();
    let most = |paths: &[f32]| (0..ALL).rev().max_by(|a, b| paths[*a].total_cmp(&paths[*b])).unwrap_or(0);
    // the likeliest way through all of them, where changing has its price: it
    // is lower where a bar begins
    let (mut paths, mut back, mut first) = (vec![0f32; ALL], Vec::with_capacity(beats.len()), 0);
    for (i, (at, on_bar)) in beats.iter().enumerate() {
        let ends = beats.get(i + 1).map_or(end, |b| b.0);
        while notes.get(first).is_some_and(|n| n.at < at - longest) {
            first += 1;
        }
        let (heard, lowest) = heard_between(&notes[first..], *at, ends);
        let best = most(&paths);
        let change = paths[best] - if *on_bar { 0.12 } else { 0.3 };
        let came: Vec<u16> = (0..ALL).map(|c| if paths[c] >= change { c } else { best } as u16).collect();
        // one note alone is no chord, whatever it might be part of
        let silent = heard.iter().filter(|part| **part > 0.05).count() < 2;
        for (path, (chord, tones)) in paths.iter_mut().zip(&chords) {
            *path = path.max(change) + if silent { 0.0 } else { fit(&heard, lowest, chord, *tones, scale) };
        }
        back.push((came, silent, lowest));
    }
    let mut chord = most(&paths);
    let mut way = Vec::with_capacity(back.len());
    for (came, silent, lowest) in back.iter().rev() {
        way.push((!silent).then_some((chord, *lowest)));
        chord = came[chord] as usize;
    }
    let mut out: Vec<(usize, Option<Chord>)> = Vec::new();
    let (mut last, mut quiet) = (None, 0);
    for (beat, found) in way.into_iter().rev().enumerate() {
        // a short breath doesn't end a chord, and a longer one ends it where it
        // began
        quiet = if found.is_none() { quiet + 1 } else { 0 };
        if found.is_none() && (quiet < 3 || last.is_none()) {
            continue;
        }
        let now = found.map(|f| f.0);
        if now != last || out.is_empty() {
            let from = if found.is_some() { beat } else { beat + 1 - quiet };
            out.push((from, found.map(|(index, lowest)| {
                let chord = chord_at(index);
                Chord { bass: lowest.map(|l| l % 12).filter(|l| *l != chord.root && chord.has(*l)), ..chord }
            })));
            last = now;
        }
    }
    out
}

/// What somebody is holding down, short and whole: a chord, or how far two
/// notes are apart
pub fn name_held(pitches: &[u8], names: &Names) -> Option<(String, String)> {
    let mut pitches = pitches.to_vec();
    pitches.sort_unstable();
    pitches.dedup();
    let (&lowest, rest) = pitches.split_first().filter(|(_, rest)| !rest.is_empty())?;
    let classes = pitches.iter().fold(0, |set: Notes, p| set | 1 << (p % 12));
    if let ([other], 2) = (rest, classes.count_ones()) {
        let apart = other - lowest;
        let interval = INTERVALS[apart as usize % 12];
        let interval = if (13..24).contains(&apart) { crate::say!("{interval} and an octave", interval = interval_display(interval)) } else { interval_display(interval).to_string() };
        return Some((format!("{} {}", names[lowest as usize % 12], names[*other as usize % 12]), interval));
    }
    let all: Vec<Chord> = (0..ALL).map(chord_at).collect();
    let mut found: Vec<&Chord> = all.iter().filter(|c| c.notes() == classes).collect();
    if found.is_empty() && classes.count_ones() >= 3 {
        // one note short of a seventh
        found = all.iter().filter(|c| c.kind().steps.len() == 4 && classes & !c.notes() == 0 && classes >> c.root & 1 == 1).collect();
    }
    // C6 and Am7 are the same notes: the lowest one decides
    let doubt = |c: &Chord| (c.root != lowest % 12) as u8 as f32 + c.kind().doubt;
    let chord = found.into_iter().min_by(|a, b| doubt(a).total_cmp(&doubt(b)))?;
    let chord = Chord { bass: Some(lowest % 12).filter(|l| *l != chord.root), ..*chord };
    Some((chord.short(names), chord.display_whole(names)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(text: &str) -> Chord {
        Chord::read(text).unwrap()
    }

    #[test]
    fn a_chord_is_read_as_people_write_it() {
        assert_eq!(chord("F♯m7"), Chord::new(6, 3));
        assert_eq!(chord("Bb/D"), Chord { root: 10, kind: 0, bass: Some(2) });
        assert_eq!((chord("Bm7b5"), chord("Cø")), (Chord::new(11, 7), Chord::new(0, 7)));
        assert_eq!((Chord::read("H"), Chord::read(""), Chord::read("Cwhat"), Chord::read("C/")), (None, None, None, None));
        for root in 0..12 {
            for kind in 0..KINDS.len() as u8 {
                let there = Chord::new(root, kind);
                assert_eq!(Chord::read(&there.short(&MIXED)), Some(there));
                let kept = serde_json::to_string(&there).unwrap();
                assert_eq!(serde_json::from_str::<Chord>(&kept).unwrap(), there);
            }
        }
    }

    #[test]
    fn what_you_hold_has_a_name() {
        let name = |pitches: &[u8]| name_held(pitches, &MIXED).map(|(short, whole)| format!("{short}, {whole}")).unwrap_or_default();
        assert_eq!(name(&[60, 64, 67]), "C, C major");
        assert_eq!(name(&[64, 67, 72]), "C/E, C major over E");
        assert_eq!(name(&[57, 60, 64, 67]), "Am7, A minor seventh");
        assert_eq!(name(&[60, 67]), "C G, Perfect fifth");
        assert_eq!(name(&[60, 76]), "C E, Major third and an octave");
        assert_eq!(name(&[60, 64, 70]), "C7, C seventh", "one note short");
        assert_eq!((name(&[60]), name(&[60, 61, 62])), (String::new(), String::new()));
    }

    #[test]
    fn a_key_knows_its_chords_and_its_names() {
        let keys = |tonic, minor| Key { tonic, minor };
        assert_eq!(keys(0, false).chords().map(|c| c.short(&MIXED)), ["C", "Dm", "Em", "F", "G", "Am", "Bdim"]);
        assert_eq!(keys(9, true).chords().map(|c| c.short(&MIXED)), ["Am", "Bdim", "C", "Dm", "E", "F", "G"]);
        assert_eq!((keys(3, false).signature(), keys(9, true).signature(), keys(4, false).signature(), keys(6, false).signature()), (-3, 0, 4, 6));
        assert_eq!((keys(3, false).name(), keys(6, true).name()), ("E♭ major".into(), "F♯ minor".into()));
        let c = Key::C;
        assert_eq!(["G7", "Dm7", "Bb", "F#dim"].map(|t| c.numeral(&chord(t))), ["V7", "ii7", "♭VII", "♯iv°"]);
    }

    #[test]
    fn notes_follow_their_chord() {
        let go = |pitches: &[u8], from: &str, to: &str| -> Vec<u8> { pitches.iter().map(|p| follow(*p, &chord(from), &chord(to), &Key::C)).collect() };
        // what belongs to the chord stays what it is, and all of it goes the shorter way
        assert_eq!(go(&[48, 60, 64, 67], "C", "G"), [43, 55, 59, 62]);
        assert_eq!(go(&[60, 64, 67], "C", "F"), [65, 69, 72]);
        assert_eq!(go(&[60, 64, 67], "C", "Am"), [57, 60, 64]);
        assert_eq!(go(&[60, 64, 67], "C", "Cm"), [60, 63, 67]);
        assert_eq!(go(&[60, 64, 67, 70], "C7", "Cmaj7"), [60, 64, 67, 71]);
        assert_eq!(go(&[60, 64, 67], "C", "Csus4"), [60, 65, 67]);
        assert_eq!(go(&[62, 65, 71], "Dm", "Dm"), [62, 65, 71]);
        // a passing note stays one, in the key: D over C becomes B over A minor
        assert_eq!(go(&[60, 62, 64], "C", "Am"), [57, 59, 60]);
        // and one outside the key stays between its neighbours
        assert_eq!(go(&[60, 61, 62], "C", "G"), [55, 56, 57]);
        // the seventh of the scale over F is E, over G it is F
        assert_eq!(go(&[64], "F", "G"), [65]);
    }

    #[test]
    fn there_and_back_again_changes_nothing_in_a_chord() {
        for key in [Key::C, Key { tonic: 9, minor: true }] {
            for from in 0..12 * KINDS.len() as u8 {
                for to in 0..12 * KINDS.len() as u8 {
                    let at = |i: u8| Chord::new(i / KINDS.len() as u8, i % KINDS.len() as u8);
                    let (from, to) = (at(from), at(to));
                    for pitch in [21, 45, 60, 61, 72, 108] {
                        let there = follow(pitch, &from, &to, &key);
                        assert!((21..=108).contains(&there));
                        if from.has(pitch) && from.kind == to.kind {
                            assert!(to.has(there), "{pitch} of {from:?} is {there} of {to:?}");
                        }
                        if from == to {
                            assert_eq!(there, pitch, "{from:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_piece_tells_its_chords() {
        // a bar each of C, F over A, G7 and C, broken
        let bars: [&[u8]; 4] = [&[48, 52, 55, 60], &[45, 53, 57, 60], &[43, 53, 59, 62], &[48, 55, 60, 64]];
        let mut notes = Vec::new();
        for (bar, pitches) in bars.iter().enumerate() {
            for (i, pitch) in pitches.iter().chain(*pitches).enumerate() {
                notes.push(Sounding { at: bar as f32 * 2.0 + i as f32 * 0.25, length: 0.25, pitch: *pitch, velocity: 0.6 });
            }
        }
        let beats: Vec<(f32, bool)> = (0..16).map(|b| (b as f32 * 0.5, b % 4 == 0)).collect();
        let key = Key::of(&notes, 0);
        assert_eq!(key, Key::C);
        let found: Vec<(usize, String)> = chords_of(&notes, &beats, 8.0, &key).into_iter().map(|(b, c)| (b, c.unwrap().short(&MIXED))).collect();
        assert_eq!(found, [(0, "C".into()), (4, "F/A".into()), (8, "G7".into()), (12, "C".into())]);
        assert!(chords_of(&[], &beats, 8.0, &key).is_empty());
    }

    #[test]
    fn a_chord_ends_where_the_silence_begins() {
        let notes: Vec<Sounding> = [48, 64, 67].map(|pitch| Sounding { at: 0.0, length: 4.0, pitch, velocity: 0.6 }).to_vec();
        let beats: Vec<(f32, bool)> = (0..12).map(|i| (i as f32, i % 4 == 0)).collect();
        let found = chords_of(&notes, &beats, 12.0, &Key::C);
        assert_eq!(found, [(0, Chord::read("C")), (4, None)]);
    }

    #[test]
    fn chords_of_other_keys_are_written_as_they_are_meant() {
        let key = Key::read("C major").unwrap();
        let written = |key: &Key, text: &str| {
            let chord = Chord::read(text).unwrap();
            chord.short(key.names_for(&chord))
        };
        assert_eq!((written(&key, "G#"), written(&key, "Gbdim"), written(&key, "C#maj7")), ("A♭".into(), "F♯dim".into(), "D♭maj7".into()));
        let key = Key::read("Bm").unwrap();
        assert_eq!((key.name().as_str(), written(&key, "C"), written(&key, "Bb")), ("B minor", "C".into(), "A♯".into()));
        assert_eq!((Key::read("Eb minor").unwrap(), Key::read("H major"), Key::read("C7")), (Key { tonic: 3, minor: true }, None, None));
    }

    #[test]
    fn numerals_outside_the_key() {
        let in_minor = Key { tonic: 9, minor: true };
        let say = |key: &Key, chord: &str| key.numeral(&Chord::read(chord).unwrap());
        assert_eq!(["Bb", "Eb", "F#dim", "Ab", "E7"].map(|c| say(&Key::C, c)), ["♭VII", "♭III", "♯iv°", "♭VI", "III7"]);
        assert_eq!(["E", "G#dim", "G", "C#", "Bb"].map(|c| say(&in_minor, c)), ["V", "♯vii°", "VII", "♯III", "♭II"]);
    }
}
