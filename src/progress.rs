//! What practising a piece leaves behind: how each bar went, which of them
//! need work, and the trainer that makes a loop a little faster whenever you
//! play it well.

use std::collections::BTreeMap;

use crate::practice::Verdict;

/// how one bar went
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Tally {
    pub hits: u32,
    pub misses: u32,
    pub extras: u32,
}

impl Tally {
    pub fn trouble(&self) -> bool {
        self.misses + self.extras > 0
    }
}

/// the bars you are in the middle of
#[derive(Default)]
pub struct Bars(BTreeMap<usize, Tally>);

impl Bars {
    pub fn note(&mut self, bar: usize, verdict: Verdict) {
        let tally = self.0.entry(bar).or_default();
        match verdict {
            Verdict::Hit => tally.hits += 1,
            Verdict::Miss => tally.misses += 1,
            Verdict::Extra => tally.extras += 1,
        }
    }

    /// the bars before this one are over: take them, with how they went
    pub fn done_before(&mut self, bar: usize) -> Vec<(usize, Tally)> {
        let rest = self.0.split_off(&bar);
        std::mem::replace(&mut self.0, rest).into_iter().collect()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// Bars next to each other are one passage to work on: from the first to the
/// last, and how much went wrong in them.
pub fn passages(trouble: &BTreeMap<usize, u32>) -> Vec<(usize, usize, u32)> {
    let mut out: Vec<(usize, usize, u32)> = Vec::new();
    for (bar, wrong) in trouble {
        match out.last_mut() {
            Some((_, last, sum)) if *last + 1 == *bar => (*last, *sum) = (*bar, *sum + wrong),
            _ => out.push((*bar, *bar, *wrong)),
        }
    }
    out
}

/// "bar 4" or "bars 4 to 6", counted from 1
pub fn bars_in_words(first: usize, last: usize) -> String {
    if first == last { format!("bar {}", first + 1) } else { format!("bars {} to {}", first + 1, last + 1) }
}

/// Bars in a few words, counted from 1: "4, 9 to 12 and 20".
pub fn in_words(passages: &[(usize, usize, u32)], most: usize) -> String {
    let name = |(a, b, _): &(usize, usize, u32)| if a == b { format!("{}", a + 1) } else { format!("{} to {}", a + 1, b + 1) };
    let mut names: Vec<String> = passages.iter().take(most).map(name).collect();
    if passages.len() > most {
        names.push(format!("{} more", passages.len() - most));
    }
    match names.pop() {
        Some(last) if !names.is_empty() => format!("{} and {last}", names.join(", ")),
        Some(only) => only,
        None => String::new(),
    }
}

/// A loop that starts slowly and speeds up each time round, once it has gone
/// well. The speed is its own: the one you chose for the piece stays as it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Trainer {
    pub speed: f32,
    pub goal: f32,
}

/// how much faster each time
pub const FASTER: f32 = 0.05;

impl Trainer {
    pub fn new(from: f32, goal: f32) -> Self {
        Trainer { speed: from.min(goal), goal }
    }

    /// The loop went round. `clean` is `None` where nobody judges, and then
    /// every time counts. True if it goes faster now.
    pub fn lap(&mut self, clean: Option<bool>) -> bool {
        let before = self.speed;
        if clean != Some(false) {
            // whole steps, so that 55 never turns into 55.000004
            self.speed = (((self.speed + FASTER) * 100.0).round() / 100.0).min(self.goal);
        }
        self.speed > before
    }

    pub fn there(&self) -> bool {
        self.speed >= self.goal - 0.001
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_is_done_when_the_next_begins() {
        let mut bars = Bars::default();
        for (bar, verdict) in [(3, Verdict::Hit), (3, Verdict::Miss), (4, Verdict::Hit), (5, Verdict::Extra)] {
            bars.note(bar, verdict);
        }
        let done = bars.done_before(5);
        assert_eq!(done, [(3, Tally { hits: 1, misses: 1, extras: 0 }), (4, Tally { hits: 1, misses: 0, extras: 0 })]);
        assert!(done[0].1.trouble() && !done[1].1.trouble());
        assert!(bars.done_before(5).is_empty(), "only once");
        assert_eq!(bars.done_before(usize::MAX).len(), 1);
    }

    #[test]
    fn bars_beside_each_other_are_one_passage() {
        let trouble = BTreeMap::from([(3, 1), (8, 2), (9, 1), (10, 4), (19, 1)]);
        let found = passages(&trouble);
        assert_eq!(found, [(3, 3, 1), (8, 10, 7), (19, 19, 1)]);
        assert_eq!(in_words(&found, 5), "4, 9 to 11 and 20");
        assert_eq!(in_words(&found, 1), "4 and 2 more");
        assert_eq!((in_words(&found[1..2], 5).as_str(), in_words(&[], 5).as_str()), ("9 to 11", ""));
    }

    #[test]
    fn the_trainer_goes_faster_only_when_it_went_well() {
        let mut trainer = Trainer::new(0.9, 1.0);
        assert!(!trainer.lap(Some(false)));
        assert!(trainer.lap(Some(true)) && trainer.speed == 0.95);
        // where nobody judges, every time round counts
        assert!(trainer.lap(None) && trainer.there());
        assert!(!trainer.lap(Some(true)) && trainer.speed == 1.0);
        // one that wants less than the piece's own speed starts there
        assert_eq!(Trainer::new(0.8, 0.6).speed, 0.6);
    }
}
