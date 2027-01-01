//! Extensions, from the app's side: turning them on, doing what they ask,
//! telling them how things stand, and keeping what they keep.

use std::path::{Path, PathBuf};

use macroquad::miniquad;
use serde_json::{json, Map, Value};

use super::incoming::is_music;
use super::recording::takes_of;
use super::{in_a_row, App, Screen};
use crate::cards::{Card, Wish};
use crate::events::AppEvent;
use crate::extension::{self, kept_as, load_extensions, Action, Capability, Extension, Source};
use crate::film::{Film, Order, Progress, Shoot, Subject};
use crate::fingering::suggest;
use crate::host::{Ask, FilmRequest, Request, Topic, MOST_NOTES};
use crate::midi::Score;
use crate::pane::Pane;
use crate::render::sheet_model::{engrave, Engraving};
use crate::render::words::Fonts;
use crate::render::theme::theme;
use crate::settings::{Quality, Settings};
use crate::ui::Ui;

impl App {
    // ---- extensions ----

    pub(super) fn start_extensions(&mut self) {
        for extension in self.extensions.clone() {
            if extension.program.is_none() || !self.settings.extensions_on.contains(&extension.id) {
                continue;
            }
            if self.wants_more(&extension) {
                // an update brought more than you agreed to: it waits for you
                self.settings.extensions_on.retain(|on| *on != extension.id);
                self.settings.agreed.entry(extension.id.clone()).or_default();
                self.unsaved = true;
                self.card = Some(Card::Allow { extension, then: None });
            } else {
                self.start_extension(&extension);
            }
        }
    }

    /// does it want to do more than what you agreed to when you turned it on?
    pub fn wants_more(&self, extension: &Extension) -> bool {
        extension.program.as_ref().is_some_and(|p| p.wants_more(self.settings.agreed.get(&extension.id)))
    }

    fn start_extension(&mut self, extension: &Extension) {
        self.look_at_folder(extension);
        match self.host.start(extension, extension.set_to(&self.settings.picked)) {
            Ok(()) => self.host.tell(&extension.id, self.describe(Topic::State)),
            Err(why) => {
                self.host.complain(&extension.id, why.clone());
                self.say(crate::say!("{extension}: {why}", extension = extension.name, why = why));
            }
        }
    }

    /// you said yes to an integration
    pub fn allow_extension(&mut self, extension: &Extension) {
        self.settings.extensions_on.retain(|on| *on != extension.id);
        self.settings.extensions_on.push(extension.id.clone());
        let wants = extension.program.iter().flat_map(|p| p.wants()).collect();
        self.settings.agreed.insert(extension.id.clone(), wants);
        self.settings.save();
        self.start_extension(extension);
    }

    /// Press the button of an action. What there is to choose comes on a card
    /// first, and before that the question whether it may run at all.
    pub fn act(&mut self, extension: &Extension, action: &Action, piece: &str) {
        self.wish(extension, Wish { action: action.clone(), piece: piece.to_string(), files: Vec::new() });
    }

    pub fn wish(&mut self, extension: &Extension, wish: Wish) {
        if !self.host.is_running(&extension.id) {
            self.card = Some(Card::Allow { extension: extension.clone(), then: Some(wish) });
            return;
        }
        let action = &wish.action;
        let chosen: Vec<Value> = action.choices.iter().map(|c| c.value(self.settings.picked.get(&kept_as(&extension.id, &action.id, &c.id)))).collect();
        let waits_for_files = !action.takes.is_empty() && wish.files.is_empty();
        if action.choices.is_empty() && action.hint.is_empty() && !waits_for_files {
            self.perform(extension, &wish, &chosen);
        } else {
            self.card = Some(Card::Act { extension: extension.clone(), wish, chosen });
        }
    }

