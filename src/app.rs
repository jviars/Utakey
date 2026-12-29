//! The application state: song, playback, look, and how input moves it.

mod everything;
pub mod looks;
pub mod recording;
mod serving;
mod sounding;

use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::SystemTime;

use macroquad::prelude::*;
use rustysynth::SoundFont;

use crate::audio::{AudioEngine, Lead};
use crate::events::{AppEvent, EventBus};
use crate::cards::Card;
use crate::menu::{self, Menu};
use crate::portrait::{colours_of, Portrait, Portraits};
use crate::extension::{config_dir, load_extensions, Extension};
use crate::film::Shoot;
use crate::hand::Hand;
use crate::host::Host;
use crate::input::{Input, InputHub, MidiDeviceInfo};
use crate::library::{day_key, Attempt, Library, PieceEntry, Removed};
use crate::lights::KeyLights;
use crate::midi::{read_midi, MidiOptions, Score};
use crate::musicxml::{self, is_musicxml, read_musicxml};
use crate::panels::{Badges, Panels};
use crate::practice::{timing_window, HandChoice, PassScore, Practice, PracticeMode, StampedNote};
use crate::progress::{bars_in_words, Bars, Trainer};
use crate::registry::{PieceOffer, Registry, WallpaperDef, MATCH_WALLPAPER, OWN_SOUND, PAPER, YOUR_PICTURE};
use crate::render::sheet::SheetRenderer;
use crate::render::sheet_model::engrave;
use crate::render::wallpaper::{open_picture, Paper, Wallpapers};
use crate::settings::Settings;
pub use sounding::piano_of;
use sounding::Sounds;

pub const CANON: &[u8] = include_bytes!("../assets/canon-mids/canon_per_3_violini_e_basso.mid");

/// Melody practice can wait forever; the practice clock gives up on you after
/// this many seconds without a note.
const PATIENCE: f32 = 60.0;
/// how long you have to take back that a piece was removed, in seconds
const SECOND_THOUGHTS: f32 = 9.0;

pub struct Song {
    pub title: String,
    pub subtitle: String,
    pub score: Score,
    /// which library entry this song is — progress records against it
    pub piece_id: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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

/// something the player should know
struct Notice {
    text: String,
    at: f64,
    reply: Reply,
}

/// the button beside a message
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reply {
    None,
    /// have back what was just removed
    Undo,
    /// play what was just recorded
    Listen,
}

impl Reply {
    pub fn name(self) -> &'static str {
        match self {
            Reply::None => "",
            Reply::Undo => "Undo",
            Reply::Listen => "Listen",
        }
    }
}

/// a notice as it shows right now
pub struct Telling<'a> {
    pub text: &'a str,
    /// how long it has been there, and how much longer it stays
    pub when: (f32, f32),
    pub reply: Reply,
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
    /// what they put in the window
    pub panels: Panels,
    /// the small pictures they are known by
    pub badges: Badges,
    /// how the folders somebody is writing extensions in last looked
    watched: HashMap<String, Option<SystemTime>>,
    watched_at: f64,
    /// uses the window for an extension that may do so
    pub hand: Hand,
    /// keys an extension holds down as if you did, and until when
    pressed_for_you: Vec<(u8, f64)>,
    photos: Vec<everything::Photo>,
    wardrobe: looks::Wardrobe,
    /// the page of an extension that is open on Home in place of the pieces:
    /// whose, and which
    pub page: Option<(String, String)>,
    /// when an extension last changed something
    stirred: f64,
    /// what is being asked or shown on top of everything else
    pub card: Option<Card>,
    /// the small menu that is open
    pub menu: Option<Menu>,
    /// what you play is being written down
    recorder: Option<recording::Recorder>,
    /// a recording that lies over the piece
    pub comparing: Option<recording::Comparing>,
    /// the window fills the screen
    pub full_screen: bool,
    /// the order pieces are listed in on Home
    pub order: menu::Order,
    pub portraits: Portraits,
    /// the film being made
    pub shoot: Option<Shoot>,
    pub audio: AudioEngine,
    sounds: Sounds,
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
    /// how the bars you are playing are going
    bars: Bars,
    /// makes the loop faster as it goes well, while there is one
    pub trainer: Option<Trainer>,
    /// lighted-keyboard output
    pub lights: KeyLights,
    pub devices: Devices,
    /// which octave the typing rows start in
    pub base_octave: i32,
    /// the key the mouse is holding on the on-screen piano, if any
    pub mouse_key: Option<u8>,
    /// the attempt currently on the results card, if one is showing
    pub results: Option<(PassScore, String)>,
    notice: Option<Notice>,
    /// the piece that was removed last, and when, while you can still have it back
    removed: Option<(Removed, f64)>,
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
    if registry.sound(&settings.sound_id).is_none() {
        settings.sound_id = OWN_SOUND.into();
    }
}

