//! A recording has notes but no page: no beat, no bars, no key and no word on
//! which hand plays what. All of that is worked out here from the notes alone.
//! When a note sounds is never changed, only where on the page it stands.

use crate::heard::{Heard, Note};

/// struck this close together, they were meant as one
const TOGETHER: f32 = 0.045;

pub struct Page {
    /// where moments are on the page: a place, in parts of a beat, and the
    /// second it is played. The places are those a pianist would write, the
    /// seconds those that were heard, and in between it goes evenly
    pub places: Vec<(u32, f32)>,
    /// where each note begins
    pub begin: Vec<u32>,
    /// beats in a bar
    pub bar: usize,
    /// sharps, or flats below 0
    pub key: i8,
    pub minor: bool,
    /// is it for the left hand, for every note
    pub left: Vec<bool>,
}

/// parts of a beat
pub const BEAT: u32 = 480;

pub fn work_out(heard: &Heard) -> Page {
    let notes = &heard.notes;
    let chords = chords(notes);
    // A pulse can be counted at twice the pace or half of it. The right one is
    // where the bars stand out, unless nobody would count that fast or slow
    let pull = pull(notes, &chords);
    let count = |pace: f32| {
        let beats = beats(notes, &chords, &pull, pace);
        let (bar, first, clear) = bars(notes, &chords, &beats);
        let mut long: Vec<f32> = beats.windows(2).map(|b| b[1] - b[0]).collect();
        long.sort_by(f32::total_cmp);
        let usual = 60.0 / long.get(long.len() / 2).copied().unwrap_or(0.6);
        (clear - 0.3 * (usual / 105.0).log2().powi(2), beats, bar, first)
    };
    let (_, beats, bar, first) = [60.0, 90.0, 135.0].map(count).into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).expect("there are three");
    let beats = whole_bars(&beats, bar, &first, notes[0].on);
    let (key, minor) = key(notes);
    let (places, begin) = places(notes, &chords, &beats);
    Page { places, begin, bar, key, minor, left: left_hand(notes, &chords) }
}

