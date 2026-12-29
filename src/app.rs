//! The application state: song, playback, look, and how input moves it.

use macroquad::prelude::*;

use crate::audio::AudioEngine;
use crate::events::{AppEvent, EventBus};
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
    pub fall_seconds: f32,
}

impl App {
    pub fn new(audio: AudioEngine, bus: EventBus, sheet_font: macroquad::prelude::Font) -> Self {
        let settings = Settings::load();
        let mut registry = Registry::with_builtins();
        let loaded = crate::extension::load_extensions(&mut registry);
        for ext in &loaded {
            eprintln!("extension {} ({}): {}", ext.name, ext.kind, ext.status.describe());
        }

        let data: &[u8] = include_bytes!("../assets/canon-mids/canon_per_3_violini_e_basso.mid");
        let score = read_midi(data, &MidiOptions { split: settings.split }).expect("bundled canon must parse");
        bus.emit_song_loaded("Canon in D", &score);
        let song = Song {
            title: "Canon in D".into(),
            subtitle: "Johann Pachelbel".into(),
            score,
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
            fall_seconds: 2.8,
        }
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
        self.song = Song { title, subtitle: "Your music".into(), score };
        self.audio.set_song(&self.song.score);
        if let Some(font) = self.sheet_font.clone() {
            self.sheet = Some(SheetRenderer::new(font, engrave(&self.song.score)));
        }
        true
    }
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
