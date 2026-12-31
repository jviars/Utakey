//! Which finger for which key, where the file doesn't say. Every way to lay a
//! hand on the keys has its price, from how far two fingers have to stretch to
//! a thumb on a black key, and the way through the piece that costs the least
//! is the one suggested. It is a place to start from, not a teacher.

use crate::midi::{Hand, Note, Score};
use crate::practice::CHORD_MERGE;
use crate::render::piano::is_black;

/// For each pair of fingers, how many half steps they are apart: as far as they
/// go backwards and forwards, where it is still comfortable, and where the
/// hand is at rest. Below nothing, the thumb passes under.
const REACH: [[[i32; 6]; 5]; 5] = {
    let none = [0; 6];
    let mut all = [[none; 5]; 5];
    all[0][1] = [-5, -3, 1, 5, 8, 10];
    all[0][2] = [-4, -2, 3, 7, 10, 12];
    all[0][3] = [-3, -1, 5, 9, 12, 14];
    all[0][4] = [-1, 1, 7, 10, 13, 15];
    all[1][2] = [1, 1, 1, 2, 3, 5];
    all[1][3] = [1, 1, 3, 4, 5, 7];
    all[1][4] = [2, 2, 5, 6, 8, 10];
    all[2][3] = [1, 1, 1, 2, 2, 4];
    all[2][4] = [1, 1, 3, 4, 5, 7];
    all[3][4] = [1, 1, 1, 2, 3, 5];
    all
};

/// the most a move can cost: from there on the hand jumps, and any finger is
/// as good as another
const JUMP: f32 = 14.0;

/// how far `low` and `high` have to reach to be `apart`, the lower finger first
fn stretch(low: u8, high: u8, apart: i32) -> f32 {
    let [least, easy, rest, rests, eases, most] = REACH[low as usize - 1][high as usize - 1];
    let beyond = |from: i32, to: i32| ((from - apart).max(apart - to).max(0)) as f32;
    beyond(rest, rests) * 0.5 + beyond(easy, eases) * 1.5 + beyond(least, most) * 5.0
}

/// a key and the finger on it, with the keys counted away from the thumb
#[derive(Clone, Copy)]
struct Placed {
    finger: u8,
    key: i32,
    black: bool,
    /// from when to when it is held
    from: f32,
    until: f32,
}

/// from one key to the next with these fingers
fn step(from: Placed, to: Placed) -> f32 {
    if from.finger == to.finger {
        // the same finger again, for another key: the hand has to hop
        return if from.key == to.key { 0.0 } else { 3.0 + 0.4 * (from.key - to.key).abs() as f32 };
    }
    if from.key == to.key {
        return 1.5;
    }
    let (low, high) = if from.finger < to.finger { (from, to) } else { (to, from) };
    let apart = high.key - low.key;
    let mut cost = stretch(low.finger, high.finger, apart);
    if apart < 0 && low.finger == 1 {
        // under the hand, or the hand over it. From a white key under a black
        // one there is no way through
        cost += if low.black && !high.black { 4.0 } else if low.black == high.black { 2.0 } else { 1.0 };
    }
    cost
}

/// what a finger costs wherever it goes
fn weight(p: Placed) -> f32 {
    match p.finger {
        1 if p.black => 2.5,
        5 if p.black => 1.2,
        4 => 0.6,
        5 => 0.4,
        _ => 0.0,
    }
}

/// what one hand strikes at once, from the thumb outwards
struct Struck {
    t: f32,
    /// when the last of it is let go
    until: f32,
    /// which notes of the score, and their keys
    notes: Vec<(usize, i32)>,
}

