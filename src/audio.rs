//! Real-time piano audio: a SoundFont synthesizer driven by a sample-accurate
//! sequencer. The audio thread owns the master clock — the picture reads it,
//! so the two cannot drift apart.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, LazyLock};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rustysynth::{Preset, SoundFont, Synthesizer, SynthesizerSettings};

use crate::cover::{is_pedalled, Cover, Easing};
use crate::input::{Dial, Input};
use crate::lift::Lift;
use crate::midi::Score;
use crate::pedal::{all_or_nothing, down_for, lifted, rings_for, rings_until, steps, Foot, TOUCHES};
use crate::reverb::{Answer, Reverb, Room, Tone, NOTHING};
use crate::strings::Strings;
use crate::wire::Wire;

/// One moment in the song: a key going down or coming up.
#[derive(Clone, Copy, Default)]
pub struct SeqEvent {
    pub frame: u64,
    pub on: bool,
    pub pitch: u8,
    pub vel: u8,
    /// 0 left, 1 right — a muted hand simply never strikes. 2 is a recording
    /// of your own, played along with them
    pub hand: u8,
    /// struck with the soft pedal down
    pub soft: bool,
}

/// everything there is to strike, and what the foot and the clock do meanwhile
#[derive(Clone, Default)]
pub struct Part {
    pub events: Vec<SeqEvent>,
    /// where the sustain pedal goes, for the strings that hum along with it.
    /// How long each note sounds because of it is in the events already
    pub pedal: Vec<(u64, u8)>,
    pub easing: Easing,
}

/// how a piece is played
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Manner {
    /// Do the pedals of the piece hold its notes, and soften them? Without
    /// them a note stops with its key
    pub pedal: bool,
    /// a pedal that is written halfway down holds them for a while
    pub half: bool,
    /// what makes up for a piece that is written too softly to hear
    pub lift: Lift,
    /// what somebody who plays it adds
    pub cover: Cover,
}

impl Manner {
    pub const WRITTEN: Manner = Manner { pedal: true, half: false, lift: Lift::NONE, cover: Cover::NONE };
}

/// How the piano itself sounds, whatever is played on it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Voicing {
    /// how bright it is, -1 to 1, and 0 as it was recorded
    pub tone: f32,
    /// what it stands in, and how much of that is heard, 0 to 1
    pub room: Room,
    pub reverb: f32,
    pub answer: Answer,
    /// how much the other strings hum along while the pedal is down, 0 to 1
    pub strings: f32,
    /// how much rounder a note is that is struck with the soft pedal, 0 to 1
    pub felt: f32,
}

impl Voicing {
    /// nothing but the recording
    pub const BARE: Voicing = Voicing { tone: 0.0, room: Room::None, reverb: 0.0, answer: Answer::PLAIN, strings: 0.0, felt: 0.0 };
}

/// the hand a recording counts as
const RECORDING: u8 = 2;
/// the channel each of the three sounds on
const VOICES: [i32; 3] = [0, 1, 4];

/// Build the sequencer events for a score at a given sample rate.
/// The sound follows `s` (how long the note rings), not `d` (how long the key is held).
/// `auto_hands` says which hands the sequencer strikes itself — in the
/// practice modes your hands are yours, and only the backing plays.
pub fn build_part(score: &Score, rate: u32, auto_hands: (bool, bool), manner: &Manner) -> Part {
    let frame = |seconds: f32| (seconds.max(0.0) as f64 * rate as f64).round() as u64;
    let played = manner.cover.play(score);
    // the foot that is written, or one that is added where there is none
    let foot: Foot = if !played.pedal.is_empty() {
        steps(played.pedal, down_for(manner.cover.pedal))
    } else if !manner.pedal {
        Foot::new()
    } else if manner.half {
        score.pedal.clone()
    } else {
        all_or_nothing(&score.pedal)
    };
    let added = !is_pedalled(score) && !foot.is_empty();
    let mut events = Vec::with_capacity(score.notes.len() * 2);
    // when each key is struck next, going through them from behind
    let mut again = [u64::MAX; 128];
    for (n, (louder, later)) in score.notes.iter().zip(&played.notes).rev() {
        let auto = match n.hand {
            crate::midi::Hand::L => auto_hands.0,
            crate::midi::Hand::R => auto_hands.1,
        };
        if !auto {
            continue;
        }
        // it never comes so late that nothing of it is left
        let on = frame(n.t + later.min(n.d * 0.3));
        let rings = match (manner.pedal, manner.half) {
            _ if added => (rings_until(&foot, n.t + n.d, score.duration) - n.t).max(n.d),
            (true, true) => n.half.unwrap_or(n.s),
            (true, false) => n.s,
            (false, _) => n.d,
        };
        let soft = manner.pedal && n.soft;
        let softly = if soft { crate::midi::SOFTLY } else { 1.0 };
        let off = ((n.t + rings).max(n.t + 0.02) as f64 * rate as f64).round() as u64;
        // a key can't be let go after it is struck again
        let next = std::mem::replace(&mut again[n.p as usize & 127], on);
        let hand = match n.hand {
            crate::midi::Hand::L => 0u8,
            crate::midi::Hand::R => 1u8,
        };
        events.push(SeqEvent {
            frame: on,
            on: true,
            pitch: n.p,
            vel: (manner.lift.apply(n.v) * softly * louder * 127.0).round().clamp(1.0, 127.0) as u8,
            hand,
            soft,
        });
        events.push(SeqEvent { frame: off.min(next).max(on + 1), on: false, pitch: n.p, vel: 0, hand, soft: false });
    }
    events.reverse();
    in_order(&mut events);
    Part { events, pedal: foot.iter().map(|(at, down)| (frame(*at), *down)).collect(), easing: played.easing }
}

/// only what is struck
pub fn build_events(score: &Score, rate: u32, auto_hands: (bool, bool), manner: &Manner) -> Vec<SeqEvent> {
    build_part(score, rate, auto_hands, manner).events
}

/// at the same moment, let go before striking again: the other way round the
/// new note would be over as soon as it began
fn in_order(events: &mut [SeqEvent]) {
    events.sort_by_key(|e| (e.frame, e.on));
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
    let mut clicks = Vec::new();
    for bar in score.all_bars() {
        let beat = (score.full_bar(bar.time_sig) / bar.time_sig.0.max(1) as u64).max(1);
        for tick in (0..bar.length).step_by(beat as usize) {
            clicks.push(Click { frame: (score.tick_seconds(bar.tick + tick) as f64 * rate as f64).round() as u64, accent: tick == 0 });
        }
    }
    clicks
}

/// each hand sounds on its own channel, and so do your fingers, so letting go
/// of a key in one never cuts off the same key in another
const LIVE_CHANNEL: i32 = 2;
/// the notes extensions play
const EXTRA_CHANNEL: i32 = 3;
/// percussion, for the metronome
const DRUM_CHANNEL: i32 = 9;

/// A bar of clicks before the music starts. Lengths are in frames of the song,
/// so a slow practice speed counts slowly too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lead {
    /// how many beats there are in a bar
    pub beats: u32,
    pub beat: f64,
    /// the beat of the bar the music starts in, counted from 0, and how far
    /// into it. The clicks fall where the beats of the bar before would
    pub at: u32,
    pub into: f64,
}

impl Lead {
    pub fn length(&self) -> f64 {
        self.beats as f64 * self.beat + self.into
    }

    /// which beat of the bar is being counted when this much is left, from 1
    pub fn counted(&self, left: f64) -> u32 {
        let still = ((left - self.into) / self.beat - 0.001).ceil().clamp(0.0, self.beats as f64) as u32;
        (self.at + self.beats - still) % self.beats + 1
    }
}

/// a stretch of the song that goes round and round
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loop {
    pub from: u64,
    pub to: u64,
    /// counted before each time round but the first
    pub lead: Option<Lead>,
}

pub enum Command {
    /// from where it stands, after the clicks if there are any
    Play(Option<Lead>),
    Pause,
    /// jump to this frame; the number says which jump it is
    Seek { frame: u64, jump: u64 },
    /// replace the song; also goes back to zero and stops all sound
    SetSong { part: Part, clicks: Vec<Click>, end: u64, jump: u64 },
    /// replace the events without moving the clock: the practised hands
    /// change mid-song and the music must not notice
    SwapPart(Part),
    /// the same for a song that is being worked on: all of it may be different,
    /// and still it plays on from where it is
    ChangeSong { part: Part, clicks: Vec<Click>, end: u64 },
    /// a key the player just pressed or released, sounded as it arrives
    LiveNote { on: bool, pitch: u8, vel: u8 },
    /// the sustain pedal, 0 up to 127 all the way down
    LivePedal(u8),
    /// the pedal in the middle: it holds the keys that are down as it goes down
    LiveSostenuto(bool),
    /// the soft pedal. How hard the keys are struck knows about it already
    LiveSoft(u8),
    LiveDial(Dial, u8),
    LiveBend(i16),
    /// let go of everything the player is holding, the pedals too
    LiveOff,
    Loop(Option<Loop>),
    /// notes that have nothing to do with the song, in frames from now
    Extra(Vec<SeqEvent>),
    ExtraOff,
    /// another piano. The old one is handed back, to be taken apart where
    /// nobody is waiting for sound
    Sound(Box<Keys>, mpsc::Sender<Box<Keys>>),
    Voice(Voicing),
    /// Play on the piano at the end of this wire, or here again. What was there
    /// before is handed back too
    Wire(Option<Wire>, mpsc::Sender<Option<Wire>>),
}

/// The shared clock. Everything visual is timed from this.
pub struct Clock {
    /// song position in frames, as the bits of an f64: at half speed a frame
    /// of sound moves the song by half a frame, and that half must not be lost
    position: AtomicU64,
    pub rate: u32,
    playing: AtomicBool,
    volume: AtomicU32,
    /// bit 0: left hand muted, bit 1: right hand muted
    mute: AtomicU32,
    /// how fast song time flows, 1.0 at the written speed
    tempo: AtomicU32,
    /// the position may not pass this frame: melody practice holds the
    /// music here until your fingers find it. u64::MAX means free-flowing
    hold: AtomicU64,
    metronome: AtomicBool,
    /// how much of the count-in is left, in frames of the song as an f64
    lead: AtomicU64,
    /// how many times a loop has gone round. Told after the position, so who
    /// has seen a new lap reads a position from that lap
    laps: AtomicU64,
    /// jumps asked for and jumps the audio thread has made. While they differ
    /// the clock answers with where it is going, not where it was, so nobody
    /// ever reads the old song's position after opening a new one
    jumps_asked: AtomicU64,
    jumps_made: AtomicU64,
    jump_target: AtomicU64,
    /// When the sound that is playing was asked for, where the song was then,
    /// and how fast it was going. For what happens between two buffers
    asked: AtomicU64,
    asked_at: AtomicU64,
    flow: AtomicU32,
    /// how long after that it is heard, in seconds
    latency: AtomicU32,
}

/// nanoseconds since a while before the app began, and never 0
fn nanos(when: Instant) -> u64 {
    static LONG_AGO: LazyLock<Instant> = LazyLock::new(|| {
        let now = Instant::now();
        now.checked_sub(Duration::from_secs(60)).unwrap_or(now)
    });
    when.saturating_duration_since(*LONG_AGO).as_nanos() as u64 + 1
}

