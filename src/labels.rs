//! Words for the keys: note names in English or solfège, scale degrees,
//! octave numbers, finger hints — whatever helps the music land.

use serde::{Deserialize, Serialize};
use crate::i18n::{say, Language};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, Debug)]
pub enum LabelKind {
    #[default]
    None,
    /// C D E F G A B, spelled for the key the piece is in
    English,
    /// Do Re Mi always anchored to C — the european way
    FixedDo,
    /// Do Re Mi anchored to the key's tonic — the singing-school way
    MovableDo,
    /// ハ ニ ホ ヘ ト イ ロ, as note names are often learned in Japan
    Japanese,
    /// 1 2 3 4 5 6 7 in the key, nothing for notes outside it
    ScaleDegree,
    /// C4 C5 on the octave's first key — a key-label only
    Octaves,
    /// 1 thumb … 5 little finger, as the piece has it or as it is suggested
    FingerHints,
}

impl LabelKind {
    pub fn name(self) -> &'static str {
        match self {
            LabelKind::None => say("None"),
            LabelKind::English => say("Note names"),
            LabelKind::FixedDo => say("Fixed do"),
            LabelKind::MovableDo => say("Movable do"),
            LabelKind::Japanese => "ハニホ",
            LabelKind::ScaleDegree => say("Scale numbers"),
            LabelKind::Octaves => say("Octaves"),
            LabelKind::FingerHints => say("Fingering"),
        }
    }

    /// the stable English name extensions and assistants use, whatever the
    /// interface language is. This is the name the menu had before translation.
    pub fn machine_name(self) -> &'static str {
        match self {
            LabelKind::None => "None",
            LabelKind::English => "Note names",
            LabelKind::FixedDo => "Fixed do",
            LabelKind::MovableDo => "Movable do",
            LabelKind::Japanese => "Japanese",
            LabelKind::ScaleDegree => "Scale numbers",
            LabelKind::Octaves => "Octaves",
            LabelKind::FingerHints => "Fingering",
        }
    }

    /// the kinds that make sense written on falling bars
    pub fn note_choices() -> Vec<LabelKind> {
        Self::note_choices_for(crate::i18n::current())
    }

    fn note_choices_for(language: Language) -> Vec<LabelKind> {
        let mut kinds = vec![LabelKind::None, LabelKind::English, LabelKind::FixedDo, LabelKind::MovableDo];
        if language == Language::Japanese {
            kinds.push(LabelKind::Japanese);
        }
        kinds.extend([LabelKind::ScaleDegree, LabelKind::FingerHints]);
        kinds
    }

    /// the kinds that make sense written on the keys themselves
    pub fn key_choices() -> Vec<LabelKind> {
        Self::key_choices_for(crate::i18n::current())
    }

    fn key_choices_for(language: Language) -> Vec<LabelKind> {
        let mut kinds = vec![LabelKind::None, LabelKind::English];
        if language == Language::Japanese {
            kinds.extend([LabelKind::FixedDo, LabelKind::Japanese]);
        }
        kinds.push(LabelKind::Octaves);
        kinds
    }
}

const LETTERS: [&str; 7] = ["C", "D", "E", "F", "G", "A", "B"];
/// fixed-do names in the italian pattern
const FIXED_DO: [&str; 7] = ["Do", "Re", "Mi", "Fa", "Sol", "La", "Si"];
const FIXED_DO_JA: [&str; 7] = ["ド", "レ", "ミ", "ファ", "ソ", "ラ", "シ"];
const JAPANESE_NOTES: [&str; 7] = ["ハ", "ニ", "ホ", "ヘ", "ト", "イ", "ロ"];

/// a pitch by name, spelled the way the sheet music spells it
fn named(pitch: u8, key_sig: i8, letters: &[&str; 7]) -> String {
    let (step, alter) = crate::render::sheet_model::spell(pitch, key_sig);
    let sign = match alter {
        0 => "",
        a if a > 1 => "♯♯",
        1 => "♯",
        -1 => "♭",
        _ => "♭♭",
    };
    format!("{}{sign}", letters[step.rem_euclid(7) as usize])
}

/// a step and its accidentals as a Japanese note name: ハニホ with 嬰 and
/// 変 before it, as they are written
fn japanese_note(step: i32, alter: i32) -> String {
    let note = JAPANESE_NOTES[step.rem_euclid(7) as usize];
    let sign = match alter {
        0 => "",
        a if a > 1 => "重嬰",
        1 => "嬰",
        -1 => "変",
        _ => "重変",
    };
    format!("{sign}{note}")
}

