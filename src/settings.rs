//! User settings, persisted as JSON in the config directory.

use serde::{Deserialize, Serialize};

use crate::extension::config_dir;
use crate::labels::LabelKind;
use crate::practice::{HandChoice, PracticeMode};
use crate::registry::{MATCH_WALLPAPER, PAPER};
use crate::store;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteStyle {
    Solid,
    Shaded,
    Glass,
}

/// the ends of the falling notes: cut at an angle, up for the right hand and
/// down for the left, like the bars in the logo, or straight across
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteShape {
    Slanted,
    Straight,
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

/// how the darkening is spread over the wallpaper
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shading {
    Even,
    /// darker towards the top and bottom
    Fade,
    /// darker all the way round
    Edges,
}

/// a setting missing from the file, or added since it was written, takes its default
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub wallpaper_id: String,
    pub shading: Shading,
    pub darken: f32,
    pub blur: f32,
    pub note_style: NoteStyle,
    pub note_shape: NoteShape,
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
    pub practice_mode: PracticeMode,
    pub hand_choice: HandChoice,
    /// how fast the music flows, 1.0 as written
    pub tempo: f32,
    pub metronome: bool,
    /// a bar of clicks before the music starts
    pub count_in: bool,
    /// the typing keyboard plays notes too
    pub virtual_piano: bool,
    /// written on the falling bars
    pub note_labels: LabelKind,
    /// written on the keys themselves
    pub key_labels: LabelKind,
    /// names of the midi devices to use, remembered across runs
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    /// restart a loop after this many mistakes; 0 means never
    pub max_loop_errors: u32,
    /// the picture behind "Your picture", copied into the config folder
    pub picture: Option<std::path::PathBuf>,
    /// the integrations you have turned on, by id. No other ever runs
    pub extensions_on: Vec<String>,
    /// what you last picked on their cards, as "extension/action/choice"
    pub picked: std::collections::BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            wallpaper_id: PAPER.into(),
            shading: Shading::Even,
            darken: 0.0,
            blur: 0.0,
            note_style: NoteStyle::Solid,
            note_shape: NoteShape::Slanted,
            color_pair_id: MATCH_WALLPAPER.into(),
            note_effect: NoteEffect::None,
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
            count_in: false,
            virtual_piano: true,
            note_labels: LabelKind::None,
            key_labels: LabelKind::None,
            input_device: None,
            output_device: None,
            max_loop_errors: 0,
            picture: None,
            extensions_on: Vec::new(),
            picked: Default::default(),
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        store::load(&config_dir().join("settings.json"))
    }

    pub fn save(&self) {
        store::save(&config_dir().join("settings.json"), self);
    }
}
