//! The application state: song, playback, look, and how input moves it.

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use macroquad::prelude::*;
use rustysynth::SoundFont;
use serde_json::{json, Map, Value};

use crate::audio::{AudioEngine, Lead};
use crate::events::{AppEvent, EventBus};
use crate::cards::Card;
use crate::menu::{self, Menu};
use crate::portrait::{colours_of, Portrait, Portraits};
use crate::extension::{self, config_dir, load_extensions, Action, Extension};
use crate::film::{Film, Order, Progress, Shoot, Subject};
use crate::host::{Ask, FilmRequest, Host, Request, Topic};
use crate::input::{Input, InputHub, MidiDeviceInfo};
use crate::library::{Attempt, Library, PieceEntry};
use crate::lights::KeyLights;
use crate::midi::{read_midi, MidiOptions, Score};
use crate::practice::{timing_window, HandChoice, PassScore, Practice, PracticeMode, StampedNote};
use crate::registry::{HandColours, Registry, WallpaperDef, MATCH_WALLPAPER, PAPER, YOUR_PICTURE};
use crate::render::palette::Palette;
use crate::render::sheet::SheetRenderer;
use crate::render::sheet_model::{engrave, Engraving};
use crate::render::wallpaper::{open_picture, Paper, Wallpapers};
use crate::render::words::Fonts;
use crate::settings::Settings;

pub const CANON: &[u8] = include_bytes!("../assets/canon-mids/canon_per_3_violini_e_basso.mid");

/// Melody practice can wait forever; the practice clock gives up on you after
/// this many seconds without a note.
const PATIENCE: f32 = 60.0;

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

/// the midi devices the system last admitted to having
#[derive(Default)]
pub struct Devices {
    pub pianos: Vec<MidiDeviceInfo>,
    pub lights: Vec<MidiDeviceInfo>,
    asked_at: Option<f64>,
}

pub struct App {
    pub sheet: SheetRenderer,
    pub settings: Settings,
    /// settings differ from what is on disk
    pub unsaved: bool,
    pub registry: Registry,
    pub wallpapers: Wallpapers,
    pub bus: EventBus,
    pub extensions: Vec<Extension>,
    /// runs the integrations that are on
    pub host: Host,
    /// what is being asked or shown on top of everything else
    pub card: Option<Card>,
    /// the small menu that is open
    pub menu: Option<Menu>,
    /// the order pieces are listed in on Home
    pub order: menu::Order,
    pub portraits: Portraits,
    /// the film being made
    pub shoot: Option<Shoot>,
    pub audio: AudioEngine,
    sound_font: Arc<SoundFont>,
    pub song: Song,
    pub screen: Screen,
    pub library: Library,
    /// the music should be going: set by play, cleared by pause and by the end
    running: bool,
    /// how often the loop had gone round when we last looked
    laps: u64,
    /// where the picture is, gliding along with the sound
    view: f32,
    /// how far along extensions have heard about the notes
    announced: f32,
    /// seconds of practice not yet written to the library
    practice_pending: f32,
    last_practice_flush: f64,
    /// how long the music has been waiting for a note
    waited: f32,
    /// where your playing comes in — midi device, typing keys, mouse
    pub input: InputHub,
    /// the practice state machine: modes, waiting, scoring
    pub practice: Practice,
    /// lighted-keyboard output
    pub lights: KeyLights,
    pub devices: Devices,
    /// which octave the typing rows start in
    pub base_octave: i32,
    /// the key the mouse is holding on the on-screen piano, if any
    pub mouse_key: Option<u8>,
    /// the attempt currently on the results card, if one is showing
    pub results: Option<(PassScore, String)>,
    /// something the player should know, and when it was said
    notice: Option<(String, f64)>,
}

/// a wallpaper or colour pair that no longer exists, replaced in an update or
/// from an extension since removed, gives way quietly
fn fall_back(registry: &Registry, settings: &mut Settings) {
    if registry.wallpaper(&settings.wallpaper_id).is_none() {
        settings.wallpaper_id = PAPER.into();
        settings.darken = 0.0;
    }
    if registry.color_pair(&settings.color_pair_id).is_none() {
        settings.color_pair_id = Registry::renamed_pair(&settings.color_pair_id).unwrap_or(MATCH_WALLPAPER).into();
    }
}

fn read_score(data: &[u8], settings: &Settings) -> Result<Score, String> {
    let score = read_midi(data, &MidiOptions { split: settings.split })?;
    if score.notes.is_empty() {
        return Err("has no notes in it".into());
    }
    Ok(score)
}

impl App {
    pub fn new(audio: AudioEngine, sound_font: Arc<SoundFont>, bus: EventBus) -> Self {
        let mut settings = Settings::load();
        let mut registry = Registry::with_builtins();
        if let Some(picture) = settings.picture.clone().filter(|p| p.exists()) {
            registry.add_wallpaper(your_picture(picture));
        }
        let extensions = load_extensions(&mut registry);

        fall_back(&registry, &mut settings);

        let mut library = Library::load();
        let score = read_score(CANON, &settings).expect("bundled canon must parse");
        let sheet = SheetRenderer::new(engrave(&score));
        library.measure("bundled.canon", score.duration, sheet.eng.bars);
        audio.set_song(&score);
        audio.set_volume(settings.volume);

        let mut app = App {
            sheet,
            unsaved: false,
            registry,
            wallpapers: Wallpapers::default(),
            host: Host::new(&bus),
            bus,
            extensions,
            card: None,
            menu: None,
            order: menu::Order::default(),
            portraits: Portraits::default(),
            shoot: None,
            sound_font,
            song: Song { title: "Canon in D".into(), subtitle: "Johann Pachelbel".into(), score, piece_id: "bundled.canon".into() },
            screen: Screen::Library,
            library,
            running: false,
            laps: 0,
            view: 0.0,
            announced: 0.0,
            practice_pending: 0.0,
            last_practice_flush: 0.0,
            waited: 0.0,
            input: InputHub::new(),
            practice: Practice::new(),
            lights: KeyLights::new(),
            devices: Devices::default(),
            base_octave: 4,
            mouse_key: None,
            results: None,
            notice: None,
            settings,
            audio,
        };
        if app.audio.silent {
            app.say("No sound output was found, so the music will play silently");
        }
        app.start_extensions();
        app
    }

