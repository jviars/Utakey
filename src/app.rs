//! The application state: song, playback, look, and how input moves it.

use macroquad::prelude::*;

use crate::audio::AudioEngine;
use crate::events::{AppEvent, EventBus};
use crate::library::Library;
use crate::midi::{read_midi, MidiOptions, Score};
use crate::registry::{Registry, WallpaperSource};
use crate::render::sheet::SheetRenderer;
use crate::render::sheet_model::engrave;
use crate::render::wallpaper;
use crate::settings::Settings;

pub struct Song {
    pub title: String,
    pub subtitle: String,
    pub score: Score,
    /// which library entry this song is — progress records against it
    pub piece_id: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Library,
    Player,
}

pub struct App {
    pub sheet_font: Option<macroquad::prelude::Font>,
    pub sheet: Option<SheetRenderer>,
    pub settings: Settings,
    pub registry: Registry,
    pub bus: EventBus,
    pub audio: AudioEngine,
    pub song: Song,
    /// current wallpaper texture and what produced it
    wp_texture: Option<Texture2D>,
    wp_key: String,
    wp_generated_at: f64,
    pub fall_seconds: f32,
    pub screen: Screen,
    pub library: Library,
    /// seconds of practice not yet written to the library
    practice_pending: f32,
    last_practice_flush: f64,
}

impl App {
    pub fn new(audio: AudioEngine, bus: EventBus, sheet_font: macroquad::prelude::Font) -> Self {
        let mut settings = Settings::load();
        let mut registry = Registry::with_builtins();
        let loaded = crate::extension::load_extensions(&mut registry);
        for ext in &loaded {
            eprintln!("extension {} ({}): {}", ext.name, ext.kind, ext.status.describe());
        }

        // a wallpaper or colour pair that no longer exists — renamed in an
        // update, or from an extension since removed — falls back quietly
        if registry.wallpaper(&settings.wallpaper_id).is_none() {
            settings.wallpaper_id = "builtin.moss".into();
        }
        if registry.color_pair(&settings.color_pair_id).is_none() {
            settings.color_pair_id = "builtin.coral-gold".into();
        }

        let mut library = Library::load();
        let data: &[u8] = include_bytes!("../assets/canon-mids/canon_per_3_violini_e_basso.mid");
        let score = read_midi(data, &MidiOptions { split: settings.split }).expect("bundled canon must parse");
        let bars = crate::render::sheet_model::engrave(&score).measure_times.len().saturating_sub(2);
        library.measure("bundled.canon", score.duration, bars);
        library.save();
        bus.emit_song_loaded("Canon in D", &score);
        let song = Song {
            title: "Canon in D".into(),
            subtitle: "Johann Pachelbel".into(),
            score,
            piece_id: "bundled.canon".into(),
        };
        audio.set_song(&song.score);
        audio.set_volume(settings.volume);

        let sheet = SheetRenderer::new(sheet_font.clone(), engrave(&song.score));
        App {
            sheet_font: Some(sheet_font),
            sheet: Some(sheet),
            settings,
            registry,
            bus,
            audio,
            song,
            wp_texture: None,
            wp_key: String::new(),
            wp_generated_at: 0.0,
            fall_seconds: 2.8,
            screen: Screen::Library,
            library,
            practice_pending: 0.0,
            last_practice_flush: 0.0,
        }
    }

    /// open a library piece in the player, picking up where it left off
    pub fn open_piece(&mut self, id: &str) -> bool {
        let entry = match self.library.piece(id).cloned() {
            Some(e) => e,
            None => return false,
        };
        let (data, title, subtitle) = match &entry.path {
            None => (
                include_bytes!("../assets/canon-mids/canon_per_3_violini_e_basso.mid").to_vec(),
                entry.title.clone(),
                entry.subtitle.clone(),
            ),
            Some(path) => match std::fs::read(path) {
                Ok(d) => (d, entry.title.clone(), entry.subtitle.clone()),
                Err(_) => return false,
            },
        };
        let score = match read_midi(&data, &MidiOptions { split: self.settings.split }) {
            Ok(s) => s,
            Err(_) => return false,
        };
        if score.notes.is_empty() {
            return false;
        }
        self.bus.emit_song_loaded(&title, &score);
        self.song = Song { title, subtitle, score, piece_id: id.to_string() };
        self.audio.set_song(&self.song.score);
        if let Some(font) = self.sheet_font.clone() {
            self.sheet = Some(SheetRenderer::new(font, engrave(&self.song.score)));
        }
        // a finished piece starts over; anything else picks up where it left off
        let resume = if entry.finished() { 0.0 } else { entry.furthest_second.max(0.0) };
        self.seek(resume);
        let now = miniquad::date::now();
        self.library.touch_played(id, now);
        self.library.save();
        self.screen = Screen::Player;
        self.audio.play();
        true
    }

    /// practise time accrues while the music plays; written out in sips
    pub fn tick_practice(&mut self, dt: f32) {
        if self.screen == Screen::Player && self.is_playing() {
            self.practice_pending += dt;
            // progress rides along: the furthest the music has ever reached
            let t = self.position();
            let bar = self
                .sheet
                .as_ref()
                .map(|s| s.eng.measure_at(t))
                .unwrap_or(0);
            self.library.record_progress(&self.song.piece_id.clone(), t, bar);
        }
        let now = miniquad::date::now();
        if self.practice_pending > 8.0 || (self.practice_pending > 0.0 && now - self.last_practice_flush > 20.0) {
            self.library.record_practice(self.practice_pending, now);
            self.practice_pending = 0.0;
            self.last_practice_flush = now;
            self.library.save();
        }
    }

