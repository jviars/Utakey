//! How hard a piece is, roughly, from its notes alone. It is an estimate to
//! sort by and to choose your next piece with, not an exam board's opinion:
//! nobody can count how hard it is to play softly.

use crate::i18n::say;
use crate::midi::{Hand, Score};
use crate::render::piano::is_black;

pub const WORDS: [&str; 5] = ["Beginner", "Easy", "Medium", "Hard", "Very hard"];

/// which of the five it is, counted from 1
pub fn step(level: f32) -> usize {
    (level.round() as usize).clamp(1, WORDS.len())
}

pub fn word(level: f32) -> &'static str {
    match WORDS[step(level) - 1] {
        "Beginner" => say("Beginner"),
        "Easy" => say("Easy"),
        "Medium" => say("Medium"),
        "Hard" => say("Hard"),
        _ => say("Very hard"),
    }
}

/// what one hand strikes at once
struct Struck {
    t: f32,
    low: u8,
    high: u8,
    notes: usize,
}

fn struck_by(score: &Score, hand: Hand) -> Vec<Struck> {
    let mut notes: Vec<(f32, u8)> = score.notes.iter().filter(|n| n.hand == hand).map(|n| (n.t, n.p)).collect();
    notes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut all: Vec<Struck> = Vec::new();
    for (t, p) in notes {
        match all.last_mut().filter(|s| t - s.t < 0.03) {
            Some(s) => (s.low, s.high, s.notes) = (s.low.min(p), s.high.max(p), s.notes + 1),
            None => all.push(Struck { t, low: p, high: p, notes: 1 }),
        }
    }
    all
}

/// what most of them stay below: the hard places are what a piece is known by
fn nearly_most(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    values.get(values.len() * 85 / 100).copied().unwrap_or(0.0)
}

/// from 1 for a first piece to 5 for one that takes years
pub fn level(score: &Score) -> f32 {
    let hands = [struck_by(score, Hand::L), struck_by(score, Hand::R)];
    let every = || hands.iter().flatten();
    let count = every().count();
    if count == 0 {
        return 1.0;
    }
    // how many times a second the hands come down, where they are busy
    let windows = (score.duration.max(1.0) as usize).min(3600);
    let mut busy = vec![0f32; windows + 1];
    every().for_each(|s| busy[(s.t.max(0.0) as usize).min(windows)] += 1.0);
    let busy = nearly_most(busy.windows(2).map(|w| (w[0] + w[1]) / 2.0).filter(|b| *b > 0.0).collect());
    // how far they stretch, and how much they hold at once
    let stretch = nearly_most(every().map(|s| (s.high - s.low) as f32).collect());
    let thick = every().map(|s| s.notes as f32).sum::<f32>() / count as f32;
    // how far they travel from one to the next
    let middle = |s: &Struck| (s.low as f32 + s.high as f32) / 2.0;
    let ways: Vec<f32> = hands.iter().flat_map(|h| h.windows(2)).filter(|w| w[1].t - w[0].t < 2.0).map(|w| (middle(&w[1]) - middle(&w[0])).abs().min(24.0)).collect();
    let travel = ways.iter().sum::<f32>() / ways.len().max(1) as f32;
    let black = score.notes.iter().filter(|n| is_black(n.p)).count() as f32 / score.notes.len() as f32;
    let (few, many) = (hands[0].len().min(hands[1].len()), hands[0].len().max(hands[1].len()));
    let both = few as f32 / many as f32;

    let share = |value: f32, none: f32, all: f32| ((value - none) / (all - none)).clamp(0.0, 1.0);
    // twice as busy is one step harder, or nearly
    let level = 0.55 + 0.9 * (busy / 2.0).max(1.0).log2() + 0.5 * share(stretch, 5.0, 12.0) + 0.5 * share(thick, 1.0, 2.5) + 0.4 * share(travel, 2.0, 9.0) + 0.4 * share(black, 0.0, 0.4) + 0.4 * share(both, 0.0, 0.8);
    level.clamp(1.0, 5.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::Note;

    fn note(t: f32, p: u8, hand: Hand) -> Note {
        Note { t, d: 0.2, s: 0.2, p, v: 0.7, hand, track: 0, tick_on: 0, tick_off: 0, finger: None, alter: None, soft: false, half: None }
    }

    fn score(notes: Vec<Note>) -> Score {
        let duration = notes.iter().map(|n| n.t + n.d).fold(0.0, f32::max);
        Score { notes, duration, division: 480, tempo_map: vec![(0, 500_000)], key_sig: 0, time_sig: (4, 2), bars: Vec::new(), bass: Vec::new(), track_names: Vec::new(), asks: Default::default(), pedal: Vec::new() }
    }

    #[test]
    fn more_and_farther_is_harder() {
        // one finger, a note a second
        let slow = level(&score((0..30).map(|i| note(i as f32, 60 + (i % 5) as u8, Hand::R)).collect()));
        // the same with chords in the left hand
        let chords = (0..30).flat_map(|i| {
            let tune = note(i as f32, 72 + (i % 5) as u8, Hand::R);
            [tune].into_iter().chain([48, 52, 55].map(move |p| note(i as f32, p, Hand::L)))
        });
        let chords = level(&score(chords.collect()));
        // octaves up and down the keys, twelve a second in each hand
        let storm = (0..360).flat_map(|i| {
            let (t, up) = (i as f32 / 12.0, (i % 24) as u8);
            [note(t, 61 + up, Hand::R), note(t, 73 + up, Hand::R), note(t, 25 + up, Hand::L), note(t, 37 + up, Hand::L)]
        });
        let storm = level(&score(storm.collect()));
        assert!(slow < chords && chords < storm, "{slow} {chords} {storm}");
        assert_eq!((word(slow), word(storm)), ("Beginner", "Very hard"));
        assert_eq!(level(&score(Vec::new())), 1.0);
    }

    #[test]
    fn the_first_pieces_come_in_the_order_a_teacher_gives_them() {
        let of = |data: &[u8]| level(&crate::musicxml::read_musicxml(data).unwrap());
        let twinkle = of(include_bytes!("../assets/starters/twinkle.musicxml"));
        let minuet = of(include_bytes!("../assets/starters/minuet.musicxml"));
        let elise = of(include_bytes!("../assets/starters/fur-elise.musicxml"));
        let canon = level(&crate::midi::read_midi(crate::app::CANON, &Default::default()).unwrap());
        assert!(twinkle < minuet && minuet < elise && elise < canon, "{twinkle} {minuet} {elise} {canon}");
        assert_eq!([twinkle, minuet, elise, canon].map(step), [1, 2, 2, 3]);
    }
}
