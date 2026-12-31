//! Cover mode: what is written, played as a person would play it. The tune is
//! brought out and what is under it softened, a phrase swells and fades, its
//! end takes a little longer, the notes of a chord aren't quite together, and
//! where nobody wrote a pedal there is one that changes with the harmony.
//!
//! A piece that was played by a person has all of that already, and gets no
//! more of it. The piece itself stays as it is, and it is played the same way
//! every time.

use std::ops::Range;

use crate::midi::{Hand, Note, Score};
use crate::pedal::TOUCHES;
use crate::render::gfx::smooth;

/// how much there is to be of each, 0 to 1
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cover {
    /// the tune over the rest
    pub melody: f32,
    /// louder towards the middle of a phrase, and softer at its end
    pub phrasing: f32,
    /// give and take in time
    pub timing: f32,
    /// how far down the pedal is where it is added
    pub pedal: f32,
}

impl Cover {
    /// as it is written
    pub const NONE: Cover = Cover { melody: 0.0, phrasing: 0.0, timing: 0.0, pedal: 0.0 };
}

/// What a piece leaves to the one who plays it: 0 nothing, 1 everything
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Leaves {
    /// how loud each note is
    pub touch: f32,
    /// when exactly it comes
    pub timing: f32,
    pub pedal: bool,
}

impl Leaves {
    pub fn of(score: &Score) -> Leaves {
        // Under a hand hardly two notes are equally loud. Where most are as
        // loud as the one before them, nobody has played them yet
        let (mut pairs, mut differ) = (0usize, 0usize);
        for hand in [Hand::L, Hand::R] {
            let mut last: Option<f32> = None;
            for n in score.notes.iter().filter(|n| n.hand == hand) {
                pairs += last.is_some() as usize;
                differ += last.is_some_and(|v| (v - n.v).abs() > 0.012) as usize;
                last = Some(n.v);
            }
        }
        // and hardly one comes exactly on a sixteenth or on a third of a beat
        let quarter = score.division.max(1) as u64;
        let near = quarter / 480;
        let exact = |tick: u64| [quarter / 8, quarter / 12].into_iter().filter(|step| *step > 0).any(|step| (tick % step).min(step - tick % step) <= near);
        let on_time = score.notes.iter().filter(|n| exact(n.tick_on)).count();
        Leaves {
            touch: 1.0 - smooth(0.35, 0.8, differ as f32 / pairs.max(1) as f32),
            timing: smooth(0.6, 0.9, on_time as f32 / score.notes.len().max(1) as f32),
            pedal: !is_pedalled(score),
        }
    }

    /// did somebody play this, all of it?
    pub fn nothing(&self) -> bool {
        self.touch == 0.0 && self.timing == 0.0 && !self.pedal
    }
}

/// is there a sustain pedal in it?
pub fn is_pedalled(score: &Score) -> bool {
    score.pedal.iter().any(|(_, down)| *down >= TOUCHES) || score.notes.iter().any(|n| n.s > n.d + 0.01)
}

/// where the music takes its time, in seconds of the piece
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Easing(Vec<Slowing>);

#[derive(Clone, Copy, PartialEq, Debug)]
struct Slowing {
    from: f32,
    to: f32,
    /// how much of the speed is gone at the end of it. Then it is back at once
    by: f32,
}

impl Slowing {
    fn flow(&self, at: f32) -> f32 {
        let along = (at - self.from) / (self.to - self.from).max(0.001);
        1.0 - self.by * along * along
    }
}

impl Easing {
    pub fn is_none(&self) -> bool {
        self.0.is_empty()
    }

    /// how fast the music goes there: 1 as written, less where it eases
    pub fn flow(&self, at: f32) -> f32 {
        let next = self.0.partition_point(|s| s.to <= at);
        self.0.get(next).filter(|s| s.from < at).map_or(1.0, |s| s.flow(at))
    }