    // ---- messages ----

    pub fn say(&mut self, what: impl Into<String>) {
        self.notice = Some((what.into(), miniquad::date::now()));
    }

    /// the message to show, how long it has been there and how long it stays
    pub fn notice(&self) -> Option<(&str, (f32, f32))> {
        let (what, at) = self.notice.as_ref()?;
        let age = (miniquad::date::now() - at) as f32;
        (age < 5.5).then_some((what.as_str(), (age, 5.5 - age)))
    }

    // ---- the look ----

    pub fn wallpaper(&self) -> &WallpaperDef {
        self.registry.wallpaper(&self.settings.wallpaper_id).unwrap_or(&self.registry.wallpapers[0])
    }

    /// the wallpaper's colours, with your own for the hands if you chose some
    pub fn palette(&self) -> Palette {
        let colours = self.registry.color_pair(&self.settings.color_pair_id).map_or(HandColours::FromWallpaper, |def| def.colours);
        colours.on(self.wallpaper().palette)
    }

    pub fn paper(&mut self) -> Option<Paper> {
        let def = self.wallpaper().clone();
        match self.wallpapers.full(&def, self.settings.blur) {
            Ok(paper) => Some(paper),
            Err(_) => {
                self.say(format!("The picture for “{}” couldn't be opened", def.name));
                self.choose_wallpaper(PAPER);
                None
            }
        }
    }

    /// a new wallpaper starts with the darkness that suits it
    pub fn choose_wallpaper(&mut self, id: &str) {
        let Some(def) = self.registry.wallpaper(id) else { return };
        self.settings.darken = def.dark;
        self.settings.wallpaper_id = id.to_string();
        self.look_changed();
    }

