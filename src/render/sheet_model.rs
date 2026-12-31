//! Turns a Score into something that can be engraved: measures, positions,
//! diatonic steps, note values, accidentals and beams. Pure logic, no drawing.

use std::collections::{BTreeMap, HashMap};

use crate::midi::{Hand, Note, Score};

/// written note values, shortest first
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Dur {
    Sixteenth,
    Eighth,
    Quarter,
    Half,
    Whole,
}

impl Dur {
    /// does this note value carry a flag when stemmed (eighth and shorter)?
    pub fn flagged(self) -> bool {
        self <= Dur::Eighth
    }
}

#[derive(Clone, Debug)]
pub struct EngNote {
    /// which staff the note lives on, highest first
    pub staff: usize,
    pub measure: usize,
    /// position inside the measure, 0..1
    pub pos: f32,
    pub pitch: u8,
    /// diatonic step: octave * 7 + letter (C=0..B=6)
    pub step: i32,
    /// semitones above the plain letter: 1 for a sharp, -1 for a flat
    pub alter: i32,
    /// whether a sign has to be written: the key signature and what came
    /// earlier in the bar don't already say it
    pub marked: bool,
    pub dur: Dur,
    pub dotted: bool,
    pub hand: Hand,
    /// seconds from song start — for colouring played notes and click-to-seek
    pub t: f32,
    pub end_t: f32,
}

pub struct Engraving {
    /// in the order they begin
    pub notes: Vec<EngNote>,
    /// start time of each measure in seconds, with a few to spare past the end
    pub measure_times: Vec<f32>,
    /// how many bars the piece has
    pub bars: usize,
    pub key_sig: i8,
    pub time_sig: (u8, u8),
    /// the time signature of each bar, and how much of it one group of beamed
    /// notes covers
    pub metres: Vec<((u8, u8), f32)>,
    /// mean pitch per staff, highest first
    pub staff_mean_pitch: Vec<f32>,
    /// which staves are written in the bass clef
    pub bass: Vec<bool>,
}

/// letter positions: C D E F G A B -> semitones within the octave
const LETTER_SEMITONES: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
/// letters in the order sharps are added to a key signature, F C G D A E B
const SHARP_ORDER: [usize; 7] = [3, 0, 4, 1, 5, 2, 6];

/// Split a pitch into (diatonic step, alteration from the plain letter).
///
/// Notes are lined up a fifth apart — B♭ F C G D A E B F♯ — and the key picks
/// which twelve in a row are in use: its own seven, five of its neighbours. So
/// A minor gets G♯ and C minor gets B♮, as a player would expect to read them.
pub fn spell(pitch: u8, key_sig: i8) -> (i32, i32) {
    let key = key_sig as i32;
    let fifths = (key - 3..=key + 8).find(|f| (f * 7).rem_euclid(12) == pitch as i32 % 12).unwrap_or(0);
    let letter = SHARP_ORDER[(fifths + 1).rem_euclid(7) as usize];
    let alter = (fifths + 1).div_euclid(7);
    let octave = (pitch as i32 - 12 - LETTER_SEMITONES[letter] - alter).div_euclid(12);
    (octave * 7 + letter as i32, alter)
}

/// the same where the spelling is known, if there is such a letter
fn spelled(pitch: u8, alter: i32) -> Option<(i32, i32)> {
    let plain = pitch as i32 - 12 - alter;
    let letter = LETTER_SEMITONES.iter().position(|s| *s == plain.rem_euclid(12))?;
    Some((plain.div_euclid(12) * 7 + letter as i32, alter))
}

/// what the key signature does to each letter, C first: 1 sharp, -1 flat
pub fn key_alterations(key_sig: i8) -> [i32; 7] {
    let mut out = [0i32; 7];
    let count = (key_sig.unsigned_abs() as usize).min(7);
    if key_sig > 0 {
        SHARP_ORDER.iter().take(count).for_each(|&l| out[l] = 1);
    } else {
        SHARP_ORDER.iter().rev().take(count).for_each(|&l| out[l] = -1);
    }
    out
}