/// the notes struck at one moment, as ranges of notes in order
fn chords(notes: &[Note]) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, note) in notes.iter().enumerate() {
        match out.last_mut() {
            Some(chord) if note.on - notes[chord.start].on <= TOGETHER => chord.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

// ---- the beat ----

const PER_SECOND: f32 = 100.0;
/// a beat lasts from 0.3 to 1.2 seconds, in frames
const SHORTEST: usize = 30;
const LONGEST: usize = 120;

/// How much each moment asks to be a beat, 0 to 1: loud, full and low chords
/// do, and those with room after them.
fn pull(notes: &[Note], chords: &[std::ops::Range<usize>]) -> Vec<f32> {
    let end = notes.last().map_or(0.0, |n| n.on) + 2.0;
    let mut out = vec![0f32; (end * PER_SECOND) as usize + 1];
    let weight: Vec<f32> = chords
        .iter()
        .enumerate()
        .map(|(i, chord)| {
            let loud: f32 = notes[chord.clone()].iter().map(|n| n.loud as f32 / 127.0).fold(0.0, f32::max);
            let low = notes[chord.clone()].iter().map(|n| n.pitch).min().unwrap_or(60);
            let room = chords.get(i + 1).map_or(1.0, |next| notes[next.start].on - notes[chord.start].on);
            let full = (chord.len() as f32).sqrt();
            loud * full * (1.0 + ((60.0 - low as f32) / 24.0).clamp(0.0, 1.0)) * (0.5 + room.min(0.6))
        })
        .collect();
    for (i, chord) in chords.iter().enumerate() {
        // measured against what is around it, so that soft parts have beats too
        let near = &weight[i.saturating_sub(12)..(i + 13).min(weight.len())];
        let most = near.iter().copied().fold(0.0, f32::max).max(1e-6);
        let at = notes[chord.start].on * PER_SECOND;
        for f in (at as usize).saturating_sub(5)..(at as usize + 6).min(out.len()) {
            let off = (f as f32 - at) / 2.0;
            out[f] = out[f].max((weight[i] / most).sqrt() * (-0.5 * off * off).exp());
        }
    }
    out
}

/// The likeliest beats: a clock that runs through beats of every length and
/// may change its pace a little at each one. Of all the ways it can run, the
/// one that agrees best with the music.
fn beats(notes: &[Note], chords: &[std::ops::Range<usize>], pull: &[f32], pace: f32) -> Vec<f32> {
    let lengths = LONGEST - SHORTEST + 1;
    // it keeps near the pace it was given
    let liking: Vec<f32> = (SHORTEST..=LONGEST).map(|l| -0.5 * ((60.0 * PER_SECOND / l as f32 / pace).log2() / 0.5).powi(2)).collect();
    // from one length to another
    let change: Vec<Vec<f32>> = (SHORTEST..=LONGEST).map(|to| (SHORTEST..=LONGEST).map(|from| -40.0 * (to as f32 / from as f32 - 1.0).abs()).collect()).collect();
    // best[f][l]: the best way to have a beat in frame f, `l` after the last one
    let frames = pull.len();
    let miss: Vec<f32> = pull.iter().map(|p| (1.0 - 0.8 * p).ln()).collect();
    let mut missed = vec![0f32; frames + 1];
    for f in 0..frames {
        missed[f + 1] = missed[f] + miss[f] * 0.35;
    }
    let hit: Vec<f32> = pull.iter().map(|p| (0.17 + 0.83 * p).ln()).collect();
    let mut best = vec![f32::NEG_INFINITY; frames * lengths];
    let mut came = vec![0u8; frames * lengths];
    for f in 0..frames {
        for l in 0..lengths {
            let length = l + SHORTEST;
            let cost = hit[f] + liking[l] * length as f32 / PER_SECOND * 1.05;
            let (score, from) = if f < length {
                // nothing before it but silence
                (missed[f], l)
            } else {
                let before = &best[(f - length) * lengths..][..lengths];
                let (from, score) = before.iter().zip(&change[l]).map(|(b, c)| b + c).enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((l, f32::NEG_INFINITY));
                // what sounded in between wanted to be a beat as well
                (score + missed[f - 2] - missed[(f - length + 3).min(f - 2)], from)
            };
            best[f * lengths + l] = score + cost;
            came[f * lengths + l] = from as u8;
        }
    }
    // the last beat is somewhere in the last stretch
    let from = frames.saturating_sub(LONGEST);
    let (mut at, mut l) = (from..frames)
        .flat_map(|f| (0..lengths).map(move |l| (f, l)))
        .filter(|(f, l)| f + l + SHORTEST >= frames)
        .max_by(|a, b| (best[a.0 * lengths + a.1] + missed[frames] - missed[a.0]).total_cmp(&(best[b.0 * lengths + b.1] + missed[frames] - missed[b.0])))
        .unwrap_or((0, 0));
    let mut out = vec![at];
    while at >= l + SHORTEST {
        let before = came[at * lengths + l] as usize;
        at -= l + SHORTEST;
        l = before;
        out.push(at);
    }
    out.reverse();
    // onto the chord that is played there
    let near = |t: f32| {
        let i = chords.partition_point(|c| notes[c.start].on < t);
        let close = [i.wrapping_sub(1), i].into_iter().filter_map(|i| chords.get(i)).map(|c| notes[c.start].on);
        close.min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs())).filter(|on| (on - t).abs() < 0.05).unwrap_or(t)
    };
    let mut times: Vec<f32> = out.into_iter().map(|f| near(f as f32 / PER_SECOND)).collect();
    times.dedup_by(|b, a| *b - *a < 0.15);
    times
}