    /// how long it takes to get from one moment of the piece to another
    pub fn lasts(&self, from: f32, to: f32) -> f32 {
        const STEPS: usize = 200;
        let more = |s: &Slowing| {
            let (a, b) = (s.from.max(from), s.to.min(to));
            let step = (b - a) / STEPS as f32;
            if step <= 0.0 { 0.0 } else { (0..STEPS).map(|i| (1.0 / s.flow(a + (i as f32 + 0.5) * step) - 1.0) * step).sum::<f32>() }
        };
        to - from + self.0.iter().map(more).sum::<f32>()
    }

    /// Where the music is every so many seconds, beginning at `from`. After
    /// `to` it is over, and time goes on as usual.
    pub fn moments(&self, from: f32, to: f32, every: f32, count: usize) -> Vec<f32> {
        if self.is_none() {
            return (0..count).map(|i| from + i as f32 * every).collect();
        }
        let steps = (every / 0.002).ceil().max(1.0);
        let step = (every / steps) as f64;
        let mut at = from as f64;
        (0..count)
            .map(|_| {
                let here = at;
                for _ in 0..steps as usize {
                    at += step * if at < to as f64 { self.flow(at as f32) as f64 } else { 1.0 };
                }
                here as f32
            })
            .collect()
    }
}

/// a piece as it is played
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Played {
    /// for each note, how many times as strong it is and how many seconds later
    pub notes: Vec<(f32, f32)>,
    pub easing: Easing,
    /// from when to when the pedal is down that nobody wrote
    pub pedal: Vec<(f32, f32)>,
}

// all of these at their most, in parts of what is written
const TUNE: f32 = 0.18;
const UNDER: f32 = -0.22;
const BESIDE: f32 = -0.15;
const SWELL: f32 = 0.26;
const RISES: f32 = 0.06;
const BEAT: f32 = 0.03;
const UNEVEN: f32 = 0.02;
/// in seconds: how much later the inside of a chord comes than its top, and how
/// uneven that is
const SPREAD: f32 = 0.010;
const LOOSE: f32 = 0.012;
/// how much slower it gets by the end of a phrase, and by the very end
const BREATH: f32 = 0.3;
const LAST: f32 = 0.55;

impl Cover {
    /// how somebody would play this
    pub fn play(&self, score: &Score) -> Played {
        let leaves = Leaves::of(score);
        let (melody, phrasing, timing) = (self.melody * leaves.touch, self.phrasing * leaves.touch, self.timing * leaves.timing);
        let mut played = Played { notes: vec![(1.0, 0.0); score.notes.len()], ..Default::default() };
        if score.notes.is_empty() {
            return played;
        }
        let beats = Beats::of(score);
        if self.pedal > 0.0 && leaves.pedal {
            played.pedal = footwork(score, &beats);
        }
        if melody + phrasing + timing <= 0.0 {
            return played;
        }
        let strokes = strokes(score);
        let tune = tune(score, &strokes);
        let phrases = phrases(score, &tune, &beats);
        for stroke in &strokes {
            let at = stroke.notes(score).next().map_or(0.0, |n| n.t);
            let phrase = phrases.iter().rev().find(|p| p.from <= at + 0.001).or(phrases.first());
            let alone = stroke.0.len() == 1;
            for &i in &stroke.0 {
                let n = &score.notes[i];
                let sings = tune.binary_search_by(|j| score.notes[*j].t.total_cmp(&n.t).then(j.cmp(&i))).is_ok();
                let mut louder = 1.0;
                louder += melody * if sings { TUNE } else if n.hand == Hand::R && !alone { UNDER } else { BESIDE };
                if let Some(phrase) = phrase {
                    let rises = if sings { ((n.p as f32 - phrase.middle) / 12.0).clamp(-1.0, 1.0) * RISES } else { 0.0 };
                    louder += phrasing * (SWELL * (arch((at - phrase.from) / (phrase.to - phrase.from).max(0.001)) - 0.6) + rises + beats.weight(at) * BEAT + UNEVEN * chance(i, 1));
                }
                // the tune leads
                let later = if sings { 0.0 } else { SPREAD * if n.hand == Hand::R { 1.0 } else { 0.4 } } + LOOSE * (chance(i, 2) + 1.0) * if alone { 0.35 } else { 0.5 };
                played.notes[i] = (louder.max(0.3), if timing > 0.0 { later * timing } else { 0.0 });
            }
        }
        if timing > 0.0 {
            played.easing = easing(score, &phrases, &beats, timing);
        }
        played
    }
}

