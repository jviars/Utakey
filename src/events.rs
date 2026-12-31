//! The event bus. Everything interesting that happens in the player is
//! broadcast here, and `host.rs` passes it on to the extensions that listen.
//! The names are part of what extensions are written against.

use std::sync::{Arc, Mutex};

use serde::Serialize;

use crate::midi::{Hand, Score};

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum AppEvent {
    /// a song was loaded or swapped
    SongLoaded {
        /// its id in the library
        piece: String,
        title: String,
        duration: f32,
        note_count: usize,
        key_sig: i8,
        time_sig: (u8, u8),
    },
    Play { at: f32 },
    Pause { at: f32 },
    Seek { to: f32 },
    /// the song reached its end
    Ended,
    /// a judged pass is over; accuracy is 0..1
    Graded { piece: String, mode: String, grade: String, accuracy: f32, timing_ms: f32, speed: f32 },
    /// you have played a bar, counted from 1, in a mode that judges
    BarPlayed { bar: usize, hits: u32, misses: u32, extras: u32 },
    /// the loop has gone round. `clean` if there was hardly a mistake in it;
    /// `None` where nobody judges
    Lap { from: f32, to: f32, accuracy: Option<f32>, clean: Option<bool>, speed: f32 },
    /// other bars go round and round now, or none
    LoopChanged { from: Option<f32>, to: Option<f32> },
    /// the open piece is played this many half steps higher now
    Transposed { piece: String, by: i8 },
    /// practice time was written down: how much, and how much today, in
    /// seconds, and what day that is where you are
    Practised { seconds: f32, today: f32, day: String },
    /// you recorded yourself, from one moment to another: how many of the
    /// notes written there you played, how many you played that aren't, and how
    /// late they came on average
    Recorded { piece: String, from: f32, to: f32, right: usize, wanted: usize, extras: usize, late_ms: f32 },
    /// the piece was closed and Home is showing
    WentHome,
    /// the music struck a note. There are many, so listeners ask for them
    NoteOn { pitch: u8, velocity: f32, hand: Hand },
    /// and let go of it
    NoteOff { pitch: u8, hand: Hand },
    /// you pressed a key: on a piano, the screen or the typing keys
    KeyDown { pitch: u8, velocity: f32 },
    KeyUp { pitch: u8 },
    /// the sustain pedal
    Pedal { down: bool },
    /// the look of the player changed
    ThemeChanged,
    /// a song is on the workbench of the Studio
    StudioOpened { song: String, title: String },
    /// somebody changed it, you or an extension: what the step is called, and
    /// how many there have been
    StudioChanged { song: String, step: u32, label: String },
    /// something else is chosen in it
    StudioPicked { picked: serde_json::Value },
    StudioClosed,
    /// the player window is closing
    Shutdown,
}

pub type EventHandler = Arc<dyn Fn(&AppEvent) + Send + Sync>;

#[derive(Default, Clone)]
pub struct EventBus {
    handlers: Arc<Mutex<Vec<EventHandler>>>,
}

impl EventBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn subscribe(&self, handler: EventHandler) {
        if let Ok(mut h) = self.handlers.lock() {
            h.push(handler);
        }
    }

    pub fn emit(&self, event: &AppEvent) {
        if let Ok(handlers) = self.handlers.lock() {
            for h in handlers.iter() {
                h(event);
            }
        }
    }

    pub fn emit_song_loaded(&self, piece: &str, title: &str, score: &Score) {
        self.emit(&AppEvent::SongLoaded {
            piece: piece.to_string(),
            title: title.to_string(),
            duration: score.duration,
            note_count: score.notes.len(),
            key_sig: score.key_sig,
            time_sig: score.time_sig,
        });
    }
}
