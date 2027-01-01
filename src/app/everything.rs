//! What an extension with `app.control` may do: everything you can. Any line
//! of the menus, any setting, your pieces and recordings, the keys, other
//! extensions, and for whatever is left a look at the window and a hand to
//! click with.
//!
//! What stays yours is to say whether a program may run at all.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use macroquad::prelude::*;
use serde_json::{json, Map, Value};

use super::incoming::{kind_of, FileKind};
use super::recording::{keep, takes_of, Heard};
use super::{App, Reply, Screen};
use crate::pianos::{Piano, PIANOS};
use crate::cards::{self, Card, Wish};
use crate::extension::{data_dir, kept_as};
use crate::fields::{Field, Kind};
use crate::hand::Asker;
use crate::host::{Request, TakeUse, Topic};
use crate::input::{InputNote, Role};
use crate::keys;
use crate::menubar::{self, Listed};
use crate::i18n::say;
use crate::pane::Pane;
use crate::settings::Settings;
use crate::ui::Ui;

const ASKED: &str = "the person at the computer is being asked whether a program may run or go, which only they can answer";

/// what a setting can be set to
enum Choice {
    Switch,
    /// from, to, and how many of these are one in `Settings`
    Number(f32, f32, f32),
    Words(&'static [&'static str]),
    Wallpaper,
    Theme,
    Colours,
    /// is this part of the app to be seen? See `looks.rs`
    Part(&'static str),
    Sound,
    /// what you play on
    Piano,
    /// a keyboard with lights
    Lights,
    /// what the music sounds on
    Outside,
    /// parts for its pedals and buttons to play
    Controls,
}

struct Setting {
    name: &'static str,
    /// what it is called in `Settings`
    field: &'static str,
    about: &'static str,
    choice: Choice,
}

const fn set(name: &'static str, field: &'static str, about: &'static str, choice: Choice) -> Setting {
    Setting { name, field, about, choice }
}

const LABELS: &[&str] = &["None", "English", "FixedDo", "MovableDo", "Japanese", "ScaleDegree", "FingerHints"];

