//! Transkun, by Yujia Yan and Zhiyao Duan. It scores every stretch of time for
//! every key and both pedals; the best set of stretches that don't overlap is
//! what was played.
//!
//! What goes in and comes out is worked out as in the original, which is
//! (c) 2021 Yujia Yan and under the MIT licence: github.com/Yujia-Yan/Transkun

use crate::heard::{Heard, Note, Tell};
use crate::sound::Sound;
use rayon::prelude::*;
use realfft::RealFftPlanner;
use rten::Model;
use rten_tensor::prelude::*;
use rten_tensor::NdTensor;
use std::path::Path;

const RATE: u32 = 44100;
const HOP: usize = 1024;
const WINDOW: usize = 4096;
/// how much it hears at a time, and how far it moves on
const SEGMENT: usize = 16 * RATE as usize;
const STEP: usize = (8 * RATE as usize).div_ceil(HOP) * HOP;
const PAD: usize = 8 * RATE as usize;
const FRAMES: usize = SEGMENT.div_ceil(HOP) + 1;
const MELS: usize = 229;
const BINS: usize = WINDOW / 2 + 1;
/// the same moment seen through six windows
const VIEWS: usize = 6;
/// two pedals and 88 keys
const EVENTS: usize = 90;
const CONTEXT: usize = 256;

pub const FILES: [&str; 5] = ["transkun.onnx", "transkun-heads.onnx", "freq2mels.f32", "windows.f32", "symbols.i32"];

pub struct Transkun {
    main: Model,
    heads: Model,
    windows: Vec<f32>,
    /// for each mel the bins it covers, and how much of each
    mels: Vec<(usize, Vec<f32>)>,
    /// a pitch, or less than 0 for the pedal of that number
    events: Vec<i32>,
}

/// one key or pedal held down, in seconds
#[derive(Clone, Copy)]
struct Held {
    on: f32,
    off: f32,
    loud: u8,
    begins: bool,
    ends: bool,
}

fn numbers(folder: &Path, name: &str, count: usize) -> Result<Vec<[u8; 4]>, String> {
    let bytes = std::fs::read(folder.join(name)).map_err(|e| format!("{name}: {e}"))?;
    let numbers = bytes.as_chunks::<4>().0.to_vec();
    if numbers.len() == count { Ok(numbers) } else { Err(format!("{name} isn't what it should be")) }
}

impl Transkun {
    pub fn load(folder: &Path) -> Result<Self, String> {
        let model = |name: &str| Model::load_file(folder.join(name)).map_err(|e| format!("{name}: {e}"));
        let floats = |name, count| Ok::<_, String>(numbers(folder, name, count)?.into_iter().map(f32::from_le_bytes).collect::<Vec<_>>());
        let table = floats(FILES[2], BINS * MELS)?;
        let mels = (0..MELS)
            .map(|m| {
                let column: Vec<f32> = (0..BINS).map(|b| table[b * MELS + m]).collect();
                let first = column.iter().position(|w| *w != 0.0).unwrap_or(0);
                let last = column.iter().rposition(|w| *w != 0.0).map_or(first, |l| l + 1);
                (first, column[first..last].to_vec())
            })
            .collect();
        Ok(Transkun {
            main: model(FILES[0])?,
            heads: model(FILES[1])?,
            windows: floats(FILES[3], VIEWS * WINDOW)?,
            mels,
            events: numbers(folder, FILES[4], EVENTS)?.into_iter().map(i32::from_le_bytes).collect(),
        })
    }

    pub fn listen(&self, sound: &Sound, tell: Tell) -> Result<Option<Heard>, String> {
        let channels = sound.at(RATE);
        let whole = channels[0].len() + 2 * PAD;
        let mut found: Vec<Vec<Held>> = vec![Vec::new(); EVENTS];
        // where each key was let go for the last time, in frames of this segment
        let mut from = vec![PAD / HOP; EVENTS];
        for start in (0..whole).step_by(STEP) {
            if !tell(start as f32 / whole as f32) {
                return Ok(None);
            }
            let slice: Vec<Vec<f32>> = channels.iter().map(|c| padded(c, start as isize - PAD as isize, SEGMENT)).collect();
            let began = start as f32 / RATE as f32 - PAD as f32 / RATE as f32;
            let (held, last) = self.segment(&slice, &from)?;
            from = last.into_iter().map(|l| l.saturating_sub(STEP / HOP)).collect();
            for (all, new) in found.iter_mut().zip(held) {
                for mut one in new {
                    one.on = (one.on + began).max(0.0);
                    one.off = (one.off + began).max(one.on);
                    join(all, one);
                }
            }
        }
        Ok(Some(self.gather(found)))
    }