    /// Who takes a file the player itself has no use for? One that is running
    /// goes before one that you would have to turn on.
    pub fn taker(&self, file: &Path) -> Option<(Extension, Action)> {
        if is_music(file) || file.extension()?.eq_ignore_ascii_case("utaext") {
            return None;
        }
        let find = |e: &Extension| e.actions.iter().find(|a| a.takes(file)).map(|a| (e.clone(), a.clone()));
        let able = || self.extensions.iter().filter(|e| e.program.is_some());
        able().filter(|e| self.host.is_running(&e.id)).find_map(find).or_else(|| able().find_map(find))
    }

    /// a file for an extension: onto its card, which may be there already
    pub fn hand_over(&mut self, extension: &Extension, action: &Action, file: PathBuf) {
        match &mut self.card {
            Some(Card::Act { extension: there, wish, .. } | Card::Allow { extension: there, then: Some(wish) }) if there.id == extension.id && wish.action.id == action.id => {
                if !wish.files.contains(&file) {
                    wish.files.push(file);
                }
            }
            _ => self.wish(extension, Wish { action: action.clone(), piece: String::new(), files: vec![file] }),
        }
    }

    /// what else than its own files becomes music here, by how it ends
    pub fn turned_into_music(&self) -> Vec<String> {
        let brings_pieces = |e: &&Extension| e.program.as_ref().is_some_and(|p| p.capabilities.contains(&Capability::AddPieces));
        let mut ends: Vec<String> = Vec::new();
        for end in self.extensions.iter().filter(brings_pieces).flat_map(|e| &e.actions).flat_map(|a| &a.takes) {
            if !ends.contains(end) {
                ends.push(end.clone());
            }
        }
        ends
    }

    /// "MIDI or MusicXML", and the best known of what an extension takes
    pub fn kinds_of_music(&self) -> String {
        let more = self.turned_into_music().first().map(|end| end.to_uppercase());
        in_a_row(&["MIDI".to_string(), "MusicXML".to_string()].into_iter().chain(more).collect::<Vec<_>>())
    }

    /// the actions of running extensions that have a button in the player
    pub fn in_the_bar(&self) -> Vec<(Extension, Action)> {
        const MOST: usize = 5;
        let running = self.extensions.iter().filter(|e| self.host.is_running(&e.id));
        running.flat_map(|e| e.actions.iter().filter(|a| a.bar).map(|a| (e.clone(), a.clone()))).take(MOST).collect()
    }

    /// tell an integration to go ahead
    pub fn perform(&mut self, extension: &Extension, wish: &Wish, chosen: &[Value]) {
        let action = &wish.action;
        let mut choices = Map::new();
        for (choice, value) in action.choices.iter().zip(chosen) {
            choices.insert(choice.id.clone(), value.clone());
            self.settings.picked.insert(kept_as(&extension.id, &action.id, &choice.id), value.clone());
        }
        self.unsaved = true;
        let mut event = json!({ "event": "action", "action": action.id, "choices": choices });
        if !action.takes.is_empty() {
            event["files"] = json!(wish.files);
        }
        if let Some(entry) = self.library.piece(&wish.piece).filter(|_| action.is_for_a_piece()) {
            event["piece"] = json!(entry.id);
            event["title"] = json!(entry.title);
            event["composer"] = json!(entry.subtitle);
            event["loop"] = json!(entry.loop_region);
        }
        self.host.tell(&extension.id, event);
    }

    /// the letter of an action was pressed, together with Command and Shift
    pub fn shortcut(&mut self, letter: char) {
        let fits = |a: &&Action| a.shortcut() == Some(letter) && (!a.is_for_the_player() || self.screen == Screen::Player);
        let found = self.extensions.iter().find_map(|e| e.actions.iter().find(fits).map(|a| (e.clone(), a.clone())));
        if let Some((extension, action)) = found {
            // with a piece it is the one you are in
            let piece = if self.screen == Screen::Player { self.song.piece_id.clone() } else { self.library.current_id.clone() };
            self.act(&extension, &action, &piece);
        }
    }

