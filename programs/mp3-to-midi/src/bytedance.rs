//! The model of "High-resolution Piano Transcription with Pedals by Regressing
//! Onsets and Offsets Times", by Qiuqiang Kong and others at ByteDance. A
//! hundred times a second it says how near each key is to going down or up.
//!
//! What comes out is read as in the original, which is (c) Qiuqiang Kong and
//! under the MIT licence: github.com/qiuqiangkong/piano_transcription_inference

use crate::heard::{Heard, Note, Tell};
use crate::sound::Sound;
use rten::Model;
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, Tensor};
use std::path::Path;

const RATE: u32 = 16000;
/// ten seconds at a time, half of them heard before
const SEGMENT: usize = 10 * RATE as usize;
const FRAMES: usize = 1000;
const PER_SECOND: f32 = 100.0;
const LOWEST: u8 = 21;
const KEYS: usize = 88;

pub const FILES: [&str; 1] = ["piano_transcription.onnx"];

pub struct ByteDance {
    model: Model,
}

/// in the order in which the model gives them
#[derive(Default)]
struct Said {
    on: Vec<f32>,
    off: Vec<f32>,
    sounding: Vec<f32>,
    loud: Vec<f32>,
    pedal_off: Vec<f32>,
    pedal: Vec<f32>,
}

impl ByteDance {
    pub fn load(folder: &Path) -> Result<Self, String> {
        Ok(ByteDance { model: Model::load_file(folder.join(FILES[0])).map_err(|e| format!("{}: {e}", FILES[0]))? })
    }

    pub fn listen(&self, sound: &Sound, tell: Tell) -> Result<Option<Heard>, String> {
        let mut x = sound.mono_at(RATE);
        x.resize(x.len().div_ceil(SEGMENT) * SEGMENT, 0.0);
        let starts: Vec<usize> = (0..=x.len() - SEGMENT).step_by(SEGMENT / 2).collect();
        let mut said = Said::default();
        for (i, start) in starts.iter().enumerate() {
            if !tell(i as f32 / starts.len() as f32) {
                return Ok(None);
            }
            let part = NdTensor::from_data([1, SEGMENT], x[*start..][..SEGMENT].to_vec());
            let answers = self.model.run([(self.model.input_ids()[0], part.into())].into(), self.model.output_ids(), None).map_err(|e| format!("the model failed: {e}"))?;
            // the middle of each is what it is surest of
            let quarter = FRAMES / 4;
            let kept = if i == 0 { 0 } else { quarter }..if i + 1 == starts.len() { FRAMES } else { 3 * quarter };
            let all = [Some((&mut said.on, KEYS)), Some((&mut said.off, KEYS)), Some((&mut said.sounding, KEYS)), Some((&mut said.loud, KEYS)), None, Some((&mut said.pedal_off, 1)), Some((&mut said.pedal, 1))];
            if answers.len() != all.len() {
                return Err("the model answered something else".into());
            }
            for (answer, all) in answers.into_iter().zip(all) {
                let Some((all, wide)) = all else { continue };
                let answer: Tensor<f32> = answer.try_into().map_err(|_| "the model answered something else")?;
                if answer.shape() != [1, FRAMES + 1, wide] {
                    return Err("the model answered something else".into());
                }
                all.extend(&answer.to_vec()[kept.start * wide..kept.end * wide]);
            }
        }
        Ok(Some(said.read()))
    }
}

/// Where a curve has its peaks, and how far beside the frame each one is.
fn peaks(x: &[f32], least: f32, reach: usize) -> Vec<Option<f32>> {
    let mut out = vec![None; x.len()];
    for n in reach..x.len().saturating_sub(reach) {
        let rises = (0..reach).all(|i| x[n - i] >= x[n - i - 1] && x[n + i] >= x[n + i + 1]);
        if x[n] > least && rises {
            let (before, after) = (x[n - 1], x[n + 1]);
            let lower = if before > after { after } else { before };
            out[n] = Some(if x[n] > lower { (after - before) / (x[n] - lower) / 2.0 } else { 0.0 });
        }
    }
    out
}