/// everything in Settings, page by page
const SETTINGS: [Setting; 73] = [
    set("language", "language", "The language of the interface", Choice::Words(&["system", "english", "japanese"])),
    set("mode", "practice_mode", "How the piece is practised", Choice::Words(&["Watch", "Melody", "Rhythm", "Recital"])),
    set("hands", "hand_choice", "Which hand you play", Choice::Words(&["Both", "Left", "Right"])),
    set("speed", "tempo", "In percent of what is written", Choice::Number(25.0, 150.0, 100.0)),
    set("speed_up_loops", "trainer", "A loop begins slowly and speeds up as it goes well", Choice::Switch),
    set("loops_begin_at", "trainer_from", "The speed such a loop begins at, in percent", Choice::Number(30.0, 95.0, 100.0)),
    set("mistakes", "max_loop_errors", "Start a loop over after this many mistakes; 0 for never", Choice::Number(0.0, 20.0, 1.0)),
    set("keys_come_late", "key_delay", "How late the keys arrive, in thousandths of a second, or early if it is below 0. Rhythm, Recital and recordings allow for it", Choice::Number(-100.0, 300.0, 1000.0)),
    set("metronome", "metronome", "Click on every beat", Choice::Switch),
    set("count_in", "count_in", "Click a bar before the music starts", Choice::Switch),
    set("sheet_music", "sheet_music", "Show the page above the falling notes", Choice::Switch),
    set("hide_top_bar", "focus", "Hide the bar at the top while the music plays", Choice::Switch),
    set("less_motion", "less_motion", "What opens, closes and slides is there at once", Choice::Switch),
    set("stay_awake", "stay_awake", "The screen stays on while the music plays", Choice::Switch),
    set("side_bar", "sidebar", "The names beside the icons at the side of Home", Choice::Switch),
    set("studio_panel", "studio_panel", "What can be done with a song in the Studio, beside its notes", Choice::Switch),
    set("note_shape", "note_shape", "The ends of the falling notes", Choice::Words(&["Slanted", "Straight"])),
    set("note_style", "note_style", "The finish of the falling notes", Choice::Words(&["Solid", "Shaded", "Glass"])),
    set("hand_colours", "color_pair_id", "The colours of the two hands", Choice::Colours),
    set("note_labels", "note_labels", "Written on the falling notes", Choice::Words(LABELS)),
    set("suggest_fingers", "suggest_fingers", "Where note_labels is FingerHints, suggest a finger for the notes the file has none for", Choice::Switch),
    set("key_labels", "key_labels", "Written on the keys", Choice::Words(&["None", "English", "FixedDo", "Japanese", "Octaves"])),
    set("fitted_keys", "fitted_keys", "Only the keys the piece needs, and wider", Choice::Switch),
    set("note_speed", "note_speed", "How fast the notes fall; the music keeps its own speed", Choice::Number(0.5, 2.0, 1.0)),
    set("show_loudness", "show_loudness", "Paler notes where the music is quiet", Choice::Switch),
    set("bar_lines", "bar_lines", "Lines between the bars", Choice::Switch),
    set("octave_lines", "octave_lines", "Upright lines between the octaves", Choice::Switch),
    set("note_effect", "note_effect", "What happens where a note lands", Choice::Words(&["None", "Ripples", "Petals", "Dust"])),
    set("theme", "theme_id", "The colours of the page and its controls. For ones of your own, ask for “set_theme” with “keep”", Choice::Theme),
    set("show_card", "", "On Home, the piece you left off at", Choice::Part("card")),
    set("show_search", "", "On Home, the search", Choice::Part("search")),
    set("show_recent", "", "On Home, the pieces you played last, at the side", Choice::Part("recent")),
    set("show_week", "", "On Home, this week's practice", Choice::Part("week")),
    set("show_names", "", "In the player's top row, the name of the piece", Choice::Part("names")),
    set("show_record", "", "In the player's top row, the record button", Choice::Part("record")),
    set("show_timeline", "", "In the player's top row, the timeline", Choice::Part("timeline")),
    set("show_score", "", "Over the notes, how much was right so far and how many in a row, where you are graded", Choice::Part("score")),
    set("wallpaper", "wallpaper_id", "Behind the falling notes", Choice::Wallpaper),
    set("shading", "shading", "How the wallpaper is darkened", Choice::Words(&["Even", "Fade", "Edges"])),
    set("darken", "darken", "How much", Choice::Number(0.0, 0.8, 1.0)),
    set("blur", "blur", "How blurred the wallpaper is", Choice::Number(0.0, 1.0, 1.0)),
    set("air_effect", "air_effect", "What drifts through the air", Choice::Words(&["None", "Mist", "Rain", "Snow"])),
    set("quality", "quality", "How much work the picture is; plainer is smoother on a slow computer. How sharp it is changes when the app is next opened", Choice::Words(&["Best", "Fast"])),
    set("volume", "volume", "In percent", Choice::Number(0.0, 100.0, 100.0)),
    set("piano_sound", "sound_id", "What the piano sounds like", Choice::Sound),
    set("play_through", "sound_device", "The digital piano that plays the music with its own sound, over MIDI. Null for this computer", Choice::Outside),
    set("piece_reverb", "piece_reverb", "The reverb the piece asks for comes first, where it asks for any. To change room or reverb while it does switches this off", Choice::Switch),
    set("room", "room", "What the piano stands in", Choice::Words(&["None", "Room", "Hall", "Church"])),
    set("reverb", "reverb", "How much of the room is heard, in percent", Choice::Number(0.0, 100.0, 100.0)),
    set("piece_pedal", "piece_pedal", "The pedals written in the piece hold and soften its notes", Choice::Switch),
    set("lift_quiet_pieces", "lift_quiet", "A piece that is written too softly to hear is played louder, with its louds and softs kept", Choice::Switch),
    set("cover_mode", "cover", "A written piece is played as a person would play it. One that a person played already gets nothing added", Choice::Switch),
    set("cover_melody", "cover_melody", "In cover mode, how much the tune stands out from the rest, in percent", Choice::Number(0.0, 100.0, 100.0)),
    set("cover_phrasing", "cover_phrasing", "In cover mode, how much a phrase swells and fades, in percent", Choice::Number(0.0, 100.0, 100.0)),
    set("cover_timing", "cover_timing", "In cover mode, how freely time is taken, in percent. There is none of it while you practise or record, or with the metronome", Choice::Number(0.0, 100.0, 100.0)),
    set("cover_pedal", "cover_pedal", "In cover mode, how far down the pedal goes in a piece that has none, in percent", Choice::Number(0.0, 100.0, 100.0)),
    set("half_pedal", "half_pedal", "A pedal that a piece has halfway down holds its notes for a while, instead of fully or not at all", Choice::Switch),
    set("ringing_strings", "strings", "How much the other strings hum along while the pedal is down, in percent", Choice::Number(0.0, 100.0, 100.0)),
    set("soft_pedal_felt", "soft_felt", "How much rounder the soft pedal makes a note, besides quieter, in percent", Choice::Number(0.0, 100.0, 100.0)),
    set("echo_pause", "echo_pause", "How long the room takes to answer, in thousandths of a second", Choice::Number(0.0, 100.0, 1000.0)),
    set("echo_width", "echo_width", "How much of the echo stays on the side it was played on, in percent", Choice::Number(0.0, 100.0, 100.0)),
    set("echo_bass", "echo_bass", "How much of the bass comes back from the room, in percent", Choice::Number(0.0, 100.0, 100.0)),
    set("tone", "tone", "How bright the piano is, from -100 for dark to 100; 0 is as it was recorded", Choice::Number(-100.0, 100.0, 100.0)),
    set("touch", "touch", "How your keyboard's touch is taken: Light is loud with little force, Even is the same for every key", Choice::Words(&["Light", "Normal", "Heavy", "Even"])),
    set("controls", "controls", "The pedals, knobs and buttons of your keyboard that do something else than MIDI says, as {\"their number\": \"what they do\"}. Those left out do what they usually do", Choice::Controls),
    set("swap_pedal", "contrary_pedal", "For a sustain pedal that works the wrong way round", Choice::Switch),
    set("hear_left_hand", "left_hand", "The left hand sounds", Choice::Switch),
    set("hear_right_hand", "right_hand", "The right hand sounds", Choice::Switch),
    set("typing_keys_play", "virtual_piano", "The computer's keyboard plays notes", Choice::Switch),
    set("piano", "input_device", "The one MIDI keyboard that is listened to. Null for all of them", Choice::Piano),
    set("lights", "output_device", "The MIDI keyboard that lights up", Choice::Lights),
    // these two aren't kept
    set("octave", "", "The octave the lower row of typing keys starts in", Choice::Number(0.0, 5.0, 1.0)),
    set("full_screen", "", "The window fills the screen", Choice::Switch),
];