    /// take an extension away, with everything it brought. A folder somebody is
    /// writing it in is only forgotten
    pub fn remove_extension(&mut self, extension: &Extension) {
        self.turn_off_extension(&extension.id);
        match extension.source {
            Source::Folder => self.settings.extension_folders.retain(|f| *f != extension.folder),
            _ => {
                if let Err(why) = extension::remove(extension) {
                    return self.say(why);
                }
            }
        }
        let own = format!("{}/", extension.id);
        self.settings.picked.retain(|key, _| !key.starts_with(&own));
        self.settings.agreed.remove(&extension.id);
        self.reload_extensions(&extension.id);
        self.settings.save();
        self.say(crate::say!("{extension} is removed", extension = extension.name));
    }

    /// read what they bring and what is wrong with them again
    fn reread_extensions(&mut self) {
        self.registry.only_ours();
        self.extensions = load_extensions(&mut self.registry, &self.settings.extension_folders);
        super::fall_back(&self.registry, &mut self.settings);
        self.look_changed();
    }

    /// read them all again after one of them changed or went
    fn reload_extensions(&mut self, changed: &str) {
        // pictures may have changed under the same name
        let theirs: Vec<String> = self.registry.wallpapers.iter().filter(|w| w.origin == changed).map(|w| w.id.clone()).collect();
        theirs.iter().for_each(|w| self.wallpapers.forget(w));
        self.badges.forget(changed);
        self.reread_extensions();
    }

    /// the interface's own words in what they brought follow the language at once
    pub fn language_changed(&mut self) {
        crate::i18n::apply(self.settings.language);
        self.reread_extensions();
    }

    pub fn turn_off_extension(&mut self, id: &str) {
        self.host.stop(id);
        self.panels.forget(id);
        self.audio.extra_off();
        self.settings.extensions_on.retain(|on| on != id);
        self.settings.save();
    }

    /// change one of an extension's own settings
    pub fn set_up_extension(&mut self, extension: &Extension, field: &str, value: Value) {
        self.settings.picked.insert(kept_as(&extension.id, "", field), value);
        self.unsaved = true;
        let settings = extension.set_to(&self.settings.picked);
        self.host.tell(&extension.id, json!({ "event": "settings_changed", "settings": settings }));
    }

    // ---- writing one ----

    /// Use the extension in this folder where it is, and start it afresh
    /// whenever something in there changes.
    pub fn use_folder(&mut self, folder: &Path) {
        let id = match extension::id_in(folder) {
            Ok(id) => id,
            Err(why) => return self.say(why),
        };
        self.turn_off_extension(&id);
        self.settings.extension_folders.retain(|f| f != folder);
        self.settings.extension_folders.insert(0, folder.to_path_buf());
        self.settings.save();
        self.reload_extensions(&id);
        self.introduce(&id);
    }

    /// write the beginnings of an extension into a new folder, and use it
    pub fn make_extension(&mut self, folder: &Path) {
        match extension::make(folder) {
            Ok(()) => self.use_folder(folder),
            Err(why) => self.say(why),
        }
    }

    /// remember how its folder looks now, if somebody is working in it
    fn look_at_folder(&mut self, extension: &Extension) {
        if extension.source == Source::Folder {
            self.watched.insert(extension.id.clone(), extension.changed());
        }
    }

    /// Once a second: has somebody saved something in a folder they are
    /// writing an extension in?
    fn watch_folders(&mut self) {
        let now = miniquad::date::now();
        if self.settings.extension_folders.is_empty() || now - self.watched_at < 1.0 {
            return;
        }
        self.watched_at = now;
        for old in self.extensions.clone().iter().filter(|e| e.source == Source::Folder) {
            let changed = old.changed();
            // seen for the first time, or just as it was
            if self.watched.insert(old.id.clone(), changed).is_none_or(|before| before == changed) {
                continue;
            }
            let was_on = self.settings.extensions_on.contains(&old.id);
            self.host.stop(&old.id);
            self.panels.forget(&old.id);
            self.reload_extensions(&old.id);
            let Some(new) = self.extensions.iter().find(|e| e.folder == old.folder).cloned() else { continue };
            let may = |e: &Extension| e.program.as_ref().map(|p| p.capabilities.clone()).unwrap_or_default();
            if let Some(why) = new.problems.first() {
                self.say(crate::say!("{extension}: {why}", extension = new.name, why = why));
            } else if was_on && may(old) == may(&new) && old.id == new.id {
                self.start_extension(&new);
                self.say(crate::say!("{extension} is up to date", extension = new.name));
            } else if was_on {
                // it wants to do something else than what you agreed to
                self.settings.extensions_on.retain(|on| *on != old.id);
                self.card = Some(Card::Allow { extension: new, then: None });
            }
        }
    }

