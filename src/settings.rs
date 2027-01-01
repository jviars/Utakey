//! User settings, persisted as JSON in the config directory.

use serde::{Deserialize, Serialize};

use crate::extension::{config_dir, follow};
use crate::i18n::LanguageChoice;
use crate::input::{Role, Touch};
use crate::labels::LabelKind;
use crate::practice::{HandChoice, PracticeMode};
use crate::registry::{LIGHT, MATCH_WALLPAPER, OWN_SOUND, PAPER};
use crate::render::piano::{keys_for, WHOLE};
use crate::render::theme::Colours;
use crate::audio::{Manner, Voicing};
use crate::cover::Cover;
use crate::lift::Lift;
use crate::menu::Order;
use crate::midi::{Asks, Score};
use crate::reverb::{Answer, Room};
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

/// How much work the picture is. A weaker computer draws a plainer one in time
/// for every frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Quality {
    Best,
    Fast,
}

impl Quality {
    /// how many samples smooth an edge. The window is made with them, so
    /// another number takes a new window
    pub fn samples(self) -> i32 {
        if self == Quality::Best { 4 } else { 2 }
    }

    /// is every pixel of a dense screen drawn? Also up to the window
    pub fn dense(self) -> bool {
        self != Quality::Fast
    }

    /// weather, sparks and shadows
    pub fn extras(self) -> bool {
        self != Quality::Fast
    }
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
    /// the language of the interface, or the computer's own
    pub language: LanguageChoice,
    pub wallpaper_id: String,
    pub shading: Shading,
    pub darken: f32,
    pub blur: f32,
    pub note_style: NoteStyle,
    pub note_shape: NoteShape,
    pub color_pair_id: String,
    /// what the page is made of; see `render/theme.rs`
    pub theme_id: String,
    pub own_theme: Option<Colours>,
    /// parts of the app you have put away, by id; see `app/looks.rs`
    pub hidden: Vec<String>,
    pub note_effect: NoteEffect,
    pub air_effect: AirEffect,
    pub quality: Quality,
    pub left_hand: bool,
    pub right_hand: bool,
    pub sheet_music: bool,
    /// how fast the notes come down; the music goes no faster for it
    pub note_speed: f32,
    /// faint lines where the bars begin, behind the falling notes
    pub bar_lines: bool,
    /// and faint upright ones where the octaves do
    pub octave_lines: bool,
    /// soft notes are paler than loud ones
    pub show_loudness: bool,
    /// only the keys the piece needs, which are wider for it
    pub fitted_keys: bool,
    /// nothing but the notes and the keys while the music plays
    pub focus: bool,
    /// what opens, closes and slides is there at once
    pub less_motion: bool,
    /// the screen stays on while the music plays
    pub stay_awake: bool,
    /// how large the window was, for the next time
    pub window: Option<(i32, i32)>,
    /// the order your pieces are listed in
    pub order: Order,
    /// the list of places at the side of Home, rather than only its icons
    pub sidebar: bool,
    /// what can be done with a song in the Studio, beside its notes
    pub studio_panel: bool,
    pub volume: f32,
    /// the piano sound; see `registry.rs`
    pub sound_id: String,
    /// how bright it is, from -1 to 1; 0 is as it was recorded
    pub tone: f32,
    /// what it stands in, and how much of that is heard: your own choice, for
    /// where the piece has none or you don't want its own
    pub room: Room,
    pub reverb: f32,
    /// what the piece asks for comes first
    pub piece_reverb: bool,
    /// the pedals written in the piece hold its notes, and soften them
    pub piece_pedal: bool,
    /// a piece that is written too softly to hear is played louder
    pub lift_quiet: bool,
    /// A written piece is played as a person would play it, with this much of
    /// each: the tune over the rest, the swell of a phrase, give and take in
    /// time, and a pedal where the piece has none
    pub cover: bool,
    pub cover_melody: f32,
    pub cover_phrasing: f32,
    pub cover_timing: f32,
    pub cover_pedal: f32,
    /// a pedal that a piece has halfway down holds its notes for a while
    pub half_pedal: bool,
    /// how much the other strings hum along while the pedal is down
    pub strings: f32,
    /// how much rounder the soft pedal makes a note, besides quieter
    pub soft_felt: f32,
    /// how the room answers: how long it takes, in seconds, how much of it stays
    /// on the side it was played on, and how much of the bass comes back
    pub echo_pause: f32,
    pub echo_width: f32,
    pub echo_bass: f32,
    /// your sustain pedal says it is up when it is down
    pub contrary_pedal: bool,
    /// pitch that splits the hands for single-track files
    pub split: Option<u8>,
    /// how the piece is practised
    pub practice_mode: PracticeMode,
    pub hand_choice: HandChoice,
    /// how fast the music flows, 1.0 as written
    pub tempo: f32,
    /// a loop starts slowly and speeds up as it goes well, from this speed on
    pub trainer: bool,
    pub trainer_from: f32,
    pub metronome: bool,
    /// a bar of clicks before the music starts
    pub count_in: bool,
    /// the typing keyboard plays notes too
    pub virtual_piano: bool,
    /// written on the falling bars
    pub note_labels: LabelKind,
    /// a finger for the notes the file has none for
    pub suggest_fingers: bool,
    /// written on the keys themselves
    pub key_labels: LabelKind,
    /// how your touch is taken
    pub touch: Touch,
    /// the pedals, knobs and buttons that play another part than they usually
    /// do, by their number
    pub controls: std::collections::BTreeMap<u8, Role>,
    /// the one keyboard to listen to, or none for all of them
    pub input_device: Option<String>,
    /// the one to light up
    pub output_device: Option<String>,
    /// the piano that plays the music, or none for this computer
    pub sound_device: Option<String>,
    /// How late your keys come, in seconds, or early if it is below 0: wireless
    /// headphones and some keyboards take their time, which is no fault of yours
    pub key_delay: f32,
    /// restart a loop after this many mistakes; 0 means never
    pub max_loop_errors: u32,
    /// the picture behind "Your picture", copied into the config folder
    pub picture: Option<std::path::PathBuf>,
    /// the integrations you have turned on, by id. No other ever runs
    pub extensions_on: Vec<String>,
    /// what you agreed that each of them may do when you turned it on
    pub agreed: std::collections::BTreeMap<String, Vec<String>>,
    /// what you last picked on their cards, as "extension/action/choice", and
    /// their own settings, as "extension//setting"
    pub picked: std::collections::BTreeMap<String, serde_json::Value>,
    /// folders you are writing extensions in, used where they are
    pub extension_folders: Vec<std::path::PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: LanguageChoice::System,
            wallpaper_id: PAPER.into(),
            shading: Shading::Even,
            darken: 0.0,
            blur: 0.0,
            note_style: NoteStyle::Solid,
            note_shape: NoteShape::Slanted,
            color_pair_id: MATCH_WALLPAPER.into(),
            theme_id: LIGHT.into(),
            own_theme: None,
            hidden: Vec::new(),
            note_effect: NoteEffect::None,
            air_effect: AirEffect::None,
            quality: Quality::Best,
            left_hand: true,
            right_hand: true,
            sheet_music: true,
            note_speed: 1.0,
            bar_lines: true,
            octave_lines: true,
            show_loudness: true,
            focus: false,
            fitted_keys: false,
            less_motion: false,
            stay_awake: true,
            window: None,
            order: Order::LastPlayed,
            sidebar: true,
            studio_panel: true,
            volume: 0.8,
            sound_id: OWN_SOUND.into(),
            tone: 0.0,
            room: Room::Room,
            reverb: 0.35,
            piece_reverb: true,
            piece_pedal: true,
            lift_quiet: true,
            cover: true,
            cover_melody: 0.5,
            cover_phrasing: 0.5,
            cover_timing: 0.5,
            cover_pedal: 0.8,
            half_pedal: true,
            strings: 0.4,
            soft_felt: 0.5,
            echo_pause: 0.02,
            echo_width: 1.0,
            echo_bass: 0.4,
            contrary_pedal: false,
            split: None,
            practice_mode: PracticeMode::Watch,
            hand_choice: HandChoice::Both,
            tempo: 1.0,
            trainer: false,
            trainer_from: 0.6,
            metronome: false,
            count_in: false,
            virtual_piano: true,
            note_labels: LabelKind::None,
            suggest_fingers: true,
            key_labels: LabelKind::None,
            touch: Touch::Normal,
            controls: Default::default(),
            input_device: None,
            output_device: None,
            sound_device: None,
            key_delay: 0.0,
            max_loop_errors: 0,
            picture: None,
            extensions_on: Vec::new(),
            agreed: Default::default(),
            picked: Default::default(),
            extension_folders: Vec::new(),
        }
    }
}