/// something between -1 and 1 that is the same every time for the same note
fn chance(i: usize, which: u64) -> f32 {
    let mut n = (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ which.wrapping_mul(0xD1B5_4A32_D192_ED03);
    n = (n ^ n >> 31).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    n = (n ^ n >> 29).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((n >> 40) as f32 / (1u64 << 23) as f32) - 1.0
}

/// how high a phrase is, from its beginning at 0 to its end at 1
fn arch(along: f32) -> f32 {
    const TOP: f32 = 0.62;
    let along = along.clamp(0.0, 1.0);
    let part = if along < TOP { along / TOP } else { (1.0 - along) / (1.0 - TOP) };
    (part * std::f32::consts::FRAC_PI_2).sin()
}

/// the notes that begin together, by their places in the piece
struct Stroke(Vec<usize>);

impl Stroke {
    fn notes<'a>(&'a self, score: &'a Score) -> impl Iterator<Item = &'a Note> {
        self.0.iter().map(|i| &score.notes[*i])
    }
}

/// how far apart notes may begin and still be a chord, in seconds
const TOGETHER: f32 = 0.03;

fn strokes(score: &Score) -> Vec<Stroke> {
    let mut order: Vec<usize> = (0..score.notes.len()).collect();
    order.sort_by(|a, b| score.notes[*a].t.total_cmp(&score.notes[*b].t).then(a.cmp(b)));
    let mut out: Vec<Stroke> = Vec::new();
    for i in order {
        match out.last_mut() {
            Some(stroke) if score.notes[i].t - score.notes[stroke.0[0]].t < TOGETHER => stroke.0.push(i),
            _ => out.push(Stroke(vec![i])),
        }
    }
    out
}

/// The notes of the tune: the highest of the right hand, but not what moves
/// under a note that is still held, or far below one just heard if the tune comes
/// back up there. Where the right hand rests for long the left one has the tune.
fn tune(score: &Score, strokes: &[Stroke]) -> Vec<usize> {
    let (mut out, mut last, mut right): (Vec<usize>, Option<&Note>, f32) = (Vec::new(), None, f32::NEG_INFINITY);
    for (k, stroke) in strokes.iter().enumerate() {
        let now = score.notes[stroke.0[0]].t;
        // how high the right hand is right after this
        let soon = || strokes[k + 1..].iter().map(|s| &s.0).take_while(|s| score.notes[s[0]].t < now + 1.0).find_map(|s| s.iter().map(|i| &score.notes[*i]).filter(|n| n.hand == Hand::R).map(|n| n.p).max());
        let top = |hand: Option<Hand>| stroke.0.iter().copied().filter(|i| hand.is_none_or(|hand| score.notes[*i].hand == hand)).max_by_key(|i| score.notes[*i].p);
        let highest = match top(Some(Hand::R)) {
            Some(i) => {
                right = now;
                Some(i)
            }
            None if now - right < 2.0 => None,
            None => top(None),
        };
        let Some(i) = highest else { continue };
        let n = &score.notes[i];
        let under = last.is_some_and(|last| n.p < last.p && (last.t + last.d > now + 0.06 || last.p - n.p > 9 && now - last.t < 1.5 && soon().is_some_and(|p| p + 4 >= last.p)));
        if !under {
            out.push(i);
            last = Some(n);
        }
    }
    out.sort_by(|a, b| score.notes[*a].t.total_cmp(&score.notes[*b].t).then(a.cmp(b)));
    out
}

/// where the beats are, in seconds
struct Beats {
    /// and whether a bar begins there
    at: Vec<(f32, bool)>,
    bars: Vec<f32>,
}

impl Beats {
    fn of(score: &Score) -> Beats {
        let (mut at, mut bars) = (Vec::new(), Vec::new());
        for bar in score.all_bars() {
            let (count, unit) = bar.time_sig;
            // six eighths are two beats
            let group = if count > 3 && count % 3 == 0 && unit >= 3 { 3 } else { 1 };
            let beat = (score.full_bar(bar.time_sig) * group / count.max(1) as u64).max(1);
            for tick in (0..bar.length).step_by(beat as usize) {
                let second = score.tick_seconds(bar.tick + tick);
                at.push((second, tick == 0));
                if tick == 0 {
                    bars.push(second);
                }
            }
        }
        Beats { at, bars }
    }

    /// how strong a moment is: 1 where a bar begins, 0 on a beat, -1 between
    fn weight(&self, at: f32) -> f32 {
        let next = self.at.partition_point(|b| b.0 < at - 0.02);
        self.at.get(next).filter(|b| (b.0 - at).abs() <= 0.02).map_or(-1.0, |b| b.1 as u8 as f32)
    }

    /// which bar a moment is in, and how far into it
    fn bar(&self, at: f32) -> f32 {
        let next = self.bars.partition_point(|b| *b <= at + 0.001).max(1);
        let from = self.bars[next - 1];
        let long = self.bars.get(next).map_or(2.0, |to| to - from).max(0.01);
        (next - 1) as f32 + ((at - from) / long).clamp(0.0, 1.0)
    }

    /// how long a beat is there
    fn beat(&self, at: f32) -> f32 {
        let next = self.at.partition_point(|b| b.0 <= at + 0.001).clamp(1, self.at.len().max(2) - 1);
        self.at.get(next).map_or(0.5, |b| b.0 - self.at[next - 1].0)
    }
}

/// what is sung in one breath
struct Phrase {
    from: f32,
    to: f32,
    /// how clearly it ends there, 0 to 1
    ends: f32,
    /// how high its tune is on the whole
    middle: f32,
}

/// Cut the tune where it waits longest: after a long note or a rest, and rather
/// on a bar line and after four bars than anywhere else.
fn phrases(score: &Score, tune: &[usize], beats: &Beats) -> Vec<Phrase> {
    let sung: Vec<&Note> = tune.iter().map(|i| &score.notes[*i]).collect();
    let Some(first) = sung.first() else { return Vec::new() };
    let waits: Vec<f32> = sung.windows(2).map(|w| w[1].t - w[0].t).collect();
    // how clear a cut there would be before each note
    let clear = |i: usize| {
        let mut near = waits[i.saturating_sub(9)..(i + 8).min(waits.len())].to_vec();
        near.sort_by(f32::total_cmp);
        let usual = near[near.len() / 2].max(0.02);
        let rest = (sung[i].t - sung[i - 1].t - sung[i - 1].d).max(0.0);
        ((waits[i - 1] + rest * 0.5) / usual).min(4.0)
    };
    let end = score.notes.iter().map(|n| n.t).fold(0.0, f32::max);
    let (mut out, mut from): (Vec<Phrase>, usize) = (Vec::new(), 0);
    let mut start = first.t.min(score.notes.iter().map(|n| n.t).fold(f32::INFINITY, f32::min));
    let mut close = |from: Range<usize>, start: f32, to: f32, ends: f32| {
        let pitches = sung[from.clone()].iter().map(|n| n.p as f32).sum::<f32>();
        out.push(Phrase { from: start, to, ends, middle: pitches / from.len().max(1) as f32 });
    };
    loop {
        let began = beats.bar(start);
        let left = beats.bar(end) - began;
        let long = |i: &usize| beats.bar(sung[*i].t) - began;
        let fits = |i: &usize| (1.5..=8.5).contains(&long(i)) && (3.0..=24.0).contains(&(sung[*i].t - start)) && left - long(i) > 1.2;
        let worth = |i: usize| clear(i) + if beats.weight(sung[i].t) > 0.0 { 0.3 } else { 0.0 } - 0.12 * (long(&i) - 4.0).abs();
        let Some(cut) = (from + 1..sung.len()).take_while(|i| long(i) <= 8.5).filter(fits).max_by(|a, b| worth(*a).total_cmp(&worth(*b))) else { break };
        close(from..cut, start, sung[cut].t, smooth(1.2, 2.5, clear(cut)));
        (from, start) = (cut, sung[cut].t);
    }
    close(from..sung.len(), start, end.max(start + 0.1), 1.0);
    out
}

/// A phrase takes a little time to end, and the piece takes its own. Where the
/// writer changes the speed there, that is left to them.
fn easing(score: &Score, phrases: &[Phrase], beats: &Beats, much: f32) -> Easing {
    let changes: Vec<f32> = score.tempo_map.windows(2).filter(|w| w[0].1.abs_diff(w[1].1) * 100 > w[0].1).map(|w| score.tick_seconds(w[1].0)).collect();
    let mut out = Vec::new();
    for (i, phrase) in phrases.iter().enumerate() {
        let (long, beat, last) = (phrase.to - phrase.from, beats.beat(phrase.to - 0.01), i + 1 == phrases.len());
        let (over, by) = if last { ((beat * 8.0).min(6.0).min(long * 0.4), LAST) } else { ((beat * 2.0).min(1.6).min(long * 0.3), BREATH * (0.4 + 0.6 * phrase.ends)) };
        let (from, to) = (phrase.to - over, phrase.to);
        if over > 0.1 && !changes.iter().any(|at| *at > from - beat && *at < to + 0.01) {
            out.push(Slowing { from, to, by: by * much });
        }
    }
    Easing(out)
}

/// Where a foot would go: down behind the first note of a harmony, and up as the
/// next one comes. Runs and short, parted notes are left dry.
fn footwork(score: &Score, beats: &Beats) -> Vec<(f32, f32)> {
    /// what sounds since the foot went down
    struct Held {
        from: f32,
        low: Option<u8>,
        heard: [bool; 12],
    }
    let end = score.notes.iter().map(|n| n.t + n.d).fold(0.0, f32::max);
    let mut order: Vec<&Note> = score.notes.iter().collect();
    order.sort_by(|a, b| a.t.total_cmp(&b.t).then(a.p.cmp(&b.p)));
    // when each hand strikes again
    let mut after = vec![f32::INFINITY; order.len()];
    let mut next = [f32::INFINITY; 2];
    let mut same = [f32::INFINITY; 2];
    for (i, n) in order.iter().enumerate().rev() {
        let hand = (n.hand == Hand::R) as usize;
        if same[hand] - n.t > TOGETHER {
            next[hand] = same[hand];
        }
        same[hand] = n.t;
        after[i] = next[hand];
    }
    let (mut out, mut held): (Vec<(f32, f32)>, Option<Held>) = (Vec::new(), None);
    let mut lift = |held: &mut Option<Held>, at: f32| {
        if let Some(held) = held.take().filter(|held| held.from < at) {
            out.push((held.from, at));
        }
    };
    let (mut i, mut sounds_to) = (0, 0.0f32);
    for (b, (at, bar)) in beats.at.iter().copied().enumerate() {
        let to = beats.at.get(b + 1).map_or(end + 1.0, |next| next.0);
        let begins = i;
        while i < order.len() && order[i].t < to - 0.02 {
            i += 1;
        }
        let new = &order[begins..i];
        if new.is_empty() {
            // a rest is a rest
            if sounds_to <= at + 0.05 {
                lift(&mut held, at);
            }
            continue;
        }
        sounds_to = new.iter().map(|n| n.t + n.d).fold(sounds_to, f32::max);
        let parted = (begins..i).filter(|k| order[*k].d < 0.35 && after[*k] - order[*k].t > order[*k].d * 1.8).count();
        let mut steps = 0.0;
        for hand in [Hand::L, Hand::R] {
            let mut last: Option<&Note> = None;
            for n in new.iter().filter(|n| n.hand == hand) {
                if last.is_some_and(|last| n.t - last.t > TOGETHER && (1..=2).contains(&n.p.abs_diff(last.p))) {
                    // what is high dies away before it can blur
                    steps += match n.p { 0..60 => 1.0, 60..72 => 0.7, 72..84 => 0.4, _ => 0.2 };
                }
                last = Some(n);
            }
        }
        if parted * 5 > new.len() * 3 || steps >= 2.0 {
            lift(&mut held, at);
            continue;
        }
        let low = new.iter().map(|n| n.p).min().filter(|p| *p < 60);
        let mut heard = [false; 12];
        new.iter().for_each(|n| heard[n.p as usize % 12] = true);
        let changes = bar
            || held.as_ref().is_none_or(|held| {
                // the bass goes down, or up a step. Further up it is a broken chord
                let moves = low.is_some_and(|low| held.low.is_none_or(|bass| low % 12 != bass % 12 && low <= bass.saturating_add(2)));
                let rubs = new.iter().any(|n| {
                    let p = n.p as usize % 12;
                    n.p < 76 && !held.heard[p] && (held.heard[(p + 1) % 12] || held.heard[(p + 11) % 12])
                });
                moves || rubs
            });
        if changes {
            lift(&mut held, at);
            held = Some(Held { from: at + ((to - at) * 0.35).min(0.1), low, heard });
        } else if let Some(held) = &mut held {
            held.low = [held.low, low].into_iter().flatten().min();
            (0..12).for_each(|p| held.heard[p] |= heard[p]);
        }
    }
    lift(&mut held, end.max(score.duration));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::made_up::score_of;

    const ALL: Cover = Cover { melody: 1.0, phrasing: 1.0, timing: 1.0, pedal: 1.0 };

    /// Eight bars of four beats, two seconds each: a tune with a long note at the
    /// end of every fourth bar, over chords that change with the bar
    fn song() -> Score {
        let mut notes = Vec::new();
        for bar in 0..8u64 {
            let root = [48u8, 53, 55, 48][bar as usize % 4];
            for beat in 0..4u64 {
                let long = bar % 4 == 3;
                if !long || beat == 0 {
                    notes.push((bar * 4 + beat, if long { 4 } else { 1 }, root + 24 + [0, 4, 7, 4][beat as usize], Hand::R));
                    notes.push((bar * 4 + beat, 1, root + 19, Hand::R));
                }
                notes.push((bar * 4 + beat, 1, root + [0, 4, 7, 4][beat as usize], Hand::L));
            }
        }
        score_of(&notes.iter().map(|(at, long, p, hand)| (at * 480, long * 480, *p, *hand)).collect::<Vec<_>>())
    }

    #[test]
    fn the_tune_stands_out_from_what_is_under_it() {
        let score = song();
        let played = Cover { phrasing: 0.0, timing: 0.0, ..ALL }.play(&score);
        for (n, (louder, later)) in score.notes.iter().zip(&played.notes) {
            let sings = n.hand == Hand::R && score.notes.iter().all(|other| other.t != n.t || other.p <= n.p);
            assert_eq!(*louder > 1.0, sings, "{} at {}", n.p, n.t);
            assert_eq!(*later, 0.0);
        }
        assert!(Cover::NONE.play(&score).notes.iter().all(|n| *n == (1.0, 0.0)));
    }

    #[test]
    fn a_phrase_swells_and_takes_its_time_to_end() {
        let score = song();
        let played = Cover { melody: 0.0, ..ALL }.play(&score);
        let loud = |from: f32, to: f32| {
            let there: Vec<f32> = score.notes.iter().zip(&played.notes).filter(|(n, _)| n.t >= from && n.t < to).map(|(_, p)| p.0).collect();
            there.iter().sum::<f32>() / there.len() as f32
        };
        assert!(loud(4.0, 6.0) > loud(0.0, 1.0) + 0.05 && loud(4.0, 6.0) > loud(6.0, 8.0) + 0.05);
        // slower as the second phrase nears, and at once as fast as before
        let flow = |at| played.easing.flow(at);
        assert!(flow(1.0) == 1.0 && flow(7.9) < 0.85 && flow(7.9) < flow(7.4) && flow(8.0) == 1.0);
        assert!(flow(15.4) < 0.6 && flow(15.6) == 1.0, "the very end takes longest");
    }

    #[test]
    fn it_takes_as_long_as_it_says() {
        let easing = ALL.play(&song()).easing;
        let every = 1.0 / 60.0;
        let moments = easing.moments(0.0, 16.0, every, 1200);
        let over = moments.iter().position(|at| *at >= 16.0).unwrap() as f32 * every;
        assert!((over - easing.lasts(0.0, 16.0)).abs() < 0.03, "{over} or {}", easing.lasts(0.0, 16.0));
        assert!(over > 16.3 && moments.windows(2).all(|w| w[1] > w[0]));
        assert_eq!(Easing::default().lasts(2.0, 5.0), 3.0);
        assert_eq!(Easing::default().moments(-2.0, 9.0, 0.5, 3), [-2.0, -1.5, -1.0]);
    }

    #[test]
    fn where_the_writer_slows_down_nobody_else_does() {
        let mut score = song();
        score.tempo_map.push((480 * 27, 700_000));
        assert!(ALL.play(&score).easing.0.len() < ALL.play(&song()).easing.0.len());
    }

    #[test]
    fn the_notes_of_a_chord_come_nearly_together_and_none_too_soon() {
        let score = song();
        let played = ALL.play(&score);
        assert!(played.notes.iter().all(|(_, later)| (0.0..0.025).contains(later)));
        let mut late: Vec<f32> = score.notes.iter().zip(&played.notes).filter(|(n, _)| n.t == 2.0).map(|(_, p)| p.1).collect();
        late.dedup();
        assert_eq!(late.len(), 3, "but not quite");
        assert!(played == ALL.play(&score), "and the same way again");
    }

    #[test]
    fn what_a_person_played_is_left_as_it_is() {
        let mut score = song();
        for (i, n) in score.notes.iter_mut().enumerate() {
            n.v += chance(i, 5) * 0.2;
            n.tick_on += ((chance(i, 6) + 1.0) * 37.0) as u64;
        }
        let leaves = Leaves::of(&score);
        assert!(leaves.touch == 0.0 && leaves.timing < 0.05 && leaves.pedal, "{leaves:?}");
        assert!(Leaves::of(&song()) == Leaves { touch: 1.0, timing: 1.0, pedal: true });
        let played = Cover { timing: 0.0, ..ALL }.play(&score);
        assert!(played.notes.iter().all(|n| *n == (1.0, 0.0)) && !played.pedal.is_empty(), "but for the pedal, which it hasn't");
        score.pedal = vec![(0.0, 127), (1.0, 0)];
        assert!(Leaves::of(&score).nothing() || leaves.timing > 0.0);
        assert!(ALL.play(&score).pedal.is_empty());
    }

    #[test]
    fn the_pedal_changes_with_the_harmony() {
        let feet = ALL.play(&song()).pedal;
        assert_eq!(feet.len(), 8, "{feet:?}");
        for (bar, (down, up)) in feet.iter().enumerate() {
            let begins = bar as f32 * 2.0;
            assert!((begins + 0.05..begins + 0.2).contains(down) && (*up - begins - 2.0).abs() < 0.01, "{down} to {up}");
        }
    }

    #[test]
    fn runs_and_rests_are_left_dry() {
        // a scale down there, then a chord, then nothing, then a chord
        let mut notes: Vec<_> = (0..16u64).map(|i| (i * 120, 120, 48 + [0, 2, 4, 5, 7, 9, 11, 12][i as usize % 8], Hand::L)).collect();
        notes.extend([(1920, 960, 48, Hand::L), (1920, 960, 64, Hand::R), (5760, 960, 48, Hand::L), (5760, 960, 64, Hand::R)]);
        let feet = ALL.play(&score_of(&notes)).pedal;
        assert_eq!(feet.len(), 2, "{feet:?}");
        assert!(feet[0].0 > 2.0 && feet[0].1 <= 3.51 && feet[1].0 > 6.0, "{feet:?}");
        // short, parted notes stay short
        let short: Vec<_> = (0..16u64).map(|i| (i * 480, 90, 60 + [0, 4, 7][i as usize % 3], Hand::R)).collect();
        assert!(ALL.play(&score_of(&short)).pedal.is_empty());
    }

    #[test]
    fn nothing_comes_of_nothing() {
        let mut score = song();
        score.notes.clear();
        assert_eq!(ALL.play(&score), Played::default());
        score.notes = song().notes[..1].to_vec();
        assert_eq!(ALL.play(&score).notes.len(), 1);
    }
}
