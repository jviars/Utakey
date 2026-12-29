//! Real-time piano audio: a SoundFont synthesizer driven by a sample-accurate
//! sequencer. The audio thread owns the master clock — the picture reads it,
//! so the two cannot drift apart.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, RwLock};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};

use crate::midi::Score;

/// One moment in the song: a key going down or coming up.
#[derive(Clone, Copy)]
pub struct SeqEvent {
    pub frame: u64,
    pub on: bool,
    pub pitch: u8,
    pub vel: u8,
    /// 0 left, 1 right — a muted hand simply never strikes
    pub hand: u8,
}

/// Build the sequencer events for a score at a given sample rate.
/// The sound follows `s` (how long the note rings), not `d` (how long the key is held).
pub fn build_events(score: &Score, rate: u32) -> Vec<SeqEvent> {
    let mut events = Vec::with_capacity(score.notes.len() * 2);
    for n in &score.notes {
        let on = (n.t as f64 * rate as f64).round() as u64;
        let off = ((n.t + n.s).max(n.t + 0.02) as f64 * rate as f64).round() as u64;
        let hand = match n.hand {
            crate::midi::Hand::L => 0u8,
            crate::midi::Hand::R => 1u8,
        };
        events.push(SeqEvent {
            frame: on,
            on: true,
            pitch: n.p,
            vel: (n.v * 127.0).round().clamp(1.0, 127.0) as u8,
            hand,
        });
        events.push(SeqEvent { frame: off.max(on + 1), on: false, pitch: n.p, vel: 0, hand });
    }
    // at the same moment, let go before striking again
    events.sort_by(|a, b| a.frame.cmp(&b.frame).then((!a.on).cmp(&(!b.on))));
    events
}

pub enum Command {
    Play,
    Pause,
    /// jump to this position in seconds
    Seek(f32),
    /// replace the song; also seeks to zero and stops sound
    SetEvents(Vec<SeqEvent>),
    SetVolume(f32),
}

/// The shared clock. Everything visual is timed from this.
pub struct Clock {
    frames: AtomicU64,
    pub rate: u32,
    playing: AtomicBool,
    volume: AtomicU32,
    /// bit 0: left hand muted, bit 1: right hand muted
    mute: AtomicU32,
}

impl Clock {
    pub fn seconds(&self) -> f32 {
        self.frames.load(Ordering::Relaxed) as f32 / self.rate as f32
    }
    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }
    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed))
    }
    pub fn muted(&self, hand: u8) -> bool {
        self.mute.load(Ordering::Relaxed) & (1 << hand) != 0
    }
}

pub struct AudioEngine {
    pub clock: Arc<Clock>,
    commands: mpsc::Sender<Command>,
    #[allow(dead_code)]
    stream: cpal::Stream,
}

impl AudioEngine {
    /// Open the default output device and start rendering. The stream lives
    /// as long as the engine does.
    pub fn new(sound_font: Arc<SoundFont>) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or("no audio output device")?;
        let default_config = device.default_output_config().map_err(|e| e.to_string())?;
        let rate = default_config.sample_rate().0;
        let channels = default_config.channels() as usize;

        let clock = Arc::new(Clock {
            frames: AtomicU64::new(0),
            rate,
            playing: AtomicBool::new(false),
            volume: AtomicU32::new(0.8f32.to_bits()),
            mute: AtomicU32::new(0),
        });

        let (tx, rx) = mpsc::channel::<Command>();
        let events_shared: Arc<RwLock<Arc<Vec<SeqEvent>>>> = Arc::new(RwLock::new(Arc::new(Vec::new())));

        let mut settings = SynthesizerSettings::new(rate as i32);
        settings.maximum_polyphony = 128;
        let mut synth = Synthesizer::new(&sound_font, &settings).map_err(|e| e.to_string())?;