    /// Use a picture of your own. The app keeps its own copy, so moving or
    /// deleting the original does no harm.
    pub fn choose_picture(&mut self, from: &Path) {
        let kept = config_dir().join("picture.jpg");
        let made = open_picture(from).and_then(|picture| {
            let mut jpeg = Vec::new();
            ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 92).encode_image(&picture).map_err(|e| e.to_string())?;
            std::fs::write(&kept, jpeg).map_err(|e| e.to_string())
        });
        if made.is_err() {
            return self.say(format!("“{}” couldn't be used as a wallpaper. PNG and JPEG pictures work", file_name(from)));
        }
        self.registry.add_wallpaper(your_picture(kept.clone()));
        self.wallpapers.forget(YOUR_PICTURE);
        self.settings.picture = Some(kept);
        self.choose_wallpaper(YOUR_PICTURE);
    }

    pub fn look_changed(&mut self) {
        self.unsaved = true;
        self.bus.emit(&AppEvent::ThemeChanged);
    }

    // ---- extensions ----

    fn start_extensions(&mut self) {
        for extension in self.extensions.clone() {
            if extension.program.is_some() && self.settings.extensions_on.contains(&extension.id) {
                self.start_extension(&extension);
            }
        }
    }

    fn start_extension(&mut self, extension: &Extension) {
        match self.host.start(extension) {
            Ok(()) => self.host.tell(&extension.id, self.describe(Topic::State)),
            Err(why) => self.say(format!("{} {why}", extension.name)),
        }
    }

    /// you said yes to an integration
    pub fn allow_extension(&mut self, extension: &Extension) {
        self.settings.extensions_on.push(extension.id.clone());
        self.settings.save();
        self.start_extension(extension);
    }

    /// Press the button of an action. What there is to choose comes on a card
    /// first, and before that the question whether it may run at all.
    pub fn act(&mut self, extension: &Extension, action: &Action, piece: &str) {
        if !self.host.is_running(&extension.id) {
            self.card = Some(Card::Allow { extension: extension.clone(), then: Some((action.clone(), piece.to_string())) });
            return;
        }
        let last = |choice: &extension::Choice| {
            let picked = self.settings.picked.get(&format!("{}/{}/{}", extension.id, action.id, choice.id));
            choice.options.iter().position(|o| Some(o) == picked).unwrap_or(0)
        };
        let chosen: Vec<usize> = action.choices.iter().map(last).collect();
        if action.choices.is_empty() && action.hint.is_empty() {
            self.perform(extension, action, &chosen, piece);
        } else {
            self.card = Some(Card::Act { extension: extension.clone(), action: action.clone(), chosen, piece: piece.to_string() });
        }
    }

    /// tell an integration to go ahead
    pub fn perform(&mut self, extension: &Extension, action: &Action, chosen: &[usize], piece: &str) {
        let mut choices = Map::new();
        for (choice, option) in action.choices.iter().zip(chosen) {
            let option = &choice.options[*option];
            choices.insert(choice.id.clone(), json!(option));
            self.settings.picked.insert(format!("{}/{}/{}", extension.id, action.id, choice.id), option.clone());
        }
        self.unsaved = true;
        let mut event = json!({ "event": "action", "action": action.id, "choices": choices });
        if let Some(entry) = self.library.piece(piece).filter(|_| action.is_for_a_piece()) {
            event["piece"] = json!(entry.id);
            event["title"] = json!(entry.title);
            event["composer"] = json!(entry.subtitle);
            event["loop"] = json!(entry.loop_region);
        }
        self.host.tell(&extension.id, event);
    }

    /// take an extension away, with everything it brought
    pub fn remove_extension(&mut self, extension: &Extension) {
        self.turn_off_extension(&extension.id);
        if let Err(why) = extension::remove(extension) {
            return self.say(why);
        }
        let own = format!("{}/", extension.id);
        self.settings.picked.retain(|key, _| !key.starts_with(&own));
        self.reload_extensions(&extension.id);
        self.settings.save();
        self.say(format!("{} is removed", extension.name));
    }

    /// read them all again after one of them changed or went
    fn reload_extensions(&mut self, changed: &str) {
        // pictures may have changed under the same name
        let theirs: Vec<String> = self.registry.wallpapers.iter().filter(|w| w.origin == changed).map(|w| w.id.clone()).collect();
        theirs.iter().for_each(|w| self.wallpapers.forget(w));
        self.registry.remove_origin(changed);
        self.extensions = load_extensions(&mut self.registry);
        fall_back(&self.registry, &mut self.settings);
        self.look_changed();
    }

    pub fn turn_off_extension(&mut self, id: &str) {
        self.host.stop(id);
        self.settings.extensions_on.retain(|on| on != id);
        self.settings.save();
    }

    /// copy an extension in and start using it at once
    pub fn add_extension(&mut self, from: &Path) {
        match extension::install(from) {
            Err(why) => self.say(why),
            Ok(id) => {
                // what you agreed to was the program it had before
                self.turn_off_extension(&id);
                self.reload_extensions(&id);
                let Some(new) = self.extensions.iter().find(|e| e.id == id).cloned() else { return };
                match new.problems.first() {
                    Some(why) => self.say(format!("{}: {why}", new.name)),
                    None if new.program.is_some() => self.card = Some(Card::Allow { extension: new, then: None }),
                    None => self.say(format!("{} is ready: {}", new.name, new.brings)),
                }
            }
        }
    }

    /// do what the running extensions ask
    pub fn serve_extensions(&mut self) {
        let (requests, news) = self.host.listen();
        if !news.is_empty() {
            // one that stopped by itself stays off until you turn it on again
            let host = &self.host;
            self.settings.extensions_on.retain(|id| host.is_running(id));
            self.unsaved = true;
        }
        for line in news {
            self.say(line);
        }
        for Ask { by, id, what } in requests {
            let answer = self.obey(&by, &id, what).unwrap_or_else(|why| Some(json!({ "event": "error", "about": why })));
            match answer {
                Some(answer) => self.host.answer(&by, &id, answer),
                None if id.is_some() => self.host.answer(&by, &id, json!({ "event": "done" })),
                None => {}
            }
        }
    }

    /// do one thing an extension asks. The answer is its own event, if it has one
    fn obey(&mut self, by: &str, id: &Option<Value>, request: Request) -> Result<Option<Value>, String> {
        match request {
            Request::Play if self.screen == Screen::Player => self.play(),
            Request::Play => self.open_piece(&self.library.current_id.clone())?,
            Request::Pause => self.pause(),
            Request::Seek { to } => self.seek(to),
            Request::Open { piece, paused } => {
                if self.screen == Screen::Player && self.song.piece_id != piece {
                    self.leave_piece();
                }
                self.open_piece(&piece)?;
                if paused {
                    self.pause();
                }
            }
            Request::SetSpeed { percent } => {
                self.settings.tempo = (percent / 100.0).clamp(0.25, 1.5);
                self.audio.set_tempo(self.settings.tempo);
                self.unsaved = true;
            }
            Request::SetLoop { from, to } => {
                let from = from.clamp(0.0, (self.song.score.duration - 0.5).max(0.0));
                self.set_loop_region(Some((from, to.min(self.song.score.duration).max(from + 0.5))));
            }
            Request::ClearLoop => self.set_loop_region(None),
            Request::SetPractice(wants) => {
                let words = [("mode", "practice_mode"), ("hands", "hand_choice"), ("metronome", "metronome"), ("count_in", "count_in"), ("mistakes", "max_loop_errors")];
                self.settings = with_words(&self.settings, wants, &words)?;
                self.apply_practice_setup();
                self.unsaved = true;
            }
            Request::SetLook(wants) => self.set_look(wants)?,
            Request::AddPiece { path, title, composer } => {
                let known: Vec<String> = self.library.pieces.iter().map(|p| p.id.clone()).collect();
                let piece = self.import_midi(&path)?;
                // a piece you already had keeps the name you gave it
                if !known.contains(&piece) {
                    self.library.rename(&piece, title.as_deref(), composer.as_deref());
                    self.library.save();
                }
                return Ok(Some(json!({ "event": "piece_added", "piece": piece })));
            }
            Request::Film(film) => return self.start_film(by, id, film).map(Some),
            // always signed, so it can't pass for the player's own words
            Request::Say { text } => {
                let text: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
                self.say(format!("{}: {text}", self.host.name(by)));
            }
            Request::Get { what: Topic::Score, piece: Some(piece) } if piece != self.song.piece_id => {
                let (entry, score) = self.read_piece(&piece)?;
                return Ok(Some(describe_score(&entry.id, &entry.title, &score, &engrave(&score))));
            }
            Request::Get { what, .. } => return Ok(Some(self.describe(what))),
        }
        Ok(None)
    }

    fn set_look(&mut self, mut wants: Map<String, Value>) -> Result<(), String> {
        // these two go by id or by name
        let mut take = |key: &str| wants.remove(key).and_then(|v| v.as_str().map(str::to_lowercase));
        let is = |wanted: &str, id: &str, name: &str| wanted == id.to_lowercase() || wanted == name.to_lowercase();
        let (wallpaper, pair) = (take("wallpaper"), take("hand_colours"));
        let wallpaper = match wallpaper {
            Some(wanted) => Some(self.registry.wallpapers.iter().find(|w| is(&wanted, &w.id, &w.name)).map(|w| w.id.clone()).ok_or("there is no wallpaper called that")?),
            None => None,
        };
        let pair = match pair {
            Some(wanted) => Some(self.registry.color_pairs.iter().find(|c| is(&wanted, &c.id, &c.name)).map(|c| c.id.clone()).ok_or("there are no hand colours called that")?),
            None => None,
        };
        let same = |key: &'static str| (key, key);
        let words = [
            same("shading"), same("darken"), same("blur"), same("note_style"), same("note_shape"), same("note_effect"), same("air_effect"),
            same("left_hand"), same("right_hand"), same("sheet_music"), same("note_labels"), same("key_labels"),
        ];
        let darken = wants.get("darken").and_then(Value::as_f64);
        self.settings = with_words(&self.settings, wants, &words)?;
        if let Some(wallpaper) = wallpaper {
            self.choose_wallpaper(&wallpaper);
        }
        if let Some(pair) = pair {
            self.settings.color_pair_id = pair;
        }
        // a new wallpaper brings a darkness of its own; one asked for wins
        self.settings.darken = darken.map_or(self.settings.darken, |d| d as f32).clamp(0.0, 0.8);
        self.settings.blur = self.settings.blur.clamp(0.0, 1.0);
        self.look_changed();
        Ok(())
    }

    /// the player as an extension sees it
    fn describe(&self, what: Topic) -> Value {
        let (song, look, eng) = (&self.song, &self.settings, &self.sheet.eng);
        match what {
            Topic::State => json!({
                "event": "state",
                "screen": if self.screen == Screen::Player { "player" } else { "home" },
                "piece": song.piece_id,
                "title": song.title,
                "composer": song.subtitle,
                "position": self.position(),
                "duration": song.score.duration,
                "bar": eng.measure_at(self.position() + 0.01) + 1,
                "bars": eng.bars,
                "playing": self.running,
                "speed": look.tempo * 100.0,
                "mode": format!("{:?}", look.practice_mode).to_lowercase(),
                "hands": format!("{:?}", look.hand_choice).to_lowercase(),
                "metronome": look.metronome,
                "count_in": look.count_in,
                "loop": self.loop_region(),
                "loop_bars": self.looped_bars().map(|(a, b)| [a + 1, b + 1]),
            }),
            Topic::Library => json!({
                "event": "library",
                "pieces": self.library.pieces.iter().map(|p| json!({
                    "piece": p.id,
                    "title": p.title,
                    "composer": p.subtitle,
                    "duration": p.duration,
                    "bars": p.total_bars,
                    "reached": p.furthest_second,
                    "last_played": p.last_played,
                    "attempts": p.attempts,
                    "practice_seconds": p.practice,
                    "loop": p.loop_region,
                })).collect::<Vec<_>>(),
                "practice_seconds": self.library.practice,
            }),
            Topic::Score => describe_score(&song.piece_id, &song.title, &song.score, eng),
            Topic::Look => json!({
                "event": "look",
                "wallpaper": self.wallpaper().name,
                "wallpapers": self.registry.wallpapers.iter().map(|w| &w.name).collect::<Vec<_>>(),
                "hand_colours": self.registry.color_pair(&look.color_pair_id).map(|c| &c.name),
                "all_hand_colours": self.registry.color_pairs.iter().map(|c| &c.name).collect::<Vec<_>>(),
                "shading": look.shading,
                "darken": look.darken,
                "blur": look.blur,
                "note_style": look.note_style,
                "note_shape": look.note_shape,
                "note_effect": look.note_effect,
                "air_effect": look.air_effect,
                "left_hand": look.left_hand,
                "right_hand": look.right_hand,
                "sheet_music": look.sheet_music,
                "note_labels": look.note_labels,
                "key_labels": look.key_labels,
            }),
        }
    }

    /// tell whoever follows them about the notes that began up to `to`
    fn announce_notes(&mut self, to: f32) {
        let from = std::mem::replace(&mut self.announced, to);
        if self.host.follows_notes() && self.running && to > from && to - from < 0.5 {
            for n in self.song.score.notes.iter().filter(|n| n.t > from && n.t <= to) {
                self.bus.emit(&AppEvent::NoteOn { pitch: n.p, velocity: n.v, hand: n.hand });
            }
        }
    }

    // ---- films ----

    /// a piece as a film shows it, looking the way the player looks now
    pub fn subject(&mut self, piece: &str) -> Result<Subject, String> {
        let (entry, score) = self.read_piece(piece)?;
        Ok(Subject { score, title: entry.title, subtitle: entry.subtitle, look: self.settings.clone(), palette: self.palette(), paper: self.paper() })
    }

    fn start_film(&mut self, by: &str, id: &Option<Value>, wants: FilmRequest) -> Result<Value, String> {
        if self.shoot.is_some() {
            return Err("another film is being made".into());
        }
        let piece = wants.piece.unwrap_or_else(|| self.song.piece_id.clone());
        let part = wants.from.zip(wants.to);
        let order = Order { width: wants.width, height: wants.height, fps: wants.fps, title: wants.title, sheet_music: wants.sheet_music, part };
        let film = Film::new(self.subject(&piece)?, &order)?;
        self.pause();
        let answer = json!({ "event": "film_started", "frames": film.frames, "seconds": film.frames as f32 / wants.fps as f32 });
        self.shoot = Some(Shoot::start(by.to_string(), id.clone(), film, wants.port, self.sound_font.clone()));
        Ok(answer)
    }

    /// draw the next frames of the film, if one is being made
    pub fn go_on_filming(&mut self, fonts: &Fonts) {
        let Some(shoot) = &mut self.shoot else { return };
        let end = if self.host.is_running(&shoot.by) { shoot.go_on(fonts) } else { Progress::Failed("the program that wanted it has stopped".into()) };
        match end {
            Progress::Going => {}
            Progress::Done => self.end_film(json!({ "event": "film_done" })),
            Progress::Failed(why) => self.end_film(json!({ "event": "error", "about": why })),
        }
    }

    pub fn stop_filming(&mut self) {
        self.end_film(json!({ "event": "error", "about": "stopped by you" }));
    }

    fn end_film(&mut self, news: Value) {
        if let Some(shoot) = self.shoot.take() {
            self.host.answer(&shoot.by, &shoot.id, news);
        }
    }

    // ---- devices ----

    /// connect the midi devices the settings remember, or the first one
    /// the system offers when nothing is remembered yet
    pub fn connect_devices(&mut self) {
        self.find_devices();
        if self.input.connected_name.is_none() {
            let remembered = self.settings.input_device.as_ref();
            let pianos = &self.devices.pianos;
            let chosen = pianos.iter().find(|d| Some(&d.name) == remembered).or_else(|| pianos.first());
            if let Some(index) = chosen.map(|d| d.index) {
                let _ = self.input.connect(Some(index));
            }
        }
        if self.lights.connected_name.is_none() {
            let remembered = self.settings.output_device.as_ref();
            if let Some(index) = self.devices.lights.iter().find(|d| Some(&d.name) == remembered).map(|d| d.index) {
                let _ = self.lights.connect(Some(index));
            }
        }
    }

    /// look for midi devices, at most once a second
    pub fn find_devices(&mut self) {
        let now = miniquad::date::now();
        if self.devices.asked_at.is_none_or(|at| now - at > 1.0) {
            self.devices = Devices { pianos: InputHub::devices(), lights: KeyLights::devices(), asked_at: Some(now) };
        }
    }

    // ---- practice ----

    /// everything about the practice setup follows the settings and the
    /// song: the assignment of your notes, what the sequencer strikes,
    /// how fast time flows, whether the metronome ticks
    pub fn apply_practice_setup(&mut self) {
        self.practice.mode = self.settings.practice_mode;
        self.practice.hands = self.settings.hand_choice;
        self.practice.max_loop_errors = self.settings.max_loop_errors;
        self.practice.assign(&self.song.score);
        let auto = if self.settings.practice_mode == PracticeMode::Watch { (true, true) } else { self.settings.hand_choice.auto_hands() };
        self.audio.set_auto_hands(&self.song.score, auto);
        self.audio.set_tempo(self.settings.tempo);
        self.audio.set_metronome(self.settings.metronome);
        self.audio.set_hold_frame(u64::MAX);
        self.apply_loop();
        self.practice.mark_played_until(self.position());
    }

    /// the clicks before the music starts from `t`, if you want them. Melody
    /// practice waits for you anyway
    fn lead(&self, t: f32) -> Option<Lead> {
        if !self.settings.count_in || self.settings.practice_mode == PracticeMode::Melody {
            return None;
        }
        let eng = &self.sheet.eng;
        // a hair on, so the start of a bar isn't taken for the end of the last
        let bar = eng.measure_at(t + 0.01);
        let beats = eng.time_sig.0.max(1) as u32;
        let along = eng.place_in_measure(bar, t) * beats as f32;
        let at = (along + 0.05).floor().min(beats as f32 - 1.0);
        let beat = (eng.time_in_measure(bar, 1.0) - eng.time_in_measure(bar, 0.0)) as f64 / beats as f64;
        let into = if along - at < 0.05 { 0.0 } else { (along - at) as f64 };
        let frames = beat.max(0.05) * self.audio.clock.rate as f64;
        Some(Lead { beats, beat: frames, at: at as u32, into: into * frames })
    }

    /// which beat is being counted in, from 1, and how far through it we are
    pub fn counting(&self) -> Option<(u32, f32)> {
        let left = self.audio.clock.lead_seconds();
        let lead = self.lead(self.position()).filter(|_| left > 0.0 && self.is_playing())?;
        let left = left as f64 * self.audio.clock.rate as f64;
        let through = 1.0 - ((left - lead.into) / lead.beat).rem_euclid(1.0);
        Some((lead.counted(left), through as f32))
    }

    /// the loop turns by itself, in the sound. Where you are graded and want
    /// clicks, you get them each time round
    pub fn apply_loop(&mut self) {
        let region = self.loop_region();
        self.audio.set_loop(region, region.and_then(|(from, _)| self.loop_lead(from)));
    }

    fn loop_lead(&self, from: f32) -> Option<Lead> {
        self.lead(from).filter(|_| self.settings.practice_mode == PracticeMode::Rhythm)
    }

    /// keys from every source, stamped in song time and sent where they
    /// belong: the synth to sound them, the practice engine to judge them
    pub fn process_input(&mut self) {
        let events = self.input.drain();
        if events.is_empty() {
            return;
        }
        self.waited = 0.0;
        // if the loop has just turned, these belong to the new lap
        self.notice_lap();
        // while counting in, the music is still to come
        let lead = self.audio.clock.lead_seconds();
        let at = self.position() - lead;
        // with a bar counted first, nothing before the turn is meant for after it
        let turning = self.loop_region().filter(|(from, to)| self.is_playing() && lead == 0.0 && at <= *to && self.loop_lead(*from).is_none());
        for event in events {
            match event {
                Input::Pedal(down) => self.audio.pedal(down),
                Input::Key(note) => {
                    self.audio.live_note(note.on, note.pitch, note.vel);
                    // what you play during the count is only heard, up to
                    // where it could be meant for the first beat
                    if note.on && lead > timing_window(self.settings.practice_mode) {
                        continue;
                    }
                    let event = StampedNote { note, at };
                    match turning {
                        Some(region) => self.practice.handle_near_turn(event, region),
                        None => self.practice.handle_input(&[event]),
                    }
                }
            }
        }
    }

    /// let go of every key, as when the player closes under your fingers
    fn release_keys(&mut self) {
        self.input.clear();
        self.mouse_key = None;
        self.practice.release_held();
        self.audio.live_off();
    }

    /// the per-frame practice heartbeat: hold the music for you in melody
    /// practice, judge what has passed in the flowing modes, turn loops
    /// around, notice when the piece is done
    pub fn update_practice(&mut self) {
        self.notice_lap();
        let position = self.position();
        let mode = self.settings.practice_mode;

        // melody practice decides how far the music may flow; the other modes
        // answer `None`
        let hold = self.practice.melody_hold_seconds(position, self.is_playing());
        self.audio.set_hold_frame(hold.map_or(u64::MAX, |t| self.audio.frame_of(t)));
        self.practice.expire_passed(position);

        // the music stops itself at the very end, so being there while it is
        // meant to be going is what "finished" looks like
        let last = self.song.score.duration - 0.05;
        if self.running {
            let region = self.loop_region();
            if let Some((start, _)) = region.filter(|_| self.practice.wants_loop_restart) {
                self.seek(start);
                self.audio.play(self.lead(start));
            } else if position >= last && region.is_none_or(|(_, end)| end < last) {
                self.pause();
                self.bus.emit(&AppEvent::Ended);
                if mode.scored() {
                    self.finish_attempt();
                }
            }
        }

        // the lighted hardware follows your next notes
        let lit = match mode {
            PracticeMode::Melody => self.practice.expected_pitches(self.position()),
            _ => self.practice.upcoming_pitches(self.position(), 1.4),
        };
        self.lights.set_desired(&lit);
    }

    /// Has the loop gone round? To be asked before the position is read: see
    /// `Clock::laps`.
    fn notice_lap(&mut self) {
        let laps = self.audio.clock.laps();
        if std::mem::replace(&mut self.laps, laps) == laps {
            return;
        }
        let Some((from, _)) = self.loop_region() else { return };
        self.view = self.position();
        self.practice.go_round(from);
        self.bus.emit(&AppEvent::Seek { to: from });
    }

    /// bank the pass in progress, write it to the piece's history, and
    /// put the results card up
    fn finish_attempt(&mut self) {
        self.practice.finish_pass();
        let Some(pass) = self.practice.finished.take().filter(|pass| pass.judged() > 0) else { return };
        let mode = self.settings.practice_mode;
        let attempt = Attempt {
            date: miniquad::date::now(),
            mode: match mode {
                PracticeMode::Melody => "melody",
                PracticeMode::Rhythm => "rhythm",
                PracticeMode::Recital => "recital",
                PracticeMode::Watch => "watch",
            }
            .into(),
            accuracy: pass.accuracy(),
            grade: pass.grade().to_string(),
            timing_ms: pass.mean_abs_timing_ms(),
        };
        self.bus.emit(&AppEvent::Graded {
            piece: self.song.piece_id.clone(),
            mode: attempt.mode.clone(),
            grade: attempt.grade.clone(),
            accuracy: attempt.accuracy,
            timing_ms: attempt.timing_ms,
            speed: self.settings.tempo * 100.0,
        });
        self.library.record_attempt(&self.song.piece_id, attempt);
        self.library.save();
        self.results = Some((pass, mode.name().to_string()));
    }

    pub fn loop_region(&self) -> Option<(f32, f32)> {
        self.library.piece(&self.song.piece_id).and_then(|p| p.loop_region)
    }

    /// set or clear the loop, remembered with the piece
    pub fn set_loop_region(&mut self, region: Option<(f32, f32)>) {
        self.library.set_loop(&self.song.piece_id, region);
        self.library.save();
        self.apply_loop();
        // from anywhere else, go there
        if let Some((from, to)) = region.filter(|(from, to)| !(*from - 0.01..*to).contains(&self.position())) {
            debug_assert!(from < to);
            self.seek(from);
        }
    }

    /// loop whole bars, from the first to the last of these, counted from 0
    pub fn loop_bars(&mut self, bars: Option<(usize, usize)>) {
        let eng = &self.sheet.eng;
        let region = bars.map(|(a, b)| (eng.time_in_measure(a.min(b), 0.0), eng.time_in_measure(a.max(b), 1.0).min(self.song.score.duration)));
        self.set_loop_region(region.filter(|(from, to)| to - from > 0.1));
    }

    /// the bars the loop goes over, the first and the last
    pub fn looped_bars(&self) -> Option<(usize, usize)> {
        self.loop_region().map(|(from, to)| (self.sheet.eng.measure_at(from + 0.01), self.sheet.eng.measure_at(to - 0.01)))
    }

    /// how you practise, in a few words
    pub fn practice_words(&self) -> String {
        let s = &self.settings;
        let hands = match (s.practice_mode, s.hand_choice, s.left_hand, s.right_hand) {
            (PracticeMode::Watch, _, true, false) => "left hand",
            (PracticeMode::Watch, _, false, true) => "right hand",
            (PracticeMode::Watch, ..) | (_, HandChoice::Both, ..) => "both hands",
            (_, HandChoice::Left, ..) => "left hand",
            (_, HandChoice::Right, ..) => "right hand",
        };
        let mut words = if s.practice_mode == PracticeMode::Watch { hands.to_string() } else { format!("{}, {hands}", s.practice_mode.name()) };
        if s.tempo != 1.0 {
            words += &format!(", {:.0}% speed", s.tempo * 100.0);
        } else if s.practice_mode == PracticeMode::Watch {
            words += ", full speed";
        }
        words[..1].make_ascii_uppercase();
        words
    }

    /// does the music just play, all of it, as fast as it was written?
    pub fn plays_plainly(&self) -> bool {
        let s = &self.settings;
        s.practice_mode == PracticeMode::Watch && s.tempo == 1.0 && s.left_hand && s.right_hand
    }

    // ---- the library ----

    fn read_piece(&self, id: &str) -> Result<(PieceEntry, Score), String> {
        let entry = self.library.piece(id).cloned().ok_or("That piece isn't in the library")?;
        let score = match &entry.path {
            None => read_score(CANON, &self.settings),
            Some(path) => std::fs::read(path).map_err(|_| "is missing its file. Add it again to repair it".into()).and_then(|data| read_score(&data, &self.settings)),
        }
        .map_err(|why| format!("“{}” {why}", entry.title))?;
        Ok((entry, score))
    }

    /// What stands for a piece in a list. `None` while it is still to be made,
    /// which happens once a frame, or if its file is gone.
    pub fn portrait(&mut self, id: &str) -> Option<Rc<Portrait>> {
        if let Some(made) = self.portraits.get(id) {
            return made;
        }
        if std::mem::replace(&mut self.portraits.busy, true) {
            return None;
        }
        let made = self.read_piece(id).ok().map(|(_, score)| Portrait::new(&score, colours_of(id, &self.library.pieces)));
        self.portraits.keep(id, made);
        self.portraits.get(id).flatten()
    }

    /// open a library piece in the player, picking up where you stopped
    pub fn open_piece(&mut self, id: &str) -> Result<(), String> {
        let (entry, score) = self.read_piece(id)?;

        self.release_keys();
        self.results = None;
        self.bus.emit_song_loaded(id, &entry.title, &score);
        self.hold(entry, score);
        self.library.touch_played(id, miniquad::date::now());
        self.library.save();
        self.screen = Screen::Player;
        self.play();
        Ok(())
    }

    /// make this the piece the player holds, stopped where you left it
    fn hold(&mut self, entry: PieceEntry, score: Score) {
        self.sheet = SheetRenderer::new(engrave(&score));
        self.library.measure(&entry.id, score.duration, self.sheet.eng.bars);
        let at = entry.resume().0;
        self.song = Song { title: entry.title, subtitle: entry.subtitle, score, piece_id: entry.id };
        self.audio.set_song(&self.song.score);
        self.apply_practice_setup();
        self.seek(at);
    }

    /// open a piece, or say why not
    pub fn open_or_say(&mut self, id: &str) {
        if let Err(why) = self.open_piece(id) {
            self.say(why);
        }
    }

    pub fn rename_piece(&mut self, id: &str, title: &str, composer: &str) {
        self.library.rename(id, Some(title), Some(composer));
        self.library.save();
        if let Some(entry) = self.library.piece(&self.song.piece_id) {
            (self.song.title, self.song.subtitle) = (entry.title.clone(), entry.subtitle.clone());
        }
    }

    /// take a piece out of the library, with its history and the app's own
    /// copy of the file
    pub fn remove_piece(&mut self, id: &str) {
        match self.library.remove(id) {
            Ok(title) => {
                self.library.save();
                self.portraits.forget(id);
                // the player always holds some piece, and this one is gone
                if self.song.piece_id == id {
                    if let Ok((entry, score)) = self.read_piece(&self.library.current_id.clone()) {
                        self.hold(entry, score);
                    }
                }
                self.say(format!("“{title}” is removed"));
            }
            Err(why) => self.say(why),
        }
    }

    /// add a midi file to the library; returns its id there, or why not
    pub fn import_midi(&mut self, path: &Path) -> Result<String, String> {
        let name = file_name(path);
        let data = std::fs::read(path).map_err(|_| format!("“{name}” couldn't be read"))?;
        let score = read_score(&data, &self.settings).map_err(|why| {
            // what the reader found wrong is of no use to a pianist
            if why.starts_with("has") { format!("“{name}” {why}") } else { format!("“{name}” isn't a MIDI file this app can read") }
        })?;
        let bars = engrave(&score).bars;
        let id = self
            .library
            .add_file(&data, title_from_filename(path), score.duration, bars, miniquad::date::now())
            .map_err(|why| format!("“{name}” {why}"))?;
        self.library.save();
        // its file may have been missing until now
        self.portraits.forget(&id);
        Ok(id)
    }

    /// add a file and start playing it, for when a piece is already open
    pub fn import_and_open(&mut self, path: &Path) {
        match self.import_midi(path) {
            Ok(id) if id == self.song.piece_id => {}
            Ok(id) => {
                self.leave_piece();
                self.open_or_say(&id);
            }
            Err(why) => self.say(why),
        }
    }

    /// practise time accrues while the music plays; written out in sips
    pub fn tick_practice(&mut self, dt: f32) {
        self.waited = if self.audio.clock.is_held() { self.waited + dt } else { 0.0 };
        if self.is_playing() && self.waited < PATIENCE {
            self.practice_pending += dt;
        }
        if self.running {
            let t = self.position();
            self.library.record_progress(&self.song.piece_id, t, self.sheet.eng.measure_at(t));
            self.announce_notes(t);
        }
        let now = miniquad::date::now();
        if self.practice_pending > 8.0 || (self.practice_pending > 0.0 && now - self.last_practice_flush > 20.0) {
            self.library.record_practice(&self.song.piece_id, std::mem::take(&mut self.practice_pending), now);
            self.last_practice_flush = now;
            self.library.save();
        }
    }

    /// everything pending, written out — on the way home, and on the way out
    pub fn flush(&mut self) {
        self.library.record_practice(&self.song.piece_id, std::mem::take(&mut self.practice_pending), miniquad::date::now());
        self.library.save();
        self.settings.save();
        self.unsaved = false;
    }

    /// stop, and keep the score of a pass that got somewhere
    fn leave_piece(&mut self) {
        self.pause();
        if self.settings.practice_mode.scored() && self.practice.pass.judged() >= 8 {
            self.finish_attempt();
        }
        self.results = None;
        self.release_keys();
        self.lights.all_off();
        self.audio.set_hold_frame(u64::MAX);
        self.flush();
    }

    pub fn go_home(&mut self) {
        self.leave_piece();
        self.screen = Screen::Library;
    }

    pub fn quit(&mut self) {
        if self.screen == Screen::Player {
            self.leave_piece();
        }
        self.flush();
        self.shoot = None;
        self.bus.emit(&AppEvent::Shutdown);
        self.host.stop_all();
    }

    // ---- playback ----

    pub fn position(&self) -> f32 {
        self.audio.clock.seconds()
    }

    pub fn is_playing(&self) -> bool {
        self.audio.clock.is_playing()
    }

    /// Where the picture should be. The sound moves in steps the size of its
    /// buffer; the eye would see that as a stutter, so this glides between.
    pub fn glide(&mut self, dt: f32) -> f32 {
        let sounding = self.position();
        let drift = sounding - self.view;
        // while counting in, the keys that come first are lit: time to find them
        let still = !self.is_playing() || self.audio.clock.is_held() || self.audio.clock.lead_seconds() > 0.0;
        if still || drift.abs() > 0.08 {
            self.view = sounding;
        } else {
            self.view += dt * self.settings.tempo + drift * 0.1;
        }
        self.view
    }

    pub fn play(&mut self) {
        // at the very end, start again
        let end = self.song.score.duration - 0.5;
        if self.position() >= end {
            self.seek(self.loop_region().filter(|(_, to)| *to >= end).map_or(0.0, |(from, _)| from));
        }
        self.running = true;
        self.audio.play(self.lead(self.position()));
        self.bus.emit(&AppEvent::Play { at: self.position() });
    }

    pub fn pause(&mut self) {
        if self.running {
            self.running = false;
            self.audio.pause();
            self.bus.emit(&AppEvent::Pause { at: self.position() });
        }
    }

    pub fn toggle_play(&mut self) {
        if self.running {
            self.pause();
        } else {
            self.play();
        }
    }

    /// Jump. In a judged mode every jump starts a fresh scorecard from where
    /// you land, whichever control you used.
    pub fn seek(&mut self, to: f32) {
        let to = to.clamp(0.0, self.song.score.duration);
        self.audio.seek(to);
        self.view = to;
        if self.settings.practice_mode.scored() {
            self.practice.reset_pass();
            self.practice.mark_played_until(to);
        }
        if self.screen == Screen::Player {
            self.library.record_progress(&self.song.piece_id, to, self.sheet.eng.measure_at(to));
        }
        self.bus.emit(&AppEvent::Seek { to });
    }
}