/// The written value of a length, and whether it is dotted. Triplets are
/// written as the plain value they are played three to the space of two of.
fn duration_of(ticks: u64, division: u16) -> (Dur, bool) {
    let sixteenths = ticks as f64 * 4.0 / division as f64;
    let near = |v: f64| (sixteenths - v).abs() < v * 0.06;
    if near(4.0 / 3.0) {
        return (Dur::Eighth, false);
    }
    if near(8.0 / 3.0) {
        return (Dur::Quarter, false);
    }
    if near(16.0 / 3.0) {
        return (Dur::Half, false);
    }
    match sixteenths.round() as i64 {
        16.. => (Dur::Whole, false),
        12..=15 => (Dur::Half, true),
        8..=11 => (Dur::Half, false),
        6..=7 => (Dur::Quarter, true),
        4..=5 => (Dur::Quarter, false),
        3 => (Dur::Eighth, true),
        2 => (Dur::Eighth, false),
        _ => (Dur::Sixteenth, false),
    }
}

/// How much of a bar one group of beamed notes covers: a beat, where 6/8, 9/8
/// and 12/8 count in threes and 3/8 is a single beat.
pub fn beam_span(time_sig: (u8, u8)) -> f32 {
    let (beats, unit) = (time_sig.0.max(1) as f32, time_sig.1);
    match unit {
        3.. if time_sig.0 % 3 == 0 => 3.0 / beats,
        3.. => (2.0 / beats).min(1.0),
        // in 2/2 the beat is a half note, but quarters are what the eye wants
        _ => 1.0 / (beats * f32::from(4u8 >> unit)),
    }
}

/// which staff each note belongs to, and the mean pitch of each staff.
///
/// A multi-track file gives each track its own staff, ordered by pitch — a
/// string canon becomes a little score. A single-track piano piece holds both
/// hands in one stream, so there the hands divide into a grand staff instead.
fn staves(score: &Score) -> (HashMap<usize, usize>, Vec<f32>, bool) {
    let mut tracks: Vec<usize> = score.notes.iter().map(|n| n.track).collect();
    tracks.sort_unstable();
    tracks.dedup();
    let by_track = tracks.len() > 1;
    let mut sums: BTreeMap<usize, (f32, f32)> = BTreeMap::new();
    for n in &score.notes {
        let sum = sums.entry(part_of(n, by_track)).or_default();
        sum.0 += n.p as f32;
        sum.1 += 1.0;
    }
    let mut parts: Vec<(usize, f32)> = sums.into_iter().map(|(part, (sum, count))| (part, sum / count)).collect();
    parts.sort_by(|a, b| b.1.total_cmp(&a.1));
    let staff_of = parts.iter().enumerate().map(|(staff, (part, _))| (*part, staff)).collect();
    (staff_of, parts.iter().map(|p| p.1).collect(), by_track)
}

fn part_of(n: &Note, by_track: bool) -> usize {
    if by_track { n.track } else { (n.hand == Hand::R) as usize }
}