    /// copy an extension in and start using it at once
    pub fn add_extension(&mut self, from: &Path) -> Result<String, String> {
        let id = extension::install(from)?;
        // what you agreed to was the program it had before
        self.turn_off_extension(&id);
        self.reload_extensions(&id);
        self.introduce(&id);
        Ok(id)
    }

    /// a new one is there: say what is wrong with it, what it brought, or ask
    /// whether it may run
    fn introduce(&mut self, id: &str) {
        let Some(new) = self.extensions.iter().find(|e| e.id == id).cloned() else { return };
        match new.problems.first() {
            Some(why) => self.say(crate::say!("{extension}: {why}", extension = new.name, why = why)),
            None if new.program.is_some() => self.card = Some(Card::Allow { extension: new, then: None }),
            None => self.say(crate::say!("{extension} is ready: {brings}", extension = new.name, brings = new.brings)),
        }
    }

    /// do what the running extensions ask
    pub fn serve_extensions(&mut self, pane: &mut Pane, ui: &mut Ui) {
        self.finish_up();
        self.watch_folders();
        self.tell_of_song();
        let (requests, news) = self.host.listen();
        if !news.is_empty() {
            // one that stopped by itself stays off until you turn it on again
            let host = &self.host;
            let (on, stopped): (Vec<String>, Vec<String>) = std::mem::take(&mut self.settings.extensions_on).into_iter().partition(|id| host.is_running(id));
            self.settings.extensions_on = on;
            stopped.iter().for_each(|id| self.panels.forget(id));
            self.audio.extra_off();
            self.unsaved = true;
        }
        for line in news {
            self.say(line);
        }
        for Ask { by, id, what } in requests {
            // asked for just before it stopped
            if !self.host.is_running(&by) {
                continue;
            }
            let later = App::answers_later(&what);
            if !matches!(what, Request::Get { .. }) {
                self.stirred = miniquad::date::now();
            }
            let answer = self.obey(&by, &id, what, pane, ui).unwrap_or_else(|why| {
                self.host.complain(&by, why.clone());
                Some(json!({ "event": "error", "about": why }))
            });
            match answer {
                Some(answer) => self.host.answer(&by, &id, answer),
                None if later => {}
                None if id.is_some() => self.host.answer(&by, &id, json!({ "event": "done" })),
                None => {}
            }
        }
    }