/// Three or four beats to a bar, and which one is the first: where the bass
/// moves, the harmony changes and the weight lies.
fn bars(notes: &[Note], chords: &[std::ops::Range<usize>], beats: &[f32]) -> (usize, Vec<usize>, f32) {
    let mut weight = Vec::with_capacity(beats.len());
    let mut before = [0f32; 12];
    for (i, beat) in beats.iter().enumerate() {
        let until = beats.get(i + 1).copied().unwrap_or(beat + 0.6);
        let mut now = [0f32; 12];
        for n in notes.iter().filter(|n| n.on >= beat - 0.05 && n.on < until - 0.05) {
            now[n.pitch as usize % 12] += n.loud as f32;
        }
        let long = |v: &[f32; 12]| v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
        let alike = now.iter().zip(&before).map(|(a, b)| a * b).sum::<f32>() / long(&now) / long(&before);
        let chord = chords.iter().find(|c| (notes[c.start].on - beat).abs() < 0.05).map(|c| &notes[c.clone()]).unwrap_or_default();
        let low = chord.iter().map(|n| n.pitch).min().map_or(0.0, |p| ((64.0 - p as f32) / 30.0).clamp(0.0, 1.2));
        let loud: f32 = chord.iter().map(|n| n.loud as f32 / 127.0).sum();
        weight.push(1.6 * low + 0.8 * (1.0 - alike) + 0.15 * loud.sqrt());
        if now.iter().any(|x| *x > 0.0) {
            before = now;
        }
    }
    // measured against how much it changes at all, so that a plain pattern
    // counts as much as a dramatic one
    let mean = weight.iter().sum::<f32>() / weight.len().max(1) as f32;
    let spread = (weight.iter().map(|w| (w - mean).powi(2)).sum::<f32>() / weight.len().max(1) as f32).sqrt().max(0.05);
    let weight: Vec<f32> = weight.into_iter().map(|w| (w - mean) / spread).collect();
    let opening = beats.partition_point(|b| *b < notes[0].on - 0.05);
    // All bars are as long as each other, but where the player lingers a beat
    // may have been counted twice, or not at all. Each time that costs
    let count = |bar: usize| {
        const ODD: f32 = 2.5;
        let mut best: Vec<(f32, usize)> = Vec::with_capacity(weight.len());
        for (i, w) in weight.iter().enumerate() {
            // most music begins on the first beat of a bar
            let begin = if i < bar { (if i == opening { 3.0 } else { 0.0 }, i) } else { (f32::NEG_INFINITY, i) };
            let before = [(bar, 0.0), (bar + 1, ODD), (bar - 1, ODD)].into_iter().filter(|(long, _)| *long <= i).map(|(long, cost)| (best[i - long].0 - cost, i - long));
            let (score, from) = before.chain([begin]).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or(begin);
            best.push((score + w, from));
        }
        let from = best.len().saturating_sub(bar);
        let mut at = (from..best.len()).max_by(|a, b| best[*a].0.total_cmp(&best[*b].0)).unwrap_or(0);
        let score = best.get(at).map_or(0.0, |b| b.0);
        let mut firsts = vec![at];
        while best.get(at).is_some_and(|b| b.1 != at) {
            at = best[at].1;
            firsts.push(at);
        }
        firsts.reverse();
        (score / (beats.len() as f32 / bar as f32).max(1.0), firsts)
    };
    let (three, four) = (count(3), count(4));
    // four is what most music has
    if three.0 > four.0 * 1.15 { (3, three.1, three.0) } else { (4, four.1, four.0) }
}

/// Every bar with as many beats as the others, from the one with the first
/// note in it to the end of one. At an even pace where nothing was heard
fn whole_bars(beats: &[f32], bar: usize, firsts: &[usize], start: f32) -> Vec<f32> {
    if beats.len() < 2 {
        let at = beats.first().copied().unwrap_or(start);
        return (0..=bar).map(|i| at + i as f32 * 0.5).collect();
    }
    let mut out: Vec<f32> = Vec::with_capacity(beats.len() + 2 * bar);
    for pair in firsts.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        if to - from == bar {
            out.extend(&beats[from..to]);
        } else {
            let long = (beats[to] - beats[from]) / bar as f32;
            out.extend((0..bar).map(|i| beats[from] + i as f32 * long));
        }
    }
    out.extend(&beats[firsts[firsts.len() - 1]..]);
    let (first, last) = (out[1] - out[0], out[out.len() - 1] - out[out.len() - 2]);
    while out.len() % bar != 1 {
        out.push(out[out.len() - 1] + last);
    }
    while out[0] > start + 0.05 {
        let at = out[0];
        out.splice(0..0, (1..=bar).rev().map(|i| at - i as f32 * first));
    }
    // whole bars of silence at the start are of no use
    while out.len() > bar + 1 && out[bar] <= start + 0.05 {
        out.drain(..bar);
    }
    out
}

// ---- the places on the page ----

