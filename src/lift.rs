//! Some files are written so softly that they can hardly be heard. Those are
//! played louder, as if on the same piano by a firmer hand: every note rises,
//! and what was louder than its neighbour still is. Nothing is ever made
//! softer, and the piece itself is left as it is.

use crate::midi::Score;
use crate::render::gfx::smooth;

/// where most notes of such a piece end up, and its loud ones
const USUAL: f32 = 80.0;
const LOUD: f32 = 110.0;
/// A piece whose loud notes are no stronger than the first of these is lifted
/// all the way, and one that reaches the second not at all.
const SOFT: f32 = 56.0;
const FINE: f32 = 72.0;

/// How a piece is lifted. Worked out from all of it, so that it is the same
/// whichever hand you hear.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lift {
    /// how strong its notes usually are, and its loud ones, 0..127
    usual: f32,
    loud: f32,
    /// 0 not at all, 1 all the way
    much: f32,
}

impl Lift {
    /// as it is written
    pub const NONE: Lift = Lift { usual: USUAL, loud: LOUD, much: 0.0 };

    pub fn of(score: &Score) -> Lift {
        let mut strong: Vec<f32> = score.notes.iter().map(|n| n.v * 127.0).collect();
        if strong.is_empty() {
            return Lift::NONE;
        }
        strong.sort_by(f32::total_cmp);
        // a few loud ones don't make it a loud piece
        let at = |part: f32| strong[((strong.len() - 1) as f32 * part).round() as usize].max(1.0);
        let (usual, loud) = (at(0.5), at(0.95));
        Lift { usual, loud, much: smooth(FINE, SOFT, loud) }
    }

    /// does it make a difference?
    pub fn lifts(&self) -> bool {
        self.much > 0.0
    }

    /// how strongly to play a note that is written this strong, both 0..1
    pub fn apply(&self, v: f32) -> f32 {
        if !self.lifts() {
            return v;
        }
        let written = v * 127.0;
        // where every note is the same, or nearly, they stay that close
        let loud = LOUD.min(USUAL * self.loud / self.usual);
        let along = |from: (f32, f32), to: (f32, f32)| from.1 + (to.1 - from.1) * ((written - from.0) / (to.0 - from.0).max(0.001)).clamp(0.0, 1.0);
        let lifted = if written <= self.usual {
            written * USUAL / self.usual
        } else if written <= self.loud {
            along((self.usual, USUAL), (self.loud, loud))
        } else {
            along((self.loud, loud), (127.0, 127.0))
        };
        (written + (lifted.max(written) - written) * self.much) / 127.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::{read_midi, write_midi, MidiOptions};

    /// a piece with notes as strong as these
    fn piece(strengths: &[u8]) -> Score {
        let mut score = read_midi(crate::app::CANON, &MidiOptions::default()).unwrap();
        score.notes.truncate(strengths.len());
        score.notes.iter_mut().zip(strengths).for_each(|(n, v)| n.v = *v as f32 / 127.0);
        score
    }

    fn played(score: &Score) -> Vec<f32> {
        let lift = Lift::of(score);
        score.notes.iter().map(|n| lift.apply(n.v) * 127.0).collect()
    }

    #[test]
    fn a_whispered_piece_is_played_out_loud() {
        // like “Lumiere”: from 7 to 44, mostly about 23
        let written: Vec<u8> = (0..60).map(|i| [7, 15, 20, 23, 23, 26, 38, 39, 23, 44][i % 10]).collect();
        let score = piece(&written);
        let heard = played(&score);
        assert!((heard[3] - USUAL).abs() < 1.0, "most notes are as strong as anywhere: {}", heard[3]);
        for (i, a) in heard.iter().enumerate() {
            assert!(*a >= written[i] as f32 && *a <= 127.0);
            for (j, b) in heard.iter().enumerate() {
                assert_eq!(written[i] < written[j], a < b, "what was louder still is");
            }
        }
    }

    #[test]
    fn a_piece_that_can_be_heard_is_left_alone() {
        let loud: Vec<u8> = (0..60).map(|i| 40 + i as u8).collect();
        assert!(!Lift::of(&piece(&loud)).lifts());
        assert_eq!(Lift::of(&piece(&[90; 40])).apply(0.3), 0.3);
        // a soft beginning doesn't make a soft piece
        let mut mixed = vec![20u8; 40];
        mixed.extend([100; 20]);
        assert!(!Lift::of(&piece(&mixed)).lifts());
    }

    #[test]
    fn it_comes_in_gradually_and_never_lowers() {
        let mut last = 200.0;
        for loud in 30..=80u8 {
            let heard = played(&piece(&[loud; 40]))[0];
            assert!(heard >= loud as f32 - 0.01);
            if loud > 56 && loud < 72 {
                assert!((heard - last).abs() < 6.0, "no sudden step at {loud}");
            }
            last = heard;
        }
        assert_eq!(Lift::NONE.apply(0.2), 0.2);
    }

    #[test]
    fn the_piece_itself_stays_as_it_is() {
        let score = piece(&[20; 40]);
        let before = write_midi(&score);
        let _ = Lift::of(&score);
        assert!(before == write_midi(&score));
    }
}
