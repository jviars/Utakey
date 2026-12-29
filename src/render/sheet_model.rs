//! Turns a Score into something that can be engraved: measures, positions,
//! diatonic steps, note values. Pure logic, no drawing — heavily tested.

use crate::midi::{Hand, Score};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dur {
    Whole,
    Half,
    Quarter,
    Eighth,
    Sixteenth,
}

impl Dur {
    /// does this note value carry a flag when stemmed (eighth and shorter)?
    pub fn flagged(self) -> bool {
        matches!(self, Dur::Eighth | Dur::Sixteenth)
    }
    pub fn hollow(self) -> bool {
        matches!(self, Dur::Whole | Dur::Half)
    }
}

#[derive(Clone, Debug)]
pub struct EngNote {
    /// which staff the note lives on — one per source track, highest first
    pub staff: usize,
    pub measure: usize,
    /// position inside the measure, 0..1
    pub pos: f32,
    pub pitch: u8,
    /// diatonic step: octave * 7 + letter (C=0..B=6)
    pub step: i32,
    /// accidental needed beyond the key signature: 1 sharp, -1 flat, 0 none/key
    pub alter: i32,
    pub dur: Dur,
    pub dotted: bool,
    pub hand: Hand,
    /// seconds from song start — for colouring played notes and click-to-seek
    pub t: f32,
    pub end_t: f32,
    pub velocity: f32,
}

pub struct Engraving {
    pub notes: Vec<EngNote>,
    /// start time of each measure in seconds
    pub measure_times: Vec<f32>,
    pub key_sig: i8,
    pub time_sig: (u8, u8),
    /// mean pitch per staff, highest first — the renderer picks clefs from it
    pub staff_mean_pitch: Vec<f32>,
}

/// letter positions: C D E F G A B -> semitones within the octave
const LETTER_SEMITONES: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];

/// Split a pitch into (diatonic step, semitone-alteration from the natural).
/// Sharp keys spell with sharps, flat keys with flats.
pub fn spell(pitch: u8, key_sig: i8) -> (i32, i32) {
    let octave = pitch as i32 / 12 - 1;
    let pc = pitch as i32 % 12;
    if key_sig >= 0 {
        // sharps: choose the letter at or just below the pitch class
        let mut best = 0usize;
        for (i, &s) in LETTER_SEMITONES.iter().enumerate() {
            if s <= pc {
                best = i;
            }
        }
        let letter = best as i32;
        let alter = pc - LETTER_SEMITONES[best];
        (octave * 7 + letter, alter)
    } else {
        // flats: choose the letter at or just above the pitch class
        let mut best = 6usize;
        for (i, &s) in LETTER_SEMITONES.iter().enumerate() {
            if s >= pc {
                best = i;
                break;
            }
        }
        let letter = best as i32;
        let mut alter = pc - LETTER_SEMITONES[best];
        let mut step = octave * 7 + letter;
        // e.g. B flat spelled as the B position lowered
        if alter > 0 {
            alter -= 0; // keep as-is; negative alterations arise naturally
        }
        let _ = &mut step;
        (step, alter)
    }
}

/// accidentals that the key signature itself provides for each letter.
/// returns array indexed by letter (C=0): +1 sharp, -1 flat, 0 natural
pub fn key_alterations(key_sig: i8) -> [i32; 7] {
    let mut out = [0i32; 7];
    // sharps order: F C G D A E B ; flats order: B E A D G C F
    let sharp_order = [3usize, 0, 4, 1, 5, 2, 6]; // F=3? letters C=0 D=1 E=2 F=3 G=4 A=5 B=6
    let flat_order = [6usize, 2, 5, 1, 4, 0, 3];
    if key_sig > 0 {
        for i in 0..(key_sig as usize).min(7) {
            out[sharp_order[i]] = 1;
        }
    } else if key_sig < 0 {
        for i in 0..((-key_sig) as usize).min(7) {
            out[flat_order[i]] = -1;
        }
    }
    out
}

fn duration_of(ticks: u64, division: u16) -> (Dur, bool) {
    // measure in sixteenths: division ticks per quarter, 4 sixteenths per quarter
    let per16 = division as f64 / 4.0;
    let sixteenths = (ticks as f64 / per16).round() as i32;
    match sixteenths {
        16..=i32::MAX => (Dur::Whole, false),
        12..=15 => (Dur::Half, true),
        8..=11 => (Dur::Half, false),
        6..=7 => (Dur::Quarter, true),
        4..=5 => (Dur::Quarter, false),
        3 => (Dur::Eighth, true),
        2 => (Dur::Eighth, false),
        _ => (Dur::Sixteenth, false),
    }
}