/// People don't play like clocks, but music is written as if they did: every
/// beat is taken in as many equal parts as suits what is played in it, and what
/// is struck together stands together.
fn places(notes: &[Note], chords: &[std::ops::Range<usize>], beats: &[f32]) -> (Vec<(u32, f32)>, Vec<u32>) {
    /// a beat in so many parts, and how unusual that is
    const PARTS: [(u32, f32); 6] = [(1, 0.0), (2, 0.5), (4, 1.5), (3, 2.5), (8, 5.0), (6, 6.0)];
    /// how far off, in beats, is nothing out of the ordinary
    const LOOSE: f32 = 0.035;
    const SAME_PLACE: f32 = 8.0;
    /// two places are never closer than this
    const LEAST: u32 = BEAT / 16;
    let within = |c: &std::ops::Range<usize>, i: usize| (notes[c.start].on - beats[i]) / (beats[i + 1] - beats[i]);
    let mut struck: Vec<(u32, f32)> = Vec::with_capacity(chords.len());
    for i in 0..beats.len() - 1 {
        let at = |t: f32| chords.partition_point(|c| notes[c.start].on < t);
        // what is played before the first beat or after the last belongs to it
        let from = if i == 0 { 0 } else { at(beats[i]) };
        let to = if i + 2 == beats.len() { chords.len() } else { at(beats[i + 1]) };
        let mine: Vec<f32> = chords[from..to].iter().map(|c| within(c, i).max(0.0)).collect();
        let next_begins = i + 2 < beats.len() && chords.get(to).is_some_and(|c| within(c, i + 1) < 0.12);
        let cost = |(parts, unusual): (u32, f32)| {
            let place = |p: f32| (p * parts as f32).round();
            let off: f32 = mine.iter().map(|p| ((p - place(*p) / parts as f32) / LOOSE).powi(2)).sum();
            let same = mine.windows(2).filter(|p| place(p[0]) == place(p[1])).count();
            let taken = next_begins && mine.last().is_some_and(|p| place(*p) >= parts as f32);
            off + unusual + (same + taken as usize) as f32 * SAME_PLACE
        };
        let (parts, _) = PARTS.into_iter().min_by(|a, b| cost(*a).total_cmp(&cost(*b))).expect("there are six");
        for (c, p) in chords[from..to].iter().zip(mine) {
            let place = i as u32 * BEAT + (p * parts as f32).round() as u32 * (BEAT / parts);
            let after = struck.last().map_or(0, |last| last.0 + LEAST);
            struck.push((place.max(after), notes[c.start].on));
        }
    }
    let mut begin = vec![0; notes.len()];
    for (c, (place, _)) in chords.iter().zip(&struck) {
        begin[c.clone()].fill(*place);
    }
    // a beat nobody plays on is where it was felt, as long as that is between
    // what is played before and after it
    let mut out: Vec<(u32, f32)> = Vec::with_capacity(struck.len() + beats.len());
    let mut coming = struck.into_iter().peekable();
    for (i, t) in beats.iter().enumerate() {
        let place = i as u32 * BEAT;
        while let Some(before) = coming.next_if(|s| s.0 <= place) {
            out.push(before);
        }
        let fits = out.last().is_none_or(|b| b.0 < place && b.1 + 0.02 < *t) && coming.peek().is_none_or(|a| *t + 0.02 < a.1);
        if fits {
            out.push((place, *t));
        }
    }
    out.extend(coming);
    (out, begin)
}

// ---- the key ----

/// How often each step of a major and a minor key is heard, after Krumhansl
/// and Kessler; the key whose steps agree best with the notes.
fn key(notes: &[Note]) -> (i8, bool) {
    const MAJOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MINOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let mut heard = [0f32; 12];
    for n in notes {
        heard[n.pitch as usize % 12] += (n.off - n.on).clamp(0.05, 1.5);
    }
    let agree = |steps: &[f32; 12], home: usize| {
        let (a, b) = (heard.iter().sum::<f32>() / 12.0, steps.iter().sum::<f32>() / 12.0);
        let pairs = || (0..12).map(|i| (heard[(i + home) % 12] - a, steps[i] - b));
        pairs().map(|(x, y)| x * y).sum::<f32>() / (pairs().map(|(x, _)| x * x).sum::<f32>() * pairs().map(|(_, y)| y * y).sum::<f32>()).sqrt().max(1e-6)
    };
    let all = (0..12).flat_map(|home| [(agree(&MAJOR, home), home, false), (agree(&MINOR, home), home, true)]);
    let (_, home, minor) = all.max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, 0, false));
    // round the circle of fifths from C, or from A for a minor key
    let major = if minor { (home + 3) % 12 } else { home };
    let sharps = (major as i32 * 7) % 12;
    ((if sharps > 6 { sharps - 12 } else { sharps }) as i8, minor)
}