        let stream = {
            let clock = clock.clone();
            let events_shared = events_shared.clone();
            let err_clock = clock.clone();
            device
                .build_output_stream(
                    &cpal::StreamConfig {
                        channels: channels as u16,
                        sample_rate: cpal::SampleRate(rate),
                        buffer_size: cpal::BufferSize::Default,
                    },
                    move |out: &mut [f32], _| {
                        render_callback(out, channels, &mut synth, &rx, &events_shared, &clock);
                    },
                    move |e| {
                        eprintln!("audio stream error: {e}");
                        err_clock.playing.store(false, Ordering::Relaxed);
                    },
                    None,
                )
                .map_err(|e| e.to_string())?
        };
        stream.play().map_err(|e| e.to_string())?;
        // keep the events handle for song swaps
        Ok(AudioEngine { clock, commands: tx, stream })
    }

    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }

    pub fn play(&self) {
        self.send(Command::Play);
    }
    pub fn pause(&self) {
        self.send(Command::Pause);
    }
    pub fn toggle(&self) {
        if self.clock.is_playing() {
            self.pause();
        } else {
            self.play();
        }
    }
    pub fn seek(&self, seconds: f32) {
        self.send(Command::Seek(seconds.max(0.0)));
    }
    pub fn set_song(&self, score: &Score) {
        self.send(Command::SetEvents(build_events(score, self.clock.rate)));
    }
    pub fn set_volume(&self, v: f32) {
        self.send(Command::SetVolume(v));
    }
    /// mute bits: bit 0 left hand, bit 1 right hand
    pub fn set_mute_mask(&self, mask: u32) {
        self.clock.mute.store(mask, Ordering::Relaxed);
    }
}

fn render_callback(
    out: &mut [f32],
    channels: usize,
    synth: &mut Synthesizer,
    rx: &mpsc::Receiver<Command>,
    events_shared: &Arc<RwLock<Arc<Vec<SeqEvent>>>>,
    clock: &Clock,
) {
    let mut position = clock.frames.load(Ordering::Relaxed);
    let mut playing = clock.playing.load(Ordering::Relaxed);
    let mut volume = clock.volume();

    while let Ok(command) = rx.try_recv() {
        match command {
            Command::Play => {
                playing = true;
                clock.playing.store(true, Ordering::Relaxed);
            }
            Command::Pause => {
                playing = false;
                clock.playing.store(false, Ordering::Relaxed);
                synth.note_off_all(false);
            }
            Command::Seek(seconds) => {
                position = (seconds as f64 * clock.rate as f64).round() as u64;
                synth.note_off_all(true);
                clock.frames.store(position, Ordering::Relaxed);
            }
            Command::SetEvents(new_events) => {
                if let Ok(mut guard) = events_shared.write() {
                    *guard = Arc::new(new_events);
                }
                synth.reset();
                position = 0;
                clock.frames.store(0, Ordering::Relaxed);
            }
            Command::SetVolume(v) => {
                clock.volume.store(v.to_bits(), Ordering::Relaxed);
                volume = v;
            }
        }
    }

    let events = events_shared.read().map(|e| e.clone()).unwrap_or_default();
    let mut cursor = events.partition_point(|e| e.frame < position);
    let frames_in_buf = out.len() / channels;
    let mut done = 0usize;
    let mut left = [0f32; 1024];
    let mut right = [0f32; 1024];

    while done < frames_in_buf {
        let remaining = frames_in_buf - done;
        let mut chunk = remaining.min(1024);

        if playing {
            // fire everything due right now, then render exactly up to the next
            // event so every note starts on its own sample
            while cursor < events.len() && events[cursor].frame <= position {
                let e = events[cursor];
                if e.on {
                    if !clock.muted(e.hand) {
                        synth.note_on(0, e.pitch as i32, e.vel as i32);
                    }
                } else {
                    synth.note_off(0, e.pitch as i32);
                }
                cursor += 1;
            }
            if cursor < events.len() {
                chunk = chunk.min((events[cursor].frame - position).max(1) as usize);
            }
        }

        synth.render(&mut left[..chunk], &mut right[..chunk]);
        for (i, (&l, &r)) in left.iter().zip(right.iter()).take(chunk).enumerate() {
            let base = (done + i) * channels;
            // tanh is a gentle clipper: linear when quiet, never cracks when loud
            let l = (l * volume).tanh();
            let r = (r * volume).tanh();
            if channels >= 2 {
                out[base] = l;
                out[base + 1] = r;
                for c in 2..channels {
                    out[base + c] = 0.0;
                }
            } else {
                out[base] = (l + r) * 0.5;
            }
        }
        done += chunk;
        if playing {
            position += chunk as u64;
        }
    }

    clock.frames.store(position, Ordering::Relaxed);
}