fn read_score(data: &[u8], settings: &Settings) -> Result<Score, String> {
    let score = if is_musicxml(data) { read_musicxml(data)? } else { read_midi(data, &MidiOptions { split: settings.split })? };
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
        sounding::find_yours(&mut registry);
        let extensions = load_extensions(&mut registry, &settings.extension_folders);

        fall_back(&registry, &mut settings);

        let mut library = Library::load();
        let by = library.piece("bundled.canon").map_or(0, |p| p.transpose);
        let score = read_score(CANON, &settings).and_then(|score| score.transposed(by)).expect("bundled canon must parse");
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
            panels: Panels::default(),
            badges: Badges::default(),
            watched: HashMap::new(),
            watched_at: 0.0,
            hand: Hand::default(),
            pressed_for_you: Vec::new(),
            photos: Vec::new(),
            stirred: 0.0,
            wardrobe: Default::default(),
            page: None,
            card: None,
            menu: None,
            recorder: None,
            comparing: None,
            full_screen: false,
            order: menu::Order::default(),
            portraits: Portraits::default(),
            shoot: None,
            sounds: Sounds::new(sound_font),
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
            bars: Bars::default(),
            trainer: None,
            lights: KeyLights::new(),
            devices: Devices::default(),
            base_octave: 4,
            mouse_key: None,
            results: None,
            notice: None,
            removed: None,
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

    /// do something, and tell you if it didn't work
    pub fn or_say(&mut self, what: impl FnOnce(&mut App) -> Result<(), String>) {
        if let Err(why) = what(self) {
            self.say(why);
        }
    }

    pub fn say(&mut self, what: impl Into<String>) {
        self.tell(what, Reply::None);
    }

    fn tell(&mut self, what: impl Into<String>, reply: Reply) {
        self.notice = Some(Notice { text: what.into(), at: miniquad::date::now(), reply });
    }

    /// the button beside the message was pressed
    pub fn answer_notice(&mut self) {
        match self.notice.take().map(|n| n.reply) {
            Some(Reply::Undo) => self.undo_remove(),
            Some(Reply::Listen) if self.screen == Screen::Player => self.listen_to_last(),
            _ => {}
        }
    }

    /// the message to show, if there is one
    pub fn notice(&self) -> Option<Telling<'_>> {
        let Notice { text, at, reply } = self.notice.as_ref()?;
        let age = (miniquad::date::now() - at) as f32;
        let stays = if *reply == Reply::None { 5.5 } else { SECOND_THOUGHTS };
        let reply = match reply {
            Reply::Undo if self.removed.is_none() => Reply::None,
            Reply::Listen if self.screen != Screen::Player => Reply::None,
            reply => *reply,
        };
        (age < stays).then_some(Telling { text, when: (age, stays - age), reply })
    }

    // ---- the window ----

    pub fn toggle_full_screen(&mut self) {
        self.full_screen ^= true;
        // a picture is taken in a window of a certain size
        if !crate::harness::is_running() {
            miniquad::window::set_fullscreen(self.full_screen);
        }
    }

    /// Once a frame: on a Mac there are other ways in and out of full screen.
    pub fn follow_window(&mut self) {
        if let Some(fills) = crate::window::fills_screen() {
            self.full_screen = fills;
        }
    }

    // ---- the look ----

    pub fn wallpaper(&self) -> &WallpaperDef {
        self.registry.wallpaper(&self.settings.wallpaper_id).unwrap_or(&self.registry.wallpapers[0])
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
    pub fn choose_picture(&mut self, from: &Path) -> Result<(), String> {
        let kept = config_dir().join("picture.jpg");
        let made = open_picture(from).and_then(|picture| {
            let mut jpeg = Vec::new();
            ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 92).encode_image(&picture).map_err(|e| e.to_string())?;
            std::fs::write(&kept, jpeg).map_err(|e| e.to_string())
        });
        if made.is_err() {
            return Err(format!("“{}” couldn't be used as a wallpaper. PNG and JPEG pictures work", file_name(from)));
        }
        self.registry.add_wallpaper(your_picture(kept.clone()));
        self.wallpapers.forget(YOUR_PICTURE);
        self.settings.picture = Some(kept);
        self.choose_wallpaper(YOUR_PICTURE);
        Ok(())
    }

    pub fn look_changed(&mut self) {
        self.unsaved = true;
        self.bus.emit(&AppEvent::ThemeChanged);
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
        // to choose how to practise is to be done with listening
        if self.comparing.as_ref().is_some_and(|c| c.mode != self.settings.practice_mode) {
            self.comparing = None;
        }
        self.practice.mode = self.mode();
        self.practice.hands = self.settings.hand_choice;
        self.practice.max_loop_errors = self.settings.max_loop_errors;
        self.practice.assign(&self.song.score);
        self.sound_out();
        self.audio.set_metronome(self.settings.metronome);
        self.audio.set_hold_frame(u64::MAX);
        self.apply_loop();
        self.practice.mark_played_until(self.position());
    }

    /// how fast the music goes right now: as fast as you chose, or as fast as
    /// the trainer lets it
    pub fn speed(&self) -> f32 {
        self.trainer.map_or(self.settings.tempo, |trainer| trainer.speed)
    }

    /// you chose another speed
    pub fn speed_changed(&mut self) {
        self.set_up_trainer(false);
    }

    /// The trainer is there while a loop is. A new one begins slowly; `afresh`
    /// is false when it is the same loop as before, which goes on as fast as
    /// it was.
    pub fn set_up_trainer(&mut self, afresh: bool) {
        let goal = self.settings.tempo;
        self.trainer = match self.trainer {
            _ if !self.settings.trainer || self.loop_region().is_none() => None,
            Some(old) if !afresh => Some(Trainer { speed: old.speed.min(goal), goal }),
            _ => Some(Trainer::new(self.settings.trainer_from, goal)),
        };
        self.audio.set_tempo(self.speed());
    }

    /// the clicks before the music starts from `t`, if you want them. Melody
    /// practice waits for you anyway
    fn lead(&self, t: f32) -> Option<Lead> {
        if !self.settings.count_in || self.mode() == PracticeMode::Melody {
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
        // a recording is played from end to end
        let region = self.loop_region().filter(|_| self.comparing.is_none());
        self.audio.set_loop(region, region.and_then(|(from, _)| self.loop_lead(from)));
        self.set_up_trainer(false);
    }

    fn loop_lead(&self, from: f32) -> Option<Lead> {
        self.lead(from).filter(|_| self.mode() == PracticeMode::Rhythm)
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
            self.sound_and_tell(event);
            // what is played while a bar is counted isn't part of it yet
            let early = lead > timing_window(self.mode());
            if let Some(recorder) = self.recorder.as_mut().filter(|_| !early || !matches!(event, Input::Key(note) if note.on)) {
                recorder.hear(event, at.max(0.0));
            }
            match event {
                Input::Pedal(_) => {}
                Input::Key(note) => {
                    // what you play during the count is only heard, up to
                    // where it could be meant for the first beat
                    if note.on && early {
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

    /// what you play is heard at once, and followed by whoever asked to
    fn sound_and_tell(&mut self, event: Input) {
        match event {
            Input::Pedal(down) => self.audio.pedal(down),
            Input::Key(note) => self.audio.live_note(note.on, note.pitch, note.vel),
        }
        if self.host.follows_keys() {
            self.bus.emit(&match event {
                Input::Pedal(down) => AppEvent::Pedal { down: down >= 64 },
                Input::Key(note) if note.on => AppEvent::KeyDown { pitch: note.pitch, velocity: note.vel as f32 / 127.0 },
                Input::Key(note) => AppEvent::KeyUp { pitch: note.pitch },
            });
        }
    }

    /// On Home there is no music to play along with. The piano is only heard
    /// while an extension shows something there to play with.
    pub fn listen_at_home(&mut self) {
        let events = self.input.drain();
        if self.panels.any(Screen::Library) {
            events.into_iter().for_each(|event| self.sound_and_tell(event));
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
        let mode = self.mode();

        // melody practice decides how far the music may flow; the other modes
        // answer `None`
        let hold = self.practice.melody_hold_seconds(position, self.is_playing());
        self.audio.set_hold_frame(hold.map_or(u64::MAX, |t| self.audio.frame_of(t)));
        self.practice.expire_passed(position);
        if mode.scored() {
            self.settle_bars(position, false);
        }

        // a recording is over before the piece is
        if self.running && self.comparing.as_ref().is_some_and(|c| position >= c.take.to) {
            self.pause();
        }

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
        let mut lit = match mode {
            PracticeMode::Melody => self.practice.expected_pitches(self.position()),
            _ => self.practice.upcoming_pitches(self.position(), 1.4),
        };
        lit.extend(self.panels.lit(miniquad::date::now()));
        self.lights.set_desired(&lit);
    }

    /// Put what was judged with the bars it belongs to. Those the music has
    /// left behind are over, or `all` of them when it is about to jump: then
    /// how they went is kept with the piece.
    fn settle_bars(&mut self, now: f32, all: bool) {
        let eng = &self.sheet.eng;
        for (t, verdict) in self.practice.take_judged() {
            self.bars.note(eng.measure_at(t + 0.01), verdict);
        }
        let over = if all { usize::MAX } else { eng.measure_at((now - 0.25).max(0.0)) };
        for (bar, tally) in self.bars.done_before(over) {
            let wanted = self.practice.wanted_between(eng.time_in_measure(bar, 0.0), eng.time_in_measure(bar, 1.0));
            // one you only came into halfway proves nothing by being right
            let whole = (tally.hits + tally.misses) as usize >= wanted;
            if tally.trouble() || whole {
                self.library.record_bar(&self.song.piece_id, bar, tally.misses + tally.extras);
            }
            if whole {
                self.bus.emit(&AppEvent::BarPlayed { bar: bar + 1, hits: tally.hits, misses: tally.misses, extras: tally.extras });
            }
        }
    }

    /// loop the bars that went wrong, of one passage
    pub fn work_on(&mut self, from: usize, to: usize) {
        self.loop_bars(Some((from, to)));
        self.say(format!("Going over {}", bars_in_words(from, to)));
    }

    /// Has the loop gone round? To be asked before the position is read: see
    /// `Clock::laps`.
    fn notice_lap(&mut self) {
        let laps = self.audio.clock.laps();
        if std::mem::replace(&mut self.laps, laps) == laps {
            return;
        }
        let Some((from, to)) = self.loop_region() else { return };
        self.finish_recording_at(to);
        self.view = self.position();
        // how it went has to be asked before the next lap begins
        let lap = self.practice.end_lap(to);
        self.settle_bars(to, true);
        let clean = lap.as_ref().map(PassScore::clean);
        self.bus.emit(&AppEvent::Lap { from, to, accuracy: lap.map(|l| l.accuracy()), clean, speed: self.speed() * 100.0 });
        if self.trainer.as_mut().is_some_and(|trainer| trainer.lap(clean)) {
            self.audio.set_tempo(self.speed());
            if self.trainer.is_some_and(|trainer| trainer.there()) {
                self.say("The loop is up to speed");
            }
        }
        self.practice.go_round(from);
        self.bus.emit(&AppEvent::Seek { to: from });
    }

    /// bank the pass in progress, write it to the piece's history, and
    /// put the results card up
    fn finish_attempt(&mut self) {
        self.settle_bars(self.position(), true);
        self.practice.finish_pass();
        let Some(pass) = self.practice.finished.take().filter(|pass| pass.judged() > 0) else { return };
        let mode = self.mode();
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
            speed: self.speed() * 100.0,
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
        self.set_up_trainer(true);
        self.bus.emit(&AppEvent::LoopChanged { from: region.map(|r| r.0), to: region.map(|r| r.1) });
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
        if self.is_recording() {
            return "Recording".into();
        }
        if self.comparing.is_some() {
            return "Listening to your recording".into();
        }
        let s = &self.settings;
        let hands = match (s.practice_mode, s.hand_choice, s.left_hand, s.right_hand) {
            (PracticeMode::Watch, _, true, false) => "left hand",
            (PracticeMode::Watch, _, false, true) => "right hand",
            (PracticeMode::Watch, ..) | (_, HandChoice::Both, ..) => "both hands",
            (_, HandChoice::Left, ..) => "left hand",
            (_, HandChoice::Right, ..) => "right hand",
        };
        let mut words = if s.practice_mode == PracticeMode::Watch { hands.to_string() } else { format!("{}, {hands}", s.practice_mode.name()) };
        if self.speed() != 1.0 {
            words += &format!(", {:.0}% speed", self.speed() * 100.0);
        } else if s.practice_mode == PracticeMode::Watch {
            words += ", full speed";
        }
        words[..1].make_ascii_uppercase();
        words
    }

    /// does the music just play, all of it, as fast as it was written?
    pub fn plays_plainly(&self) -> bool {
        let s = &self.settings;
        !self.is_recording() && self.comparing.is_none() && s.practice_mode == PracticeMode::Watch && self.speed() == 1.0 && s.left_hand && s.right_hand
    }

    // ---- the library ----

    fn read_piece(&self, id: &str) -> Result<(PieceEntry, Score), String> {
        let entry = self.library.piece(id).cloned().ok_or("That piece isn't in the library")?;
        let score = match &entry.path {
            None => read_score(CANON, &self.settings),
            Some(path) => std::fs::read(path).map_err(|_| "is missing its file. Add it again to repair it".into()).and_then(|data| read_score(&data, &self.settings)),
        }
        .map_err(|why| format!("“{}” {why}", entry.title))?;
        let score = score.transposed(entry.transpose)?;
        Ok((entry, score))
    }

    /// how many half steps higher than written the open piece is played
    pub fn transposed(&self) -> i8 {
        self.library.piece(&self.song.piece_id).map_or(0, |p| p.transpose)
    }

    /// Play a piece this many half steps higher than it was written, from now
    /// on. The picture, the sound, the sheet music and what practice wants from
    /// you all follow.
    pub fn transpose(&mut self, piece: &str, by: i8) -> Result<(), String> {
        let before = self.library.piece(piece).ok_or("That piece isn't in the library")?.transpose;
        if before == by {
            return Ok(());
        }
        self.finish_recording();
        let set = |app: &mut App, by| app.library.piece_mut(piece).into_iter().for_each(|p| p.transpose = by);
        set(self, by);
        let read = self.read_piece(piece);
        if read.is_err() {
            set(self, before);
        }
        let (entry, score) = read?;
        self.library.save();
        self.portraits.forget(piece);
        if self.song.piece_id == piece {
            let (at, running) = (self.position(), std::mem::take(&mut self.running));
            self.release_keys();
            self.hold(entry, score);
            self.seek(at);
            if running {
                self.running = true;
                self.audio.play(None);
            }
            self.bus.emit(&AppEvent::Transposed { piece: piece.into(), by });
        }
        Ok(())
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
        self.panels.forget_music();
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
        self.bars.clear();
        self.trainer = None;
        self.recorder = None;
        self.comparing = None;
        self.audio.set_song(&self.song.score);
        self.apply_practice_setup();
        self.practice.take_judged();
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
    /// copy of the file. For a little while it can be had back
    pub fn remove_piece(&mut self, id: &str) {
        self.forget_removed();
        match self.library.take_out(id) {
            Ok(removed) => {
                let title = removed.entry.title.clone();
                let now = miniquad::date::now();
                self.removed = Some((removed, now));
                self.library.save();
                self.portraits.forget(id);
                // the player always holds some piece, and this one is gone
                if self.song.piece_id == id {
                    if let Ok((entry, score)) = self.read_piece(&self.library.current_id.clone()) {
                        self.hold(entry, score);
                    }
                }
                self.tell(format!("“{title}” is removed"), Reply::Undo);
            }
            Err(why) => self.say(why),
        }
    }

    /// the piece that was just removed is back, as if nothing had happened
    pub fn undo_remove(&mut self) {
        let Some((removed, _)) = self.removed.take() else { return };
        let title = removed.entry.title.clone();
        self.library.put_back(removed);
        self.library.save();
        self.say(format!("“{title}” is back"));
    }

    /// nobody wanted it back: its file can go
    fn forget_removed(&mut self) {
        if let Some((removed, _)) = self.removed.take() {
            self.library.delete_file(&removed.entry);
            if self.library.piece(&removed.entry.id).is_none() {
                recording::forget(&removed.entry.id);
            }
        }
    }

    /// pieces that come with the app or an extension and aren't yours yet
    pub fn offers(&self) -> impl Iterator<Item = &PieceOffer> {
        self.registry.pieces.iter().filter(|offer| self.library.piece(&offer.id).is_none())
    }

    pub fn add_offer(&mut self, offer: &PieceOffer) {
        let added = offer.read().and_then(|data| self.import_bytes(&data, &offer.title, offer.title.clone()));
        match added {
            Ok(id) => {
                self.library.rename(&id, None, Some(&offer.composer));
                self.library.save();
                self.say(format!("“{}” is in your library", offer.title));
            }
            Err(why) => self.say(why),
        }
    }

    /// add a file of music to the library; returns its id there, or why not
    pub fn import_music(&mut self, path: &Path) -> Result<String, String> {
        let name = file_name(path);
        let data = std::fs::read(path).map_err(|_| format!("“{name}” couldn't be read"))?;
        let count = self.library.pieces.len();
        let id = self.import_bytes(&data, &name, title_from_filename(path))?;
        // notation says what it is and who wrote it, which beats its file name.
        // A piece that was here before keeps the names you gave it
        if self.library.pieces.len() > count && is_musicxml(&data) {
            let names = musicxml::names(&data);
            self.library.rename(&id, names.title.as_deref(), names.composer.as_deref());
            self.library.save();
        }
        Ok(id)
    }

    fn import_bytes(&mut self, data: &[u8], name: &str, title: String) -> Result<String, String> {
        let score = read_score(data, &self.settings).map_err(|why| {
            // what the reader found wrong is of no use to a pianist
            if ["has ", "is "].iter().any(|start| why.starts_with(start)) { format!("“{name}” {why}") } else { format!("“{name}” isn't music this app can read") }
        })?;
        let bars = engrave(&score).bars;
        let id = self
            .library
            .add_file(data, title, score.duration, bars, miniquad::date::now())
            .map_err(|why| format!("“{name}” {why}"))?;
        self.library.save();
        // its file may have been missing until now
        self.portraits.forget(&id);
        Ok(id)
    }

    /// add a file and start playing it, for when a piece is already open
    pub fn import_and_open(&mut self, path: &Path) {
        match self.import_music(path) {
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
            self.bank_practice();
            self.last_practice_flush = now;
            self.library.save();
        }
    }

    fn bank_practice(&mut self) {
        let (seconds, now) = (std::mem::take(&mut self.practice_pending), miniquad::date::now());
        if seconds > 0.0 {
            self.library.record_practice(&self.song.piece_id, seconds, now);
            self.bus.emit(&AppEvent::Practised { seconds, today: self.library.today(now), day: day_key(now) });
        }
    }

    /// once a frame, whatever shows: what only time can settle
    pub fn tidy_up(&mut self) {
        if self.removed.as_ref().is_some_and(|(_, at)| miniquad::date::now() - at > SECOND_THOUGHTS as f64) {
            self.forget_removed();
        }
        self.follow_sound();
    }

    /// everything pending, written out — on the way home, and on the way out
    pub fn flush(&mut self) {
        self.bank_practice();
        self.library.save();
        self.settings.save();
        self.unsaved = false;
    }

    /// stop, and keep the score of a pass that got somewhere
    fn leave_piece(&mut self) {
        self.stop_comparing();
        self.pause();
        if self.mode().scored() && self.practice.pass.judged() >= 8 {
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
        self.panels.forget_music();
        self.screen = Screen::Library;
        self.bus.emit(&AppEvent::WentHome);
    }

    pub fn quit(&mut self) {
        if self.screen == Screen::Player {
            self.leave_piece();
        }
        self.flush();
        self.forget_removed();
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
            self.view += dt * self.speed() + drift * 0.1;
        }
        self.view
    }

    pub fn play(&mut self) {
        // a recording starts again where it began
        if let Some(from) = self.comparing.as_ref().filter(|c| self.position() >= c.take.to - 0.05).map(|c| c.take.from) {
            self.seek(from);
        }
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
            self.finish_recording();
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
        self.finish_recording();
        if self.mode().scored() {
            self.settle_bars(self.position(), true);
        }
        self.audio.seek(to);
        self.view = to;
        if self.mode().scored() {
            self.practice.reset_pass();
            self.practice.mark_played_until(to);
        }
        if self.screen == Screen::Player {
            self.library.record_progress(&self.song.piece_id, to, self.sheet.eng.measure_at(to));
        }
        self.bus.emit(&AppEvent::Seek { to });
    }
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
    fn file_names_become_titles() {
        assert_eq!(title_from_filename(Path::new("/music/fuer_elise.mid")), "Fuer Elise");
        assert_eq!(title_from_filename(Path::new("élégie-no-1.mid")), "Élégie No 1");
        assert_eq!(title_from_filename(Path::new("___.mid")), "Untitled");
    }
}