/// what `Settings` keeps that isn't changed this way, and what is instead
#[cfg(test)]
const OTHERWISE: [(&str, &str); 10] = [
    ("window", "the window itself"),
    ("order", "the list on Home"),
    ("hidden", "the settings that begin with show_"),
    ("own_theme", "set_theme"),
    ("split", "nothing in the app sets it"),
    ("extensions_on", "use_extension"),
    ("agreed", "only by you"),
    ("picked", "use_extension"),
    ("extension_folders", "add_file"),
    ("picture", "add_file"),
];

/// these settings, with everything there is in Settings back at its start
fn first_day(now: &Settings) -> Settings {
    let whole = |settings: &Settings| serde_json::to_value(settings).unwrap_or_default();
    let (mut all, fresh) = (whole(now), whole(&Settings::default()));
    // the parts that are hidden are kept in one list
    for field in SETTINGS.iter().map(|s| s.field).filter(|field| !field.is_empty()).chain(["hidden"]) {
        all[field] = fresh[field].clone();
    }
    serde_json::from_value(all).unwrap_or_else(|_| now.clone())
}

/// a picture of the window on its way to an extension
pub(super) struct Photo {
    by: Asker,
    /// nothing until things have come to rest
    taken: Option<Receiver<Result<Value, String>>>,
}

/// what an extension did may still be on its way in for this long, in seconds
const SETTLE: f64 = 0.45;

