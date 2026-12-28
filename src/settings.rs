//! User settings, persisted as JSON in the config directory.

use serde::{Deserialize, Serialize};

use crate::extension::config_dir;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteStyle {
    Solid,
    Shaded,
    Glass,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteEffect {
    None,
    Ripples,
    Petals,
    Dust,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AirEffect {
    None,
    Mist,
    Rain,
    Snow,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    pub wallpaper_id: String,
    pub darken: f32,
    pub blur: f32,
    pub note_style: NoteStyle,
    pub color_pair_id: String,
    pub note_effect: NoteEffect,
    pub air_effect: AirEffect,
    pub left_hand: bool,
    pub right_hand: bool,
    pub sheet_music: bool,
    pub volume: f32,
    /// pitch that splits the hands for single-track files
    pub split: Option<u8>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            wallpaper_id: "builtin.ambient".into(),
            darken: 0.25,
            blur: 0.0,
            note_style: NoteStyle::Shaded,
            color_pair_id: "builtin.coral-gold".into(),
            note_effect: NoteEffect::Ripples,
            air_effect: AirEffect::None,
            left_hand: true,
            right_hand: true,
            sheet_music: true,
            volume: 0.8,
            split: None,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let path = config_dir().join("settings.json");
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = config_dir().join("settings.json");
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }
}