    /// everything pending, written out — on the way home, and on the way out
    pub fn flush(&mut self) {
        if self.practice_pending > 0.0 {
            self.library.record_practice(self.practice_pending, miniquad::date::now());
            self.practice_pending = 0.0;
        }
        self.library.save();
        self.settings.save();
    }

    /// pause and go back to the library
    pub fn go_home(&mut self) {
        if self.is_playing() {
            self.audio.pause();
        }
        self.flush();
        self.screen = Screen::Library;
    }

    /// add a midi file to the library; returns the new piece id
    pub fn import_midi(&mut self, path: &std::path::Path) -> Option<String> {
        let data = std::fs::read(path).ok()?;
        let score = read_midi(&data, &MidiOptions { split: self.settings.split }).ok()?;
        if score.notes.is_empty() {
            return None;
        }
        let bars = crate::render::sheet_model::engrave(&score).measure_times.len().saturating_sub(2);
        let title = title_from_filename(path);
        let id = self.library.add_file(path, &data, title, score.duration, bars, miniquad::date::now());
        self.library.save();
        Some(id)
    }

    pub fn position(&self) -> f32 {
        self.audio.clock.seconds()
    }

    pub fn is_playing(&self) -> bool {
        self.audio.clock.is_playing()
    }

    pub fn toggle_play(&self) {
        if self.is_playing() {
            self.audio.pause();
            self.bus.emit(&AppEvent::Pause { at: self.position() });
        } else {
            // at the very end, start again
            if self.position() >= self.song.score.duration - 0.5 {
                self.seek(0.0);
            }
            self.audio.play();
            self.bus.emit(&AppEvent::Play { at: self.position() });
        }
    }

    pub fn seek(&self, to: f32) {
        let to = to.clamp(0.0, self.song.score.duration);
        self.audio.seek(to);
        self.bus.emit(&AppEvent::Seek { to });
    }

    /// The wallpaper texture for the current settings, regenerated when the
    /// selection or the blur changes.
    pub fn wallpaper_texture(&mut self) -> Option<Texture2D> {
        let key = format!("{}|{:.2}", self.settings.wallpaper_id, self.settings.blur);
        if key == self.wp_key {
            return self.wp_texture.clone();
        }
        // procedural generation costs real milliseconds; while a slider drags
        // the key changes every frame, so pace regeneration to a breeze
        let now = miniquad::date::now();
        if now - self.wp_generated_at < 0.14 && !self.wp_key.is_empty() {
            return self.wp_texture.clone();
        }
        self.wp_generated_at = now;
        let def = self.registry.wallpaper(&self.settings.wallpaper_id)?.clone();
        let texture = match &def.source {
            WallpaperSource::Procedural(kind) => {
                let img = wallpaper::generate(*kind, self.settings.blur);
                let tex = Texture2D::from_image(&img);
                tex.set_filter(FilterMode::Linear);
                tex
            }
            WallpaperSource::ImageFile(path) => {
                // load through the image crate macroquad re-uses
                let img = ::image::open(path).ok()?.to_rgba8();
                let (w, h) = (img.width() as u16, img.height() as u16);
                let mut mimg = Image::gen_image_color(w, h, BLACK);
                mimg.bytes.copy_from_slice(&img);
                let tex = Texture2D::from_image(&mimg);
                tex.set_filter(FilterMode::Linear);
                tex
            }
        };
        self.wp_texture = Some(texture.clone());
        self.wp_key = key;
        Some(texture)
    }

    pub fn invalidate_wallpaper(&mut self) {
        self.wp_key.clear();
    }

    /// load a new song from a midi file; returns false when the file won't parse
    pub fn load_midi_file(&mut self, path: &std::path::Path) -> bool {
        let data = match std::fs::read(path) {
            Ok(d) => d,
            Err(_) => return false,
        };
        let score = match read_midi(&data, &MidiOptions { split: self.settings.split }) {
            Ok(s) => s,
            Err(_) => return false,
        };
        if score.notes.is_empty() {
            return false;
        }
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().replace(['_', '-'], " "))
            .unwrap_or_else(|| "Untitled".into());
        // capitalise the first letter of each word for the title
        let title = title
            .split_whitespace()
            .map(|w| {
                let mut c = w.chars();
                match c.next() {
                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        self.bus.emit_song_loaded(&title, &score);
        self.song = Song { title, subtitle: "Your music".into(), score, piece_id: String::new() };
        self.audio.set_song(&self.song.score);
        if let Some(font) = self.sheet_font.clone() {
            self.sheet = Some(SheetRenderer::new(font, engrave(&self.song.score)));
        }
        true
    }
}

/// "fuer_elise.mid" becomes "Fuer Elise"
pub fn title_from_filename(path: &std::path::Path) -> String {
    let title = path
        .file_stem()
        .map(|s| s.to_string_lossy().replace(['_', '-'], " "))
        .unwrap_or_else(|| "Untitled".into());
    title
        .split_whitespace()
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Draw the wallpaper scaled to cover the window, then the dimming layer.
pub fn draw_wallpaper(tex: &Texture2D, darken: f32) {
    let sw = screen_width();
    let sh = screen_height();
    let tw = tex.width();
    let th = tex.height();
    let scale = (sw / tw).max(sh / th);
    let w = tw * scale;
    let h = th * scale;
    draw_texture_ex(
        tex,
        (sw - w) / 2.0,
        (sh - h) / 2.0,
        WHITE,
        DrawTextureParams { dest_size: Some(vec2(w, h)), ..Default::default() },
    );
    if darken > 0.01 {
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, darken * 0.75));
    }
}