impl Clock {
    fn new(rate: u32) -> Self {
        Clock {
            position: AtomicU64::new(0f64.to_bits()),
            rate,
            playing: AtomicBool::new(false),
            volume: AtomicU32::new(0.8f32.to_bits()),
            mute: AtomicU32::new(0),
            tempo: AtomicU32::new(1.0f32.to_bits()),
            hold: AtomicU64::new(u64::MAX),
            metronome: AtomicBool::new(false),
            lead: AtomicU64::new(0f64.to_bits()),
            laps: AtomicU64::new(0),
            jumps_asked: AtomicU64::new(0),
            jumps_made: AtomicU64::new(0),
            jump_target: AtomicU64::new(0),
            asked: AtomicU64::new(0),
            asked_at: AtomicU64::new(0f64.to_bits()),
            flow: AtomicU32::new(0f32.to_bits()),
            latency: AtomicU32::new(0f32.to_bits()),
        }
    }
    fn frames(&self) -> f64 {
        if self.jumps_made.load(Ordering::Acquire) != self.jumps_asked.load(Ordering::Relaxed) {
            return self.jump_target.load(Ordering::Relaxed) as f64;
        }
        f64::from_bits(self.position.load(Ordering::Relaxed))
    }
    pub fn seconds(&self) -> f32 {
        (self.frames() / self.rate as f64) as f32
    }
    /// Where the song was at a moment just past. The position moves in steps the
    /// size of a buffer, too coarse to write down when a key was struck.
    pub fn seconds_at(&self, when: Instant) -> f32 {
        let now = self.seconds();
        if self.jumps_made.load(Ordering::Acquire) != self.jumps_asked.load(Ordering::Relaxed) {
            return now;
        }
        for _ in 0..4 {
            let asked = self.asked.load(Ordering::Acquire);
            let (from, flow) = (f64::from_bits(self.asked_at.load(Ordering::Acquire)), f32::from_bits(self.flow.load(Ordering::Acquire)));
            if asked == 0 || asked != self.asked.load(Ordering::Acquire) {
                continue;
            }
            let since = (nanos(when) as f64 - asked as f64) / 1e9;
            let at = from / self.rate as f64 + since.max(-0.2) * flow as f64;
            return (at as f32).clamp(0.0, now.max(0.0));
        }
        now
    }
    /// how long it takes until what is played is heard, in seconds
    pub fn latency(&self) -> f32 {
        f32::from_bits(self.latency.load(Ordering::Relaxed))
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
    /// how fast it flows at this moment: slower where the music takes its time,
    /// and 0 while it stands still
    pub fn flow(&self) -> f32 {
        f32::from_bits(self.flow.load(Ordering::Relaxed))
    }
    pub fn hold_frame(&self) -> u64 {
        self.hold.load(Ordering::Relaxed)
    }
    /// seconds of the song until the count-in is over
    pub fn lead_seconds(&self) -> f32 {
        (f64::from_bits(self.lead.load(Ordering::Relaxed)) / self.rate as f64) as f32
    }
    pub fn laps(&self) -> u64 {
        self.laps.load(Ordering::Acquire)
    }
    /// is the music frozen, waiting for you
    pub fn is_held(&self) -> bool {
        self.is_playing() && self.frames() >= self.hold.load(Ordering::Relaxed) as f64
    }
}

/// what the sequencer plays on: the piano, silence, or a test's notebook
pub trait Instrument {
    fn note_on(&mut self, channel: i32, pitch: i32, vel: i32);
    fn note_off(&mut self, channel: i32, pitch: i32);
    fn release_channel(&mut self, channel: i32);
    /// a control of the instrument, by its number, 0 to 127
    fn control(&mut self, _channel: i32, _which: u8, _value: u8) {}
    /// the wheel that bends the pitch, -8192 to 8191
    fn bend(&mut self, _channel: i32, _by: i16) {}
    fn reset(&mut self);
    /// how it sounds
    fn voice(&mut self, _voicing: &Voicing) {}
    /// what is struck from now on is struck with the soft pedal, or without
    fn soften(&mut self, _soft: bool) {}
    /// how far the dampers are off the strings, 0 to 1, and the keys that sound
    fn undamp(&mut self, _lifted: f32, _struck: u128) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]);
    /// become this one, leaving the old one in its place
    fn become_another(&mut self, _other: &mut Keys) {}
    /// what is played from now on is heard at this moment
    fn begin(&mut self, _heard: Instant) {}
}

/// What there is to play on: the computer's own piano, or the one at the end of
/// a wire. The metronome always clicks here, where you hear it with either.
struct Either<I: Instrument> {
    own: I,
    wire: Option<Wire>,
    rate: u32,
    /// when the sound being made now is heard, and how much of it is made
    heard: Instant,
    made: usize,
}

impl<I: Instrument> Either<I> {
    fn new(own: I, rate: u32) -> Self {
        Either { own, wire: None, rate, heard: Instant::now(), made: 0 }
    }

    /// The wire, if this channel goes that way, and when it is to be there.
    /// What you play yourself is wanted at once.
    fn outside(&mut self, channel: i32) -> Option<(&mut Wire, Instant)> {
        let at = if channel == LIVE_CHANNEL { Instant::now() } else { self.heard + Duration::from_secs_f64(self.made as f64 / self.rate as f64) };
        self.wire.as_mut().filter(|_| channel != DRUM_CHANNEL).map(|wire| (wire, at))
    }
}

impl<I: Instrument> Instrument for Either<I> {
    fn note_on(&mut self, channel: i32, pitch: i32, vel: i32) {
        match self.outside(channel) {
            Some((wire, at)) => wire.note_on(channel, pitch, vel, at),
            None => self.own.note_on(channel, pitch, vel),
        }
    }
    fn note_off(&mut self, channel: i32, pitch: i32) {
        match self.outside(channel) {
            Some((wire, at)) => wire.note_off(channel, pitch, at),
            None => self.own.note_off(channel, pitch),
        }
    }
    fn release_channel(&mut self, channel: i32) {
        match self.outside(channel) {
            Some((wire, at)) => wire.release_channel(channel, at),
            None => self.own.release_channel(channel),
        }
    }
    fn control(&mut self, channel: i32, which: u8, value: u8) {
        self.own.control(channel, which, value);
    }
    fn bend(&mut self, channel: i32, by: i16) {
        self.own.bend(channel, by);
    }
    fn reset(&mut self) {
        if let Some((wire, at)) = self.outside(0) {
            wire.release_all(at);
        }
        self.own.reset();
    }
    fn voice(&mut self, voicing: &Voicing) {
        self.own.voice(voicing);
    }
    fn soften(&mut self, soft: bool) {
        self.own.soften(soft);
    }
    fn undamp(&mut self, lifted: f32, struck: u128) {
        // what a piano of your own does with its strings is its own affair
        self.own.undamp(if self.wire.is_some() { 0.0 } else { lifted }, struck);
    }
    fn begin(&mut self, heard: Instant) {
        (self.heard, self.made) = (heard, 0);
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.own.render(left, right);
        self.made += left.len();
    }
    fn become_another(&mut self, other: &mut Keys) {
        self.own.become_another(other);
    }
}

/// The metronome: a piece of wood that is struck, made here instead of recorded.
/// A small high one begins the bar, a larger one marks the beats.
struct Wood {
    rate: f32,
    /// what still sounds; there are never more than a few at once
    struck: [Strike; 4],
    next: usize,
}

#[derive(Clone, Copy, Default)]
struct Strike {
    pitch: f32,
    /// 0 once it is over
    loud: f32,
    /// in seconds
    age: f32,
}

impl Wood {
    /// what wood sounds of besides its own pitch: how many times higher, how
    /// strong, and how fast it dies away
    const TONES: [(f32, f32, f32); 3] = [(1.0, 1.0, 75.0), (2.57, 0.5, 150.0), (4.9, 0.3, 380.0)];
    const HIGH: f32 = 1130.0;
    const LOW: f32 = 800.0;
    /// nothing is left of it after this long
    const OVER: f32 = 0.16;

    fn new(rate: u32) -> Self {
        Wood { rate: rate as f32, struck: Default::default(), next: 0 }
    }

    fn strike(&mut self, pitch: i32, vel: i32) {
        let loud = 0.085 * (vel as f32 / 127.0).powi(2);
        self.struck[self.next] = Strike { pitch: if pitch == HIGH_WOOD { Self::HIGH } else { Self::LOW }, loud, age: 0.0 };
        self.next = (self.next + 1) % self.struck.len();
    }

    /// add it to what sounds already
    fn add(&mut self, left: &mut [f32], right: &mut [f32]) {
        for strike in self.struck.iter_mut().filter(|s| s.loud > 0.0) {
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                let turn = std::f32::consts::TAU * strike.pitch * strike.age;
                let now: f32 = Self::TONES.iter().map(|(times, strong, dies)| (turn * times).sin() * strong * (-dies * strike.age).exp()).sum();
                (*l, *r) = (*l + now * strike.loud, *r + now * strike.loud);
                strike.age += 1.0 / self.rate;
                if strike.age > Self::OVER {
                    strike.loud = 0.0;
                    break;
                }
            }
        }
    }

    fn hush(&mut self) {
        self.struck = Default::default();
    }
}

/// The same piano twice. The second one plays what is struck with the soft
/// pedal, which can then be made rounder without touching what rings already.
pub struct Keys {
    open: Synthesizer,
    muffled: Synthesizer,
    /// how long the second one has been silent, in frames. After a while nobody
    /// need listen to it
    silent: usize,
}

impl Keys {
    fn new(sound_font: &Arc<SoundFont>, rate: u32) -> Result<Keys, String> {
        Ok(Keys { open: synth(sound_font, rate)?, muffled: synth(sound_font, rate)?, silent: usize::MAX })
    }

    fn both(&mut self) -> [&mut Synthesizer; 2] {
        [&mut self.open, &mut self.muffled]
    }
}

/// What the soft pedal does to a note besides making it quieter: the hammer
/// strikes with a softer part of its felt, and what is high in it is less.
struct Felt {
    slow: f32,
    low: [f32; 2],
    amount: f32,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl Felt {
    /// where high begins, in cycles a second, and how much of it can go, in decibels
    const HIGH: f32 = 700.0;
    const MOST: f32 = -14.0;

    fn new(rate: u32) -> Felt {
        Felt { slow: 1.0 - (-std::f32::consts::TAU * Self::HIGH / rate as f32).exp(), low: [0.0; 2], amount: 0.0, left: vec![0.0; 1024], right: vec![0.0; 1024] }
    }

    /// add what the muffled keys play
    fn add(&mut self, keys: &mut Keys, left: &mut [f32], right: &mut [f32]) {
        let high = 10f32.powf(Self::MOST * self.amount / 20.0);
        for (left, right) in left.chunks_mut(1024).zip(right.chunks_mut(1024)) {
            let (mine, yours) = (&mut self.left[..left.len()], &mut self.right[..left.len()]);
            keys.muffled.render(mine, yours);
            keys.silent = if mine.iter().chain(yours.iter()).all(|s| *s == 0.0) { keys.silent.saturating_add(left.len()) } else { 0 };
            for ((out, muffled), low) in [(left, mine), (right, yours)].into_iter().zip(&mut self.low) {
                for (out, sample) in out.iter_mut().zip(muffled.iter()) {
                    *low += (*sample - *low) * self.slow;
                    *out += *low + (*sample - *low) * high;
                }
                if low.abs() < NOTHING {
                    *low = 0.0;
                }
            }
        }
    }
}

/// A piano in a room, with a metronome on it, which doesn't echo: a click has
/// to be exact.
struct Piano {
    keys: Keys,
    felt: Felt,
    /// is what is struck now to be muffled?
    soft: bool,
    strings: Strings,
    clicks: Wood,
    tone: Tone,
    room: Reverb,
    rate: u32,
}

impl Piano {
    fn new(keys: &Arc<SoundFont>, rate: u32) -> Result<Self, String> {
        Ok(Piano {
            keys: Keys::new(keys, rate)?,
            felt: Felt::new(rate),
            soft: false,
            strings: Strings::new(rate),
            clicks: Wood::new(rate),
            tone: Tone::new(rate),
            room: Reverb::new(rate),
            rate,
        })
    }
}

impl Instrument for Piano {
    fn become_another(&mut self, other: &mut Keys) {
        std::mem::swap(&mut self.keys, other);
    }
    fn note_on(&mut self, channel: i32, pitch: i32, vel: i32) {
        match channel {
            DRUM_CHANNEL => self.clicks.strike(pitch, vel),
            _ if self.soft && self.felt.amount > 0.0 => {
                // the same key may still sound without it
                self.keys.open.note_off(channel, pitch);
                self.keys.muffled.note_on(channel, pitch, vel);
                self.keys.silent = 0;
            }
            _ => {
                self.keys.muffled.note_off(channel, pitch);
                self.keys.open.note_on(channel, pitch, vel);
            }
        }
    }
    fn note_off(&mut self, channel: i32, pitch: i32) {
        self.keys.both().into_iter().for_each(|keys| keys.note_off(channel, pitch));
    }
    fn release_channel(&mut self, channel: i32) {
        self.keys.both().into_iter().for_each(|keys| keys.note_off_all_channel(channel, false));
    }
    fn control(&mut self, channel: i32, which: u8, value: u8) {
        self.keys.both().into_iter().for_each(|keys| keys.process_midi_message(channel, 0xB0, which as i32, value as i32));
    }
    fn bend(&mut self, channel: i32, by: i16) {
        let by = by as i32 + 8192;
        self.keys.both().into_iter().for_each(|keys| keys.process_midi_message(channel, 0xE0, by & 0x7F, by >> 7));
    }
    fn voice(&mut self, voicing: &Voicing) {
        self.tone.set(voicing.tone);
        self.room.set(voicing.room, voicing.reverb);
        self.room.answers(voicing.answer);
        self.strings.set(voicing.strings);
        self.felt.amount = voicing.felt.clamp(0.0, 1.0);
    }
    fn soften(&mut self, soft: bool) {
        self.soft = soft;
    }
    fn undamp(&mut self, lifted: f32, struck: u128) {
        self.strings.follow(lifted, struck);
    }
    fn reset(&mut self) {
        for keys in self.keys.both() {
            keys.reset();
            in_no_room(keys);
        }
        self.strings.hush();
        self.clicks.hush();
        self.room.hush();
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.keys.open.render(left, right);
        if self.keys.silent < self.rate as usize {
            self.felt.add(&mut self.keys, left, right);
        }
        self.strings.add(left, right);
        self.tone.change(left, right);
        self.room.add(left, right);
        self.clicks.add(left, right);
    }
}

/// keeps time when there is nothing to hear it with
struct Silence;

impl Instrument for Silence {
    fn note_on(&mut self, _: i32, _: i32, _: i32) {}
    fn note_off(&mut self, _: i32, _: i32) {}
    fn release_channel(&mut self, _: i32) {}
    fn reset(&mut self) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
    }
}

