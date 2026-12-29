//! Words for the keys: note names in English or solfège, scale degrees,
//! octave numbers, finger hints — whatever helps the music land.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LabelKind {
    #[default]
    None,
    /// C D E F G A B, spelled for the key the piece is in
    English,
    /// Do Re Mi always anchored to C — the european way
    FixedDo,
    /// Do Re Mi anchored to the key's tonic — the singing-school way
    MovableDo,
    /// 1 2 3 4 5 6 7 in the key, nothing for notes outside it
    ScaleDegree,
    /// C4 C5 on the octave's first key — a key-label only
    Octaves,
    /// 1 thumb … 5 little finger, where the piece carries the hints
    FingerHints,
}

impl LabelKind {
    pub fn name(self) -> &'static str {
        match self {
            LabelKind::None => "None",
            LabelKind::English => "Note names",
            LabelKind::FixedDo => "Fixed do",
            LabelKind::MovableDo => "Movable do",
            LabelKind::ScaleDegree => "Scale numbers",
            LabelKind::Octaves => "Octaves",
            LabelKind::FingerHints => "Finger hints",
        }
    }

    /// the kinds that make sense written on falling bars
    pub fn note_choices() -> [LabelKind; 6] {
        [
            LabelKind::None,
            LabelKind::English,
            LabelKind::FixedDo,
            LabelKind::MovableDo,
            LabelKind::ScaleDegree,
            LabelKind::FingerHints,
        ]
    }

    /// the kinds that make sense written on the keys themselves
    pub fn key_choices() -> [LabelKind; 3] {
        [LabelKind::None, LabelKind::English, LabelKind::Octaves]
    }
}

/// pitch class spellings, sharps first
const SHARP_NAMES: [&str; 12] = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"];
const FLAT_NAMES: [&str; 12] = ["C", "D♭", "D", "E♭", "E", "F", "G♭", "G", "A♭", "A", "B♭", "B"];
/// fixed-do names in the italian pattern
const FIXED_DO_SHARP: [&str; 12] = ["Do", "Do♯", "Re", "Re♯", "Mi", "Fa", "Fa♯", "Sol", "Sol♯", "La", "La♯", "Si"];
const FIXED_DO_FLAT: [&str; 12] = ["Do", "Re♭", "Re", "Mi♭", "Mi", "Fa", "Sol♭", "Sol", "La♭", "La", "Si♭", "Si"];
/// movable-do syllables by scale degree, chromatic steps spelled simply
const MOVABLE_DO: [&str; 12] = ["Do", "Di", "Re", "Ri", "Mi", "Fa", "Fi", "Sol", "Si", "La", "Li", "Ti"];

/// the pitch class of the tonic for a key signature in fifths —
/// sharp keys count up from C, flat keys down
pub fn tonic_pitch_class(key_sig: i8) -> u8 {
    if key_sig >= 0 {
        (7 * key_sig as i32).rem_euclid(12) as u8
    } else {
        (5 * -(key_sig as i32)).rem_euclid(12) as u8
    }
}

/// what to write for a pitch, in the key the piece is in.
/// returns None when the system has nothing to say — scale numbers for
/// out-of-scale notes, octaves for non-C keys, finger hints when absent
pub fn label_for(kind: LabelKind, pitch: u8, key_sig: i8, finger: Option<u8>) -> Option<String> {
    let pc = (pitch % 12) as usize;
    let sharp_key = key_sig >= 0;
    match kind {
        LabelKind::None => None,
        LabelKind::English => Some(if sharp_key { SHARP_NAMES[pc] } else { FLAT_NAMES[pc] }.to_string()),
        LabelKind::FixedDo => Some(if sharp_key { FIXED_DO_SHARP[pc] } else { FIXED_DO_FLAT[pc] }.to_string()),
        LabelKind::Octaves => {
            if pc == 0 {
                // midi 60 is middle c — C4 in scientific pitch notation
                Some(format!("C{}", pitch as i32 / 12 - 1))
            } else {
                None
            }
        }
        LabelKind::MovableDo => {
            let tonic = tonic_pitch_class(key_sig) as usize;
            let degree = (pc as i32 - tonic as i32).rem_euclid(12) as usize;
            Some(MOVABLE_DO[degree].to_string())
        }
        LabelKind::ScaleDegree => {
            let tonic = tonic_pitch_class(key_sig) as usize;
            let semitone = (pc as i32 - tonic as i32).rem_euclid(12) as usize;
            // major scale degrees: 0 2 4 5 7 9 11 are in the scale
            let in_scale = [0, 2, 4, 5, 7, 9, 11];
            in_scale
                .iter()
                .position(|&s| s == semitone)
                .map(|d| (d + 1).to_string())
        }
        LabelKind::FingerHints => finger.filter(|f| (1..=5).contains(f)).map(|f| f.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_spells_with_the_key() {
        // d major: two sharps, spell with sharps
        assert_eq!(label_for(LabelKind::English, 66, 2, None).unwrap(), "F♯");
        // f major: one flat, spell with flats
        assert_eq!(label_for(LabelKind::English, 70, -1, None).unwrap(), "B♭");
    }

    #[test]
    fn movable_do_follows_the_tonic() {
        // in d major, d is do
        assert_eq!(label_for(LabelKind::MovableDo, 62, 2, None).unwrap(), "Do");
        // and f sharp is mi
        assert_eq!(label_for(LabelKind::MovableDo, 66, 2, None).unwrap(), "Mi");
        // in c major, c is do and b is ti
        assert_eq!(label_for(LabelKind::MovableDo, 60, 0, None).unwrap(), "Do");
        assert_eq!(label_for(LabelKind::MovableDo, 71, 0, None).unwrap(), "Ti");
    }

    #[test]
    fn scale_degrees_skip_outsiders() {
        // in c major: c=1 d=2 e=3, but c sharp has no number
        assert_eq!(label_for(LabelKind::ScaleDegree, 60, 0, None).unwrap(), "1");
        assert_eq!(label_for(LabelKind::ScaleDegree, 64, 0, None).unwrap(), "3");
        assert_eq!(label_for(LabelKind::ScaleDegree, 61, 0, None), None);
        // in d major, d is 1
        assert_eq!(label_for(LabelKind::ScaleDegree, 62, 2, None).unwrap(), "1");
    }

    #[test]
    fn octaves_only_on_c() {
        assert_eq!(label_for(LabelKind::Octaves, 60, 0, None).unwrap(), "C4");
        assert_eq!(label_for(LabelKind::Octaves, 61, 0, None), None);
    }

    #[test]
    fn finger_hints_need_data() {
        assert_eq!(label_for(LabelKind::FingerHints, 60, 0, Some(3)).unwrap(), "3");
        assert_eq!(label_for(LabelKind::FingerHints, 60, 0, None), None);
        assert_eq!(label_for(LabelKind::FingerHints, 60, 0, Some(9)), None);
    }

    #[test]
    fn tonic_of_flat_keys() {
        // b flat major: two flats — tonic is b flat, pitch class 10
        assert_eq!(tonic_pitch_class(-2), 10);
        // e major: four sharps — tonic e, pitch class 4
        assert_eq!(tonic_pitch_class(4), 4);
    }
}
