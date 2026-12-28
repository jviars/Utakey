//! The event bus. Everything interesting that happens in the player is
//! broadcast here. Extensions subscribe to these events — a YouTube uploader
//! wants SongLoaded, an AI companion wants Play/Pause, editor support wants
//! the score itself.

use std::sync::{Arc, Mutex};

use crate::midi::{Hand, Score};

#[derive(Clone, Debug)]
pub enum AppEvent {
    /// a song was loaded or swapped
    SongLoaded {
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
    /// a note started sounding — high frequency, extensions must opt in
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

    pub fn emit_song_loaded(&self, title: &str, score: &Score) {
        self.emit(&AppEvent::SongLoaded {
            title: title.to_string(),
            duration: score.duration,
            note_count: score.notes.len(),
            key_sig: score.key_sig,
            time_sig: score.time_sig,
        });
    }
}