/// the two pieces of wood, by the keys they have on every drum kit
const HIGH_WOOD: i32 = 76;
const LOW_WOOD: i32 = 77;

/// one tick of the metronome: high for the bar, low for the beat
fn tick(instrument: &mut impl Instrument, accent: bool) {
    let (pitch, vel) = if accent { (HIGH_WOOD, 88) } else { (LOW_WOOD, 58) };
    instrument.note_on(DRUM_CHANNEL, pitch, vel);
}

fn begin(lead: Lead) -> (Lead, f64, i64) {
    (lead, lead.length(), lead.beats as i64)
}

/// from where on the soft pedal is down
const SOFT_FROM: u8 = 32;
/// how often the speed is looked at where it changes, in frames
const OFTEN: usize = 256;

/// Walks the song and strikes its notes, each on its own sample. Lives on the
/// audio thread and owns the position; everyone else reads the clock.
struct Sequencer<I: Instrument> {
    instrument: Either<I>,
    clock: Arc<Clock>,
    commands: mpsc::Receiver<Command>,
    part: Part,
    clicks: Vec<Click>,
    /// the next event to fire. It only moves forward between jumps, so no
    /// note can be struck twice
    cursor: usize,
    click_cursor: usize,
    pedal_cursor: usize,
    /// how far down the pedal of the song is
    foot: u8,
    position: f64,
    /// everything up to this frame has been fired
    fired_to: f64,
    /// the frame the song is over
    end: f64,
    playing: bool,
    volume: f32,
    /// which keys each hand has down, a bit for each, so a swap can let go of
    /// the right ones
    sounding: [u128; 3],
    /// the keys you hold down, a bit for each, and those that the pedal in the
    /// middle keeps
    held: u128,
    kept: u128,
    sostenuto: bool,
    /// how far down the sustain pedal is, and the keys that were let go and
    /// sound on because of it, with how much of them is left, from 1 to 0. The
    /// synthesizer knows this pedal only as up or down, so it is not told
    pedal: u8,
    soft: u8,
    ringing: Vec<(u8, f32)>,
    damped_to: u64,
    /// how the dials and the wheel stand, for a piano that takes over
    dials: Vec<(Dial, u8)>,
    bend: i16,
    /// what the extensions want played, by a clock that never stops
    extras: std::collections::VecDeque<SeqEvent>,
    rendered: u64,
    /// the count-in, how much of it is left, and the next click: 1 is the beat
    /// before the start
    lead: Option<(Lead, f64, i64)>,
    looped: Option<Loop>,
    /// whether the end of the loop is still ahead. Start beyond it and the
    /// music plays on
    inside: bool,
    laps: u64,
}

impl<I: Instrument> Sequencer<I> {
    fn new(instrument: I, clock: Arc<Clock>, commands: mpsc::Receiver<Command>) -> Self {
        let volume = clock.volume();
        Sequencer {
            instrument: Either::new(instrument, clock.rate),
            clock,
            commands,
            part: Part::default(),
            clicks: Vec::new(),
            cursor: 0,
            click_cursor: 0,
            pedal_cursor: 0,
            foot: 0,
            position: 0.0,
            fired_to: -1.0,
            end: f64::INFINITY,
            playing: false,
            volume,
            sounding: [0; 3],
            held: 0,
            kept: 0,
            sostenuto: false,
            pedal: 0,
            soft: 0,
            ringing: Vec::with_capacity(128),
            damped_to: 0,
            dials: Vec::with_capacity(4),
            bend: 0,
            extras: Default::default(),
            rendered: 0,
            lead: None,
            looped: None,
            inside: false,
            laps: 0,
        }
    }

    fn release_song(&mut self) {
        VOICES.into_iter().for_each(|channel| self.instrument.release_channel(channel));
        self.sounding = [0; 3];
        self.foot = 0;
    }

    fn let_go(&mut self, pitch: u8) {
        if self.pedal >= TOUCHES {
            self.ringing.push((pitch, 1.0));
        } else {
            self.instrument.note_off(LIVE_CHANNEL, pitch as i32);
        }
    }

    /// the strings the pedal doesn't quite hold die away
    fn damp(&mut self) {
        let passed = (self.rendered - std::mem::replace(&mut self.damped_to, self.rendered)) as f32 / self.clock.rate as f32;
        let Some(rings) = rings_for(self.pedal) else { return };
        let instrument = &mut self.instrument;
        self.ringing.retain_mut(|(pitch, left)| {
            *left -= if rings > 0.0 { passed / rings } else { 1.0 };
            if *left <= 0.0 {
                instrument.note_off(LIVE_CHANNEL, *pitch as i32);
            }
            *left > 0.0
        });
    }

    /// the dials and the wheel are as they were, on whatever plays now
    fn set_dials(&mut self) {
        for (dial, value) in &self.dials {
            self.instrument.control(LIVE_CHANNEL, dial.number(), *value);
        }
        self.instrument.bend(LIVE_CHANNEL, self.bend);
    }

    fn swap_part(&mut self, part: Part) {
        self.part = part;
        self.find_place();
        // a note already sounding is let go now, unless the new plan
        // still has its release coming
        for (hand, channel) in VOICES.into_iter().enumerate() {
            for pitch in 0..128 {
                if self.sounding[hand] >> pitch & 1 == 0 {
                    continue;
                }
                let next = self.part.events[self.cursor..]
                    .iter()
                    .find(|e| e.hand as usize == hand && e.pitch as usize == pitch);
                if next.is_none_or(|e| e.on) {
                    self.instrument.note_off(channel, pitch as i32);
                    self.sounding[hand] &= !(1 << pitch);
                }
            }
        }
    }

    /// what of the piano sounds, and what may hum along
    fn undamp(&mut self) {
        let ringing = self.ringing.iter().fold(0u128, |keys, (pitch, _)| keys | 1 << (pitch & 127));
        let struck = self.sounding.iter().fold(self.held | self.kept | ringing, |all, keys| all | keys);
        self.instrument.undamp(lifted(self.pedal.max(self.foot)), struck);
    }

    /// the notes of the extensions that are due. Gives how long until the next
    fn play_extras(&mut self) -> Option<usize> {
        while let Some(e) = self.extras.front().copied().filter(|e| e.frame <= self.rendered) {
            self.extras.pop_front();
            if e.on {
                self.instrument.soften(false);
                self.instrument.note_on(EXTRA_CHANNEL, e.pitch as i32, e.vel as i32);
            } else {
                self.instrument.note_off(EXTRA_CHANNEL, e.pitch as i32);
            }
        }
        self.extras.front().map(|e| (e.frame - self.rendered) as usize)
    }

    fn go_to(&mut self, frame: u64) {
        self.position = (frame as f64).min(self.end);
        self.fired_to = self.position - 1.0;
        self.find_place();
        self.find_loop();
        self.lead = None;
    }

    fn find_loop(&mut self) {
        self.inside = self.looped.is_some_and(|l| self.position < l.to as f64 || l.to as f64 >= self.end);
    }

    /// back to where the loop begins
    fn turn(&mut self, l: Loop) {
        self.release_song();
        self.go_to(l.from);
        self.lead = l.lead.map(begin);
        self.laps += 1;
    }

    /// Click along to the count-in. Returns how many frames of sound there are
    /// until the next click or the start, or `None` when it is over.
    fn count(&mut self, tempo: f64) -> Option<usize> {
        let (lead, left, next) = self.lead.as_mut()?;
        // starting between two beats, the beat before the start is counted too
        let last = if lead.into > 1.0 { 0 } else { 1 };
        let due = |click: i64| lead.into + click as f64 * lead.beat;
        while *next >= last && *left <= due(*next) + 0.5 {
            tick(&mut self.instrument, (lead.at as i64 - *next).rem_euclid(lead.beats as i64) == 0);
            *next -= 1;
        }
        if *left <= 0.5 {
            self.lead = None;
            return None;
        }
        let until = if *next >= last { due(*next) } else { 0.0 };
        Some(((*left - until) / tempo).ceil().max(1.0) as usize)
    }

    fn jump(&mut self, frame: u64, number: u64) {
        self.go_to(frame);
        self.clock.position.store(self.position.to_bits(), Ordering::Relaxed);
        self.clock.jumps_made.store(number, Ordering::Release);
    }

    fn find_place(&mut self) {
        let done = self.fired_to;
        self.cursor = self.part.events.partition_point(|e| e.frame as f64 <= done);
        self.click_cursor = self.clicks.partition_point(|c| c.frame as f64 <= done);
        self.pedal_cursor = self.part.pedal.partition_point(|p| p.0 as f64 <= done);
        // the foot is where it was put last, while there is music
        self.foot = if self.playing && self.pedal_cursor > 0 { self.part.pedal[self.pedal_cursor - 1].1 } else { 0 };
    }