impl Settings {
    /// which keys of the piano to show for these notes
    pub fn keys_for(&self, score: &Score) -> (u8, u8) {
        if self.fitted_keys { keys_for(score) } else { WHOLE }
    }

    /// Where the piano stands, and how much of that is heard. A piece that asks
    /// for something gets it, unless you chose otherwise; what it leaves open is
    /// up to you.
    pub fn reverb_for(&self, asks: &Asks) -> (Room, f32) {
        if !self.piece_reverb || *asks == Asks::default() {
            return (self.room, self.reverb);
        }
        // it wants some, and nothing but a room can give it
        let yours = if self.room == Room::None { Room::Room } else { self.room };
        (asks.room.unwrap_or(yours), asks.reverb.unwrap_or(self.reverb))
    }

    /// How the notes of a piece are to be played. `exact` is for when somebody
    /// plays along or listens closely: then every one comes when it is written.
    pub fn manner(&self, score: &Score, exact: bool) -> Manner {
        let timing = if exact { 0.0 } else { self.cover_timing };
        let cover = Cover { melody: self.cover_melody, phrasing: self.cover_phrasing, timing, pedal: self.cover_pedal };
        Manner {
            pedal: self.piece_pedal,
            half: self.half_pedal,
            lift: if self.lift_quiet { Lift::of(score) } else { Lift::NONE },
            cover: if self.cover { cover } else { Cover::NONE },
        }
    }