    fn gather(&self, found: Vec<Vec<Held>>) -> Heard {
        let mut heard = Heard::default();
        for (event, mut held) in self.events.iter().zip(found) {
            if let Some(last) = held.last_mut() {
                last.ends = true;
            }
            held.retain(|h| h.ends);
            held.sort_by(|a, b| a.on.total_cmp(&b.on));
            // a key has to come up before it can go down again
            for i in 1..held.len() {
                held[i - 1].off = held[i - 1].off.min(held[i].on);
            }
            for h in held.into_iter().filter(|h| h.on < h.off) {
                match event {
                    -64 => heard.sustain.push((h.on, h.off)),
                    -67 => heard.soft.push((h.on, h.off)),
                    pitch => heard.notes.push(Note { on: h.on, off: h.off, pitch: *pitch as u8, loud: h.loud.max(1) }),
                }
            }
        }
        heard.sorted()
    }

    /// sixteen seconds, and the last frame in which each key was let go
    fn segment(&self, slice: &[Vec<f32>], from: &[usize]) -> Result<(Vec<Vec<Held>>, Vec<usize>), String> {
        let wrong = |e: rten::RunError| format!("the model failed: {e}");
        let seen = NdTensor::from_data([1, FRAMES, MELS, VIEWS], self.features(slice));
        let ids = self.main.output_ids();
        let [score, context] = self.main.run_n([(self.main.input_ids()[0], seen.into())].into(), [ids[0], ids[1]], None).map_err(wrong)?;
        let score: NdTensor<f32, 3> = score.try_into().map_err(|_| "the model answered something else")?;
        let context: NdTensor<f32, 3> = context.try_into().map_err(|_| "the model answered something else")?;
        if score.shape() != [FRAMES, FRAMES, EVENTS] || context.shape() != [EVENTS, FRAMES, CONTEXT] {
            return Err("the model answered something else".into());
        }
        let spans = best_spans(&score.to_vec(), FRAMES, EVENTS, from);
        drop(score);
        let count: usize = spans.iter().map(Vec::len).sum();
        if count == 0 {
            return Ok((vec![Vec::new(); EVENTS], vec![0; EVENTS]));
        }

        // how hard, and where exactly between two frames
        let context = context.to_vec();
        let at = |event: usize, frame: usize| &context[(event * FRAMES + frame) * CONTEXT..][..CONTEXT];
        let mut about = Vec::with_capacity(count * CONTEXT * 3);
        for (event, spans) in spans.iter().enumerate() {
            for &(begin, end) in spans {
                let (a, b) = (at(event, begin), at(event, end));
                about.extend_from_slice(a);
                about.extend_from_slice(b);
                about.extend(a.iter().zip(b).map(|(a, b)| a * b));
            }
        }
        let about = NdTensor::from_data([count, CONTEXT * 3], about);
        let ids = self.heads.output_ids();
        let [loud, place] = self.heads.run_n([(self.heads.input_ids()[0], about.into())].into(), [ids[0], ids[1]], None).map_err(wrong)?;
        let loud: NdTensor<f32, 2> = loud.try_into().map_err(|_| "the model answered something else")?;
        let place: NdTensor<f32, 2> = place.try_into().map_err(|_| "the model answered something else")?;
        let (loud, place) = (loud.to_vec(), place.to_vec());

        let frame = HOP as f32 / RATE as f32;
        let last_frame = (SEGMENT as f32 / HOP as f32).round() as usize;
        let (mut held, mut last, mut n) = (Vec::new(), Vec::new(), 0);
        for spans in spans {
            let (mut mine, mut let_go, mut end_of_last) = (Vec::with_capacity(spans.len()), 0, 0f32);
            for (begin, end) in spans {
                let (loud, place) = (&loud[n * 128..][..128], &place[n * 4..][..4]);
                n += 1;
                let on = ((begin as f32 + between(place[0])) * frame).max(end_of_last);
                let off = ((end as f32 + between(place[1])) * frame).max(on + 1e-6);
                end_of_last = off;
                let ends = end < last_frame || place[3] > 0.0;
                if ends {
                    let_go = end;
                }
                let loudest = (0..128).max_by(|a, b| loud[*a].total_cmp(&loud[*b])).unwrap_or(64) as u8;
                mine.push(Held { on, off, loud: loudest, begins: begin > 0 || place[2] > 0.0, ends });
            }
            held.push(mine);
            last.push(let_go);
        }
        Ok((held, last))
    }