pub fn engrave(score: &Score) -> Engraving {
    let laid = score.all_bars();
    let bars = laid.len() - 2;
    let measure_times = laid.iter().map(|b| score.tick_seconds(b.tick)).collect();
    let metres = laid.iter().map(|b| (b.time_sig, beam_span(b.time_sig) * score.full_bar(b.time_sig) as f32 / b.length as f32)).collect();
    let (staff_of, staff_mean_pitch, by_track) = staves(score);
    // the clef the file asks for, or the one most of the notes fit into
    let mut bass: Vec<bool> = staff_mean_pitch.iter().map(|mean| *mean < 57.0).collect();
    for (track, low) in score.bass.iter().filter(|_| by_track) {
        if let Some(staff) = staff_of.get(track) {
            bass[*staff] = *low;
        }
    }

    let mut order: Vec<(usize, &Note)> = score.notes.iter().map(|n| (staff_of[&part_of(n, by_track)], n)).collect();
    order.sort_by_key(|(staff, n)| (n.tick_on, *staff, n.p));

    // each staff is written as one voice, so a note lasts at most until the
    // next one begins; and a note let go a little early is still a full one
    let mut next_on: HashMap<usize, (u64, Option<u64>)> = HashMap::new();
    let mut lengths = vec![0; order.len()];
    for (i, (staff, n)) in order.iter().enumerate().rev() {
        let (latest, after) = next_on.get(staff).copied().unwrap_or((u64::MAX, None));
        let next = if latest == n.tick_on { after } else { Some(latest).filter(|t| *t != u64::MAX) };
        next_on.insert(*staff, (n.tick_on, next));
        let held = n.tick_off.saturating_sub(n.tick_on).max(1);
        lengths[i] = match next.map(|t| t - n.tick_on) {
            Some(gap) if held * 10 >= gap * 7 => gap,
            _ => held,
        };
    }

    let in_key = key_alterations(score.key_sig);
    // what a line or space currently means, bar by bar
    let mut signs: HashMap<(usize, i32), i32> = HashMap::new();
    let mut signs_bar = 0;
    let mut notes = Vec::with_capacity(order.len());
    for ((staff, n), length) in order.into_iter().zip(lengths) {
        let measure = laid.partition_point(|b| b.tick <= n.tick_on).max(1) - 1;
        if measure != signs_bar {
            signs.clear();
            signs_bar = measure;
        }
        let (step, alter) = n.alter.and_then(|alter| spelled(n.p, alter as i32)).unwrap_or_else(|| spell(n.p, score.key_sig));
        let standing = signs.insert((staff, step), alter).unwrap_or(in_key[step.rem_euclid(7) as usize]);
        let (dur, dotted) = duration_of(length, score.division);
        notes.push(EngNote {
            staff,
            measure,
            pos: (n.tick_on - laid[measure].tick) as f32 / laid[measure].length as f32,
            pitch: n.p,
            step,
            alter,
            marked: alter != standing,
            dur,
            dotted,
            hand: n.hand,
            t: n.t,
            end_t: n.t + n.d,
        });
    }

    Engraving { notes, measure_times, bars, key_sig: score.key_sig, time_sig: score.time_sig, metres, staff_mean_pitch, bass }
}

impl Engraving {
    /// the bar playing at time t (seconds), counted from 0
    pub fn measure_at(&self, t: f32) -> usize {
        self.measure_times.partition_point(|start| *start <= t).saturating_sub(1).min(self.bars - 1)
    }

    /// how far through its bar a moment is, 0..1
    pub fn place_in_measure(&self, measure: usize, t: f32) -> f32 {
        let (start, end) = (self.measure_times[measure], self.measure_times[measure + 1]);
        ((t - start) / (end - start).max(0.001)).clamp(0.0, 1.0)
    }

    /// when each bar begins, in seconds, and at the end when the last one is over
    pub fn bar_times(&self) -> &[f32] {
        &self.measure_times
    }

    /// does another time signature begin with this bar?
    pub fn new_metre(&self, bar: usize) -> bool {
        bar > 0 && self.metres[bar].0 != self.metres[bar - 1].0
    }