    /// how the piano sounds, in the room there is for this
    pub fn voicing(&self, (room, reverb): (Room, f32)) -> Voicing {
        let answer = Answer { pause: self.echo_pause, width: self.echo_width, bass: self.echo_bass };
        Voicing { tone: self.tone, room, reverb, answer, strings: self.strings, felt: self.soft_felt }
    }

    /// everything under Advanced: what most people leave as it came
    pub fn finer(&self) -> (bool, [f32; 5]) {
        (self.half_pedal, [self.strings, self.soft_felt, self.echo_pause, self.echo_width, self.echo_bass])
    }

    pub fn set_finer(&mut self, finer: (bool, [f32; 5])) {
        (self.half_pedal, [self.strings, self.soft_felt, self.echo_pause, self.echo_width, self.echo_bass]) = finer;
    }

    /// you want this instead, whatever the piece says
    pub fn choose_reverb(&mut self, asks: &Asks, room: Room, amount: f32) {
        self.piece_reverb &= *asks == Asks::default();
        (self.room, self.reverb) = (room, amount);
    }

    pub fn load() -> Self {
        let mut settings: Settings = store::load(&config_dir().join("settings.json"));
        if let Some(picture) = &mut settings.picture {
            follow(picture, &config_dir());
        }
        settings
    }

    pub fn save(&self) {
        store::save(&config_dir().join("settings.json"), self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_is_system_until_you_choose() {
        let settings: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.language, crate::i18n::LanguageChoice::System);
    }

    #[test]
    fn the_piece_comes_first_until_you_choose() {
        let mut settings = Settings { room: Room::Church, reverb: 0.8, ..Default::default() };
        let (silent, level, whole) = (Asks::default(), Asks { room: None, reverb: Some(0.24) }, Asks { room: Some(Room::Hall), reverb: Some(0.5) });
        assert_eq!(settings.reverb_for(&silent), (Room::Church, 0.8), "it says nothing, so yours stands");
        assert_eq!(settings.reverb_for(&level), (Room::Church, 0.24), "it leaves the room to you");
        assert_eq!(settings.reverb_for(&whole), (Room::Hall, 0.5));
        // for a piece that asks for nothing you can choose without giving up the rest
        settings.choose_reverb(&silent, Room::None, 0.8);
        assert_eq!((settings.reverb_for(&silent), settings.reverb_for(&whole)), ((Room::None, 0.8), (Room::Hall, 0.5)));
        assert_eq!(settings.reverb_for(&level), (Room::Room, 0.24), "it wants some, so there has to be a room");
        // over one that asks, yours wins from then on
        settings.choose_reverb(&whole, Room::Room, 0.1);
        assert_eq!((settings.reverb_for(&whole), settings.reverb_for(&level)), ((Room::Room, 0.1), (Room::Room, 0.1)));
        settings.piece_reverb = true;
        assert_eq!(settings.reverb_for(&whole), (Room::Hall, 0.5), "and back");
    }
}