    fn obey(&mut self, command: Command) {
        match command {
            Command::Play(lead) => {
                self.lead = lead.map(begin).or(self.lead);
                self.playing = true;
                self.find_place();
                self.clock.playing.store(true, Ordering::Relaxed);
            }
            Command::Pause => {
                self.playing = false;
                self.clock.playing.store(false, Ordering::Relaxed);
                self.lead = None;
                self.release_song();
            }
            Command::Loop(looped) => {
                self.looped = looped.filter(|l| l.to > l.from + self.clock.rate as u64 / 20);
                self.find_loop();
            }
            Command::Seek { frame, jump } => {
                self.release_song();
                self.jump(frame, jump);
            }
            Command::SetSong { part, clicks, end, jump } => {
                self.part = part;
                self.clicks = clicks;
                self.end = end as f64;
                self.instrument.reset();
                self.set_dials();
                self.extras.clear();
                self.ringing.clear();
                self.sounding = [0; 3];
                self.looped = None;
                self.jump(0, jump);
            }
            Command::SwapPart(part) => {
                self.swap_part(part);
            }
            Command::ChangeSong { part, clicks, end } => {
                self.clicks = clicks;
                self.end = end as f64;
                self.swap_part(part);
                self.find_loop();
            }
            Command::Extra(notes) => {
                let now = self.rendered;
                self.extras.extend(notes.into_iter().map(|e| SeqEvent { frame: e.frame + now, ..e }));
                in_order(self.extras.make_contiguous());
            }
            Command::ExtraOff => {
                self.extras.clear();
                self.instrument.release_channel(EXTRA_CHANNEL);
            }
            Command::Sound(mut piano, back) => {
                self.instrument.become_another(&mut piano);
                self.sounding = [0; 3];
                self.ringing.clear();
                self.set_dials();
                let _ = back.send(piano);
            }
            Command::Voice(voicing) => self.instrument.voice(&voicing),
            Command::Wire(wire, back) => {
                self.release_song();
                [LIVE_CHANNEL, EXTRA_CHANNEL].into_iter().for_each(|channel| self.instrument.release_channel(channel));
                self.ringing.clear();
                let _ = back.send(std::mem::replace(&mut self.instrument.wire, wire));
            }
            Command::LiveNote { on: true, pitch, vel } => {
                self.held |= 1 << (pitch & 127);
                // it is under a finger again, and no pedal decides about it
                self.ringing.retain(|(ringing, _)| *ringing != pitch);
                self.instrument.soften(self.soft >= SOFT_FROM);
                self.instrument.note_on(LIVE_CHANNEL, pitch as i32, vel.max(1) as i32);
            }
            Command::LiveNote { on: false, pitch, .. } => {
                self.held &= !(1 << (pitch & 127));
                if self.kept & 1 << (pitch & 127) == 0 {
                    self.let_go(pitch);
                }
            }
            Command::LiveSostenuto(down) if down != self.sostenuto => {
                let kept = std::mem::replace(&mut self.kept, if down { self.held } else { 0 });
                self.sostenuto = down;
                let free = kept & !self.held;
                for pitch in (0..128).filter(|p| free >> p & 1 == 1) {
                    self.let_go(pitch);
                }
            }
            Command::LiveSostenuto(_) => {}
            Command::LivePedal(down) => {
                self.damp();
                self.pedal = down.min(127);
                self.damp();
            }
            Command::LiveSoft(down) => self.soft = down,
            Command::LiveDial(dial, value) => {
                self.dials.retain(|(other, _)| *other != dial);
                self.dials.push((dial, value));
                self.instrument.control(LIVE_CHANNEL, dial.number(), value);
            }
            Command::LiveBend(by) => {
                self.bend = by;
                self.instrument.bend(LIVE_CHANNEL, by);
            }
            Command::LiveOff => {
                self.instrument.release_channel(LIVE_CHANNEL);
                (self.held, self.kept, self.sostenuto, self.pedal, self.soft) = (0, 0, false, 0, 0);
                self.ringing.clear();
            }
        }
    }

    /// strike and release everything due by now
    fn fire(&mut self, metronome: bool) {
        while let Some(&(_, down)) = self.part.pedal.get(self.pedal_cursor).filter(|p| p.0 as f64 <= self.position) {
            self.foot = down;
            self.pedal_cursor += 1;
        }
        while let Some(&e) = self.part.events.get(self.cursor).filter(|e| e.frame as f64 <= self.position) {
            let (hand, pitch) = (e.hand.min(RECORDING) as usize, (e.pitch & 127) as usize);
            if !e.on {
                self.instrument.note_off(VOICES[hand], pitch as i32);
                self.sounding[hand] &= !(1 << pitch);
            } else if !self.clock.muted(e.hand) {
                self.instrument.soften(e.soft);
                self.instrument.note_on(VOICES[hand], pitch as i32, e.vel as i32);
                self.sounding[hand] |= 1 << pitch;
            }
            self.cursor += 1;
        }
        while let Some(&c) = self.clicks.get(self.click_cursor).filter(|c| c.frame as f64 <= self.position) {
            if metronome {
                tick(&mut self.instrument, c.accent);
            }
            self.click_cursor += 1;
        }
        self.fired_to = self.position;
    }

    /// how fast the music goes here, of what it would
    fn ease(&self) -> f64 {
        self.part.easing.flow((self.position / self.clock.rate as f64) as f32).max(0.05) as f64
    }

    /// fill one buffer of interleaved sound, moving the song along with it
    fn render(&mut self, out: &mut [f32], channels: usize) {
        while let Ok(command) = self.commands.try_recv() {
            self.obey(command);
        }
        let written = self.clock.tempo().max(0.01) as f64;
        let metronome = self.clock.metronome.load(Ordering::Relaxed);
        let target_volume = self.clock.volume();
        let hold = self.clock.hold.load(Ordering::Relaxed) as f64;
        let mut left = [0f32; 1024];
        let mut right = [0f32; 1024];
        let mut frames = out.chunks_exact_mut(channels.max(1));
        let mut remaining = frames.len();
        let flows = self.playing && self.lead.is_none() && self.position < hold;
        self.clock.asked.store(0, Ordering::Release);
        self.clock.asked_at.store(self.position.to_bits(), Ordering::Release);
        self.clock.flow.store((if flows { (written * self.ease()) as f32 } else { 0.0 }).to_bits(), Ordering::Release);
        let now = Instant::now();
        self.clock.asked.store(nanos(now), Ordering::Release);
        self.instrument.begin(now + Duration::from_secs_f32(self.clock.latency().clamp(0.0, 1.0)));

        while remaining > 0 {
            let mut chunk = remaining.min(1024);
            let mut tempo = written;
            self.damp();
            if let Some(next) = self.play_extras() {
                chunk = chunk.min(next.max(1));
            }
            if let Some(l) = self.looped.filter(|l| self.playing && self.inside && self.position >= (l.to as f64).min(self.end)) {
                self.turn(l);
            }
            // the longest it may be until the next click, if we are counting in
            let count = if self.playing { self.count(tempo) } else { None };
            let turn = self.looped.filter(|_| self.inside).map_or(f64::INFINITY, |l| l.to as f64);
            let flowing = self.playing && count.is_none() && self.position < hold;
            if let Some(most) = count {
                chunk = chunk.min(most);
            }
            if flowing {
                if !self.part.easing.is_none() {
                    tempo *= self.ease();
                    chunk = chunk.min(OFTEN);
                }
                self.fire(metronome);
                if self.position >= self.end {
                    // the song is over; what is still ringing may ring out
                    self.playing = false;
                    self.clock.playing.store(false, Ordering::Relaxed);
                    continue;
                }
                // render exactly up to the next thing that happens. Distances
                // are in song frames, and tempo says how many of those pass
                // with each frame of sound
                let next_event = self.part.events.get(self.cursor).map_or(f64::INFINITY, |e| e.frame as f64);
                let next_click = self.clicks.get(self.click_cursor).map_or(f64::INFINITY, |c| c.frame as f64);
                let next_step = self.part.pedal.get(self.pedal_cursor).map_or(f64::INFINITY, |p| p.0 as f64);
                let next = next_event.min(next_step).min(next_click).min(hold).min(turn).min(self.end);
                let distance = ((next - self.position) / tempo).ceil().max(1.0);
                if distance < chunk as f64 {
                    chunk = distance as usize;
                }
            }

            self.undamp();
            self.instrument.render(&mut left[..chunk], &mut right[..chunk]);
            for ((frame, &l), &r) in frames.by_ref().take(chunk).zip(&left).zip(&right) {
                // slide to a new volume instead of stepping, which crackles
                self.volume += (target_volume - self.volume) * 0.002;
                // tanh is a gentle clipper: linear when quiet, never cracks when loud
                let (l, r) = ((l * self.volume).tanh(), (r * self.volume).tanh());
                frame.fill(0.0);
                if let [a, b, ..] = frame {
                    (*a, *b) = (l, r);
                } else {
                    frame[0] = (l + r) * 0.5;
                }
            }
            remaining -= chunk;
            self.rendered += chunk as u64;
            if flowing {
                self.position = (self.position + chunk as f64 * tempo).min(hold).min(turn).min(self.end);
            } else if let Some((_, left, _)) = self.lead.as_mut().filter(|_| self.playing) {
                *left -= chunk as f64 * tempo;
            }
        }
        self.clock.lead.store(self.lead.map_or(0.0, |(_, left, _)| left.max(0.0)).to_bits(), Ordering::Relaxed);
        self.clock.position.store(self.position.to_bits(), Ordering::Relaxed);
        self.clock.laps.store(self.laps, Ordering::Release);
    }
}

/// what to play into memory, in seconds
pub struct Take {
    pub from: f32,
    pub to: f32,
    /// silence before it, and time for the last notes to ring out after
    pub before: f32,
    pub after: f32,
    /// left and right
    pub hands: (bool, bool),
    pub manner: Manner,
    pub voicing: Voicing,
}

/// Play a piece into memory instead of the speakers, left and right in turn,
/// as loud as it can be without distorting.
pub fn record(score: &Score, sound_font: &Arc<SoundFont>, rate: u32, take: &Take) -> Result<Vec<i16>, String> {
    let clock = Arc::new(Clock::new(rate));
    let piano = Piano::new(sound_font, rate)?;
    let (_commands, rx) = mpsc::channel();
    let frame = |seconds: f32| (seconds.max(0.0) as f64 * rate as f64).round() as u64;
    // quiet enough that the gentle clipper has nothing to do
    clock.volume.store(0.4f32.to_bits(), Ordering::Relaxed);
    let mut sequencer = Sequencer::new(piano, clock, rx);
    let part = build_part(score, rate, take.hands, &take.manner);
    // it takes longer than it is written where it takes its time
    let lasts = part.easing.lasts(take.from, take.to);
    sequencer.obey(Command::Voice(take.voicing));
    sequencer.obey(Command::SetSong { part, clicks: Vec::new(), end: frame(take.to), jump: 0 });
    sequencer.jump(frame(take.from), 0);
    sequencer.obey(Command::Play(None));

    let before = frame(take.before) as usize * 2;
    let mut sound = vec![0f32; before + frame(lasts + take.after) as usize * 2];
    for buffer in sound[before..].chunks_mut(2048) {
        sequencer.render(buffer, 2);
    }
    // nothing is cut off at the very end
    let fade = (frame(take.after.min(1.0)) as usize * 2).max(1);
    for (i, sample) in sound.iter_mut().rev().take(fade).enumerate() {
        *sample *= i as f32 / fade as f32;
    }
    let peak = sound.iter().fold(0f32, |most, s| most.max(s.abs()));
    let gain = if peak > 0.0001 { 0.89 / peak } else { 0.0 } * i16::MAX as f32;
    Ok(sound.into_iter().map(|s| (s * gain) as i16).collect())
}

/// The synthesizer knows one room only, so we have our own. But some sounds,
/// electric pianos above all, are meant to have a chorus, and it does both or
/// neither: for those it does both, and is told to leave out the room.
fn synth(sound_font: &Arc<SoundFont>, rate: u32) -> Result<Synthesizer, String> {
    let mut settings = SynthesizerSettings::new(rate as i32);
    settings.maximum_polyphony = 128;
    // the one it plays when nothing else is asked for
    let played = sound_font.get_presets().iter().min_by_key(|p| (p.get_bank_number(), p.get_patch_number()));
    settings.enable_reverb_and_chorus = played.is_some_and(|preset| wants_chorus(sound_font, preset));
    let mut synth = Synthesizer::new(sound_font, &settings).map_err(|e| e.to_string())?;
    in_no_room(&mut synth);
    Ok(synth)
}

fn wants_chorus(sound_font: &SoundFont, preset: &Preset) -> bool {
    preset.get_regions().iter().any(|part| {
        let instrument = &sound_font.get_instruments()[part.get_instrument_id()];
        instrument.get_regions().iter().any(|region| part.get_chorus_effects_send() + region.get_chorus_effects_send() > 0.0)
    })
}

fn in_no_room(synth: &mut Synthesizer) {
    const REVERB: i32 = 91;
    (0..16).for_each(|channel| synth.process_midi_message(channel, 0xB0, REVERB, 0));
}

pub struct AudioEngine {
    pub clock: Arc<Clock>,
    /// true when no sound output could be opened: the music still scrolls,
    /// silently, and the app says why
    pub silent: bool,
    commands: mpsc::Sender<Command>,
    /// where a piano that was replaced comes back to, and goes no further
    back: (mpsc::Sender<Box<Keys>>, mpsc::Receiver<Box<Keys>>),
    /// and a wire, which ends with it
    back_wire: (mpsc::Sender<Option<Wire>>, mpsc::Receiver<Option<Wire>>),
    /// how it was last told to sound
    voicing: Cell<Voicing>,
    _stream: Option<cpal::Stream>,
}

/// What you play goes to the sound this way, without waiting for the picture.
#[derive(Clone)]
pub struct Fingers(mpsc::Sender<Command>);

impl Fingers {
    #[cfg(test)]
    pub fn to(commands: mpsc::Sender<Command>) -> Self {
        Fingers(commands)
    }

