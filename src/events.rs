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
    /// the music struck a note. There are many, so listeners ask for them
    NoteOn { pitch: u8, velocity: f32, hand: Hand },
    /// the look of the player changed
    ThemeChanged,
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
