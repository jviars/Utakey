//! User settings, persisted as JSON in the config directory.

use serde::{Deserialize, Serialize};

use crate::extension::config_dir;
use crate::labels::LabelKind;
use crate::practice::{HandChoice, PracticeMode};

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
    /// how the piece is practised
    #[serde(default = "default_mode")]
    pub practice_mode: PracticeMode,
    #[serde(default = "default_hands")]
    pub hand_choice: HandChoice,
    /// how fast the music flows, 1.0 as written
    #[serde(default = "default_tempo")]
    pub tempo: f32,
    #[serde(default)]
    pub metronome: bool,
    /// the typing keyboard plays notes too
    #[serde(default = "default_true")]
    pub virtual_piano: bool,
    /// written on the falling bars
    #[serde(default)]
    pub note_labels: LabelKind,
    /// written on the keys themselves
    #[serde(default)]
    pub key_labels: LabelKind,
    /// names of the midi devices to use, remembered across runs
    #[serde(default)]
    pub input_device: Option<String>,
    #[serde(default)]
    pub output_device: Option<String>,
    /// restart a loop after this many mistakes; 0 means never
    #[serde(default)]
    pub max_loop_errors: u32,
}

fn default_mode() -> PracticeMode {
    PracticeMode::Watch
}
fn default_hands() -> HandChoice {
    HandChoice::Both
}
fn default_tempo() -> f32 {
    1.0
}
fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            wallpaper_id: "builtin.moss".into(),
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
            practice_mode: PracticeMode::Watch,
            hand_choice: HandChoice::Both,
            tempo: 1.0,
            metronome: false,
            virtual_piano: true,
            note_labels: LabelKind::None,
            key_labels: LabelKind::None,
            input_device: None,
            output_device: None,
            max_loop_errors: 0,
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
