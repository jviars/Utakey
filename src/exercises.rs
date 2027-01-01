//! Scales, arpeggios and five-finger patterns in any key, written out as
//! notation, so that they are pieces like any others: with sheet music, grades,
//! loops and progress of their own.
//!
//! The fingering is the usual one. Where the fourth finger goes in each scale,
//! and all of the arpeggios, were checked against the charts of a university's
//! piano class. A scale is known by the finger on its lowest note, those on its
//! seven steps wherever it goes on, and the one it turns on at the top.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::i18n::{say, Language};
use crate::practice::HandChoice;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Major,
    Natural,
    Harmonic,
    Melodic,
    Chromatic,
    MajorArpeggio,
    MinorArpeggio,
    MajorFive,
    MinorFive,
}

/// what they are grouped by
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    Scale,
    Arpeggio,
    Five,
}

impl Family {
    pub const ALL: [Family; 3] = [Family::Scale, Family::Arpeggio, Family::Five];

    pub fn name(self) -> &'static str {
        match self {
            Family::Scale => say("Scale"),
            Family::Arpeggio => say("Arpeggio"),
            Family::Five => say("Five fingers"),
        }
    }

    pub fn kinds(self) -> &'static [Kind] {
        match self {
            Family::Scale => &[Kind::Major, Kind::Natural, Kind::Harmonic, Kind::Melodic, Kind::Chromatic],
            Family::Arpeggio => &[Kind::MajorArpeggio, Kind::MinorArpeggio],
            Family::Five => &[Kind::MajorFive, Kind::MinorFive],
        }
    }
}

impl Kind {
    pub fn family(self) -> Family {
        *Family::ALL.iter().find(|family| family.kinds().contains(&self)).unwrap_or(&Family::Scale)
    }