/// the Japanese note name of a pitch, spelled the way the sheet music spells it
fn japanese_named(pitch: u8, key_sig: i8) -> String {
    let (step, alter) = crate::render::sheet_model::spell(pitch, key_sig);
    japanese_note(step, alter)
}

/// the Japanese name of a note already spelled in letters, such as F♯ or B♭.
/// Key names use these traditionally: D major is ニ長調, not D長調.
pub(crate) fn japanese_written_name(name: &str) -> String {
    let Some(first) = name.chars().next() else { return name.to_string() };
    let Some(step) = "CDEFGAB".find(first) else { return name.to_string() };
    let alter = name.chars().skip(1).fold(0, |alter, c| alter + match c {
        '♯' | '#' => 1,
        '♭' | 'b' => -1,
        _ => 0,
    });
    japanese_note(step as i32, alter)
}

/// movable-do syllables by scale degree, chromatic steps spelled simply
const MOVABLE_DO: [&str; 12] = ["Do", "Di", "Re", "Ri", "Mi", "Fa", "Fi", "Sol", "Si", "La", "Li", "Ti"];
const MOVABLE_DO_JA: [&str; 12] = ["ド", "ディ", "レ", "リ", "ミ", "ファ", "フィ", "ソ", "シ", "ラ", "リ", "ティ"];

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
    label_for_language(kind, pitch, key_sig, finger, crate::i18n::current())
}

fn label_for_language(kind: LabelKind, pitch: u8, key_sig: i8, finger: Option<u8>, language: Language) -> Option<String> {
    let pc = (pitch % 12) as usize;
    match kind {
        LabelKind::None => None,
        LabelKind::English => Some(named(pitch, key_sig, &LETTERS)),
        LabelKind::FixedDo => Some(named(pitch, key_sig, if language == Language::Japanese { &FIXED_DO_JA } else { &FIXED_DO })),
        LabelKind::Japanese => Some(japanese_named(pitch, key_sig)),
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
            Some(if language == Language::Japanese { MOVABLE_DO_JA[degree] } else { MOVABLE_DO[degree] }.to_string())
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
    fn japanese_note_names_and_solfège_are_kana() {
        let japanese = |kind, pitch, key| label_for_language(kind, pitch, key, None, Language::Japanese);
        assert_eq!(japanese(LabelKind::Japanese, 60, 0).unwrap(), "ハ");
        assert_eq!(japanese(LabelKind::Japanese, 62, 0).unwrap(), "ニ");
        assert_eq!(japanese(LabelKind::Japanese, 66, 2).unwrap(), "嬰ヘ");
        assert_eq!(japanese(LabelKind::Japanese, 70, -1).unwrap(), "変ロ");
        assert_eq!(japanese(LabelKind::FixedDo, 60, 0).unwrap(), "ド");
        assert_eq!(japanese(LabelKind::FixedDo, 71, 0).unwrap(), "シ");
        assert_eq!(japanese(LabelKind::MovableDo, 62, 2).unwrap(), "ド");
        assert_eq!(japanese(LabelKind::MovableDo, 71, 0).unwrap(), "ティ");
    }

    #[test]
    fn tonic_of_flat_keys() {
        // b flat major: two flats — tonic is b flat, pitch class 10
        assert_eq!(tonic_pitch_class(-2), 10);
        // e major: four sharps — tonic e, pitch class 4
        assert_eq!(tonic_pitch_class(4), 4);
    }

    #[test]
    fn japanese_key_notes_follow_the_spelling() {
        assert_eq!(japanese_written_name("D"), "ニ");
        assert_eq!(japanese_written_name("F♯"), "嬰ヘ");
        assert_eq!(japanese_written_name("B♭"), "変ロ");
    }

    #[test]
    fn japanese_key_labels_offer_fixed_do_and_japanese_names() {
        let keys = LabelKind::key_choices_for(Language::Japanese);
        assert!(keys.contains(&LabelKind::FixedDo));
        assert!(keys.contains(&LabelKind::Japanese));
        assert!(!LabelKind::key_choices_for(Language::English).contains(&LabelKind::FixedDo));
    }
}