impl App {
    /// one of the requests that need `app.control`
    pub(super) fn obey_all(&mut self, by: &str, id: &Option<Value>, request: Request, pane: &mut Pane, ui: &mut Ui) -> Result<Option<Value>, String> {
        let asker = || (by.to_string(), id.clone());
        match request {
            Request::Run { command } => {
                let menus = menubar::menus(self, ui);
                let wanted = command.trim().trim_end_matches('…').to_lowercase();
                let fits = |line: &Listed| line.does.id() == wanted || line.name.trim_end_matches('…').to_lowercase() == wanted;
                let lines = menubar::listed(&menus, self);
                let line = lines.into_iter().find(fits).ok_or(format!("there is no command “{command}”. Ask for “commands” to see them all"))?;
                if let Some(why) = line.does.yours() {
                    return Err(why.into());
                }
                if cards::asks_you(self) {
                    return Err(ASKED.into());
                }
                if !line.on {
                    return Err(format!("“{}” can't be chosen right now", line.name));
                }
                menubar::perform(line.does, self, pane, ui);
            }
            Request::Change { settings } => self.change(settings)?,
            Request::EditPiece { piece, title, composer } => {
                let entry = self.library.piece(&piece).ok_or("there is no such piece")?;
                let (title, composer) = (title.unwrap_or(entry.title.clone()), composer.unwrap_or(entry.subtitle.clone()));
                self.rename_piece(&piece, &title, &composer);
            }
            Request::RemovePiece { piece } => {
                let entry = self.library.piece(&piece).ok_or("there is no such piece")?;
                if entry.path.is_none() {
                    return Err(format!("“{}” comes with the app and stays", entry.title));
                }
                if self.screen == Screen::Player && self.song.piece_id == piece {
                    self.go_home();
                }
                self.remove_piece(&piece);
            }
            Request::AddStarter { piece } => {
                let offer = self.offers().find(|o| o.id == piece).cloned().ok_or("there is no such piece to add. Ask for “starters”")?;
                self.add_offer(&offer);
            }
            Request::Bookmark { bar, at, remove } => {
                if self.screen != Screen::Player {
                    return Err("no piece is open".into());
                }
                let end = self.sheet.eng.bars;
                let at = match (bar, at) {
                    (Some(bar), _) if bar == 0 || bar > end => return Err(format!("this piece has bars 1 to {end}")),
                    (Some(bar), _) => self.sheet.eng.time_in_measure(bar - 1, 0.0),
                    (None, Some(at)) => at.clamp(0.0, self.song.score.duration),
                    (None, None) => self.position(),
                };
                let piece = self.song.piece_id.clone();
                if remove {
                    self.library.remove_bookmark(&piece, at);
                } else {
                    self.library.add_bookmark(&piece, at);
                }
                self.library.save();
            }
            Request::UseRecording { number, piece, action } => {
                let piece = piece.unwrap_or_else(|| self.song.piece_id.clone());
                let mut takes = takes_of(&piece);
                if number == 0 || number > takes.len() {
                    return Err(format!("there are {} recordings of that piece", takes.len()));
                }
                match action {
                    TakeUse::Play if self.go_to(&piece) => self.listen_to(takes.swap_remove(number - 1)),
                    TakeUse::Play => return Err("that piece can't be opened".into()),
                    TakeUse::MakePiece => self.take_to_piece(&piece, &takes[number - 1]),
                    TakeUse::Delete => {
                        let gone = takes.remove(number - 1);
                        keep(&piece, &takes);
                        self.take_deleted(&piece, gone.date);
                    }
                }
            }
            Request::Hear { what } => {
                if self.comparing.is_none() {
                    return Err("no recording is being played back".into());
                }
                match what.as_str() {
                    "nothing" => self.stop_comparing(),
                    what => self.hear(match what {
                        "you" => Heard::You,
                        "both" => Heard::Both,
                        "piece" => Heard::Piece,
                        _ => return Err("“what” is you, both, piece, or nothing to put it away".into()),
                    }),
                }
            }
            Request::AddFile { path } => return self.take_file(&path).map(Some),
            Request::DownloadPiano { piano, stop } => {
                let known = || PIANOS.iter().map(|p| p.name).collect::<Vec<_>>().join(", ");
                let piano = Piano::called(&piano).ok_or_else(|| format!("there is no piano “{piano}” to download. There are {}", known()))?;
                if stop {
                    self.stop_downloading(piano);
                } else if self.pianos_to_get().any(|p| p.name == piano.name) {
                    self.download_piano(piano);
                } else {
                    return Err(format!("“{}” is here already. Choose it with the setting “piano_sound”", piano.name));
                }
            }
            Request::UseExtension { extension, on, settings, action, choices, piece, files } => return self.use_extension(&extension, on, settings, action.map(|action| Asked { action, choices, piece, files })),
            Request::PressKeys { keys, seconds, velocity } => {
                if keys.iter().any(|k| *k > 127) {
                    return Err("keys go up to 127".into());
                }
                let until = miniquad::date::now() + seconds.clamp(0.05, 60.0) as f64;
                for pitch in keys {
                    self.input.push_local(InputNote { pitch, vel: (velocity.clamp(0.05, 1.0) * 127.0) as u8, on: true });
                    self.pressed_for_you.push((pitch, until));
                }
            }
            Request::Click { .. } | Request::Point { .. } | Request::Scroll { .. } | Request::Type { .. } | Request::PressKey { .. } if cards::asks_you(self) => return Err(ASKED.into()),
            // these answer once they are done, from `finish_up`
            Request::Click { x, y, to } => self.hand.click(inside(x, y)?, to.map(|(x, y)| inside(x, y)).transpose()?, asker()),
            Request::Point { x, y } => self.hand.point(inside(x, y)?, asker()),
            Request::Scroll { x, y, down } => self.hand.scroll(inside(x, y)?, down.clamp(-4000.0, 4000.0), asker()),
            Request::Type { text } => self.hand.write(text.chars().filter(|c| !c.is_control()).take(400).collect(), asker()),
            Request::PressKey { key } => {
                let key = keys::called(&key).ok_or("“key” is a letter, a digit, Space, Enter, Escape, Backspace, Left, Right, Comma or Period")?;
                self.hand.press(key, asker());
            }
            Request::Get { what: Topic::Commands, .. } => {
                let menus = menubar::menus(self, ui);
                let lines = menubar::listed(&menus, self);
                let told = |line: &Listed| json!({ "command": line.does.id(), "name": line.name, "menu": line.place, "on": line.ticked, "can": line.on });
                let commands: Vec<Value> = lines.iter().filter(|line| line.does.yours().is_none()).map(told).collect();
                return Ok(Some(json!({ "event": "commands", "commands": commands })));
            }
            Request::Get { what: Topic::Settings, .. } => {
                self.find_devices();
                let settings: Vec<Value> = SETTINGS.iter().map(|s| self.describe_setting(s)).collect();
                return Ok(Some(json!({ "event": "settings", "settings": settings })));
            }
            Request::Get { what: Topic::Extensions, .. } => return Ok(Some(self.describe_extensions())),
            Request::Get { what: Topic::Starters, .. } => {
                let pieces: Vec<Value> = self.offers().map(|o| json!({ "piece": o.id, "title": o.title, "composer": o.composer })).collect();
                return Ok(Some(json!({ "event": "starters", "pieces": pieces })));
            }
            Request::Get { what: Topic::Pianos, .. } => {
                let pianos: Vec<Value> = PIANOS.iter().map(|p| self.describe_piano(p)).collect();
                return Ok(Some(json!({ "event": "pianos", "pianos": pianos })));
            }
            Request::Get { what: Topic::Picture, .. } => self.photos.push(Photo { by: asker(), taken: None }),
            _ => return Err("this isn't something that can be asked".into()),
        }
        Ok(None)
    }

