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
/// `auto_hands` says which hands the sequencer strikes itself — in the
/// practice modes your hands are yours, and only the backing plays.
pub fn build_events(score: &Score, rate: u32, auto_hands: (bool, bool)) -> Vec<SeqEvent> {
    let mut events = Vec::with_capacity(score.notes.len() * 2);
    for n in &score.notes {
        let auto = match n.hand {
            crate::midi::Hand::L => auto_hands.0,
            crate::midi::Hand::R => auto_hands.1,
        };
        if !auto {
            continue;
        }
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

/// one metronome tick: when, and whether it is the beat's first
#[derive(Clone, Copy)]
pub struct Click {
    pub frame: u64,
    pub accent: bool,
}

/// the metronome marks every beat, accented on the bar —
/// built from the score's time signature, in song time
pub fn build_clicks(score: &Score, rate: u32) -> Vec<Click> {
    let measure = score.measure_ticks().max(1);
    let beats = score.time_sig.0.max(1) as u64;
    let beat_ticks = measure / beats.max(1);
    if beat_ticks == 0 {
        return Vec::new();
    }
    let end_tick = score.notes.iter().map(|n| n.tick_off).max().unwrap_or(0) + measure;
    let mut clicks = Vec::new();
    let mut tick = 0u64;
    while tick <= end_tick {
        let on_bar = tick % measure == 0;
        clicks.push(Click {
            frame: (score.tick_seconds(tick) as f64 * rate as f64).round() as u64,
            accent: on_bar,
        });
        tick += beat_ticks;
    }
    clicks
}

pub enum Command {
    Play,
    Pause,
    /// jump to this position in seconds
    Seek(f32),
    /// replace the song; also seeks to zero and stops sound
    SetEvents(Vec<SeqEvent>),
    /// replace the events without moving the clock — the practised hands
    /// change mid-song and the music must not notice
    SwapEvents(Vec<SeqEvent>),
    /// replace the metronome's plan
    SetClicks(Vec<Click>),
    /// a key the player just pressed or released, sounded as it arrives
    LiveNote { on: bool, pitch: u8, vel: u8 },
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
    /// how fast song time flows, 1.0 at the written speed
    tempo: AtomicU32,
    /// the position may not pass this frame — melody practice holds the
    /// music here until your fingers find it. u64::MAX means free-flowing
    hold: AtomicU64,
    metronome: AtomicBool,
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
    pub fn tempo(&self) -> f32 {
        f32::from_bits(self.tempo.load(Ordering::Relaxed))
    }
    pub fn hold_frame(&self) -> u64 {
        self.hold.load(Ordering::Relaxed)
    }
    /// is the music frozen, waiting for you
    pub fn is_held(&self) -> bool {
        self.playing.load(Ordering::Relaxed) && self.frames.load(Ordering::Relaxed) >= self.hold.load(Ordering::Relaxed)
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
            tempo: AtomicU32::new(1.0f32.to_bits()),
            hold: AtomicU64::new(u64::MAX),
            metronome: AtomicBool::new(false),
        });

        let (tx, rx) = mpsc::channel::<Command>();
        let events_shared: Arc<RwLock<Arc<Vec<SeqEvent>>>> = Arc::new(RwLock::new(Arc::new(Vec::new())));
        let clicks_shared: Arc<RwLock<Arc<Vec<Click>>>> = Arc::new(RwLock::new(Arc::new(Vec::new())));

        let mut settings = SynthesizerSettings::new(rate as i32);
        settings.maximum_polyphony = 128;
        let mut synth = Synthesizer::new(&sound_font, &settings).map_err(|e| e.to_string())?;

        let stream = {
            let clock = clock.clone();
            let events_shared = events_shared.clone();
            let clicks_shared = clicks_shared.clone();
            let err_clock = clock.clone();
            device
                .build_output_stream(
                    &cpal::StreamConfig {
                        channels: channels as u16,
                        sample_rate: cpal::SampleRate(rate),
                        buffer_size: cpal::BufferSize::Default,
                    },
                    move |out: &mut [f32], _| {
                        render_callback(out, channels, &mut synth, &rx, &events_shared, &clicks_shared, &clock);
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
        self.send(Command::SetEvents(build_events(score, self.clock.rate, (true, true))));
        self.send(Command::SetClicks(build_clicks(score, self.clock.rate)));
    }

    /// replace the events mid-song, choosing which hands the sequencer
    /// strikes — the practice engine calls this when your assignment changes
    pub fn set_auto_hands(&self, score: &Score, auto_hands: (bool, bool)) {
        self.send(Command::SwapEvents(build_events(score, self.clock.rate, auto_hands)));
    }

    /// a key from your fingers, sounded the moment it arrives
    pub fn live_note(&self, on: bool, pitch: u8, vel: u8) {
        self.send(Command::LiveNote { on, pitch, vel });
    }

    /// how fast song time flows; 0.5 is half speed
    pub fn set_tempo(&self, tempo: f32) {
        self.clock.tempo.store(tempo.clamp(0.2, 2.0).to_bits(), Ordering::Relaxed);
    }

    /// hold the music at this song-time frame, or set u64::MAX to flow free
    pub fn set_hold_frame(&self, frame: u64) {
        self.clock.hold.store(frame, Ordering::Relaxed);
    }

    /// song seconds to the frame the clock counts in
    pub fn frame_of(&self, seconds: f32) -> u64 {
        (seconds.max(0.0) as f64 * self.clock.rate as f64).round() as u64
    }

    pub fn set_metronome(&self, on: bool) {
        self.clock.metronome.store(on, Ordering::Relaxed);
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
    clicks_shared: &Arc<RwLock<Arc<Vec<Click>>>>,
    clock: &Clock,
) {
    // song time is counted in frames but moves fractionally: at half speed a
    // real second carries the music half as far
    let mut position = clock.frames.load(Ordering::Relaxed) as f64;
    let mut playing = clock.playing.load(Ordering::Relaxed);
    let mut volume = clock.volume();
    let tempo = clock.tempo();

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
                position = (seconds as f64 * clock.rate as f64).round();
                synth.note_off_all(true);
                clock.frames.store(position as u64, Ordering::Relaxed);
            }
            Command::SetEvents(new_events) => {
                if let Ok(mut guard) = events_shared.write() {
                    *guard = Arc::new(new_events);
                }
                synth.reset();
                position = 0.0;
                clock.frames.store(0, Ordering::Relaxed);
            }
            Command::SwapEvents(new_events) => {
                if let Ok(mut guard) = events_shared.write() {
                    *guard = Arc::new(new_events);
                }
            }
            Command::SetClicks(new_clicks) => {
                if let Ok(mut guard) = clicks_shared.write() {
                    *guard = Arc::new(new_clicks);
                }
            }
            Command::LiveNote { on, pitch, vel } => {
                if on {
                    synth.note_on(0, pitch as i32, vel.max(1) as i32);
                } else {
                    synth.note_off(0, pitch as i32);
                }
            }
            Command::SetVolume(v) => {
                clock.volume.store(v.to_bits(), Ordering::Relaxed);
                volume = v;
            }
        }
    }

    let events = events_shared.read().map(|e| e.clone()).unwrap_or_default();
    let clicks = clicks_shared.read().map(|c| c.clone()).unwrap_or_default();
    let metronome = clock.metronome.load(Ordering::Relaxed);
    let mut cursor = events.partition_point(|e| (e.frame as f64) < position);
    let mut click_cursor = clicks.partition_point(|c| (c.frame as f64) < position);
    let hold = clock.hold.load(Ordering::Relaxed) as f64;
    let frames_in_buf = out.len() / channels;
    let mut done = 0usize;
    let mut left = [0f32; 1024];
    let mut right = [0f32; 1024];

    while done < frames_in_buf {
        let remaining = frames_in_buf - done;
        let mut chunk = remaining.min(1024);

        let flowing = playing && position < hold;
        if flowing {
            // fire everything due right now, then render exactly up to the next
            // event so every note starts on its own sample
            while cursor < events.len() && (events[cursor].frame as f64) <= position {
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
            while metronome && click_cursor < clicks.len() && (clicks[click_cursor].frame as f64) <= position {
                let c = clicks[click_cursor];
                // wood blocks on the percussion channel: high for the bar, low for the beat
                let (pitch, vel) = if c.accent { (76, 88) } else { (77, 58) };
                synth.note_on(9, pitch, vel);
                click_cursor += 1;
            }
            if cursor < events.len() {
                let dist = (events[cursor].frame as f64 - position).ceil().max(1.0) as usize;
                chunk = chunk.min(dist);
            }
            // never flow past the hold — render the sound but freeze the clock
            let room = (hold - position).max(0.0);
            let want = chunk as f64 * tempo as f64;
            if want > room {
                chunk = (room / tempo as f64).floor().max(0.0) as usize;
            }
        }
        if chunk == 0 {
            // frozen at the hold: keep rendering so ringing notes decay
            // naturally, but the clock does not move
            chunk = remaining.min(1024);
            synth.render(&mut left[..chunk], &mut right[..chunk]);
            for (i, (&l, &r)) in left.iter().zip(right.iter()).take(chunk).enumerate() {
                let base = (done + i) * channels;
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
            continue;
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
        if flowing {
            position = (position + chunk as f64 * tempo as f64).min(hold);
        }
    }

    clock.frames.store(position as u64, Ordering::Relaxed);
}

#[cfg(test)]
mod click_tests {
    use super::*;
    use crate::midi::{Note, Hand, Score};

    #[test]
    fn clicks_mark_every_beat() {
        let score = Score {
            notes: vec![Note { t: 0.0, d: 4.0, s: 4.0, p: 60, v: 0.8, hand: Hand::R, track: 0, tick_on: 0, tick_off: 1920, finger: None }],
            division: 480,
            tempo_map: vec![(0, 500_000)], // 120bpm — a quarter is half a second
            key_sig: 0,
            time_sig: (4, 2),              // 4/4 — the bar is 2 seconds here
            track_names: vec![],
            duration: 4.0,
        };
        let clicks = build_clicks(&score, 48000);
        assert!(!clicks.is_empty());
        // a beat every half second: the first at zero, accented on the bar
        assert_eq!(clicks[0].frame, 0);
        assert!(clicks[0].accent);
        assert!((clicks[1].frame as f64 / 48000.0 - 0.5).abs() < 0.01);
        assert!(!clicks[1].accent);
        // the fifth click is the next bar — accented again
        assert!(clicks[4].accent);
    }
}