// ---- the hands ----

/// The hands lie side by side, and where they part moves with the music: at
/// each moment the place that leaves two groups, close together and each about
/// as loud as itself, without jumping about.
fn left_hand(notes: &[Note], chords: &[std::ops::Range<usize>]) -> Vec<bool> {
    const LOW: usize = 40;
    const HIGH: usize = 81;
    /// how far ahead and back it looks
    const AROUND: f32 = 0.8;
    /// what a step to the side costs
    const STEP: f32 = 1.6;
    let mut best: Vec<f32> = vec![0.0; HIGH - LOW];
    let mut came: Vec<Vec<u8>> = Vec::with_capacity(chords.len());
    // the keys that are down
    let mut down: Vec<Note> = Vec::new();
    for chord in chords {
        let now = notes[chord.start].on;
        down.retain(|n| n.off > now + 0.03);
        down.extend(&notes[chord.clone()]);
        let (from, to) = (notes.partition_point(|n| n.on < now - AROUND), notes.partition_point(|n| n.on <= now + AROUND));
        let near = &notes[from..to];
        let cost = |split: usize| {
            let mut out = 0.0;
            for left in [true, false] {
                let mine = |p: &u8| ((*p as usize) < split) == left;
                let (mut count, mut sum, mut squares, mut loud, mut louds) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
                for n in near.iter().filter(|n| mine(&n.pitch)) {
                    let weight = 1.0 - (n.on - now).abs() / AROUND * 0.7;
                    count += weight;
                    sum += weight * n.pitch as f32;
                    squares += weight * (n.pitch as f32).powi(2);
                    loud += weight * n.loud as f32;
                    louds += weight * (n.loud as f32).powi(2);
                }
                if count > 0.0 {
                    out += (squares - sum * sum / count).max(0.0) / near.len() as f32;
                    out += 0.15 * (louds - loud * loud / count).max(0.0) / near.len() as f32;
                }
                // what is under the fingers has to be within reach
                let held = || down.iter().map(|n| n.pitch).filter(|p| mine(p));
                if let (Some(low), Some(high)) = (held().min(), held().max()) {
                    out += ((high - low) as f32 - 12.0).max(0.0) * 6.0;
                }
            }
            // both hands are at home on their own side of the middle
            out + (split as f32 - 60.0).abs() * 0.25
        };
        // moving costs the same whichever way, so two sweeps find the best
        let mut from: Vec<u8> = (0..best.len() as u8).collect();
        for i in 1..best.len() {
            if best[i - 1] + STEP < best[i] {
                (best[i], from[i]) = (best[i - 1] + STEP, from[i - 1]);
            }
        }
        for i in (0..best.len() - 1).rev() {
            if best[i + 1] + STEP < best[i] {
                (best[i], from[i]) = (best[i + 1] + STEP, from[i + 1]);
            }
        }
        best.iter_mut().enumerate().for_each(|(i, b)| *b += cost(LOW + i));
        came.push(from);
    }
    let mut at = best.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).map_or(20, |(i, _)| i);
    let mut left = vec![false; notes.len()];
    for (chord, from) in chords.iter().zip(&came).rev() {
        for i in chord.clone() {
            left[i] = (notes[i].pitch as usize) < LOW + at;
        }
        at = from[at] as usize;
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(on: f32, long: f32, pitch: u8, loud: u8) -> Note {
        Note { on, off: on + long, pitch, loud }
    }

    /// bars of a low note and chords above it, or a melody, at a steady pace
    fn waltz(beats: usize, bar: usize, pace: f32, start: f32) -> Heard {
        let mut heard = Heard::default();
        for i in 0..beats {
            let (t, home) = (start + i as f32 * pace, [48u8, 53, 55, 48][i / bar % 4]);
            if i % bar == 0 {
                heard.notes.push(note(t, pace, home - 12, 80));
                heard.notes.push(note(t, pace * bar as f32, home + 24, 85));
            } else {
                heard.notes.extend([0, 4, 7].map(|step| note(t, pace * 0.8, home + step, 55)));
            }
        }
        heard.sorted()
    }

    #[test]
    fn a_waltz_has_three_beats_and_a_march_four() {
        for (bar, pace) in [(3, 0.5), (4, 0.62), (3, 0.71), (4, 0.45)] {
            let page = work_out(&waltz(48, bar, pace, 1.3));
            assert_eq!(page.bar, bar, "{pace}: {:?}", &page.places[..8]);
            assert!(page.places[0].0 == 0 && (page.places[0].1 - 1.3).abs() < 0.03, "{:?}", &page.places[..4]);
            assert!(page.places.windows(2).all(|p| p[1].0 - p[0].0 == BEAT && (p[1].1 - p[0].1 - pace).abs() < 0.04), "{pace}: {:?}", &page.places[..8]);
            assert_eq!((page.key, page.minor), (0, false));
        }
    }

    #[test]
    fn what_is_played_loosely_is_written_plainly() {
        // beats of half a second: two eighths, a chord not quite together,
        // three triplets and four sixteenths, over and over
        let mut heard = Heard::default();
        for i in 0..12 {
            let t = i as f32 * 2.0;
            let loose = |k: usize| [0.012, -0.009, 0.004, -0.013, 0.008][(i + k) % 5];
            for (k, at) in [0.0, 0.25, 0.5, 1.0, 1.1667, 1.3333, 1.5, 1.625, 1.75, 1.875].into_iter().enumerate() {
                heard.notes.push(note((t + at + loose(k)).max(0.0), 0.1, 72 + k as u8, 70));
            }
            heard.notes.extend([(0.0, 36), (0.51, 60), (0.52, 64), (0.5, 48), (1.0, 43), (1.5, 48)].map(|(at, p)| note(t + at, 0.3, p, 80)));
        }
        let heard = heard.sorted();
        let page = work_out(&heard);
        let of = |i: usize| -> Vec<u32> { heard.notes.iter().zip(&page.begin).filter(|(n, _)| (n.on + 0.05) as usize / 2 == i && n.pitch >= 72).map(|(_, b)| b % (4 * BEAT)).collect() };
        assert_eq!(of(5), [0, 240, 480, 960, 1120, 1280, 1440, 1560, 1680, 1800]);
        // and still everything is played when it was
        for (n, begin) in heard.notes.iter().zip(&page.begin) {
            let (_, t) = page.places.iter().find(|p| p.0 == *begin).unwrap();
            assert!((t - n.on).abs() <= TOGETHER, "{t} for {n:?}");
        }
        assert!(page.places.windows(2).all(|p| p[0].0 < p[1].0 && p[0].1 < p[1].1));
    }

    #[test]
    fn hands_part_where_the_music_does() {
        let heard = waltz(48, 3, 0.5, 0.0);
        let left = work_out(&heard).left;
        for (n, left) in heard.notes.iter().zip(left) {
            assert_eq!(left, n.pitch < 68, "{n:?}");
        }
    }

    #[test]
    fn a_single_note_has_a_page_too() {
        let page = work_out(&Heard { notes: vec![note(2.0, 1.0, 60, 70)], ..Default::default() });
        assert!(page.places.len() >= 2 && page.places[0].1 <= 2.05);
    }

    #[test]
    fn keys_are_told_apart() {
        let scale = |home: u8, steps: [u8; 7]| -> Vec<Note> {
            let up = steps.iter().map(|s| home + s).chain([home + 12, home, home + 7, home]);
            up.enumerate().map(|(i, p)| note(i as f32 * 0.5, if p % 12 == home % 12 { 1.0 } else { 0.4 }, p, 70)).collect()
        };
        assert_eq!(key(&scale(62, [0, 2, 4, 5, 7, 9, 11])), (2, false), "D major");
        assert_eq!(key(&scale(63, [0, 2, 4, 5, 7, 9, 11])), (-3, false), "E flat major");
        assert_eq!(key(&scale(57, [0, 2, 3, 5, 7, 8, 11])), (0, true), "A minor");
    }
}