    /// how strong each of 229 bands is in every frame, through each window
    fn features(&self, slice: &[Vec<f32>]) -> Vec<f32> {
        let padded: Vec<Vec<f32>> = slice.iter().map(|c| padded(c, -(WINDOW as isize) / 2, (FRAMES - 1) * HOP + WINDOW)).collect();
        // as loud as any other recording. Frames overlap, and count as often
        // as they are seen
        let frames = || padded.iter().flat_map(|c| (0..FRAMES).flat_map(move |f| &c[f * HOP..][..WINDOW]));
        let count = (padded.len() * FRAMES * WINDOW) as f64;
        let mean = frames().map(|s| *s as f64).sum::<f64>() / count;
        let spread = (frames().map(|s| (*s as f64 - mean).powi(2)).sum::<f64>() / (count - 1.0)).sqrt() + 1e-8;
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(WINDOW);
        const EPS: f32 = 1e-5;
        let mut out = vec![0f32; FRAMES * MELS * VIEWS];
        out.par_chunks_mut(MELS * VIEWS).enumerate().for_each(|(f, out)| {
            let (mut x, mut y, mut power) = (fft.make_input_vec(), fft.make_output_vec(), vec![0f32; BINS]);
            for view in 0..VIEWS {
                power.fill(0.0);
                for channel in &padded {
                    let window = &self.windows[view * WINDOW..][..WINDOW];
                    for ((x, s), w) in x.iter_mut().zip(&channel[f * HOP..]).zip(window) {
                        *x = ((*s as f64 - mean) / spread) as f32 * w;
                    }
                    fft.process(&mut x, &mut y).expect("the lengths fit");
                    power.iter_mut().zip(&y).for_each(|(p, y)| *p += y.norm_sqr() / WINDOW as f32 / slice.len() as f32);
                }
                for (mel, (first, weights)) in self.mels.iter().enumerate() {
                    let sum: f32 = weights.iter().zip(&power[*first..]).map(|(w, p)| w * p).sum();
                    out[mel * VIEWS + view] = ((sum + EPS).ln() - EPS.ln()) / -EPS.ln();
                }
            }
        });
        out
    }
}

/// this many samples from there on, with silence where there are none
fn padded(x: &[f32], from: isize, count: usize) -> Vec<f32> {
    let before = ((-from).max(0) as usize).min(count);
    let mut out = vec![0f32; before];
    let rest = x.get(from.max(0) as usize..).unwrap_or_default();
    out.extend(&rest[..rest.len().min(count - before)]);
    out.resize(count, 0.0);
    out
}

/// Segments overlap, so a note may have been heard before, or only its end now.
fn join(all: &mut Vec<Held>, new: Held) {
    match all.last_mut() {
        Some(last) if new.on < last.off => {
            if new.begins {
                *last = new;
            } else {
                last.ends = new.ends;
                last.off = last.off.max(new.off);
            }
        }
        _ if new.begins => all.push(new),
        _ => {}
    }
}