fn struck(notes: &[Note], hand: Hand) -> Vec<Struck> {
    let mut all: Vec<Struck> = Vec::new();
    let mut mine: Vec<usize> = (0..notes.len()).filter(|i| notes[*i].hand == hand).collect();
    mine.sort_by(|a, b| notes[*a].t.total_cmp(&notes[*b].t));
    for i in mine {
        let n = &notes[i];
        // the left hand is the right one in a mirror
        let key = if hand == Hand::R { n.p as i32 } else { -(n.p as i32) };
        match all.last_mut().filter(|s| n.t - s.t < CHORD_MERGE) {
            Some(s) => {
                s.until = s.until.max(n.t + n.d);
                s.notes.push((i, key));
            }
            None => all.push(Struck { t: n.t, until: n.t + n.d, notes: vec![(i, key)] }),
        }
    }
    all.iter_mut().for_each(|s| s.notes.sort_by_key(|n| n.1));
    all
}

/// every way to lay the hand on these keys, and what it costs by itself. None
/// for more keys than there are fingers.
fn ways(struck: &Struck, notes: &[Note]) -> Vec<(Vec<Placed>, f32)> {
    let count = struck.notes.len();
    let mut all = Vec::new();
    for fingers in 0u8..32 {
        if fingers.count_ones() as usize != count {
            continue;
        }
        let chosen = (1..=5u8).filter(|f| fingers >> (f - 1) & 1 == 1);
        let placed: Vec<Placed> = chosen.zip(&struck.notes).map(|(finger, (i, key))| Placed { finger, key: *key, black: is_black(notes[*i].p), from: notes[*i].t, until: notes[*i].t + notes[*i].d }).collect();
        // what the file says about some of them holds for the others too
        let against = placed.iter().zip(&struck.notes).filter(|(p, (i, _))| notes[*i].finger.is_some_and(|f| f != p.finger)).count();
        let own: f32 = placed.iter().map(|p| weight(*p)).sum::<f32>() / count as f32;
        let apart: f32 = placed.windows(2).map(|w| stretch(w[0].finger, w[1].finger, w[1].key - w[0].key)).sum();
        all.push((placed, own + apart + against as f32 * 100.0));
    }
    all
}

fn change(from: &[Placed], to: &[Placed]) -> f32 {
    let pairs = || from.iter().flat_map(|a| to.iter().map(move |b| (*a, *b)));
    let moves: f32 = pairs().map(|(a, b)| step(a, b)).sum();
    // a finger that still holds a key can't be on another one
    let taken = pairs().filter(|(a, b)| a.finger == b.finger && a.key != b.key && a.until > b.from + HELD).count();
    (moves / (from.len() * to.len()) as f32).min(JUMP) + taken as f32 * JUMP
}

/// keys may overlap this long and still be one after the other
const HELD: f32 = 0.06;

/// Is this for one hand at all? Music for several instruments isn't: more of
/// it sounds at once than a hand can hold.
fn is_for_a_hand(struck: &[Struck], notes: &[Note]) -> bool {
    /// a ninth, which most hands can reach
    const SPAN: i32 = 14;
    let mut held: Vec<(i32, f32)> = Vec::new();
    let mut beyond = 0;
    for s in struck {
        held.retain(|(_, until)| *until > s.t + HELD);
        held.extend(s.notes.iter().map(|(i, key)| (*key, notes[*i].t + notes[*i].d)));
        let keys = held.iter().map(|(key, _)| *key);
        let span = keys.clone().max().unwrap_or(0) - keys.min().unwrap_or(0);
        beyond += (span > SPAN || held.len() > 5) as usize;
    }
    // a few wide moments are for the pedal; of the violins in the Canon it is
    // more than one in five
    beyond < 8 || beyond * 10 < struck.len()
}