fn describe_score(piece: &str, title: &str, score: &Score, eng: &Engraving) -> Value {
    json!({
        "event": "score",
        "piece": piece,
        "title": title,
        "key_signature": score.key_sig,
        "time_signature": [score.time_sig.0 as u32, 1u32 << score.time_sig.1.min(6)],
        "duration": score.duration,
        "bars": (0..eng.bars).map(|bar| eng.time_in_measure(bar, 0.0)).collect::<Vec<_>>(),
        "notes": score.notes.iter().map(|n| json!({ "at": n.t, "length": n.d, "pitch": n.p, "velocity": n.v, "hand": n.hand })).collect::<Vec<_>>(),
    })
}

/// The settings with some of them changed by name: `words` pairs what an
/// extension calls each one with its name here. Anything else is refused.
fn with_words(settings: &Settings, wants: Map<String, Value>, words: &[(&str, &str)]) -> Result<Settings, String> {
    let mut all = serde_json::to_value(settings).map_err(|e| e.to_string())?;
    // the number of the request travels with it
    for (key, value) in wants.into_iter().filter(|(key, _)| key != "id" && key != "do") {
        let Some((_, name)) = words.iter().find(|(word, _)| *word == key) else {
            let known: Vec<&str> = words.iter().map(|w| w.0).collect();
            return Err(format!("“{key}” can't be set here, only {}", known.join(", ")));
        };
        // the names of choices are written with a capital, but nobody has to know
        all[*name] = match value {
            Value::String(text) => {
                let mut letters = text.chars();
                json!(letters.next().map(|first| first.to_uppercase().chain(letters).collect::<String>()).unwrap_or_default())
            }
            other => other,
        };
        if let Err(why) = serde_json::from_value::<Settings>(all.clone()) {
            return Err(format!("{key}: {why}"));
        }
    }
    serde_json::from_value(all).map_err(|e| e.to_string())
}