    fn describe_piano(&self, piano: &Piano) -> Value {
        let coming = self.downloading(piano).map(|d| d.progress().map_or(100.0, |part| (part * 100.0).floor()));
        let here = !self.pianos_to_get().any(|p| p.name == piano.name);
        json!({ "piano": piano.name, "about": piano.about, "by": piano.by, "licence": piano.licence, "page": piano.page, "bytes": piano.bytes, "here": here, "percent": coming })
    }

    /// does its answer come later, once it has been carried out?
    pub(super) fn answers_later(request: &Request) -> bool {
        matches!(request, Request::Click { .. } | Request::Point { .. } | Request::Scroll { .. } | Request::Type { .. } | Request::PressKey { .. } | Request::Get { what: Topic::Picture, .. })
            || matches!(request, Request::ExportSong { path, .. } if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")))
    }

    /// Once a frame: keys are let go again, and those who asked for something
    /// that takes a while hear about it.
    pub(super) fn finish_up(&mut self) {
        let now = miniquad::date::now();
        let input = &self.input;
        self.pressed_for_you.retain(|(pitch, until)| {
            if *until <= now {
                input.push_local(InputNote { pitch: *pitch, vel: 0, on: false });
            }
            *until > now
        });
        if cards::asks_you(self) {
            for (by, id) in self.hand.stop() {
                self.host.answer(&by, &id, json!({ "event": "error", "about": ASKED }));
            }
        }
        for (by, id) in self.hand.done() {
            self.host.answer(&by, &id, json!({ "event": "done" }));
        }
        let (host, still) = (&self.host, now - self.stirred > SETTLE);
        self.photos.retain_mut(|photo| {
            let Some(taken) = &photo.taken else {
                if still {
                    photo.taken = Some(photograph(&photo.by.0));
                }
                return true;
            };
            let answer = match taken.try_recv() {
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => Err("the picture couldn't be taken".into()),
                Ok(taken) => taken,
            };
            host.answer(&photo.by.0, &photo.by.1, answer.unwrap_or_else(|why| json!({ "event": "error", "about": why })));
            false
        });
    }

    // ---- settings ----

    /// the names something can be set to, and the ids they stand for
    fn names_of(&self, choice: &Choice) -> Vec<(String, String)> {
        let same = |name: &String| (name.clone(), name.clone());
        match choice {
            Choice::Words(words) => words.iter().map(|w| (w.to_string(), w.to_string())).collect(),
            Choice::Wallpaper => self.registry.wallpapers.iter().map(|w| (w.name.clone(), w.id.clone())).collect(),
            Choice::Theme => self.themes().into_iter().filter(|t| !t.looks.is_empty()).map(|t| (t.machine, t.id)).collect(),
            Choice::Colours => self.registry.color_pairs.iter().map(|c| (c.name.clone(), c.id.clone())).collect(),
            Choice::Sound => self.registry.sounds.iter().map(|s| (s.name.clone(), s.id.clone())).collect(),
            Choice::Piano => self.devices.pianos.iter().map(|d| same(&d.name)).collect(),
            Choice::Lights | Choice::Outside => self.devices.lights.iter().map(|d| same(&d.name)).collect(),
            Choice::Controls => Role::ALL.iter().map(|r| same(&format!("{r:?}"))).collect(),
            Choice::Switch | Choice::Part(_) | Choice::Number(..) => Vec::new(),
        }
    }

    fn describe_setting(&self, setting: &Setting) -> Value {
        let all = serde_json::to_value(&self.settings).unwrap_or_default();
        let now = match setting.name {
            _ if matches!(setting.choice, Choice::Part(_)) => json!(!self.settings.hidden.iter().any(|h| matches!(setting.choice, Choice::Part(part) if part == h))),
            "octave" => json!(self.base_octave - 1),
            "full_screen" => json!(self.full_screen),
            "theme" => json!(self.theme_id()),
            _ => all[setting.field].clone(),
        };
        let mut out = json!({ "name": setting.name, "about": setting.about, "value": now });
        match &setting.choice {
            Choice::Switch | Choice::Part(_) => {}
            Choice::Number(from, to, scale) => {
                let shown = now.as_f64().map_or(0.0, |v| (v * *scale as f64 * 100.0).round() / 100.0);
                (out["value"], out["from"], out["to"]) = (json!(shown), json!(from), json!(to));
            }
            choice => {
                let names = self.names_of(choice);
                let name = names.iter().find(|(_, id)| Some(id.as_str()) == now.as_str()).map(|(name, _)| name);
                out["value"] = name.map_or(now.clone(), |name| json!(name));
                out["options"] = names.iter().map(|(name, _)| name.as_str()).collect();
            }
        }
        out
    }

    /// what `Settings` holds for this value, or why it can't be set
    fn fitting(&self, setting: &Setting, value: &Value) -> Result<Value, String> {
        let name = setting.name;
        match &setting.choice {
            Choice::Switch | Choice::Part(_) => value.as_bool().map(Value::from).ok_or(format!("“{name}” is true or false")),
            Choice::Number(from, to, scale) => {
                let number = value.as_f64().filter(|v| (*from as f64..=*to as f64).contains(v)).ok_or(format!("“{name}” is a number from {from} to {to}"))?;
                // these two are counted in whole ones
                let whole = ["mistakes", "octave"].contains(&name);
                Ok(if whole { json!(number.round() as u32) } else { json!(number / *scale as f64) })
            }
            Choice::Controls => {
                let words = || Role::ALL.map(|r| format!("{r:?}")).join(", ");
                let parts: Result<std::collections::BTreeMap<u8, Role>, _> = serde_json::from_value(value.clone());
                let parts = parts.ok().filter(|parts| parts.keys().all(|control| *control < 120));
                parts.map(|parts| json!(parts)).ok_or_else(|| format!("“{name}” is like {{\"4\": \"Sustain\"}}, with numbers up to 119 and any of {}", words()))
            }
            // these may also be nothing
            Choice::Piano | Choice::Lights | Choice::Outside if value.is_null() => Ok(Value::Null),
            choice => {
                let wanted = value.as_str().unwrap_or_default().to_lowercase();
                let names = self.names_of(choice);
                let found = names.iter().find(|(name, id)| name.to_lowercase() == wanted || id.to_lowercase() == wanted);
                let known = || names.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ");
                found.map(|(_, id)| json!(id)).ok_or_else(|| format!("“{name}” can be {}", if names.is_empty() { "nothing: none is connected".into() } else { known() }))
            }
        }
    }

    /// change any settings, with all that follows from it
    fn change(&mut self, wants: Map<String, Value>) -> Result<(), String> {
        let mut all = serde_json::to_value(&self.settings).map_err(|e| e.to_string())?;
        let mut parts = Vec::new();
        let (mut octave, mut full_screen) = (self.base_octave, self.full_screen);
        // all of them fit, or none is changed
        for (name, value) in &wants {
            let setting = SETTINGS.iter().find(|s| s.name == name).ok_or(format!("there is no setting “{name}”. Ask for “settings” to see them all"))?;
            let value = self.fitting(setting, value)?;
            if let Choice::Part(part) = setting.choice {
                parts.push((part, value == json!(true)));
                continue;
            }
            match setting.name {
                "octave" => octave = value.as_i64().unwrap_or(3) as i32 + 1,
                "full_screen" => full_screen = value == json!(true),
                _ => all[setting.field] = value,
            }
        }
        let new: Settings = serde_json::from_value(all).map_err(|e| e.to_string())?;
        let old = std::mem::replace(&mut self.settings, new);
        // to choose it is to want it, as in the pane
        if !wants.contains_key("piece_reverb") && ["room", "reverb"].iter().any(|name| wants.contains_key(*name)) {
            let (room, amount) = (self.settings.room, self.settings.reverb);
            self.settings.choose_reverb(&self.song.score.asks, room, amount);
        }
        self.base_octave = octave;
        parts.into_iter().for_each(|(part, shown)| self.show_part(part, shown));
        if wants.contains_key("theme") {
            let id = std::mem::take(&mut self.settings.theme_id);
            self.choose_theme(&id);
        }
        if self.settings.language != old.language {
            self.language_changed();
        }
        self.follow(&old, wants.contains_key("darken"));
        if full_screen != self.full_screen {
            self.toggle_full_screen();
        }
        Ok(())
    }

    /// All of Settings is as on the first day, until you want it back. What
    /// isn't in Settings, or is of your own making, stays.
    pub fn reset_settings(&mut self) {
        let fresh = first_day(&self.settings);
        let old = std::mem::replace(&mut self.settings, fresh);
        self.dress_again(&old);
        self.before_reset = Some(old);
        self.tell(say("Your settings are as they were on the first day"), Reply::UndoReset);
    }

    pub(super) fn undo_reset(&mut self) {
        let Some(before) = self.before_reset.take() else { return };
        let old = std::mem::replace(&mut self.settings, before);
        self.dress_again(&old);
        self.say(say("Your settings are back"));
    }

    /// all of them may have changed at once
    fn dress_again(&mut self, old: &Settings) {
        if self.settings.language != old.language {
            self.language_changed();
        }
        let id = std::mem::take(&mut self.settings.theme_id);
        self.choose_theme(&id);
        self.follow(old, true);
    }

    /// what else happens when these are changed by hand
    pub(super) fn follow(&mut self, old: &Settings, darkened: bool) {
        let new = self.settings.clone();
        if new.wallpaper_id != old.wallpaper_id {
            self.choose_wallpaper(&new.wallpaper_id);
            // it brings a darkness of its own; one asked for wins
            if darkened {
                self.settings.darken = new.darken;
            }
        }
        if new.practice_mode != old.practice_mode && new.practice_mode == crate::practice::PracticeMode::Recital {
            self.settings.tempo = 1.0;
        }
        let practice = |s: &Settings| (s.practice_mode, s.hand_choice, s.max_loop_errors, s.metronome, s.count_in, s.piece_pedal, s.lift_quiet);
        let manner = |s: &Settings| (s.cover, s.cover_melody, s.cover_phrasing, s.cover_timing, s.cover_pedal, s.half_pedal);
        if practice(&new) != practice(old) {
            self.apply_practice_setup();
        } else if manner(&new) != manner(old) {
            self.manner_changed();
        }
        if (new.trainer, new.trainer_from) != (old.trainer, old.trainer_from) {
            self.set_up_trainer(true);
        } else if self.settings.tempo != old.tempo {
            self.speed_changed();
        }
        self.audio.set_volume(new.volume);
        if new.input_device != old.input_device {
            self.settings.input_device = old.input_device.clone();
            if !self.choose_keyboard(new.input_device.clone()) {
                self.say(say("That piano didn't answer. Another app may be using it"));
            }
        }
        if new.output_device != old.output_device {
            self.settings.output_device = old.output_device.clone();
            if !self.light_up(new.output_device.clone()) {
                self.say(say("That keyboard didn't answer. Another app may be using it"));
            }
        }
        if new.sound_device != old.sound_device {
            self.settings.sound_device = old.sound_device.clone();
            if !self.play_through(new.sound_device.clone()) {
                self.say(say("That piano didn't answer. Another app may be using it"));
            }
        }
        self.look_changed();
    }

    // ---- files and other extensions ----

    /// a file of any kind the app knows: music, a sound, a picture, or an
    /// extension. Says what became of it
    fn take_file(&mut self, path: &Path) -> Result<Value, String> {
        if !path.is_absolute() {
            return Err("“path” must be the whole path of the file".into());
        }
        if !path.exists() {
            return Err(format!("there is nothing at {}", path.display()));
        }
        match kind_of(path) {
            Some(FileKind::Extension) => {
                self.add_extension(path)?;
                let waits = cards::asks_you(self);
                return Ok(json!({ "event": "done", "kind": "extension", "waits_for_the_person": waits }));
            }
            Some(FileKind::Sound) => {
                self.add_sound(path)?;
                return Ok(json!({ "event": "done", "kind": "sound", "sound": self.settings.sound_id }));
            }
            Some(FileKind::Picture) => {
                self.choose_picture(path)?;
                return Ok(json!({ "event": "done", "kind": "wallpaper" }));
            }
            Some(FileKind::Music | FileKind::Backup) | None => {}
        }
        if let Some((extension, action)) = self.taker(path) {
            // the way it was set last, as long as it may run
            let on = self.host.is_running(&extension.id);
            if on {
                let asked = Asked { action: action.id, choices: Map::new(), piece: None, files: vec![path.to_path_buf()] };
                self.use_extension(&extension.id, None, Map::new(), Some(asked))?;
            } else {
                self.hand_over(&extension, &action, path.to_path_buf());
            }
            return Ok(json!({ "event": "done", "kind": "handed_over", "extension": extension.id, "waits_for_the_person": !on }));
        }
        let piece = self.import_music(path)?;
        Ok(json!({ "event": "done", "kind": "piece", "piece": piece }))
    }

    fn describe_extensions(&self) -> Value {
        let told = |field: &Field, value: Value| {
            let mut out = json!({ "id": field.id, "label": field.label, "value": value });
            if !field.hint.is_empty() {
                out["hint"] = json!(field.hint);
            }
            match field.kind {
                Kind::Options => out["options"] = json!(field.options),
                Kind::Slider => (out["from"], out["to"], out["step"]) = (json!(field.min), json!(field.max), json!(field.step)),
                Kind::Switch | Kind::Text => {}
            }
            out
        };
        let all: Vec<Value> = self.extensions.iter().map(|e| {
            let now = |under: &str, f: &Field| f.value(self.settings.picked.get(&kept_as(&e.id, under, &f.id)));
            json!({
                "extension": e.id,
                "name": e.name,
                "version": e.version,
                "about": e.description,
                "brings": e.brings,
                "runs": e.program.is_some(),
                "on": self.host.is_running(&e.id),
                "problems": e.problems,
                "settings": e.settings.iter().map(|f| told(f, now("", f))).collect::<Vec<_>>(),
                "actions": e.actions.iter().map(|a| json!({
                    "action": a.id,
                    "label": a.label,
                    "about": a.hint,
                    "with_a_piece": a.is_for_a_piece(),
                    "takes_files": a.takes,
                    "choices": a.choices.iter().map(|f| told(f, now(&a.id, f))).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            })
        }).collect();
        json!({ "event": "extensions", "extensions": all })
    }

    fn use_extension(&mut self, id: &str, on: Option<bool>, settings: Map<String, Value>, asked: Option<Asked>) -> Result<Option<Value>, String> {
        let extension = self.extensions.iter().find(|e| e.id == id).cloned().ok_or("there is no such extension. Ask for “extensions”")?;
        for (key, value) in settings {
            let field = extension.settings.iter().find(|f| f.id == key).ok_or(format!("it has no setting called “{key}”"))?;
            if !field.fits(&value) {
                return Err(format!("“{key}” can't be set to {value}"));
            }
            self.set_up_extension(&extension, &key, value);
        }
        let running = self.host.is_running(id);
        match on {
            Some(false) => self.turn_off_extension(id),
            Some(true) if extension.program.is_none() => return Err("it is always on: it only brings things".into()),
            Some(true) if !running => {
                self.card = Some(Card::Allow { extension, then: None });
                return Ok(Some(json!({ "event": "done", "waits_for_the_person": true })));
            }
            _ => {}
        }
        let Some(Asked { action, choices, piece, files }) = asked else { return Ok(None) };
        let action = extension.actions.iter().find(|a| a.id == action).cloned().ok_or(format!("it has no action called “{action}”"))?;
        if !self.host.is_running(id) {
            return Err("it is off. Turn it on first, which the person at the computer has to agree to".into());
        }
        if action.takes.is_empty() != files.is_empty() {
            return Err(if files.is_empty() { format!("“files” must say with which files: {}", action.takes.join(", ")) } else { "it takes no files".into() });
        }
        if let Some(wrong) = files.iter().find(|f| !f.is_absolute() || !f.is_file() || !action.takes(f)) {
            return Err(format!("{} isn't the whole path of a file it takes: {}", wrong.display(), action.takes.join(", ")));
        }
        let mut chosen = Vec::new();
        for field in &action.choices {
            let kept = self.settings.picked.get(&kept_as(id, &action.id, &field.id));
            chosen.push(match choices.get(&field.id) {
                Some(value) if field.fits(value) => value.clone(),
                Some(value) => return Err(format!("“{}” can't be {value}", field.id)),
                None => field.value(kept),
            });
        }
        if let Some(unknown) = choices.keys().find(|key| !action.choices.iter().any(|f| f.id == **key)) {
            return Err(format!("it has no choice called “{unknown}”"));
        }
        let piece = piece.unwrap_or_else(|| self.song.piece_id.clone());
        if action.is_for_a_piece() {
            self.library.piece(&piece).ok_or("there is no such piece")?;
        }
        self.perform(&extension, &Wish { action, piece, files }, &chosen);
        Ok(None)
    }
}

/// an action of an extension, and what to do it with
struct Asked {
    action: String,
    choices: Map<String, Value>,
    piece: Option<String>,
    files: Vec<PathBuf>,
}

/// a place in the window
fn inside(x: f32, y: f32) -> Result<Vec2, String> {
    let (w, h) = (screen_width(), screen_height());
    let fits = (0.0..w).contains(&x) && (0.0..h).contains(&y);
    fits.then_some(vec2(x, y)).ok_or(format!("the window is {w:.0} wide and {h:.0} high"))
}

/// A picture of the window as it is, one pixel to a point, in the folder of
/// whoever asked. Only taking it needs the drawing thread.
fn photograph(by: &str) -> Receiver<Result<Value, String>> {
    let (w, h) = (screen_width() as u32, screen_height() as u32);
    let taken = get_screen_data();
    let path = data_dir(by).join("window.png");
    let (done, kept) = channel();
    std::thread::spawn(move || {
        let (tw, th) = (taken.width as usize, taken.height as usize);
        // from the bottom up, and see-through paint leaves its mark
        let mut pixels = Vec::with_capacity(tw * th * 3);
        for row in taken.bytes.chunks_exact(tw * 4).rev() {
            row.chunks_exact(4).for_each(|p| pixels.extend_from_slice(&p[..3]));
        }
        let picture = ::image::RgbImage::from_raw(tw as u32, th as u32, pixels).ok_or("the picture couldn't be taken".to_string());
        let saved = picture.and_then(|picture| {
            let small = if (tw as u32, th as u32) == (w, h) { picture } else { ::image::imageops::resize(&picture, w, h, ::image::imageops::FilterType::Triangle) };
            small.save(&path).map_err(|e| e.to_string())
        });
        let _ = done.send(saved.map(|()| json!({ "event": "picture", "path": path, "width": w, "height": h })));
    });
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_can_be_changed_or_is_left_out_on_purpose() {
        let all = serde_json::to_value(Settings::default()).unwrap();
        for field in all.as_object().unwrap().keys() {
            let ways = SETTINGS.iter().filter(|s| s.field == field).count() + OTHERWISE.iter().filter(|o| o.0 == field).count();
            assert_eq!(ways, 1, "{field}");
        }
        assert!(SETTINGS.iter().all(|s| s.field.is_empty() || all.get(s.field).is_some()));
    }

    #[test]
    fn a_reset_leaves_what_you_made_and_what_you_agreed_to() {
        let mine = Settings {
            volume: 0.1,
            less_motion: true,
            hidden: vec!["card".into()],
            extensions_on: vec!["x".into()],
            picture: Some("/a/picture.jpg".into()),
            ..Default::default()
        };
        let reset = first_day(&mine);
        let fresh = Settings::default();
        assert_eq!((reset.volume, reset.less_motion, reset.hidden), (fresh.volume, false, fresh.hidden));
        assert_eq!((reset.extensions_on, reset.picture), (mine.extensions_on, mine.picture));
    }

    #[test]
    fn every_word_a_setting_offers_is_one_it_takes() {
        for setting in &SETTINGS {
            let Choice::Words(words) = setting.choice else { continue };
            for word in words {
                let mut all = serde_json::to_value(Settings::default()).unwrap();
                all[setting.field] = json!(word);
                assert!(serde_json::from_value::<Settings>(all).is_ok(), "{} = {word}", setting.name);
            }
        }
    }
}