/// A finger for each note of the piece, from 1 for the thumb to 5, and 0 where
/// there are more keys at once than fingers or no hand could play it all.
pub fn suggest(score: &Score) -> Vec<u8> {
    let mut out = vec![0; score.notes.len()];
    for hand in [Hand::L, Hand::R] {
        let mut struck = struck(&score.notes, hand);
        if !is_for_a_hand(&struck, &score.notes) {
            continue;
        }
        struck.retain(|s| s.notes.len() <= 5);
        // the least it costs to get to each way, and by which way before it
        let mut before: Vec<(Vec<Placed>, f32)> = Vec::new();
        let mut came: Vec<Vec<usize>> = Vec::new();
        let mut laid: Vec<Vec<Vec<u8>>> = Vec::new();
        for (i, s) in struck.iter().enumerate() {
            // after a rest it matters less where the hand was
            let rest = if i == 0 { 0.0 } else { s.t - struck[i - 1].until };
            let matters = (1.0 - rest).clamp(0.25, 1.0);
            let mut now = ways(s, &score.notes);
            let best = |way: &[Placed]| {
                let costs = before.iter().map(|(from, cost)| cost + change(from, way) * matters).enumerate();
                costs.min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, 0.0))
            };
            came.push(now.iter_mut().map(|(way, cost)| { let (from, least) = best(way); *cost += least; from }).collect());
            laid.push(now.iter().map(|(way, _)| way.iter().map(|p| p.finger).collect()).collect());
            before = now;
        }
        let mut at = before.iter().enumerate().min_by(|a, b| a.1.1.total_cmp(&b.1.1)).map_or(0, |(i, _)| i);
        for i in (0..struck.len()).rev() {
            for ((note, _), finger) in struck[i].notes.iter().zip(&laid[i][at]) {
                out[*note] = *finger;
            }
            at = came[i][at];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// keys one after another, or together where they are in one list
    fn fingers(hand: Hand, keys: &[&[u8]]) -> Vec<Vec<u8>> {
        let note = |i: usize, p: u8| Note { t: i as f32 * 0.25, d: 0.25, s: 0.25, p, v: 0.7, hand, track: 0, tick_on: i as u64 * 240, tick_off: i as u64 * 240 + 240, finger: None, alter: None, soft: false, half: None };
        let notes: Vec<Note> = keys.iter().enumerate().flat_map(|(i, together)| together.iter().map(move |p| note(i, *p))).collect();
        let score = Score { notes, division: 480, tempo_map: vec![(0, 500_000)], key_sig: 0, time_sig: (4, 2), bars: Vec::new(), bass: Vec::new(), track_names: Vec::new(), duration: 60.0, asks: Default::default(), pedal: Vec::new() };
        let mut all = suggest(&score).into_iter();
        keys.iter().map(|together| all.by_ref().take(together.len()).collect()).collect()
    }

    fn line(hand: Hand, keys: &[u8]) -> Vec<u8> {
        let one: Vec<Vec<u8>> = keys.iter().map(|k| vec![*k]).collect();
        fingers(hand, &one.iter().map(Vec::as_slice).collect::<Vec<_>>()).concat()
    }

    const C_MAJOR: [u8; 8] = [60, 62, 64, 65, 67, 69, 71, 72];

    #[test]
    fn a_scale_goes_the_way_everybody_learns_it() {
        assert_eq!(line(Hand::R, &C_MAJOR), [1, 2, 3, 1, 2, 3, 4, 5]);
        assert_eq!(line(Hand::L, &C_MAJOR), [5, 4, 3, 2, 1, 3, 2, 1]);
        let down: Vec<u8> = C_MAJOR.into_iter().rev().collect();
        assert_eq!(line(Hand::R, &down), [5, 4, 3, 2, 1, 3, 2, 1]);
        assert_eq!(line(Hand::L, &down), [1, 2, 3, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn five_keys_have_a_finger_each() {
        assert_eq!(line(Hand::R, &[60, 62, 64, 65, 67, 65, 64, 62, 60]), [1, 2, 3, 4, 5, 4, 3, 2, 1]);
        assert_eq!(line(Hand::L, &[48, 50, 52, 53, 55, 53, 52, 50, 48]), [5, 4, 3, 2, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn chords_are_taken_with_the_hand_at_rest() {
        assert_eq!(fingers(Hand::R, &[&[60, 64, 67]]), [[1, 3, 5]]);
        assert_eq!(fingers(Hand::L, &[&[48, 52, 55]]), [[5, 3, 1]]);
        assert_eq!(fingers(Hand::R, &[&[60, 72]]), [[1, 5]]);
        // no hand has six fingers, and what is around it is none the worse
        let around = fingers(Hand::R, &[&[60], &[60, 62, 64, 65, 67, 69], &[60, 64, 67]]);
        assert_eq!((around[1].clone(), around[2].clone()), (vec![0; 6], vec![1, 3, 5]));
    }

    #[test]
    fn a_finger_stays_on_the_key_it_holds() {
        // C is held while the others are played above it
        let mut score = crate::musicxml::read_musicxml(include_bytes!("../assets/starters/twinkle.musicxml")).unwrap();
        let first = Note { hand: Hand::R, finger: None, t: 0.0, d: 2.0, p: 60, ..score.notes[0].clone() };
        score.notes = vec![first.clone()];
        score.notes.extend([64, 65, 67, 65].iter().enumerate().map(|(i, p)| Note { t: 0.4 * (i + 1) as f32, d: 0.4, p: *p, ..first.clone() }));
        let fingers = suggest(&score);
        assert!(fingers[1..].iter().all(|f| *f != fingers[0]), "{fingers:?}");
    }

    #[test]
    fn three_violins_are_not_one_hand() {
        let canon = crate::midi::read_midi(include_bytes!("../assets/canon-mids/canon_per_3_violini_e_basso.mid"), &Default::default()).unwrap();
        let fingers = suggest(&canon);
        let some = |hand: Hand| canon.notes.iter().zip(&fingers).any(|(n, f)| n.hand == hand && *f > 0);
        assert_eq!((some(Hand::L), some(Hand::R)), (true, false));
        for own in [&include_bytes!("../assets/starters/fur-elise.musicxml")[..], include_bytes!("../assets/starters/ode-to-joy.musicxml"), include_bytes!("../assets/starters/minuet.musicxml")] {
            let score = crate::musicxml::read_musicxml(own).unwrap();
            assert!(suggest(&score).iter().all(|f| *f > 0));
        }
    }

    #[test]
    fn whatever_is_played_the_fingers_make_sense() {
        // a walk over all of the keys, never far at once and never the same twice
        let mut seed = 7u32;
        let mut next = |n: u32| { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345); (seed >> 16) % n };
        let mut at = 60i32;
        let mut keys = Vec::new();
        for _ in 0..400 {
            let by = 1 + next(5) as i32;
            at = if next(2) == 0 && at - by >= 36 || at + by > 96 { at - by } else { at + by };
            keys.push(at as u8);
        }
        for hand in [Hand::L, Hand::R] {
            let fingers = line(hand, &keys);
            assert!(fingers.iter().all(|f| (1..=5).contains(f)));
            // one finger for two keys in a row is a hop, and rarely needed
            let hops = fingers.windows(2).filter(|w| w[0] == w[1]).count();
            assert!(hops < 20, "{hops}");
            let black_thumbs = fingers.iter().zip(&keys).filter(|(f, k)| **f == 1 && is_black(**k)).count();
            let blacks = keys.iter().filter(|k| is_black(**k)).count();
            assert!(black_thumbs * 5 < blacks, "{black_thumbs} of {blacks}");
        }
    }

    #[test]
    fn what_the_file_says_is_worked_around() {
        let mut score = crate::musicxml::read_musicxml(include_bytes!("../assets/starters/minuet.musicxml")).unwrap();
        // every other finger is missing
        let whole: Vec<Option<u8>> = score.notes.iter().map(|n| n.finger).collect();
        for (i, n) in score.notes.iter_mut().enumerate() {
            n.finger = n.finger.filter(|_| i % 2 == 0);
        }
        let fingers = suggest(&score);
        assert!(score.notes.iter().zip(&fingers).all(|(n, f)| n.finger.is_none_or(|own| own == *f)), "those it has stay");
        let known: Vec<_> = whole.iter().zip(&fingers).filter_map(|(own, f)| own.map(|own| own == *f)).collect();
        let same = known.iter().filter(|same| **same).count();
        assert!(same * 100 > known.len() * 75, "{same} of {} as a person wrote them", known.len());
    }
}