pub fn engrave(score: &Score) -> Engraving {
    let measure_ticks = score.measure_ticks().max(1);
    let key_alts = key_alterations(score.key_sig);

    // measure start times until the end of the song
    let total_ticks = score.notes.iter().map(|n| n.tick_off).max().unwrap_or(0) + measure_ticks;
    let count = (total_ticks / measure_ticks + 2) as usize;
    let measure_times: Vec<f32> = (0..count)
        .map(|m| score.tick_seconds(m as u64 * measure_ticks))
        .collect();

    // Staves. A multi-track file gives each track its own staff, ordered by
    // mean pitch — a string canon becomes a little score. A single-track
    // piano piece holds both hands in one stream, so there the hands divide
    // into a grand staff instead.
    use std::collections::HashMap;
    let track_count = score.notes.iter().map(|n| n.track).collect::<std::collections::HashSet<_>>().len();
    let part_of = |n: &crate::midi::Note| -> usize {
        if track_count > 1 {
            n.track
        } else {
            match n.hand {
                crate::midi::Hand::R => 1,
                crate::midi::Hand::L => 0,
            }
        }
    };
    let mut acc: HashMap<usize, (f64, usize)> = HashMap::new();
    for n in &score.notes {
        let e = acc.entry(part_of(n)).or_insert((0.0, 0));
        e.0 += n.p as f64;
        e.1 += 1;
    }
    let mut tracks: Vec<usize> = acc.keys().copied().collect();
    tracks.sort_by_key(|t| {
        let (sum, count) = acc[t];
        -(sum / count.max(1) as f64 * 100.0) as i64
    });
    let mut staff_of: HashMap<usize, usize> = HashMap::new();
    let mut staff_mean_pitch: Vec<f32> = Vec::new();
    for (i, t) in tracks.iter().enumerate() {
        staff_of.insert(*t, i);
        let (sum, count) = acc[t];
        staff_mean_pitch.push((sum / count.max(1) as f64) as f32);
    }

    let mut notes = Vec::with_capacity(score.notes.len());
    for n in &score.notes {
        let measure = (n.tick_on / measure_ticks) as usize;
        let in_measure = n.tick_on - measure as u64 * measure_ticks;
        let pos = in_measure as f32 / measure_ticks as f32;
        let (step, raw_alter) = spell(n.p, score.key_sig);
        let letter = (step % 7 + 7) % 7;
        // accidental shown only when the note departs from what the key gives
        let alter = if raw_alter == key_alts[letter as usize] { 0 } else { raw_alter };
        let dur_ticks = n.tick_off.saturating_sub(n.tick_on).max(1);
        let (dur, dotted) = duration_of(dur_ticks, score.division);
        let staff = staff_of.get(&part_of(n)).copied().unwrap_or(0);
        notes.push(EngNote {
            staff,
            measure,
            pos,
            pitch: n.p,
            step,
            alter,
            dur,
            dotted,
            hand: n.hand,
            t: n.t,
            end_t: n.t + n.d,
            velocity: n.v,
        });
    }

    Engraving { notes, measure_times, key_sig: score.key_sig, time_sig: score.time_sig, staff_mean_pitch }
}

impl Engraving {
    /// measure index playing at time t (seconds)
    pub fn measure_at(&self, t: f32) -> usize {
        let mut m = 0;
        for (i, &mt) in self.measure_times.iter().enumerate() {
            if mt <= t {
                m = i;
            } else {
                break;
            }
        }
        m
    }

    /// seconds where a measure starts; interpolates position inside the measure
    pub fn time_in_measure(&self, measure: usize, frac: f32) -> f32 {
        let start = *self.measure_times.get(measure).unwrap_or(&0.0);
        let end = *self.measure_times.get(measure + 1).unwrap_or(&(start + 4.0));
        start + (end - start) * frac.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spells_c_major_naturals() {
        assert_eq!(spell(60, 0), (4 * 7 + 0, 0), "C4"); // C4 -> step 28
        assert_eq!(spell(64, 0), (4 * 7 + 2, 0), "E4");
        assert_eq!(spell(59, 0), (3 * 7 + 6, 0), "B3");
    }

    #[test]
    fn spells_sharps_in_sharp_keys() {
        // F#5 in D major
        let (step, alter) = spell(78, 2);
        assert_eq!(step % 7, 3, "spelled as some kind of F");
        assert_eq!(alter, 1, "one sharp above natural");
    }

    #[test]
    fn key_signature_d_major() {
        let alts = key_alterations(2);
        assert_eq!(alts[3], 1, "F sharp");
        assert_eq!(alts[0], 1, "C sharp");
        assert_eq!(alts[4], 0, "G natural");
    }

    #[test]
    fn key_signature_b_flat_major() {
        let alts = key_alterations(-2);
        assert_eq!(alts[6], -1, "B flat");
        assert_eq!(alts[2], -1, "E flat");
        assert_eq!(alts[0], 0);
    }

    #[test]
    fn single_track_piano_gets_a_grand_staff() {
        // take the canon and rewrite it as one track split by pitch —
        // the shape a piano midi arrives in
        let data = include_bytes!("../../assets/canon-mids/canon_per_3_violini_e_basso.mid");
        let mut score = crate::midi::read_midi(data, &crate::midi::MidiOptions::default()).unwrap();
        for n in &mut score.notes {
            n.track = 0;
            n.hand = if n.p >= 56 { crate::midi::Hand::R } else { crate::midi::Hand::L };
        }
        let eng = engrave(&score);
        assert_eq!(eng.staff_mean_pitch.len(), 2, "treble and bass staves, got {:?}", eng.staff_mean_pitch);
        assert!(eng.staff_mean_pitch[0] > eng.staff_mean_pitch[1], "treble above bass");
        // notes sit on the staff their hand points to
        for n in &eng.notes {
            if n.hand == crate::midi::Hand::L {
                assert_eq!(n.staff, 1, "left hand below");
            }
        }
    }

    #[test]
    fn canon_engraves() {
        let data = include_bytes!("../../assets/canon-mids/canon_per_3_violini_e_basso.mid");
        let score = crate::midi::read_midi(data, &crate::midi::MidiOptions::default()).unwrap();
        let eng = engrave(&score);
        // every note lands in a measure in range
        let measures = eng.measure_times.len();
        assert!(measures > 40, "{measures} measures");
        for n in &eng.notes {
            assert!(n.measure < measures);
            assert!(n.pos >= 0.0 && n.pos < 1.0);
        }
        // the first note of the piece is a D in the bass — long note
        let first = &eng.notes.iter().min_by(|a, b| a.t.partial_cmp(&b.t).unwrap()).unwrap();
        assert_eq!(first.measure, 0);
        assert_eq!(first.pos, 0.0);
    }
}