    /// the moment `frac` of the way through a bar
    pub fn time_in_measure(&self, measure: usize, frac: f32) -> f32 {
        let measure = measure.min(self.bars - 1);
        let (start, end) = (self.measure_times[measure], self.measure_times[measure + 1]);
        start + (end - start) * frac.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spells_c_major_naturals() {
        assert_eq!(spell(60, 0), (4 * 7, 0), "C4"); // C4 -> step 28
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

    /// a one-track piece from (tick on, tick off, pitch), 480 ticks to a quarter
    fn piece(notes: &[(u64, u64, u8)], key_sig: i8, time_sig: (u8, u8)) -> Score {
        let seconds = |tick: u64| tick as f32 / 960.0;
        let mut score = crate::midi::read_midi(include_bytes!("../../assets/canon-mids/canon_per_3_violini_e_basso.mid"), &Default::default()).unwrap();
        let like = score.notes[0].clone();
        score.notes = notes
            .iter()
            .map(|&(on, off, p)| Note { t: seconds(on), d: seconds(off - on), p, tick_on: on, tick_off: off, track: 0, hand: Hand::R, ..like.clone() })
            .collect();
        score.division = 480;
        score.key_sig = key_sig;
        score.time_sig = time_sig;
        score
    }

    /// the signs written, note by note
    fn marks(notes: &[(u64, u64, u8)], key_sig: i8) -> Vec<Option<i32>> {
        engrave(&piece(notes, key_sig, (4, 2))).notes.iter().map(|n| n.marked.then_some(n.alter)).collect()
    }

    #[test]
    fn a_natural_cancels_the_key() {
        // F natural in D major, then F sharp again, then in the next bar
        let notes = [(0, 480, 77), (480, 960, 78), (960, 1440, 78), (1920, 2400, 78)];
        assert_eq!(marks(&notes, 2), [Some(0), Some(1), None, None]);
    }

    #[test]
    fn a_sign_lasts_to_the_end_of_the_bar() {
        // three G sharps in C: one sign in the first bar, a fresh one in the next
        let notes = [(0, 480, 68), (480, 960, 68), (1920, 2400, 68)];
        assert_eq!(marks(&notes, 0), [Some(1), None, Some(1)]);
    }

    #[test]
    fn minor_keys_get_their_leading_note() {
        let letter = |(step, alter): (i32, i32)| (step.rem_euclid(7), alter);
        assert_eq!(letter(spell(68, 0)), (4, 1), "G sharp in A minor");
        assert_eq!(letter(spell(71, -3)), (6, 0), "B natural in C minor");
        assert_eq!(letter(spell(66, -1)), (3, 1), "F sharp in D minor");
        assert_eq!(letter(spell(70, 0)), (6, -1), "B flat, not A sharp, in C");
        assert_eq!(spell(71, -7), (5 * 7, -1), "C flat belongs to the octave above B");
        assert_eq!(spell(60, 7), (3 * 7 + 6, 1), "B sharp to the one below C");
    }

    #[test]
    fn a_piece_that_ends_on_a_bar_line_has_no_extra_bar() {
        assert_eq!(engrave(&piece(&[(0, 1920, 60)], 0, (4, 2))).bars, 1);
        assert_eq!(engrave(&piece(&[(0, 1921, 60)], 0, (4, 2))).bars, 2);
    }

    #[test]
    fn beams_follow_the_metre() {
        assert_eq!(beam_span((4, 2)), 1.0 / 4.0);
        assert_eq!(beam_span((3, 2)), 1.0 / 3.0);
        assert_eq!(beam_span((2, 1)), 1.0 / 4.0, "cut time");
        assert_eq!(beam_span((6, 3)), 1.0 / 2.0);
        assert_eq!(beam_span((12, 3)), 1.0 / 4.0);
        assert_eq!(beam_span((3, 3)), 1.0);
        assert_eq!(beam_span((5, 3)), 2.0 / 5.0);
    }

    #[test]
    fn written_lengths_fill_the_gap_to_the_next_note() {
        // a quarter let go early, one held into the next, and a triplet
        let eng = engrave(&piece(&[(0, 400, 60), (480, 1400, 62), (960, 1120, 64), (1120, 1280, 65), (1280, 1440, 67)], 0, (4, 2)));
        let written: Vec<Dur> = eng.notes.iter().map(|n| n.dur).collect();
        assert_eq!(written, [Dur::Quarter, Dur::Quarter, Dur::Eighth, Dur::Eighth, Dur::Eighth]);
    }
}