    /// false for what makes no sound
    pub fn play(&self, input: Input) -> bool {
        let command = match input {
            Input::Key(note) => Command::LiveNote { on: note.on, pitch: note.pitch, vel: note.vel },
            Input::Pedal(down) => Command::LivePedal(down),
            Input::Sostenuto(down) => Command::LiveSostenuto(down),
            Input::Dial(dial, value) => Command::LiveDial(dial, value),
            Input::Bend(by) => Command::LiveBend(by),
            Input::Soft(down) => Command::LiveSoft(down),
            Input::Volume(_) | Input::Do(_) => return false,
        };
        self.0.send(command).is_ok()
    }
}

impl AudioEngine {
    /// Open the default output device and start rendering. The stream lives
    /// as long as the engine does.
    pub fn new(sound_font: &Arc<SoundFont>) -> Self {
        Self::with_output(sound_font).unwrap_or_else(|why| {
            eprintln!("no sound output ({why}); playing silently");
            Self::without_output()
        })
    }

    fn with_output(sound_font: &Arc<SoundFont>) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or("no audio output device")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let rate = config.sample_rate().0;
        let channels = config.channels() as usize;

        let clock = Arc::new(Clock::new(rate));
        let piano = Piano::new(sound_font, rate)?;
        let (commands, rx) = mpsc::channel();
        let mut sequencer = Sequencer::new(piano, clock.clone(), rx);
        let on_error = clock.clone();
        let stream = device
            .build_output_stream(
                &cpal::StreamConfig {
                    channels: channels as u16,
                    sample_rate: cpal::SampleRate(rate),
                    buffer_size: cpal::BufferSize::Default,
                },
                move |out: &mut [f32], info| {
                    let when = info.timestamp();
                    let latency = when.playback.duration_since(&when.callback).map_or(0.0, |d| d.as_secs_f32());
                    sequencer.clock.latency.store(latency.to_bits(), Ordering::Relaxed);
                    sequencer.render(out, channels);
                },
                move |e| {
                    eprintln!("audio stream error: {e}");
                    on_error.playing.store(false, Ordering::Relaxed);
                },
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(AudioEngine { clock, silent: false, commands, back: mpsc::channel(), back_wire: mpsc::channel(), voicing: Cell::new(Voicing::BARE), _stream: Some(stream) })
    }

    /// no speakers, no crash: a plain thread keeps the same clock moving
    fn without_output() -> Self {
        let rate = 48_000;
        let clock = Arc::new(Clock::new(rate));
        let (commands, rx) = mpsc::channel();
        let mut sequencer = Sequencer::new(Silence, clock.clone(), rx);
        let alive = Arc::downgrade(&clock);
        std::thread::spawn(move || {
            let start = std::time::Instant::now();
            let mut rendered = 0u64;
            let mut buffer = vec![0f32; rate as usize];
            // two clocks left means only this thread is still listening
            while alive.strong_count() > 1 {
                std::thread::sleep(std::time::Duration::from_millis(8));
                let due = (start.elapsed().as_secs_f64() * rate as f64) as u64;
                let n = (due - rendered).min(rate as u64) as usize;
                sequencer.render(&mut buffer[..n], 1);
                rendered = due;
            }
        });
        AudioEngine { clock, silent: true, commands, back: mpsc::channel(), back_wire: mpsc::channel(), voicing: Cell::new(Voicing::BARE), _stream: None }
    }

    /// play everything on another piano from now on
    pub fn set_sound(&self, sound_font: &Arc<SoundFont>) -> Result<(), String> {
        while self.back.1.try_recv().is_ok() {}
        let piano = Keys::new(sound_font, self.clock.rate)?;
        self.send(Command::Sound(Box::new(piano), self.back.0.clone()));
        Ok(())
    }

    /// Play on the piano this leads to from now on, or on the computer.
    pub fn set_wire(&self, wire: Option<Wire>) {
        self.send(Command::Wire(wire, self.back_wire.0.clone()));
        self.drop_old_wires();
    }

    /// what was handed back is taken apart here, where nobody waits for sound
    pub fn drop_old_wires(&self) {
        while self.back_wire.1.try_recv().is_ok() {}
    }

    /// notes that have nothing to do with the song: pitch, when, how long, both
    /// in seconds, and how loud, 0..1
    pub fn play_extra(&self, notes: &[(u8, f32, f32, f32)]) {
        let mut events = Vec::with_capacity(notes.len() * 2);
        for (pitch, at, length, velocity) in notes {
            let (on, off) = (self.frame_of(*at), self.frame_of(at + length.clamp(0.02, 20.0)));
            let note = SeqEvent { frame: on, on: true, pitch: *pitch, vel: (velocity * 127.0).clamp(1.0, 127.0) as u8, ..Default::default() };
            events.extend([note, SeqEvent { frame: off.max(on + 1), on: false, ..note }]);
        }
        self.send(Command::Extra(events));
    }