    /// do one thing an extension asks. The answer is its own event, if it has one
    fn obey(&mut self, by: &str, id: &Option<Value>, request: Request, pane: &mut Pane, ui: &mut Ui) -> Result<Option<Value>, String> {
        match request {
            // for now, any that may change the look; for good, only one that may do all
            Request::SetTheme { theme, keep } => self.wear_colours(by, theme, keep)?,
            request if request.is_everything() => return self.obey_all(by, id, request, pane, ui),
            request if request.is_for_the_studio() => return self.obey_in_studio(by, id, request),
            Request::Play if self.screen == Screen::Player || self.is_lent() => self.play(),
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
                self.speed_changed();
                self.unsaved = true;
            }
            Request::Transpose { by } => {
                let piece = self.song.piece_id.clone();
                self.transpose(&piece, by)?;
            }
            Request::Record { on } if self.is_lent() => {
                if on != self.studio.recording.is_some() {
                    self.record_song();
                }
            }
            Request::Record { on } if on != self.is_recording() => {
                if self.screen != Screen::Player {
                    return Err("no piece is open to record".into());
                }
                self.toggle_recording();
            }
            Request::Record { .. } => {}
            Request::GoHome if self.screen == Screen::Player => self.go_home(),
            Request::GoHome => {}
            Request::ShowPanel(panel) => {
                let name = self.host.name(by);
                self.panels.show(by, name, panel)?;
            }
            Request::ClosePanel { panel } => self.panels.close(by, &panel),
            Request::SetLabel { text, detail } => self.panels.label(by, &text, &detail),
            Request::SetMarks { marks } => {
                let eng = &self.sheet.eng;
                self.panels.mark(by, marks, |bar| eng.time_in_measure(bar, 0.0))?;
            }
            Request::LightKeys { keys, seconds } => {
                let until = seconds.map(|s| miniquad::date::now() + s.clamp(0.0, 3600.0) as f64);
                self.panels.light(by, keys, until);
            }
            Request::Draw { shapes } => self.panels.draw(by, shapes)?,
            Request::Hide { parts } => self.hide_parts(by, &parts)?,
            Request::PlayNotes { notes } => {
                if notes.len() > MOST_NOTES {
                    return Err(format!("no more than {MOST_NOTES} notes at a time"));
                }
                let fits = |t: &crate::host::Tone| t.pitch < 128 && (0.0..=600.0).contains(&t.at) && t.length > 0.0;
                if !notes.iter().all(fits) {
                    return Err("a note needs a pitch below 128, an “at” of 0 to 600 seconds and a length".into());
                }
                self.audio.play_extra(&notes.iter().map(|t| (t.pitch, t.at, t.length, t.velocity)).collect::<Vec<_>>());
            }
            Request::StopNotes => self.audio.extra_off(),
            Request::Save { key, value } => extension::keep(by, &key, value)?,
            Request::Load { key } => return Ok(Some(json!({ "event": "loaded", "key": key, "value": extension::kept(by, &key) }))),
            Request::Set(wants) => {
                let extension = self.extensions.iter().find(|e| e.id == by).cloned().ok_or("it is no longer there")?;
                for (key, value) in wants.into_iter().filter(|(key, _)| key != "id" && key != "do") {
                    let field = extension.settings.iter().find(|f| f.id == key).ok_or(format!("it has no setting called “{key}”"))?;
                    if !field.fits(&value) {
                        return Err(format!("“{key}” can't be set to {value}"));
                    }
                    self.set_up_extension(&extension, &key, value);
                }
            }
            // round and round in the song that is open in the Studio
            Request::SetLoop { bars, from, to } if self.is_lent() => {
                let Some(work) = self.work() else { return Err("no song is open".into()) };
                let (all, times) = (&work.seen().bars, &work.seen().times);
                let (from, to) = match (bars, from.zip(to)) {
                    (Some((first, last)), _) if first > 0 && first <= last && first <= all.len() => (all[first - 1].at, all[last.min(all.len()) - 1].end()),
                    (Some(_), _) => return Err(format!("this song has bars 1 to {}", all.len())),
                    (None, Some((from, to))) => (times.tick(from.max(0.0)), times.tick(to).min(work.song().end)),
                    _ => return Err("a loop needs “from” and “to”, or “bars”".into()),
                };
                if to <= from {
                    return Err("a loop has to end after it begins".into());
                }
                self.loop_song(Some((from, to)));
            }
            Request::ClearLoop if self.is_lent() => self.loop_song(None),
            Request::SetLoop { bars: Some((first, last)), .. } => {
                let end = self.sheet.eng.bars;
                if first == 0 || last < first || first > end {
                    return Err(format!("this piece has bars 1 to {end}"));
                }
                self.loop_bars(Some((first - 1, last.min(end) - 1)));
            }
            Request::SetLoop { from, to, .. } => {
                let (from, to) = from.zip(to).ok_or("a loop needs “from” and “to”, or “bars”")?;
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
                let piece = self.import_music(&path)?;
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
                self.say(crate::say!("{extension}: {text}", extension = self.host.name(by), text = text));
            }
            Request::Get { what: Topic::Score, piece: Some(piece), .. } if piece != self.song.piece_id => {
                let (entry, score) = self.read_piece(&piece)?;
                return Ok(Some(describe_score(&entry.id, &entry.title, &score, &engrave(&score))));
            }
            Request::Get { what: Topic::Recordings, piece: Some(piece), .. } => {
                self.library.piece(&piece).ok_or("there is no such piece")?;
                return Ok(Some(describe_takes(&piece)));
            }
            Request::Get { what, .. } => return Ok(Some(self.describe(what))),
            _ => return Err("this isn't something that can be asked".into()),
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
            same("left_hand"), same("right_hand"), same("sheet_music"), same("note_labels"), same("suggest_fingers"), same("key_labels"),
            same("note_speed"), same("bar_lines"), same("octave_lines"), same("show_loudness"),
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
        self.settings.note_speed = self.settings.note_speed.clamp(0.5, 2.0);
        self.look_changed();
        Ok(())
    }