/// a wallpaper entry for the picture you chose
fn your_picture(path: std::path::PathBuf) -> WallpaperDef {
    WallpaperDef::picture(YOUR_PICTURE.into(), "Your picture".into(), path, "user".into())
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// "fuer_elise.mid" becomes "Fuer Elise"
pub fn title_from_filename(path: &Path) -> String {
    let stem = path.file_stem().map(|s| s.to_string_lossy().replace(['_', '-'], " ")).unwrap_or_default();
    let words: Vec<String> = stem
        .split_whitespace()
        .map(|word| {
            let mut letters = word.chars();
            letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
        })
        .collect();
    if words.is_empty() { "Untitled".into() } else { words.join(" ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_change_by_name() {
        let words = [("mode", "practice_mode"), ("air_effect", "air_effect"), ("metronome", "metronome")];
        let wants = |text: &str| serde_json::from_str::<Map<String, Value>>(text).unwrap();
        let settings = with_words(&Settings::default(), wants(r#"{"id":3,"mode":"melody","air_effect":"Snow","metronome":true}"#), &words).unwrap();
        assert!(settings.practice_mode == PracticeMode::Melody && settings.air_effect == crate::settings::AirEffect::Snow && settings.metronome);
        let refused = |text: &str| with_words(&Settings::default(), wants(text), &words).err().unwrap();
        assert!(refused(r#"{"extensions_on":["x"]}"#).contains("can't be set here"));
        assert!(refused(r#"{"mode":"dance"}"#).contains("Rhythm"), "the answer says what there is");
        assert!(refused(r#"{"metronome":"yes"}"#).starts_with("metronome"));
    }

    #[test]
    fn file_names_become_titles() {
        assert_eq!(title_from_filename(Path::new("/music/fuer_elise.mid")), "Fuer Elise");
        assert_eq!(title_from_filename(Path::new("élégie-no-1.mid")), "Élégie No 1");
        assert_eq!(title_from_filename(Path::new("___.mid")), "Untitled");
    }
}