/// how far from the middle of the frame, -0.5 to 0.5: the mean of a continuous
/// Bernoulli distribution
fn between(logit: f32) -> f32 {
    let p = (1.0 / (1.0 + (-logit as f64).exp())).clamp(1.2e-7, 1.0 - 1.2e-7);
    let mean = if (p - 0.5).abs() < 1e-3 {
        let x = p - 0.5;
        0.5 + (1.0 / 3.0 + 16.0 / 45.0 * x * x) * x
    } else {
        p / (2.0 * p - 1.0) + 1.0 / (2.0 * (1.0 - 2.0 * p).atanh())
    };
    ((mean - 0.5) / 0.99).clamp(-0.5, 0.5) as f32
}

/// For each event the stretches, from frame to frame, that add up to the most
/// without overlapping. `score` is by end, then by beginning, then by event.
fn best_spans(score: &[f32], frames: usize, events: usize, from: &[usize]) -> Vec<Vec<(usize, usize)>> {
    let row = |end: usize, begin: usize| &score[(end * frames + begin) * events..][..events];
    // what can still be had from here on, worked out from the end
    let mut rest = vec![0f32; frames * events];
    // the end of the stretch that begins here, or 0 to wait a frame
    let mut next = vec![0u16; frames * events];
    for (r, s) in rest[(frames - 1) * events..].iter_mut().zip(row(frames - 1, frames - 1)) {
        *r = s.max(0.0);
    }
    for begin in (0..frames - 1).rev() {
        let (now, later) = rest[begin * events..].split_at_mut(events);
        let next = &mut next[begin * events..][..events];
        now.copy_from_slice(&later[..events]);
        for end in begin + 1..frames {
            let after = &later[(end - begin - 1) * events..][..events];
            for (((now, next), after), s) in now.iter_mut().zip(next.iter_mut()).zip(after).zip(row(end, begin)) {
                if after + s > *now {
                    *now = after + s;
                    *next = end as u16;
                }
            }
        }
        now.iter_mut().zip(row(begin, begin)).for_each(|(now, s)| *now += s.max(0.0));
    }
    (0..events)
        .map(|event| {
            let (mut spans, mut at) = (Vec::new(), from[event]);
            while at < frames - 1 {
                // a stretch of a single frame
                if row(at, at)[event] > 0.0 {
                    spans.push((at, at));
                }
                match next[at * events + event] as usize {
                    0 => at += 1,
                    end => {
                        spans.push((at, end));
                        at = end;
                    }
                }
            }
            if row(frames - 1, frames - 1)[event] > 0.0 {
                spans.push((frames - 1, frames - 1));
            }
            spans
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_best_stretches_win() {
        const FRAMES: usize = 6;
        let mut score = vec![-1f32; FRAMES * FRAMES * 2];
        let mut set = |event: usize, begin: usize, end: usize, to: f32| score[(end * FRAMES + begin) * 2 + event] = to;
        // two short ones beat the long one, for the other it is the reverse
        for (event, long) in [(0, 4.0), (1, 6.0)] {
            set(event, 0, 5, long);
            set(event, 0, 2, 2.5);
            set(event, 3, 5, 2.5);
        }
        set(0, 2, 2, 0.5);
        let got = best_spans(&score, FRAMES, 2, &[0, 0]);
        assert_eq!(got, [vec![(0, 2), (2, 2), (3, 5)], vec![(0, 5)]]);
        assert_eq!(best_spans(&score, FRAMES, 2, &[1, 1])[1], [(3, 5)]);
    }

    #[test]
    fn the_place_between_frames_is_even_on_both_sides() {
        assert!(between(0.0).abs() < 1e-6);
        for x in [0.003f32, 0.5, 3.0, 40.0] {
            assert!((between(x) + between(-x)).abs() < 1e-4 && between(x) > 0.0 && between(x) <= 0.5, "{x}");
        }
    }

    #[test]
    fn a_note_across_two_segments_is_one_note() {
        let held = |on: f32, off: f32, begins, ends| Held { on, off, loud: 60, begins, ends };
        let mut all = vec![held(1.0, 9.0, true, false)];
        join(&mut all, held(8.0, 10.0, false, true));
        assert_eq!((all.len(), all[0].on, all[0].off, all[0].ends), (1, 1.0, 10.0, true));
        join(&mut all, held(11.0, 12.0, false, true));
        assert_eq!(all.len(), 1, "an end without a beginning");
    }
}