    /// how things stand with the piece in the player
    fn state(&self) -> Value {
        let (song, look, eng) = (&self.song, &self.settings, &self.sheet.eng);
        let from_one = |p: &crate::library::PieceEntry| p.trouble.keys().map(|bar| bar + 1).collect::<Vec<_>>();
        json!({
            "event": "state",
            "screen": if self.screen == Screen::Player { "player" } else { "home" },
            "place": self.place,
            "piece": song.piece_id,
            "title": song.title,
            "composer": song.subtitle,
            "position": self.position(),
            "duration": song.score.duration,
            "bar": eng.measure_at(self.position() + 0.01) + 1,
            "bars": eng.bars,
            "playing": self.running,
            "recording": self.is_recording(),
            "speed": self.speed() * 100.0,
            "chosen_speed": look.tempo * 100.0,
            "trainer": self.trainer.is_some(),
            "transpose": self.transposed(),
            "trouble_bars": self.library.piece(&song.piece_id).map(from_one),
            "practised_today": self.library.today(miniquad::date::now()),
            "mode": format!("{:?}", look.practice_mode).to_lowercase(),
            "hands": format!("{:?}", look.hand_choice).to_lowercase(),
            "metronome": look.metronome,
            "count_in": look.count_in,
            "loop": self.loop_region(),
            "loop_bars": self.looped_bars().map(|(a, b)| [a + 1, b + 1]),
        })
    }

