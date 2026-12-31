//! Reads a recording, whatever kind of file it is in, at the rate a model wants.

use std::fs::File;
use std::path::Path;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatReader, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::StandardTag;

/// more than this at once would fill the memory of a small computer
const LONGEST_MINUTES: usize = 30;

#[derive(Default)]
pub struct Sound {
    pub rate: u32,
    /// one of them for mono, two for stereo
    pub channels: Vec<Vec<f32>>,
    pub title: Option<String>,
    pub artist: Option<String>,
}

pub fn read(path: &Path) -> Result<Sound, String> {
    let file = File::open(path).map_err(|_| "it couldn't be opened".to_string())?;
    let mut hint = Hint::new();
    if let Some(ending) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ending);
    }
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let unknown = |_| "it isn't a kind of recording this can read".to_string();
    let mut format = symphonia::default::get_probe().probe(&hint, stream, Default::default(), Default::default()).map_err(unknown)?;
    let track = format.default_track(TrackType::Audio).ok_or("there is no sound in it")?;
    let id = track.id;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("there is no sound in it")?;
    let mut decoder = symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(unknown)?;

    let mut out = Sound::default();
    let mut part: Vec<Vec<f32>> = Vec::new();
    // what comes after a fault in the file is lost, not what came before it
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != id {
            continue;
        }
        let heard = match decoder.decode(&packet) {
            Ok(heard) => heard,
            Err(Error::IoError(_) | Error::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let rate = heard.spec().rate();
        if out.channels.is_empty() {
            out.rate = rate;
            out.channels = vec![Vec::new(); heard.num_planes().clamp(1, 2)];
        }
        if rate != out.rate || heard.num_planes() < out.channels.len() {
            continue;
        }
        heard.copy_to_vecs_planar(&mut part);
        for (all, new) in out.channels.iter_mut().zip(&part) {
            all.extend(new);
        }
        if out.channels[0].len() > LONGEST_MINUTES * 60 * rate as usize {
            return Err(format!("it is longer than {LONGEST_MINUTES} minutes"));
        }
    }
    if out.channels.first().is_none_or(Vec::is_empty) {
        return Err("there is no sound in it".into());
    }
    (out.title, out.artist) = names(format.as_mut());
    Ok(out)
}

/// what the file says it is, and who by
fn names(format: &mut dyn FormatReader) -> (Option<String>, Option<String>) {
    let (mut title, mut artist) = (None, None);
    let mut log = format.metadata();
    loop {
        for tag in log.current().iter().flat_map(|now| &now.media.tags) {
            match &tag.std {
                Some(StandardTag::TrackTitle(name)) => title = Some(name.trim().to_string()),
                Some(StandardTag::Artist(name)) => artist = Some(name.trim().to_string()),
                _ => {}
            }
        }
        if log.pop().is_none() {
            break;
        }
    }
    (title.filter(|t| !t.is_empty()), artist.filter(|a| !a.is_empty()))
}

impl Sound {
    pub fn seconds(&self) -> f32 {
        self.channels[0].len() as f32 / self.rate as f32
    }

    pub fn at(&self, rate: u32) -> Vec<Vec<f32>> {
        self.channels.iter().map(|c| resample(c, self.rate, rate)).collect()
    }

    /// both sides in one
    pub fn mono_at(&self, rate: u32) -> Vec<f32> {
        let n = self.channels.len() as f32;
        let mixed: Vec<f32> = (0..self.channels[0].len()).map(|i| self.channels.iter().map(|c| c[i]).sum::<f32>() / n).collect();
        resample(&mixed, self.rate, rate)
    }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Another rate, with what the new one can't hold filtered out first: each new
/// sample is a weighted sum of the old ones around its moment.
pub fn resample(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return x.to_vec();
    }
    /// zero crossings of the filter on either side
    const REACH: f64 = 32.0;
    let common = gcd(from, to);
    // the moments fall on `up` different places between two old samples
    let (up, down) = ((to / common) as usize, (from / common) as usize);
    let cut = (to as f64 / from as f64).min(1.0) * 0.97;
    let half = (REACH / cut).ceil() as isize;
    let filters: Vec<Vec<f32>> = (0..up)
        .map(|place| {
            let within = place as f64 / up as f64;
            let weights: Vec<f64> = (-half + 1..=half)
                .map(|k| {
                    let t = k as f64 - within;
                    let wave = std::f64::consts::PI * t * cut;
                    let sinc = if wave.abs() < 1e-9 { 1.0 } else { wave.sin() / wave };
                    let edge = (t / half as f64).clamp(-1.0, 1.0) * std::f64::consts::PI;
                    // a Blackman window
                    sinc * (0.42 + 0.5 * edge.cos() + 0.08 * (2.0 * edge).cos())
                })
                .collect();
            let sum: f64 = weights.iter().sum();
            weights.iter().map(|w| (w / sum) as f32).collect()
        })
        .collect();
    let count = (x.len() as u64 * up as u64).div_ceil(down as u64) as usize;
    (0..count)
        .map(|i| {
            let at = i as u64 * down as u64;
            let (first, filter) = ((at / up as u64) as isize - half + 1, &filters[(at % up as u64) as usize]);
            let skip = (-first).clamp(0, filter.len() as isize) as usize;
            let start = (first + skip as isize) as usize;
            filter[skip..].iter().zip(x.get(start..).unwrap_or_default()).map(|(w, s)| w * s).sum()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_rate_keeps_a_note_and_drops_what_it_cannot_hold() {
        let wave = |hz: f64, rate: u32| (0..rate).map(|i| (i as f64 * hz * std::f64::consts::TAU / rate as f64).sin() as f32).collect::<Vec<_>>();
        for (from, to) in [(44100, 16000), (48000, 44100), (22050, 44100)] {
            let (got, want) = (resample(&wave(440.0, from), from, to), wave(440.0, to));
            assert_eq!(got.len(), want.len());
            let off = got.iter().zip(&want).skip(200).take(want.len() - 400).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(off < 2e-3, "{from} to {to}: {off}");
        }
        let loudest = resample(&wave(12_000.0, 44100), 44100, 16000).iter().skip(200).take(15_000).fold(0f32, |m, s| m.max(s.abs()));
        assert!(loudest < 2e-3, "{loudest}");
    }
}