    /// among its own family
    pub fn name(self) -> &'static str {
        match self {
            Kind::Major | Kind::MajorArpeggio | Kind::MajorFive => say("Major"),
            Kind::MinorArpeggio | Kind::MinorFive => say("Minor"),
            Kind::Natural => say("Natural minor"),
            Kind::Harmonic => say("Harmonic minor"),
            Kind::Melodic => say("Melodic minor"),
            Kind::Chromatic => say("Chromatic"),
        }
    }

    fn is_minor(self) -> bool {
        matches!(self, Kind::Natural | Kind::Harmonic | Kind::Melodic | Kind::MinorArpeggio | Kind::MinorFive)
    }

    /// the one like it in another family
    pub fn within(self, family: Family) -> Kind {
        if self.family() == family { self } else { family.kinds()[self.is_minor() as usize] }
    }

    /// half steps above the lowest note, up and then down again
    fn steps(self) -> (&'static [i32], &'static [i32]) {
        const MAJOR: &[i32] = &[0, 2, 4, 5, 7, 9, 11];
        const NATURAL: &[i32] = &[0, 2, 3, 5, 7, 8, 10];
        const HARMONIC: &[i32] = &[0, 2, 3, 5, 7, 8, 11];
        const MELODIC: &[i32] = &[0, 2, 3, 5, 7, 9, 11];
        const ALL: &[i32] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
        match self {
            Kind::Major => (MAJOR, MAJOR),
            Kind::Natural => (NATURAL, NATURAL),
            Kind::Harmonic => (HARMONIC, HARMONIC),
            Kind::Melodic => (MELODIC, NATURAL),
            Kind::Chromatic => (ALL, ALL),
            Kind::MajorArpeggio => (&[0, 4, 7], &[0, 4, 7]),
            Kind::MinorArpeggio => (&[0, 3, 7], &[0, 3, 7]),
            Kind::MajorFive => (&[0, 2, 4, 5], &[0, 2, 4, 5]),
            Kind::MinorFive => (&[0, 2, 3, 5], &[0, 2, 3, 5]),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Exercise {
    pub kind: Kind,
    /// half steps above C, 0 to 11
    pub root: usize,
    pub octaves: u8,
    pub hands: HandChoice,
}

impl Default for Exercise {
    fn default() -> Self {
        Exercise { kind: Kind::Major, root: 0, octaves: 2, hands: HandChoice::Both }
    }
}

/// a name for each of the twelve, and the sharps or flats of its key
const MAJOR_KEYS: [(&str, i8); 12] = [("C", 0), ("D♭", -5), ("D", 2), ("E♭", -3), ("E", 4), ("F", -1), ("F♯", 6), ("G", 1), ("A♭", -4), ("A", 3), ("B♭", -2), ("B", 5)];
const MINOR_KEYS: [(&str, i8); 12] = [("C", -3), ("C♯", 4), ("D", -1), ("E♭", -6), ("E", 1), ("F", -4), ("F♯", 3), ("G", -2), ("G♯", 5), ("A", 0), ("B♭", -5), ("B", 2)];

const LETTERS: [(char, i32); 7] = [('C', 0), ('D', 2), ('E', 4), ('F', 5), ('G', 7), ('A', 9), ('B', 11)];

/// the finger on the lowest note, those on the steps of every octave, and the
/// one at the top
type Fingers = (u8, &'static str, u8);

const WHITE: [Fingers; 2] = [(5, "1432132", 1), (1, "1231234", 5)];

/// for the left hand and the right, going up; and going down where that differs
fn scale_fingers(kind: Kind, root: usize) -> ([Fingers; 2], [Fingers; 2]) {
    let both = |hands: [Fingers; 2]| (hands, hands);
    // the left hand's, for keys that begin on a black one
    const LEFT: Fingers = (3, "3214321", 3);
    let (left, right) = (WHITE[0], WHITE[1]);
    if !kind.is_minor() {
        return both(match root {
            1 => [LEFT, (2, "2312341", 2)],
            3 => [LEFT, (3, "3123412", 3)],
            5 => [left, (1, "1234123", 4)],
            6 => [(4, "4321321", 4), (2, "2341231", 2)],
            8 => [LEFT, (3, "3412312", 3)],
            10 => [LEFT, (2, "4123123", 4)],
            11 => [(4, "1321432", 1), right],
            _ => WHITE,
        });
    }
    // where the sixth and seventh are raised, a hand may go up another way
    let raised = kind == Kind::Melodic;
    const OVER: Fingers = (3, "3412312", 3);
    const RAISED: Fingers = (2, "2312341", 3);
    match root {
        1 => ([LEFT, if raised { RAISED } else { OVER }], [LEFT, OVER]),
        3 => both([(2, "2143213", 2), (3, "3123412", 3)]),
        5 => both([left, (1, "1234123", 4)]),
        6 => ([(4, "4321321", 4), if raised { RAISED } else { OVER }], [(4, "4321321", 4), OVER]),
        8 => {
            const NATURAL: Fingers = (3, "3213214", 3);
            ([if kind == Kind::Natural { NATURAL } else { LEFT }, OVER], [if kind == Kind::Harmonic { LEFT } else { NATURAL }, OVER])
        }
        10 => both([(2, "2132143", 2), (2, "4123123", 4)]),
        11 => both([(4, "1321432", 1), right]),
        _ => both(WHITE),
    }
}

fn arpeggio_fingers(minor: bool, root: usize) -> [Fingers; 2] {
    const RIGHT: Fingers = (1, "123", 5);
    const WIDE: Fingers = (5, "142", 1);
    const CLOSE: Fingers = (5, "132", 1);
    const BLACK: [Fingers; 2] = [(2, "214", 2), (3, "412", 4)];
    match (minor, root) {
        (false, 1 | 3 | 8) | (true, 1 | 6 | 8) => BLACK,
        (false, 10) => [(3, "321", 3), (2, "412", 4)],
        (true, 10) => [(3, "321", 3), (2, "231", 2)],
        (false, 2 | 4 | 9 | 11) => [CLOSE, RIGHT],
        _ => [WIDE, RIGHT],
    }
}

/// The third finger on the black keys and the thumb on the white ones, but for
/// the second where two of those are neighbours.
fn chromatic_finger(key: i32, right: bool) -> u8 {
    match key.rem_euclid(12) {
        1 | 3 | 6 | 8 | 10 => 3,
        0 | 5 if right => 2,
        4 | 11 if !right => 2,
        _ => 1,
    }
}

/// a key as it is written, and its finger
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Step {
    pub key: i32,
    letter: usize,
    alter: i32,
    pub finger: u8,
}

impl Exercise {
    /// the twelve keys by the names they have in this kind
    pub fn roots(kind: Kind) -> [&'static str; 12] {
        (if kind.is_minor() { MINOR_KEYS } else { MAJOR_KEYS }).map(|(name, _)| name)
    }

    fn key(&self) -> (&'static str, i8) {
        if self.kind.is_minor() { MINOR_KEYS[self.root % 12] } else { MAJOR_KEYS[self.root % 12] }
    }

    fn octaves(&self) -> i32 {
        if self.kind.family() == Family::Five { 1 } else { self.octaves.clamp(1, 4) as i32 }
    }

    /// The title written into the MusicXML. It stays English so that one
    /// exercise is byte-for-byte one file in every language; `title` is what
    /// the player calls it on screen.
    pub(crate) fn english_title(&self) -> String {
        let root = self.key().0;
        let kind = match self.kind {
            Kind::Major | Kind::MajorArpeggio | Kind::MajorFive => "major",
            Kind::MinorArpeggio | Kind::MinorFive => "minor",
            Kind::Natural => "natural minor",
            Kind::Harmonic => "harmonic minor",
            Kind::Melodic => "melodic minor",
            Kind::Chromatic => "chromatic",
        };
        let mut title = match self.kind {
            Kind::Chromatic => format!("Chromatic scale from {root}"),
            Kind::MajorFive | Kind::MinorFive => format!("Five fingers in {root} {kind}"),
            which => format!("{root} {kind} {}", if which.family() == Family::Scale { "scale" } else { "arpeggio" }),
        };
        if self.kind.family() != Family::Five {
            title += &format!(", {} octave{}", self.octaves(), if self.octaves() == 1 { "" } else { "s" });
        }
        match self.hands {
            HandChoice::Both => title,
            HandChoice::Left => title + ", left hand",
            HandChoice::Right => title + ", right hand",
        }
    }

    pub fn title(&self) -> String {
        let root = self.key().0;
        let root = if crate::i18n::current() == Language::Japanese { crate::labels::japanese_written_name(root) } else { root.to_string() };
        let kind = match self.kind {
            Kind::Major | Kind::MajorArpeggio | Kind::MajorFive => crate::say_ctx!("exercise title", "major"),
            Kind::MinorArpeggio | Kind::MinorFive => crate::say_ctx!("exercise title", "minor"),
            Kind::Natural => crate::say_ctx!("exercise title", "natural minor"),
            Kind::Harmonic => crate::say_ctx!("exercise title", "harmonic minor"),
            Kind::Melodic => crate::say_ctx!("exercise title", "melodic minor"),
            Kind::Chromatic => crate::say_ctx!("exercise title", "chromatic"),
        };
        let mut title = match self.kind {
            Kind::Chromatic => crate::say!("Chromatic scale from {root}", root = root),
            Kind::MajorFive | Kind::MinorFive => crate::say!("Five fingers in {root} {kind}", root = root, kind = kind),
            which if which.family() == Family::Scale => crate::say!("{root} {kind} scale", root = root, kind = kind),
            _ => crate::say!("{root} {kind} arpeggio", root = root, kind = kind),
        };
        if self.kind.family() != Family::Five {
            let octaves = crate::say!("{n} octaves", n = self.octaves());
            title = crate::say!("{exercise}, {octaves}", exercise = title, octaves = octaves);
        }
        match self.hands {
            HandChoice::Both => title,
            HandChoice::Left => crate::say!("{exercise}, {hand}", exercise = title, hand = say("left hand")),
            HandChoice::Right => crate::say!("{exercise}, {hand}", exercise = title, hand = say("right hand")),
        }
    }

    /// the lowest note of the right hand; the left is an octave below
    fn lowest(&self) -> i32 {
        let root = self.root as i32 % 12;
        match self.octaves() {
            1 | 2 if root < 9 => 60 + root,
            1 | 2 => 48 + root,
            3 => 48 + root,
            _ => 36 + root,
        }
    }

    /// what one hand plays, up and down again
    pub fn steps(&self, right: bool) -> Vec<Step> {
        let (up, down) = self.kind.steps();
        let hand = right as usize;
        let (rising, falling) = match self.kind.family() {
            // all five have a finger of their own
            Family::Five => ([(5, "5432", 1), (1, "1234", 5)][hand], [(5, "5432", 1), (1, "1234", 5)][hand]),
            Family::Arpeggio => (arpeggio_fingers(self.kind.is_minor(), self.root)[hand], arpeggio_fingers(self.kind.is_minor(), self.root)[hand]),
            Family::Scale => {
                let (rising, falling) = scale_fingers(self.kind, self.root);
                (rising[hand], falling[hand])
            }
        };
        let start = self.lowest() - if right { 0 } else { 12 };
        let count = up.len() as i32 * self.octaves();
        let top = if self.kind.family() == Family::Five { 7 } else { 12 * self.octaves() };
        let at = |i: i32, steps: &[i32], (first, each, last): Fingers, falls: bool| {
            let (octave, step) = (i / steps.len() as i32, (i % steps.len() as i32) as usize);
            let key = start + if i == count { top } else { 12 * octave + steps[step] };
            let finger = match i {
                _ if self.kind == Kind::Chromatic => chromatic_finger(key, right),
                0 => first,
                i if i == count => last,
                _ => each.as_bytes()[step] - b'0',
            };
            let (letter, alter) = self.spelled(i, key, falls);
            Step { key, letter, alter, finger }
        };
        let mut all: Vec<Step> = (0..=count).map(|i| at(i, up, rising, false)).collect();
        all.extend((0..count).rev().map(|i| at(i, down, falling, true)));
        all
    }

    /// which letter the `i`th step is written with, and how many sharps it has
    fn spelled(&self, i: i32, key: i32, falls: bool) -> (usize, i32) {
        if self.kind == Kind::Chromatic {
            // sharps on the way up, flats on the way down
            let pitch = key.rem_euclid(12);
            let near = |alter: i32| LETTERS.iter().position(|(_, natural)| *natural == pitch - alter).map(|letter| (letter, alter));
            return near(0).or(near(if falls { -1 } else { 1 })).unwrap_or((0, 0));
        }
        let tonic = LETTERS.iter().position(|(letter, _)| self.key().0.starts_with(*letter)).unwrap_or(0) as i32;
        let along = match self.kind.family() {
            Family::Arpeggio => i / 3 * 7 + [0, 2, 4][(i % 3) as usize],
            _ => i,
        };
        let letter = (tonic + along).rem_euclid(7) as usize;
        let alter = (key - LETTERS[letter].1 + 6).rem_euclid(12) - 6;
        (letter, alter)
    }

    /// The whole of it as MusicXML. The same exercise is always the same file,
    /// so asking for it again opens the one that is there.
    pub fn write(&self) -> String {
        // two to a quarter, which is one for each note
        let beats = if self.kind.family() == Family::Arpeggio { 3 } else { 4 };
        let full = beats * 2;
        let hand = |right: bool, plays: bool| -> Vec<String> {
            let (staff, steps) = (if right { 1 } else { 2 }, self.steps(right));
            let last = steps.len() - 1;
            let bars = steps.len().div_ceil(full);
            if !plays {
                return vec![format!("<note><rest measure=\"yes\"/><duration>{full}</duration><voice>{staff}</voice><staff>{staff}</staff></note>"); bars];
            }
            let mut out = vec![String::new(); bars];
            for (i, step) in steps.iter().enumerate() {
                // the last one fills its bar
                let length = if i == last { full - i % full } else { 1 };
                let kind = match length {
                    1 => "<type>eighth</type>",
                    2 => "<type>quarter</type>",
                    4 => "<type>half</type>",
                    6 => "<type>half</type><dot/>",
                    _ => "<type>whole</type>",
                };
                let (letter, natural) = LETTERS[step.letter];
                let alter = if step.alter == 0 { String::new() } else { format!("<alter>{}</alter>", step.alter) };
                let octave = (step.key - step.alter - natural) / 12 - 1;
                out[i / full] += &format!(
                    "<note><pitch><step>{letter}</step>{alter}<octave>{octave}</octave></pitch><duration>{length}</duration><voice>{staff}</voice>{kind}<staff>{staff}</staff><notations><technical><fingering>{}</fingering></technical></notations></note>",
                    step.finger
                );
            }
            out
        };
        let (right, left) = (hand(true, self.hands != HandChoice::Left), hand(false, self.hands != HandChoice::Right));
        let mut bars = String::new();
        for (i, (right, left)) in right.iter().zip(&left).enumerate() {
            let head = if i > 0 { String::new() } else {
                format!("<attributes><divisions>2</divisions><key><fifths>{}</fifths></key><time><beats>{beats}</beats><beat-type>4</beat-type></time><staves>2</staves><clef number=\"1\"><sign>G</sign><line>2</line></clef><clef number=\"2\"><sign>F</sign><line>4</line></clef></attributes><direction placement=\"above\"><direction-type><metronome><beat-unit>quarter</beat-unit><per-minute>80</per-minute></metronome></direction-type><sound tempo=\"80\"/></direction>", if self.kind == Kind::Chromatic { 0 } else { self.key().1 })
            };
            bars += &format!("<measure number=\"{}\">{head}{right}<backup><duration>{full}</duration></backup>{left}</measure>\n", i + 1);
        }
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<score-partwise version=\"4.0\">\n<work><work-title>{}</work-title></work>\n<part-list><score-part id=\"P1\"><part-name>Piano</part-name></score-part></part-list>\n<part id=\"P1\">\n{bars}</part>\n</score-partwise>\n", self.english_title())
    }
}

/// A generated exercise's title in the language of the moment, when its stored
/// name is the canonical English one written into its MusicXML. The finite set
/// is small; remembering which parameters made each canonical name keeps this a
/// lookup rather than a parser of natural language.
fn generated(name: &str) -> Option<Exercise> {
    static GENERATED: OnceLock<HashMap<String, Exercise>> = OnceLock::new();
    let generated = GENERATED.get_or_init(|| {
        let mut out = HashMap::new();
        let kinds = [
            Kind::Major,
            Kind::Natural,
            Kind::Harmonic,
            Kind::Melodic,
            Kind::Chromatic,
            Kind::MajorArpeggio,
            Kind::MinorArpeggio,
            Kind::MajorFive,
            Kind::MinorFive,
        ];
        for kind in kinds {
            for root in 0..12 {
                for octaves in 1..=4 {
                    for hands in [HandChoice::Both, HandChoice::Left, HandChoice::Right] {
                        let exercise = Exercise { kind, root, octaves, hands };
                        out.insert(exercise.english_title(), exercise);
                    }
                }
            }
        }
        out
    });
    generated.get(name).copied()
}

pub(crate) fn generated_title(name: &str) -> Option<String> {
    generated(name).map(|exercise| exercise.title())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::Hand;
    use crate::render::piano::is_black;

    fn every() -> impl Iterator<Item = Exercise> {
        let kinds = Family::ALL.into_iter().flat_map(|family| family.kinds().iter().copied());
        kinds.flat_map(|kind| (0..12).flat_map(move |root| (1..=4).map(move |octaves| Exercise { kind, root, octaves, hands: HandChoice::Both })))
    }

    fn fingers(kind: Kind, root: usize, octaves: u8, right: bool) -> String {
        let steps = Exercise { kind, root, octaves, hands: HandChoice::Both }.steps(right);
        steps[..=steps.len() / 2].iter().map(|s| s.finger.to_string()).collect()
    }

    #[test]
    fn they_go_the_way_they_are_taught() {
        assert_eq!([fingers(Kind::Major, 0, 1, true), fingers(Kind::Major, 0, 1, false)], ["12312345", "54321321"]);
        assert_eq!([fingers(Kind::Major, 0, 2, true), fingers(Kind::Major, 0, 2, false)], ["123123412312345", "543213214321321"]);
        assert_eq!([fingers(Kind::Major, 5, 1, true), fingers(Kind::Major, 11, 1, false)], ["12341234", "43214321"]);
        assert_eq!([fingers(Kind::Major, 10, 2, true), fingers(Kind::Major, 10, 1, false)], ["212312341231234", "32143213"]);
        assert_eq!([fingers(Kind::MajorArpeggio, 0, 2, true), fingers(Kind::MajorArpeggio, 0, 2, false)], ["1231235", "5421421"]);
        assert_eq!([fingers(Kind::MajorArpeggio, 2, 2, false), fingers(Kind::MinorArpeggio, 10, 2, true)], ["5321321", "2312312"]);
        assert_eq!(fingers(Kind::Chromatic, 0, 1, true), "2313123131312");
        assert_eq!([fingers(Kind::MinorFive, 3, 1, true), fingers(Kind::MinorFive, 3, 1, false)], ["12345", "54321"]);
    }

    #[test]
    fn no_hand_has_to_do_what_it_cannot() {
        for exercise in every() {
            for right in [false, true] {
                let (steps, name) = (exercise.steps(right), exercise.title());
                assert!(steps.windows(2).all(|w| w[0].finger != w[1].finger), "{name}: one finger twice in a row");
                assert!(steps.iter().all(|s| (21..=108).contains(&s.key)), "{name} runs off the piano");
                let all_black = steps.iter().all(|s| is_black(s.key as u8));
                // only where every key is black, or each finger has its own, is the thumb on one
                let thumbs = steps.iter().filter(|s| s.finger == 1 && is_black(s.key as u8)).count();
                assert!(thumbs == 0 || all_black || exercise.kind.family() == Family::Five, "{name}: a thumb on a black key");
                for w in steps.windows(2) {
                    // out from the thumb the fingers rise, and otherwise the thumb is what passes
                    let outwards = (w[1].key > w[0].key) == right;
                    let passes = if outwards { w[1].finger == 1 } else { w[0].finger == 1 };
                    assert!((w[1].finger > w[0].finger) == outwards || passes, "{name}: {} then {}", w[0].finger, w[1].finger);
                }
                if exercise.kind.family() == Family::Scale && exercise.kind != Kind::Chromatic {
                    let up = &steps[..=steps.len() / 2];
                    let fourths = up.iter().filter(|s| s.finger == 4).count();
                    assert!(fourths.abs_diff(exercise.octaves as usize) <= 1, "{name}: the fourth finger {fourths} times");
                }
            }
        }
    }

    #[test]
    fn they_are_read_as_they_were_meant() {
        for exercise in every() {
            let name = exercise.title();
            let score = crate::musicxml::read_musicxml(exercise.write().as_bytes()).unwrap_or_else(|why| panic!("{name}: {why}"));
            for (hand, right) in [(Hand::L, false), (Hand::R, true)] {
                let mut read: Vec<_> = score.notes.iter().filter(|n| n.hand == hand).collect();
                read.sort_by(|a, b| a.t.total_cmp(&b.t));
                let read: Vec<_> = read.iter().map(|n| (n.p as i32, n.finger)).collect();
                let meant: Vec<_> = exercise.steps(right).iter().map(|s| (s.key, Some(s.finger))).collect();
                assert_eq!(read, meant, "{name}");
            }
            assert_eq!(score.time_sig.0, if exercise.kind.family() == Family::Arpeggio { 3 } else { 4 });
        }
    }

    #[test]
    fn each_step_has_a_letter_of_its_own() {
        for exercise in every().filter(|e| e.octaves == 1 && e.kind != Kind::Chromatic && e.kind.family() == Family::Scale) {
            let steps = exercise.steps(true);
            let up: Vec<_> = steps[..7].iter().map(|s| s.letter).collect();
            let mut each = up.clone();
            each.sort();
            assert_eq!(each, [0, 1, 2, 3, 4, 5, 6], "{}: {up:?}", exercise.title());
            assert!(steps.iter().all(|s| s.alter.abs() <= 2), "{}", exercise.title());
        }
        // the seventh of G♯ minor is an F with two sharps, not a G
        let steps = Exercise { kind: Kind::Harmonic, root: 8, octaves: 1, hands: HandChoice::Right }.steps(true);
        assert_eq!((LETTERS[steps[6].letter].0, steps[6].alter), ('F', 2));
    }

    #[test]
    fn canonical_titles_name_their_exercise_again() {
        let exercise = Exercise { kind: Kind::Harmonic, root: 8, octaves: 3, hands: HandChoice::Left };
        assert_eq!(generated(&exercise.english_title()), Some(exercise));
        assert_eq!(generated("A title somebody wrote themselves"), None);
    }

    #[test]
    fn one_hand_leaves_the_other_alone() {
        let exercise = Exercise { hands: HandChoice::Right, ..Default::default() };
        assert_eq!(exercise.title(), "C major scale, 2 octaves, right hand");
        assert!(exercise.write().contains("<work-title>C major scale, 2 octaves, right hand</work-title>"));
        let score = crate::musicxml::read_musicxml(exercise.write().as_bytes()).unwrap();
        assert!(score.notes.iter().all(|n| n.hand == Hand::R) && score.notes.len() == 29);
        assert_eq!(Kind::Harmonic.within(Family::Arpeggio), Kind::MinorArpeggio);
        assert_eq!(Kind::MajorFive.within(Family::Scale), Kind::Major);
        assert_eq!(Kind::MinorArpeggio.within(Family::Scale), Kind::Natural);
    }
}