    /// the player as an extension sees it
    pub(super) fn describe(&self, what: Topic) -> Value {
        let (song, look, eng) = (&self.song, &self.settings, &self.sheet.eng);
        let from_one = |p: &crate::library::PieceEntry| p.trouble.keys().map(|bar| bar + 1).collect::<Vec<_>>();
        match what {
            // on the piano is what is open in the Studio, not the piece
            Topic::State if self.is_lent() => {
                let mut state = self.state();
                let Some(work) = self.work() else { return state };
                let (at, seen) = (self.position(), work.seen());
                let bar = seen.bars.partition_point(|b| seen.times.seconds(b.at) <= at + 0.01);
                let title = &work.song().title;
                for (name, value) in [
                    ("song", json!(work.id)),
                    ("piece", Value::Null),
                    ("title", json!(title)),
                    ("composer", json!("")),
                    ("duration", json!(seen.score.duration)),
                    ("bar", json!(bar.max(1))),
                    ("bars", json!(seen.bars.len())),
                    ("playing", json!(self.is_playing())),
                    ("recording", json!(self.studio.recording.is_some())),
                    ("transpose", json!(0)),
                    ("trouble_bars", json!([])),
                    ("loop", json!(work.looped.map(|(from, to)| [seen.times.seconds(from), seen.times.seconds(to)]))),
                    ("loop_bars", Value::Null),
                ] {
                    state[name] = value;
                }
                state
            }
            Topic::State => self.state(),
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
                    "trouble_bars": from_one(p),
                    "transpose": p.transpose,
                    "loop": p.loop_region,
                    "bookmarks": p.bookmarks,
                    "yours": p.path.is_some(),
                })).collect::<Vec<_>>(),
                "practice_seconds": self.library.practice,
            }),
            Topic::Recordings => describe_takes(&song.piece_id),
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
                "note_speed": look.note_speed,
                "bar_lines": look.bar_lines,
                "octave_lines": look.octave_lines,
                "show_loudness": look.show_loudness,
            }),
            // `everything.rs` answers these
            _ => Value::Null,
        }
    }

    /// tell whoever follows them about the notes that ended or began up to `to`
    pub(super) fn announce_notes(&mut self, to: f32) {
        let from = std::mem::replace(&mut self.announced, to);
        if self.host.follows_notes() && self.running && to > from && to - from < 0.5 {
            let passed = |t: f32| t > from && t <= to;
            for n in self.song.score.notes.iter().filter(|n| passed(n.t + n.d)) {
                self.bus.emit(&AppEvent::NoteOff { pitch: n.p, hand: n.hand });
            }
            for n in self.song.score.notes.iter().filter(|n| passed(n.t)) {
                self.bus.emit(&AppEvent::NoteOn { pitch: n.p, velocity: n.v, hand: n.hand });
            }
        }
    }

    // ---- films ----

    /// a piece as a film shows it, looking the way the player looks now
    pub fn subject(&mut self, piece: &str) -> Result<Subject, String> {
        let (entry, score) = self.read_piece(piece)?;
        let fingers = if self.settings.suggest_fingers { suggest(&score) } else { Vec::new() };
        Ok(Subject { score, fingers, title: entry.display_title(), subtitle: entry.display_subtitle().to_string(), look: Settings { quality: Quality::Best, ..self.settings.clone() }, theme: theme(), palette: self.palette(), paper: self.paper() })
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
        self.shoot = Some(Shoot::start(by.to_string(), id.clone(), film, wants.port, self.sounds.now.clone()));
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
}

/// what you recorded of a piece, the latest first
fn describe_takes(piece: &str) -> Value {
    json!({
        "event": "recordings",
        "piece": piece,
        "recordings": takes_of(piece).iter().map(|take| json!({
            "date": take.date,
            "from": take.from,
            "to": take.to,
            "transpose": take.by,
            "right": take.right,
            "wanted": take.wanted,
            "extras": take.notes.len().saturating_sub(take.right),
            "late_ms": take.off * 1000.0,
            "notes": take.notes.iter().map(|n| json!({ "at": n.t, "length": n.d, "pitch": n.p, "velocity": n.v })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

fn describe_score(piece: &str, title: &str, score: &Score, eng: &Engraving) -> Value {
    json!({
        "event": "score",
        "piece": piece,
        "title": title,
        "key_signature": score.key_sig,
        "time_signature": [score.time_sig.0 as u32, 1u32 << score.time_sig.1.min(6)],
        // where it changes, with the bar it changes at
        "time_signatures": (0..eng.bars).filter(|bar| *bar == 0 || eng.new_metre(*bar)).map(|bar| {
            let (beats, unit) = eng.metres[bar].0;
            json!({ "bar": bar + 1, "beats": beats, "unit": 1u32 << unit.min(6) })
        }).collect::<Vec<_>>(),
        "duration": score.duration,
        "bars": (0..eng.bars).map(|bar| eng.time_in_measure(bar, 0.0)).collect::<Vec<_>>(),
        "notes": score.notes.iter().map(|n| json!({ "at": n.t, "length": n.d, "pitch": n.p, "velocity": n.v, "hand": n.hand, "finger": n.finger })).collect::<Vec<_>>(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::practice::PracticeMode;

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
}