    pub fn extra_off(&self) {
        self.send(Command::ExtraOff);
    }

    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }

    /// the clock answers with the new position from this moment on
    fn announce_jump(&self, frame: u64) -> u64 {
        self.clock.jump_target.store(frame, Ordering::Relaxed);
        self.clock.jumps_asked.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn play(&self, lead: Option<Lead>) {
        self.clock.playing.store(true, Ordering::Relaxed);
        self.send(Command::Play(lead));
    }
    pub fn pause(&self) {
        self.clock.playing.store(false, Ordering::Relaxed);
        self.send(Command::Pause);
    }
    pub fn seek(&self, seconds: f32) {
        let frame = self.frame_of(seconds);
        let jump = self.announce_jump(frame);
        self.send(Command::Seek { frame, jump });
    }
    pub fn set_song(&self, score: &Score) {
        let rate = self.clock.rate;
        let jump = self.announce_jump(0);
        self.send(Command::SetSong {
            part: build_part(score, rate, (true, true), &Manner::WRITTEN),
            clicks: build_clicks(score, rate),
            end: self.frame_of(score.duration),
            jump,
        });
    }

    /// replace the events mid-song, choosing which hands the sequencer
    /// strikes: the practice engine calls this when your assignment changes
    ///
    /// `recording` sounds along with them, as a voice of its own and just as it
    /// was played.
    pub fn set_auto_hands(&self, score: &Score, auto_hands: (bool, bool), manner: &Manner, recording: Option<&Score>) {
        let mut part = build_part(score, self.clock.rate, auto_hands, manner);
        if let Some(recording) = recording {
            part.events.extend(build_events(recording, self.clock.rate, (true, true), &Manner::WRITTEN).into_iter().map(|e| SeqEvent { hand: RECORDING, ..e }));
            in_order(&mut part.events);
        }
        self.send(Command::SwapPart(part));
    }

    /// The song has been worked on. Nothing stops or jumps for that; notes
    /// that are no more are let go.
    pub fn change_song(&self, score: &Score, manner: &Manner) {
        self.send(Command::ChangeSong {
            part: build_part(score, self.clock.rate, (true, true), manner),
            clicks: build_clicks(score, self.clock.rate),
            end: self.frame_of(score.duration),
        });
    }

    /// a way in for what you play, which another thread may have too
    pub fn fingers(&self) -> Fingers {
        Fingers(self.commands.clone())
    }

    /// go round and round this stretch, in seconds
    pub fn set_loop(&self, region: Option<(f32, f32)>, lead: Option<Lead>) {
        self.send(Command::Loop(region.map(|(from, to)| Loop { from: self.frame_of(from), to: self.frame_of(to), lead })));
    }

    /// let go of every key you are holding
    pub fn live_off(&self) {
        self.send(Command::LiveOff);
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
        // a picture needs no sound
        let v = if crate::harness::is_running() { 0.0 } else { v };
        self.clock.volume.store(v.to_bits(), Ordering::Relaxed);
    }
    /// how the piano sounds from now on. Saying so again costs nothing
    pub fn set_voicing(&self, voicing: Voicing) {
        if self.voicing.replace(voicing) != voicing {
            self.send(Command::Voice(voicing));
        }
    }
    /// mute bits: bit 0 left hand, bit 1 right hand
    pub fn set_mute_mask(&self, mask: u32) {
        self.clock.mute.store(mask, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod sequencer_tests {
    use super::*;
    use crate::input::InputNote;

    /// writes down what was struck, and on which sample
    #[derive(Default)]
    struct Notebook {
        at: usize,
        log: Vec<(usize, i32, i32, bool)>,
        soft: bool,
        /// when the dampers moved, and how far off they are then
        dampers: Vec<(usize, f32)>,
        struck: u128,
        softly: Vec<i32>,
    }
    impl Instrument for Notebook {
        fn note_on(&mut self, c: i32, p: i32, _: i32) {
            self.log.push((self.at, c, p, true));
            self.softly.extend(self.soft.then_some(p));
        }
        fn note_off(&mut self, c: i32, p: i32) {
            self.log.push((self.at, c, p, false));
        }
        fn release_channel(&mut self, _: i32) {}
        fn control(&mut self, c: i32, which: u8, value: u8) {
            self.log.push((self.at, c, 1000 + which as i32, value > 0));
        }
        fn soften(&mut self, soft: bool) {
            self.soft = soft;
        }
        fn undamp(&mut self, lifted: f32, struck: u128) {
            if self.dampers.last().map_or(0.0, |last| last.1) != lifted {
                self.dampers.push((self.at, lifted));
            }
            self.struck = struck;
        }
        fn reset(&mut self) {}
        fn render(&mut self, left: &mut [f32], _: &mut [f32]) {
            self.at += left.len();
        }
    }

    /// a song that is nothing but these
    fn only(events: Vec<SeqEvent>) -> Part {
        Part { events, ..Default::default() }
    }

    fn on(frame: u64, pitch: u8) -> SeqEvent {
        SeqEvent { frame, on: true, pitch, vel: 90, ..Default::default() }
    }
    fn off(frame: u64, pitch: u8) -> SeqEvent {
        SeqEvent { frame, pitch, ..Default::default() }
    }

    struct Rig {
        engine: AudioEngine,
        seq: Sequencer<Notebook>,
    }
    impl Rig {
        fn new(events: Vec<SeqEvent>, clicks: Vec<Click>, tempo: f32) -> Rig {
            let clock = Arc::new(Clock::new(48_000));
            let (commands, rx) = mpsc::channel();
            let seq = Sequencer::new(Notebook::default(), clock.clone(), rx);
            let engine = AudioEngine { clock, silent: true, commands, back: mpsc::channel(), back_wire: mpsc::channel(), voicing: Cell::new(Voicing::BARE), _stream: None };
            engine.set_tempo(tempo);
            let jump = engine.announce_jump(0);
            engine.send(Command::SetSong { part: only(events), clicks, end: 1_000_000, jump });
            engine.play(None);
            Rig { engine, seq }
        }
        fn run(&mut self, buffers: usize) {
            for _ in 0..buffers {
                self.seq.render(&mut [0.0; 1024], 2);
            }
        }
    }

    /// a song with a foot in it, at these frames
    fn pedalled(events: Vec<SeqEvent>, pedal: Vec<(u64, u8)>) -> Rig {
        let rig = Rig::new(vec![], vec![], 1.0);
        let jump = rig.engine.announce_jump(0);
        rig.engine.send(Command::SetSong { part: Part { events, pedal, ..Default::default() }, clicks: vec![], end: 1_000_000, jump });
        rig
    }

    #[test]
    fn the_dampers_follow_the_song_and_your_foot() {
        let mut rig = pedalled(vec![on(0, 60), off(9000, 60)], vec![(1000, 127), (3000, 52), (5000, 0)]);
        rig.run(12);
        assert_eq!(rig.seq.instrument.own.dampers, [(1000, 1.0), (3000, 0.5), (5000, 0.0)], "on the very sample");
        assert_eq!(rig.seq.instrument.own.struck, 1 << 60);
        // whichever foot is deeper
        rig.engine.fingers().play(Input::Pedal(127));
        rig.run(1);
        assert_eq!(rig.seq.instrument.own.dampers.last().unwrap().1, 1.0);
        rig.engine.live_off();
        rig.run(1);
        assert_eq!(rig.seq.instrument.own.dampers.last().unwrap().1, 0.0);
    }

    #[test]
    fn the_foot_is_where_it_should_be_after_a_jump() {
        let mut rig = pedalled(vec![], vec![(1000, 127), (30_000, 0)]);
        let now = |rig: &mut Rig| {
            rig.run(1);
            rig.seq.instrument.own.dampers.last().map_or(0.0, |last| last.1)
        };
        rig.engine.seek(0.2);
        assert_eq!(now(&mut rig), 1.0, "into the middle of it");
        rig.engine.pause();
        assert_eq!(now(&mut rig), 0.0, "nobody plays");
        rig.engine.play(None);
        assert_eq!(now(&mut rig), 1.0);
        rig.engine.seek(1.0);
        assert_eq!(now(&mut rig), 0.0);
        rig.engine.set_loop(Some((0.1, 0.2)), None);
        rig.engine.seek(0.19);
        rig.run(4);
        assert_eq!((rig.engine.clock.laps(), now(&mut rig)), (1, 1.0), "round a loop");
        rig.engine.send(Command::SwapPart(Part::default()));
        assert_eq!(now(&mut rig), 0.0, "and there is none in what is played now");
    }

    #[test]
    fn the_clock_slows_where_the_music_does() {
        use crate::midi::{made_up::score_of, Hand};
        // four bars of the same, and an end
        let notes: Vec<_> = (0..17u64).map(|i| (i * 480, 480, 72 + (i % 3) as u8, Hand::R)).collect();
        let score = score_of(&notes);
        let much = Manner { cover: Cover { timing: 1.0, ..Cover::NONE }, ..Manner::WRITTEN };
        let part = build_part(&score, 48_000, (true, true), &much);
        assert!(!part.easing.is_none());
        let lasts = part.easing.lasts(0.0, 8.0);
        let last = part.events.iter().rfind(|e| e.on).unwrap().frame;
        let mut rig = Rig::new(vec![], vec![], 1.0);
        let jump = rig.engine.announce_jump(0);
        rig.engine.send(Command::SetSong { part, clicks: vec![], end: 480_000, jump });
        let (mut slowest, mut before) = (1.0f32, 0.0);
        while rig.engine.clock.seconds() < 8.1 {
            rig.run(1);
            slowest = slowest.min(rig.engine.clock.flow());
            assert!(rig.engine.clock.seconds() > before);
            before = rig.engine.clock.seconds();
        }
        let struck = rig.seq.instrument.own.log.iter().rfind(|l| l.3).unwrap().0 as f32 / 48_000.0;
        let late = last as f32 / 48_000.0 - 8.0;
        assert!((struck - lasts - late).abs() < 0.02 && lasts > 8.2, "{struck}, {lasts} and {late}");
        assert!(slowest < 0.6 && rig.engine.clock.flow() == 1.0, "{slowest}");
        // and into memory it takes as long
        let take = |manner| Take { from: 0.0, to: 8.0, before: 0.0, after: 1.0, hands: (true, true), manner, voicing: Voicing::BARE };
        let long = |manner| record(&score, &bundled(), 16_000, &take(manner)).unwrap().len() as f32 / 32_000.0;
        assert!((long(much) - lasts - 1.0).abs() < 0.01 && long(Manner::WRITTEN) == 9.0);
    }

    #[test]
    fn a_key_struck_again_at_once_sounds_as_long_as_it_should() {
        use crate::midi::{made_up::score_of, Hand};
        let score = score_of(&[(0, 480, 60, Hand::R), (480, 480, 60, Hand::R), (960, 480, 60, Hand::R)]);
        let mut rig = Rig::new(build_events(&score, 48_000, (true, true), &Manner::WRITTEN), vec![], 1.0);
        rig.run(150);
        let turns: Vec<_> = rig.seq.instrument.own.log.iter().map(|l| (l.0, l.3)).collect();
        assert_eq!(turns, [(0, true), (24_000, false), (24_000, true), (48_000, false), (48_000, true), (72_000, false)]);
    }

    #[test]
    fn a_key_is_never_let_go_after_it_is_struck_again() {
        use crate::midi::{made_up::score_of, Hand};
        let notes: Vec<_> = (0..40u64).flat_map(|i| [(i * 240, 240, 60, Hand::R), (i * 240, 240, 64, Hand::R), (i * 240, 240, 40, Hand::L)]).collect();
        let cover = Cover { melody: 1.0, phrasing: 1.0, timing: 1.0, pedal: 1.0 };
        let part = build_part(&score_of(&notes), 48_000, (true, true), &Manner { cover, ..Manner::WRITTEN });
        for pitch in [40, 60, 64] {
            let turns: Vec<bool> = part.events.iter().filter(|e| e.pitch == pitch).map(|e| e.on).collect();
            assert!(turns.len() == 80 && turns.chunks(2).all(|c| c == [true, false]), "{pitch}");
        }
    }

    #[test]
    fn an_added_pedal_holds_the_notes_and_the_strings() {
        use crate::midi::{made_up::score_of, Hand};
        let notes = [(0, 480, 48, Hand::L), (480, 480, 52, Hand::L), (960, 960, 55, Hand::L), (1920, 1920, 53, Hand::L)];
        let score = score_of(&notes);
        let part = |pedal| build_part(&score, 1000, (true, true), &Manner { cover: Cover { pedal, ..Cover::NONE }, ..Manner::WRITTEN });
        let ends = |pedal| part(pedal).events.iter().filter(|e| !e.on).map(|e| (e.pitch, e.frame)).collect::<Vec<_>>();
        assert_eq!(ends(0.0), [(48, 500), (52, 1000), (55, 2000), (53, 4000)]);
        assert_eq!(ends(1.0), [(48, 2000), (52, 2000), (55, 2000), (53, 4000)], "until the harmony changes");
        // a little of it holds them only a little longer
        let little = ends(0.3);
        assert!(little[0].0 == 48 && little[0].1 > 600 && little[0].1 < 1000, "{little:?}");
        assert!(part(0.0).pedal.is_empty() && part(1.0).pedal.iter().map(|p| p.1).collect::<Vec<_>>() == [80, 0, 80, 0]);
    }

    #[test]
    fn the_soft_pedal_makes_a_note_rounder_and_leaves_the_others() {
        // yours reaches the notes that come after it
        let mut rig = Rig::new(vec![on(0, 40), SeqEvent { soft: true, ..on(10, 41) }], vec![], 1.0);
        let key = |rig: &Rig, pitch| rig.engine.fingers().play(Input::Key(InputNote { pitch, vel: 90, on: true }));
        key(&rig, 60);
        rig.engine.fingers().play(Input::Soft(127));
        key(&rig, 62);
        rig.engine.fingers().play(Input::Soft(0));
        key(&rig, 64);
        rig.run(1);
        assert_eq!(rig.seq.instrument.own.softly, [62, 41]);

        let sound_font = bundled();
        let sharp = |felt: f32, soft: bool, before: bool| {
            let mut piano = Piano::new(&sound_font, 24_000).unwrap();
            piano.voice(&Voicing { felt, ..Voicing::BARE });
            if before {
                piano.note_on(0, 60, 90);
            }
            piano.soften(soft);
            if !before {
                piano.note_on(0, 60, 90);
            }
            let (mut l, mut r) = (vec![0f32; 24_000], vec![0f32; 24_000]);
            piano.render(&mut l, &mut r);
            let power = |of: &mut dyn Iterator<Item = f32>| of.map(|s| s * s).sum::<f32>().sqrt();
            // how much of it is really high
            power(&mut l.windows(3).map(|w| w[2] - 2.0 * w[1] + w[0])) / power(&mut l.iter().copied())
        };
        let plain = sharp(1.0, false, false);
        assert!(sharp(1.0, true, false) < plain * 0.8, "{} of {plain}", sharp(1.0, true, false));
        assert_eq!(sharp(1.0, true, true), plain, "one that was struck before it stays as it was");
        assert_eq!(sharp(0.0, true, false), plain, "and it can be only quieter");
    }

    #[test]
    fn notes_land_on_time_at_any_speed() {
        for (tempo, want) in [(1.5, 600i64), (1.0, 900), (0.5, 1800)] {
            let mut rig = Rig::new(vec![on(900, 60)], vec![], tempo);
            rig.run(6);
            let at = rig.seq.instrument.own.log[0].0 as i64;
            assert!((at - want).abs() <= 1, "at {tempo}x struck on {at}, wanted {want}");
        }
    }

    #[test]
    fn every_note_is_struck_exactly_once() {
        for tempo in [0.25, 0.37, 0.71, 1.0, 1.5] {
            let events: Vec<_> = (0..300).map(|i| on(i * 23, 60)).collect();
            let mut rig = Rig::new(events, vec![], tempo);
            rig.run(80);
            assert_eq!(rig.seq.instrument.own.log.len(), 300, "at {tempo}x");
        }
    }

    #[test]
    fn the_metronome_ticks_on_time() {
        let mut rig = Rig::new(vec![], vec![Click { frame: 700, accent: true }], 1.0);
        rig.engine.set_metronome(true);
        rig.run(3);
        assert_eq!(rig.seq.instrument.own.log, vec![(700, DRUM_CHANNEL, 76, true)]);
    }

    #[test]
    fn a_piano_of_your_own_gets_the_music_and_the_clicks_stay_here() {
        let (wire, sent) = crate::wire::tests::loose();
        let mut rig = Rig::new(vec![on(0, 60), on(700, 64), off(2000, 60)], vec![Click { frame: 700, accent: true }], 1.0);
        rig.engine.set_metronome(true);
        rig.engine.set_wire(Some(wire));
        let begun = Instant::now();
        rig.run(1);
        rig.engine.fingers().play(Input::Key(InputNote { pitch: 72, vel: 70, on: true }));
        rig.run(1);
        assert_eq!(rig.seq.instrument.own.log, [(700, DRUM_CHANNEL, 76, true)]);
        let got: Vec<_> = sent.try_iter().collect();
        assert_eq!(got.iter().map(|(_, m)| *m).collect::<Vec<_>>(), [[0x90, 60, 90], [0x90, 72, 70], [0x90, 64, 90]]);
        // as far apart as they are written, though both were handed over at once
        let apart = (got[2].0 - got[1].0).as_secs_f32();
        assert!((0.0..0.1).contains(&(got[0].0 - begun).as_secs_f32()) && apart < 700.0 / 48_000.0);
        // pausing lets go there as well, and so does pulling it out
        rig.engine.pause();
        rig.run(1);
        assert_eq!(sent.try_iter().map(|(_, m)| m).collect::<Vec<_>>(), [[0x80, 60, 0], [0x80, 64, 0]]);
        rig.engine.set_wire(None);
        rig.engine.play(None);
        rig.run(4);
        rig.engine.drop_old_wires();
        assert_eq!(sent.try_iter().map(|(_, m)| m).collect::<Vec<_>>(), [[0x80, 72, 0]]);
        assert!(sent.recv().is_err(), "nobody is at the other end any more");
        // the pause took one buffer
        assert_eq!(rig.seq.instrument.own.log.last(), Some(&(2512, 0, 60, false)));
    }

    #[test]
    fn the_notes_of_an_extension_play_whether_or_not_the_music_does() {
        let mut rig = Rig::new(vec![on(700, 60)], vec![], 0.5);
        rig.engine.pause();
        rig.engine.play_extra(&[(64, 0.01, 0.02, 1.0), (67, 0.0, 0.05, 0.5)]);
        rig.run(4);
        // to the sample, by their own clock, which no speed changes
        let rate = 48_000.0f32;
        let at = |seconds: f32| (seconds * rate).round() as usize;
        assert_eq!(rig.seq.instrument.own.log, [(0, 3, 67, true), (at(0.01), 3, 64, true), (at(0.03), 3, 64, false)]);
        rig.engine.extra_off();
        rig.run(8);
        assert_eq!(rig.seq.instrument.own.log.len(), 3, "what was still to come is forgotten");
    }

    #[test]
    fn a_recording_is_a_voice_of_its_own() {
        let recorded = SeqEvent { hand: RECORDING, ..on(500, 60) };
        let mut rig = Rig::new(vec![on(500, 60), recorded], vec![], 1.0);
        // both hands muted, and you still hear yourself
        rig.engine.set_mute_mask(0b11);
        rig.run(2);
        assert_eq!(rig.seq.instrument.own.log, [(500, VOICES[2], 60, true)]);
    }

    #[test]
    fn changing_hands_mid_note_lets_go_of_it() {
        let mut rig = Rig::new(vec![on(0, 60), off(3000, 60)], vec![], 1.0);
        rig.run(2);
        rig.engine.send(Command::SwapPart(Part::default()));
        rig.run(1);
        assert_eq!(rig.seq.instrument.own.log.last(), Some(&(1024, 0, 60, false)));
        // …but a note the new plan still releases is left ringing
        let mut rig = Rig::new(vec![on(0, 60), off(3000, 60)], vec![], 1.0);
        rig.run(2);
        rig.engine.send(Command::SwapPart(only(vec![on(0, 60), off(3000, 60)])));
        rig.run(6);
        assert_eq!(rig.seq.instrument.own.log, vec![(0, 0, 60, true), (3000, 0, 60, false)]);
    }

    #[test]
    fn a_hold_stops_the_clock_exactly_there() {
        let mut rig = Rig::new(vec![on(1001, 60)], vec![], 0.7);
        rig.engine.set_hold_frame(1001);
        rig.run(8);
        assert!(rig.engine.clock.is_held());
        assert!(rig.seq.instrument.own.log.is_empty(), "the held note waits for you");
        rig.engine.set_hold_frame(u64::MAX);
        rig.run(1);
        assert_eq!(rig.seq.instrument.own.log.len(), 1);
    }

    #[test]
    fn the_clock_answers_with_the_new_place_at_once() {
        let mut rig = Rig::new(vec![], vec![], 1.0);
        rig.run(50);
        assert!(rig.engine.clock.seconds() > 0.5);
        rig.engine.seek(12.0);
        assert_eq!(rig.engine.clock.seconds(), 12.0, "before the audio thread has even woken");
        rig.run(1);
        assert!((rig.engine.clock.seconds() - 12.01).abs() < 0.01);
        rig.engine.pause();
        assert!(!rig.engine.clock.is_playing());
    }

    #[test]
    fn the_song_ends() {
        let mut rig = Rig::new(vec![on(999_000, 60), off(1_000_000, 60)], vec![], 1.0);
        rig.engine.seek(999_500.0 / 48_000.0);
        rig.run(4);
        assert!(!rig.engine.clock.is_playing());
        assert_eq!(rig.engine.clock.frames(), 1_000_000.0);
        assert!(rig.seq.instrument.own.log.iter().any(|l| !l.3), "its last key is let go");
    }

    const BAR: Lead = Lead { beats: 4, beat: 500.0, at: 0, into: 0.0 };

    #[test]
    fn a_bar_is_counted_before_the_music() {
        for (tempo, wait) in [(1.0, 500), (0.5, 1000)] {
            let mut rig = Rig::new(vec![on(0, 60)], vec![], tempo);
            rig.engine.pause();
            rig.engine.play(Some(BAR));
            rig.run(1);
            assert!(rig.engine.clock.lead_seconds() > 0.0 && rig.engine.clock.seconds() == 0.0);
            rig.run(12);
            let beat = |n: usize, pitch| (n * wait, DRUM_CHANNEL, pitch, true);
            assert_eq!(rig.seq.instrument.own.log, vec![beat(0, 76), beat(1, 77), beat(2, 77), beat(3, 77), (4 * wait, 0, 60, true)], "at {tempo}x");
            assert_eq!(rig.engine.clock.lead_seconds(), 0.0);
        }
    }

    #[test]
    fn counting_in_keeps_to_the_beats_of_the_piece() {
        // from halfway through the third beat: the beats before it, then half a beat
        let lead = Lead { at: 2, into: 250.0, ..BAR };
        let mut rig = Rig::new(vec![on(0, 60)], vec![], 1.0);
        rig.engine.pause();
        rig.engine.play(Some(lead));
        rig.run(6);
        let log: Vec<_> = rig.seq.instrument.own.log.iter().map(|l| (l.0, l.2)).collect();
        assert_eq!(log, [(0, 77), (500, 77), (1000, 76), (1500, 77), (2000, 77), (2250, 60)]);
        // what is shown while it counts: three, four, one, two, three
        let shown: Vec<u32> = [2250.0, 1700.0, 1250.0, 750.0, 200.0].into_iter().map(|left| lead.counted(left)).collect();
        assert_eq!(shown, [3, 4, 1, 2, 3]);
        let shown: Vec<u32> = [2000.0, 1501.0, 1500.0, 999.0, 1.0].into_iter().map(|left| BAR.counted(left)).collect();
        assert_eq!(shown, [1, 1, 2, 3, 4]);
    }

    #[test]
    fn a_pause_or_a_jump_ends_the_counting() {
        let mut rig = Rig::new(vec![], vec![], 1.0);
        rig.engine.play(Some(BAR));
        rig.run(1);
        rig.engine.pause();
        rig.run(1);
        assert_eq!(rig.engine.clock.lead_seconds(), 0.0);
        rig.engine.play(Some(BAR));
        rig.engine.seek(1.0);
        rig.run(1);
        assert!(rig.engine.clock.seconds() > 1.0, "it plays from there");
    }

    /// the loop's own notes, and one right after it that must stay silent
    fn looping(lead: Option<Lead>, tempo: f32) -> Rig {
        let rig = Rig::new(vec![on(0, 50), on(4800, 60), on(9600, 62)], vec![], tempo);
        rig.engine.set_loop(Some((0.1, 0.2)), lead);
        rig.engine.seek(0.1);
        rig
    }

    #[test]
    fn a_loop_turns_on_the_very_sample() {
        for tempo in [1.0, 0.5] {
            let mut rig = looping(None, tempo);
            rig.run(40);
            let turn = (4800.0 / tempo) as usize;
            let struck: Vec<_> = rig.seq.instrument.own.log.iter().map(|l| (l.0, l.2)).collect();
            let want: Vec<_> = (0..struck.len()).map(|i| (i * turn, 60)).collect();
            assert!(struck.len() >= 3);
            assert_eq!(struck, want, "at {tempo}x");
            assert_eq!(rig.engine.clock.laps(), struck.len() as u64 - 1);
        }
    }

    #[test]
    fn a_loop_can_count_in_each_time_round() {
        let mut rig = looping(Some(BAR), 1.0);
        rig.run(20);
        let struck: Vec<_> = rig.seq.instrument.own.log.iter().map(|l| (l.0, l.2)).collect();
        assert_eq!(struck, [(0, 60), (4800, 76), (5300, 77), (5800, 77), (6300, 77), (6800, 60)]);
    }

    #[test]
    fn beyond_a_loop_the_music_plays_on() {
        let mut rig = looping(None, 1.0);
        rig.engine.seek(0.2);
        rig.run(4);
        assert_eq!(rig.seq.instrument.own.log, vec![(0, 0, 62, true)]);
        assert_eq!(rig.engine.clock.laps(), 0);
        // but a loop up to the end of the piece is never stepped over
        let mut rig = looping(None, 1.0);
        rig.engine.set_loop(Some((20.0, 1_000_100.0 / 48_000.0)), None);
        rig.engine.seek(1_000_000.0 / 48_000.0);
        rig.run(2);
        assert!(rig.engine.clock.is_playing());
        assert_eq!(rig.engine.clock.laps(), 1);
    }

    fn bundled() -> Arc<SoundFont> {
        Arc::new(SoundFont::new(&mut std::fs::File::open("assets/upright-piano.sf2").unwrap()).unwrap())
    }

    #[test]
    fn a_room_is_what_the_synthesizer_would_have_made_of_it() {
        // it was always there before it could be chosen, at 40 of 127
        let sound_font = bundled();
        let (mut before, mut now) = (Synthesizer::new(&sound_font, &SynthesizerSettings::new(48_000)).unwrap(), Piano::new(&sound_font, 48_000).unwrap());
        now.voice(&Voicing { room: Room::Room, reverb: 40.0 / 127.0, ..Voicing::BARE });
        let buffers = || (vec![0f32; 48_000], vec![0f32; 48_000]);
        // until it has slid there
        now.render(&mut buffers().0, &mut buffers().1);
        let ((mut l, mut r), (mut left, mut right)) = (buffers(), buffers());
        for pitch in [48, 64, 67] {
            before.note_on(0, pitch, 100);
            now.note_on(0, pitch, 100);
        }
        before.render(&mut l, &mut r);
        now.render(&mut left, &mut right);
        let power = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt();
        let nothing = vec![0f32; 48_000];
        assert!(power(&l, &left) < power(&l, &nothing) * 0.01 && power(&r, &right) < power(&r, &nothing) * 0.01, "{} of {}", power(&l, &left), power(&l, &nothing));
    }

    #[test]
    fn the_middle_pedal_holds_the_keys_that_were_down() {
        let mut rig = Rig::new(vec![], vec![], 1.0);
        let said = |rig: &mut Rig| {
            rig.run(1);
            std::mem::take(&mut rig.seq.instrument.own.log).into_iter().map(|(_, _, pitch, on)| (pitch, on)).collect::<Vec<_>>()
        };
        let key = |rig: &Rig, on, pitch| rig.engine.fingers().play(Input::Key(InputNote { pitch, vel: 90, on }));
        let middle = |rig: &Rig, down| rig.engine.fingers().play(Input::Sostenuto(down));
        key(&rig, true, 48);
        key(&rig, true, 50);
        middle(&rig, true);
        key(&rig, true, 60);
        assert_eq!(said(&mut rig), [(48, true), (50, true), (60, true)]);
        key(&rig, false, 60);
        key(&rig, false, 48);
        // some pianos say so again and again
        middle(&rig, true);
        assert_eq!(said(&mut rig), [(60, false)]);
        middle(&rig, false);
        assert_eq!(said(&mut rig), [(48, false)], "50 is still under a finger");
        key(&rig, false, 50);
        assert_eq!(said(&mut rig), [(50, false)]);
    }

    #[test]
    fn a_sound_keeps_the_chorus_it_asks_for() {
        let plain = bundled();
        assert!(!wants_chorus(&plain, &plain.get_presets()[0]), "an upright piano has none");
        // the same piano, asking for one instead of saying how it is damped
        let mut file = std::fs::read("assets/upright-piano.sf2").unwrap();
        let first = file.windows(4).position(|w| w == b"igen").unwrap() + 8;
        assert_eq!(file[first..first + 2], [38, 0]);
        file[first..first + 4].copy_from_slice(&[15, 0, 0xF4, 0x01]);
        let sound_font = Arc::new(SoundFont::new(&mut std::io::Cursor::new(file)).unwrap());
        assert!(wants_chorus(&sound_font, &sound_font.get_presets()[0]));
        // and where there is no room, there is none, though it does both
        let mut settings = SynthesizerSettings::new(24_000);
        let ringing = |settings: &SynthesizerSettings, dry: bool| {
            let mut synth = Synthesizer::new(&sound_font, settings).unwrap();
            if dry {
                in_no_room(&mut synth);
            }
            synth.note_on(0, 60, 100);
            let (mut l, mut r) = (vec![0f32; 24_000], vec![0f32; 24_000]);
            synth.render(&mut l, &mut r);
            synth.note_off_all(true);
            synth.render(&mut l, &mut r);
            l[2000..].iter().map(|s| s * s).sum::<f32>().sqrt()
        };
        let (wet, dry) = (ringing(&settings, false), ringing(&settings, true));
        settings.enable_reverb_and_chorus = false;
        assert!(ringing(&settings, true) == 0.0 && dry < wet * 0.25, "{dry} of {wet}");
    }

    #[test]
    fn the_soft_pedal_of_a_piece_softens_it_unless_you_say_no() {
        let mut score = crate::midi::read_midi(include_bytes!("../assets/canon-mids/canon_per_3_violini_e_basso.mid"), &Default::default()).unwrap();
        let first = |score: &Score, pedal| build_events(score, 1000, (true, true), &Manner { pedal, ..Manner::WRITTEN }).iter().find(|e| e.on).unwrap().vel;
        let full = first(&score, true);
        score.notes.iter_mut().for_each(|n| n.soft = true);
        assert_eq!(first(&score, false), full);
        assert!((first(&score, true) as f32 - full as f32 * 0.7).abs() <= 1.0);
    }

    #[test]
    fn without_its_pedal_a_note_stops_with_its_key() {
        let note = crate::midi::Note { t: 0.0, d: 0.5, s: 2.0, p: 60, v: 0.7, hand: crate::midi::Hand::R, track: 0, tick_on: 0, tick_off: 1, finger: None, alter: None, soft: false, half: None };
        let score = Score { notes: vec![note], division: 480, tempo_map: vec![(0, 500_000)], key_sig: 0, time_sig: (4, 2), bars: vec![], bass: vec![], track_names: vec![], duration: 2.0, asks: Default::default(), pedal: Vec::new() };
        let ends = |pedal| build_events(&score, 1000, (true, true), &Manner { pedal, ..Manner::WRITTEN })[1].frame;
        assert_eq!((ends(true), ends(false)), (2000, 500));
        // and in a film, where the room is heard after the last note as well
        let after = |room, pedal| {
            let take = Take { from: 0.0, to: 2.0, before: 0.0, after: 1.5, hands: (true, true), manner: Manner { pedal, ..Manner::WRITTEN }, voicing: Voicing { room, reverb: 1.0, ..Voicing::BARE } };
            let sound = record(&score, &bundled(), 24_000, &take).unwrap();
            let loud = |from: f32, to: f32| sound[(from * 48_000.0) as usize..(to * 48_000.0) as usize].iter().map(|s| (*s as f64).powi(2)).sum::<f64>().sqrt();
            loud(1.2, 1.8) / loud(0.0, 0.4)
        };
        let (bare, held, church) = (after(Room::None, false), after(Room::None, true), after(Room::Church, false));
        assert!(bare < held * 0.1 && bare < church * 0.1, "{bare} {held} {church}");
    }

    /// what is struck and let go in this many buffers, and when
    fn heard(rig: &mut Rig, buffers: usize) -> Vec<(usize, i32, bool)> {
        rig.run(buffers);
        std::mem::take(&mut rig.seq.instrument.own.log).into_iter().map(|(at, _, pitch, on)| (at, pitch, on)).collect()
    }

    #[test]
    fn the_pedal_holds_what_was_let_go() {
        let mut rig = Rig::new(vec![], vec![], 1.0);
        let play = |rig: &Rig, input| rig.engine.fingers().play(input);
        let key = |pitch, on| Input::Key(InputNote { pitch, vel: 90, on });
        play(&rig, Input::Pedal(127));
        play(&rig, key(60, true));
        play(&rig, key(60, false));
        play(&rig, key(62, true));
        assert_eq!(heard(&mut rig, 500), [(0, 60, true), (0, 62, true)], "for as long as it is down");
        // struck again, it is under a finger when the pedal comes up
        play(&rig, key(60, true));
        play(&rig, Input::Pedal(0));
        assert_eq!(heard(&mut rig, 1).len(), 1);
        play(&rig, key(60, false));
        play(&rig, key(62, false));
        assert_eq!(heard(&mut rig, 1).iter().map(|h| (h.1, h.2)).collect::<Vec<_>>(), [(60, false), (62, false)]);
        // and to let go of everything is to let go of the pedal too
        play(&rig, Input::Pedal(127));
        play(&rig, key(60, true));
        rig.engine.live_off();
        play(&rig, key(64, true));
        play(&rig, key(64, false));
        assert_eq!(heard(&mut rig, 1).last().map(|h| (h.1, h.2)), Some((64, false)));
    }

    #[test]
    fn a_pedal_halfway_down_holds_for_a_while() {
        let after = |down: u8| {
            let mut rig = Rig::new(vec![], vec![], 1.0);
            rig.engine.fingers().play(Input::Pedal(down));
            rig.engine.fingers().play(Input::Key(InputNote { pitch: 60, vel: 90, on: true }));
            rig.engine.fingers().play(Input::Key(InputNote { pitch: 60, vel: 0, on: false }));
            // the foot trembles a little
            for i in 0..600 {
                rig.engine.fingers().play(Input::Pedal(down + (i % 2) as u8));
                rig.run(1);
            }
            rig.seq.instrument.own.log.iter().find(|l| !l.3).map(|l| l.0 as f32 / 48_000.0)
        };
        assert_eq!(after(10), Some(0.0));
        let (little, half) = (after(30).unwrap(), after(55).unwrap());
        assert!(little > 0.1 && little < 0.3 && half > 0.6 && half < 1.4, "{little} and {half}");
        assert_eq!((after(64).is_some(), after(100)), (true, None));
    }

    #[test]
    fn dials_stay_where_they_are_when_a_piece_is_opened() {
        let mut rig = Rig::new(vec![], vec![], 1.0);
        rig.engine.fingers().play(Input::Dial(Dial::Expression, 90));
        assert_eq!(heard(&mut rig, 1), [(0, 1011, true)]);
        let jump = rig.engine.announce_jump(0);
        rig.engine.send(Command::SetSong { part: Part::default(), clicks: vec![], end: 100, jump });
        assert_eq!(heard(&mut rig, 1).iter().map(|h| h.1).collect::<Vec<_>>(), [1011]);
    }

    #[test]
    fn a_song_can_change_while_it_plays() {
        let mut rig = Rig::new(vec![on(0, 60), off(30_000, 60), on(3000, 64)], vec![], 1.0);
        rig.run(2);
        let before = rig.engine.clock.seconds();
        // the long note is gone, another is later, and the song ends sooner
        rig.engine.send(Command::ChangeSong { part: only(vec![on(4000, 64), off(4100, 64)]), clicks: vec![], end: 5000 });
        assert_eq!(rig.engine.clock.seconds(), before, "it doesn't jump");
        assert_eq!(heard(&mut rig, 12), [(0, 60, true), (1024, 60, false), (4000, 64, true), (4100, 64, false)]);
        assert!(!rig.engine.clock.is_playing() && (rig.engine.clock.seconds() * 48_000.0 - 5000.0).abs() < 2.0);
    }

    #[test]
    fn a_key_is_timed_between_two_buffers() {
        let mut rig = Rig::new(vec![], vec![], 0.5);
        rig.run(20);
        let clock = rig.engine.clock.clone();
        let asked = Instant::now();
        let at = clock.seconds_at(asked);
        assert!(at <= clock.seconds() && at > clock.seconds() - 0.02, "{at} of {}", clock.seconds());
        // a moment earlier, at half speed, is half as much earlier in the song
        let earlier = clock.seconds_at(asked - Duration::from_millis(60));
        assert!((at - earlier - 0.03).abs() < 0.012, "{at} and {earlier}");
        rig.engine.seek(30.0);
        assert_eq!(clock.seconds_at(asked), 30.0);
    }

    #[test]
    fn a_control_reaches_the_piano() {
        let sound_font = bundled();
        let loudness = |expression: u8, tone: f32| {
            let mut piano = Piano::new(&sound_font, 48_000).unwrap();
            piano.control(LIVE_CHANNEL, Dial::Expression.number(), expression);
            piano.voice(&Voicing { tone, ..Voicing::BARE });
            piano.note_on(LIVE_CHANNEL, 100, 100);
            let (mut l, mut r) = (vec![0f32; 24_000], vec![0f32; 24_000]);
            piano.render(&mut l, &mut r);
            // how loud it is, and how much of that is high
            let power = |of: &mut dyn Iterator<Item = f32>| of.map(|s| s * s).sum::<f32>().sqrt();
            (power(&mut l.iter().copied()), power(&mut l.windows(2).map(|w| w[1] - w[0])))
        };
        let (plain, high) = loudness(127, 0.0);
        assert!(loudness(40, 0.0).0 < plain * 0.3);
        let (bright, dark) = (loudness(127, 1.0).1 / high, loudness(127, -1.0).1 / high);
        assert!(bright > 1.4 && dark < 0.85, "{bright} and {dark}");
    }

    #[test]
    fn another_sound_takes_over_while_the_music_plays() {
        let mut file = std::fs::read("assets/upright-piano.sf2").unwrap();
        let read = |file: &[u8]| Arc::new(SoundFont::new(&mut std::io::Cursor::new(file)).unwrap());
        let piano = read(&file);
        // the same instrument with nothing recorded in it
        let samples = file.windows(4).position(|w| w == b"smpl").unwrap() + 4;
        let long = u32::from_le_bytes(file[samples..samples + 4].try_into().unwrap()) as usize;
        file[samples + 4..samples + 4 + long].fill(0);
        let mute = read(&file);

        let clock = Arc::new(Clock::new(48_000));
        let (commands, rx) = mpsc::channel();
        let mut seq = Sequencer::new(Piano::new(&piano, 48_000).unwrap(), clock.clone(), rx);
        let engine = AudioEngine { clock, silent: true, commands, back: mpsc::channel(), back_wire: mpsc::channel(), voicing: Cell::new(Voicing::BARE), _stream: None };
        let jump = engine.announce_jump(0);
        let events = (0..40).map(|i| on(i * 12_000, 60)).collect();
        engine.send(Command::SetSong { part: only(events), clicks: vec![], end: 1_000_000, jump });
        engine.play(None);
        let mut loudest = || {
            let mut heard = vec![0f32; 96_000];
            seq.render(&mut heard, 2);
            heard.iter().fold(0f32, |most, s| most.max(s.abs()))
        };
        assert!(loudest() > 0.01);
        engine.set_sound(&mute).unwrap();
        assert_eq!(loudest(), 0.0);
        // and still the metronome clicks
        engine.play(Some(Lead { beats: 4, beat: 12_000.0, at: 0, into: 0.0 }));
        assert!(loudest() > 0.01);
        engine.set_sound(&piano).unwrap();
        assert!(loudest() > 0.01);
        // and the music went on meanwhile
        assert!((engine.clock.seconds() - 3.0).abs() < 0.1, "at {}", engine.clock.seconds());
    }

    #[test]
    fn a_key_held_down_dies_away() {
        for pitch in [24, 40, 60] {
            let mut piano = Piano::new(&bundled(), 16_000).unwrap();
            piano.note_on(0, pitch, 100);
            let mut second = || {
                let (mut l, mut r) = (vec![0f32; 16_000], vec![0f32; 16_000]);
                piano.render(&mut l, &mut r);
                l.iter().map(|s| s * s).sum::<f32>().sqrt()
            };
            let heard: Vec<f32> = (0..26).map(|_| second()).collect();
            assert!(heard[4] > heard[0] * 0.01, "{pitch} is over too soon: {heard:?}");
            assert!(heard[25] < heard[0] * 0.001, "{pitch} hums on: {heard:?}");
        }
    }

    #[test]
    fn the_metronome_is_short_and_loudest_on_the_bar() {
        let struck = |accent| {
            let mut wood = Piano::new(&bundled(), 48_000).unwrap();
            tick(&mut wood, accent);
            let (mut l, mut r) = (vec![0f32; 12_000], vec![0f32; 12_000]);
            wood.render(&mut l, &mut r);
            let loudest = |part: &[f32]| part.iter().fold(0f32, |most, s| most.max(s.abs()));
            assert!(l[0].abs() < 0.001 && loudest(&l[..240]) == loudest(&l), "it begins at once, and doesn't crackle");
            assert!(loudest(&l[3_000..]) < loudest(&l) * 0.02 && loudest(&l[9_000..]) == 0.0, "it is over before the next");
            loudest(&l)
        };
        assert!(struck(true) > struck(false) * 1.5);
    }

    #[test]
    fn a_silent_engine_still_keeps_time() {
        let engine = AudioEngine::without_output();
        engine.play(None);
        std::thread::sleep(std::time::Duration::from_millis(120));
        let t = engine.clock.seconds();
        assert!((0.05..0.5).contains(&t), "moved {t}");
    }
}

#[cfg(test)]
mod click_tests {
    use super::*;
    use crate::midi::{Note, Hand, Score};

    #[test]
    fn clicks_mark_every_beat() {
        let score = Score {
            notes: vec![Note { t: 0.0, d: 4.0, s: 4.0, p: 60, v: 0.8, hand: Hand::R, track: 0, tick_on: 0, tick_off: 1920, finger: None, alter: None, soft: false, half: None }],
            division: 480,
            tempo_map: vec![(0, 500_000)], // 120bpm — a quarter is half a second
            key_sig: 0,
            time_sig: (4, 2),              // 4/4 — the bar is 2 seconds here
            bars: vec![],
            bass: vec![],
            track_names: vec![],
            duration: 4.0,
            asks: Default::default(),
            pedal: Vec::new(),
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