impl Said {
    fn read(&self) -> Heard {
        let mut heard = Heard::default();
        for key in 0..KEYS {
            let column = |all: &[f32]| all.iter().skip(key).step_by(KEYS).copied().collect::<Vec<_>>();
            let (on, off) = (peaks(&column(&self.on), 0.3, 2), peaks(&column(&self.off), 0.3, 4));
            for (begin, end, shift) in held(&on, &off, &column(&self.sounding)) {
                let loud = (self.loud[begin * KEYS + key] * 128.0) as u8;
                let start = (begin as f32 + on[begin].unwrap_or(0.0)) / PER_SECOND;
                let stop = (end as f32 + shift) / PER_SECOND;
                heard.notes.push(Note { on: start.max(0.0), off: stop.max(start + 0.01), pitch: LOWEST + key as u8, loud: loud.clamp(1, 127) });
            }
        }
        heard.sustain = pedalled(&self.pedal, &peaks(&self.pedal_off, 0.2, 4));
        heard.sorted()
    }
}

/// from which frame to which a key was down, and how far beside the last one
fn held(on: &[Option<f32>], off: &[Option<f32>], sounding: &[f32]) -> Vec<(usize, usize, f32)> {
    /// it can't go on for longer than this
    const LONGEST: usize = 600;
    let mut out = Vec::new();
    let (mut begin, mut gone, mut let_go): (Option<usize>, Option<usize>, Option<usize>) = (None, None, None);
    for i in 0..on.len() {
        if on[i].is_some() {
            // struck again before it was let go
            if let Some(b) = begin {
                out.push((b, i.saturating_sub(1), 0.0));
                (gone, let_go) = (None, None);
            }
            begin = Some(i);
        }
        let Some(b) = begin.filter(|b| i > *b) else { continue };
        if sounding[i] <= 0.1 {
            gone = gone.or(Some(i));
        }
        if off[i].is_some() {
            let_go = let_go.or(Some(i));
        }
        let end = match (gone, let_go) {
            (Some(gone), Some(let_go)) if let_go - b > gone - let_go => Some(let_go),
            (Some(gone), _) => Some(gone),
            _ if i - b >= LONGEST || i + 1 == on.len() => Some(i),
            _ => None,
        };
        if let Some(end) = end {
            out.push((b, end, off[end].unwrap_or(0.0)));
            (begin, gone, let_go) = (None, None, None);
        }
    }
    out
}

fn pedalled(down: &[f32], off: &[Option<f32>]) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let (mut begin, mut gone): (Option<usize>, Option<usize>) = (None, None);
    for i in 1..down.len() {
        if begin.is_none() && down[i] >= 0.5 && down[i] > down[i - 1] {
            begin = Some(i);
        }
        let Some(b) = begin.filter(|b| i > *b) else { continue };
        if down[i] <= 0.5 {
            gone = gone.or(Some(i));
        }
        let end = if off[i].is_some() { Some(i) } else { gone.filter(|gone| i - gone >= 10) };
        if let Some(end) = end {
            out.push((b as f32 / PER_SECOND, (end as f32 + off[end].unwrap_or(0.0)) / PER_SECOND));
            (begin, gone) = (None, None);
        }
    }
    if let Some(b) = begin {
        out.push((b as f32 / PER_SECOND, down.len() as f32 / PER_SECOND));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_peak_lies_between_frames() {
        let x = [0.0, 0.0, 0.15, 0.30, 0.40, 0.35, 0.20, 0.05, 0.0, 0.0];
        let got = peaks(&x, 0.3, 2);
        assert_eq!(got.iter().filter(|p| p.is_some()).count(), 1);
        assert!((got[4].unwrap() - 0.25).abs() < 1e-5, "{:?}", got[4]);
    }

    #[test]
    fn a_key_struck_again_was_let_go_in_between() {
        let mut on = vec![None; 40];
        (on[5], on[20]) = (Some(0.0), Some(0.0));
        let mut off = vec![None; 40];
        off[30] = Some(0.25);
        let sounding: Vec<f32> = (0..40).map(|i| if (5..32).contains(&i) { 0.9 } else { 0.0 }).collect();
        assert_eq!(held(&on, &off, &sounding), [(5, 19, 0.0), (20, 30, 0.25)]);
    }
}
