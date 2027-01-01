//! The Studio, from the app's side: which song is on the workbench, playing
//! and recording it, and what comes out of it. While a song is there the piano
//! is lent to it; the piece in the player has it back afterwards.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Instant;

use macroquad::prelude::miniquad;
use serde_json::{json, Value};

use super::{file_name, App, Place, Reply};
use crate::i18n::say;
use crate::audio::{record, Clock, Lead, Manner, Take};
use crate::chords::Key;
use crate::input::Input;
use crate::menubar::Command;
use crate::midi::{fence, Hand, Score};
use crate::portrait::Portrait;
use crate::studio::song::{Song, Taken, Tick, QUARTER};
use crate::studio::{tempo_of, Picked, Recording, Studio, Work};

/// a song is written down this long after the last change, in seconds
const QUIET: f64 = 1.0;
/// while recording, the song goes on for this many bars after its end
const ROOM: Tick = 400;
/// what is played this long before the first beat was meant for it, in seconds
const EARLY: f32 = 0.2;

/// a song being made into a sound file
pub(super) struct Rendering {
    to: PathBuf,
    done: Receiver<Result<(), String>>,
    /// an extension waits for it, and what it asked
    asked: Option<(String, Option<Value>)>,
}

/// How long ago what you heard was asked for when your key arrives: what you
/// set for that counts all of it, and otherwise the sound knows its own part.
fn lag(clock: &Clock, set: f32) -> f32 {
    if set == 0.0 { clock.latency() } else { set }
}

/// sound as a file any other program reads: left and right in turn
fn wav(sound: &[i16], rate: u32) -> Vec<u8> {
    let bytes = sound.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1u8, 0, 2, 0]);
    out.extend(rate.to_le_bytes());
    out.extend((rate * 4).to_le_bytes());
    out.extend([4u8, 0, 16, 0]);
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    out.extend(sound.iter().flat_map(|s| s.to_le_bytes()));
    out
}

/// What somebody played with nothing to keep time to, as a song. The bars are a
/// guess, and all of it sounds as it was played.
pub fn song_of(played: &[(Instant, Input)], title: &str) -> Option<Song> {
    let is_struck = |input: &Input| matches!(input, Input::Key(note) if note.on);
    let first = played.iter().find(|(_, input)| is_struck(input))?.0;
    let since = |at: Instant| at.saturating_duration_since(first).as_secs_f32();
    let starts: Vec<f32> = played.iter().filter(|(_, input)| is_struck(input)).map(|(at, _)| since(*at)).collect();
    let mut song = Song::new(title, tempo_of(&starts), (4, 2), 1);
    let times = song.times();
    let mut taken = Taken::default();
    played.iter().for_each(|(at, input)| taken.hear(*input, times.tick(since(*at))));
    taken.end(times.tick(since(played.last()?.0)));
    lay(&mut song, taken);
    song.key = Key::of(&song.sounding(), 0);
    Some(song)
}

/// what was played becomes part of the song. Says which notes those are
fn lay(song: &mut Song, taken: Taken) -> Vec<u32> {
    let right = fence(taken.notes.iter().map(|n| n.2));
    let ids = taken.notes.iter().map(|&(at, length, pitch, velocity)| song.add(at, length, pitch, velocity, if pitch < right { Hand::L } else { Hand::R })).collect();
    song.pedal.extend(taken.pedal);
    song.tidy();
    ids
}

impl App {
    /// the song on the workbench, while you are in the Studio
    pub fn work(&self) -> Option<&Work> {
        self.studio.work.as_ref().filter(|_| self.place == Some(Place::Studio))
    }

    pub fn work_mut(&mut self) -> Option<&mut Work> {
        self.studio.work.as_mut().filter(|_| self.place == Some(Place::Studio))
    }

    /// has the Studio the piano?
    pub fn is_lent(&self) -> bool {
        self.work().is_some()
    }

    // ---- in and out ----

    /// the song that was there before is still on the workbench
    pub(super) fn enter_studio(&mut self) {
        self.studio.songs();
        self.lend();
    }

    pub(super) fn leave_studio(&mut self) {
        if self.is_lent() {
            self.stop_trying();
            self.stop_song();
            self.keep_song();
            self.have_back();
        }
    }

    fn lend(&mut self) {
        let Some(work) = self.studio.work.as_mut() else { return };
        self.audio.set_song(&work.seen().score);
        self.audio.set_tempo(1.0);
        self.audio.set_hold_frame(u64::MAX);
        self.audio.set_metronome(self.settings.metronome);
        self.studio.sounding = work.version;
        self.view = 0.0;
        self.set_song_loop();
    }

    /// the piece in the player has the piano again
    fn have_back(&mut self) {
        let work = self.studio.work.take();
        self.audio.set_song(&self.song.score);
        self.apply_practice_setup();
        self.audio.set_tempo(self.speed());
        let at = self.library.piece(&self.song.piece_id).map_or(0.0, |p| p.resume().0);
        self.audio.seek(at);
        self.view = at;
        self.studio.work = work;
    }

    /// put a song on the workbench
    fn put_there(&mut self, id: String, song: Song) {
        if self.is_lent() {
            self.stop_song();
            self.keep_song();
        }
        self.studio.work = Some(Work::new(id, song));
        if self.place == Some(Place::Studio) {
            self.lend();
        } else {
            self.show_place(Place::Studio);
        }
    }

    pub fn open_song(&mut self, id: &str) -> Result<(), String> {
        if self.studio.work.as_ref().is_some_and(|w| w.id == id) {
            self.show_place(Place::Studio);
            return Ok(());
        }
        let song = self.studio.read(id)?;
        self.put_there(id.into(), song);
        Ok(())
    }

    /// a song that wasn't there before
    pub fn add_song(&mut self, mut song: Song) -> String {
        let now = miniquad::date::now();
        song.title = self.studio.free_title(&song.title);
        let id = self.studio.new_id(now);
        self.studio.keep(&id, &song, now);
        self.put_there(id.clone(), song);
        id
    }

    pub fn new_song(&mut self) -> String {
        self.add_song(Song::default())
    }

    /// a copy of one of your pieces, to work on
    pub fn piece_to_song(&mut self, piece: &str) -> Result<String, String> {
        let (entry, score) = self.read_piece(piece)?;
        let mut song = Song::of_score(&score, &entry.display_title(), &self.settings.manner(&score, true).lift);
        song.from = Some(piece.into());
        Ok(self.add_song(song))
    }

    /// what you played last, as a song. `None` if you haven't played anything
    pub fn keep_playing(&mut self) -> Option<String> {
        let song = song_of(&self.memory.last(), say("What I played"))?;
        let id = self.add_song(song);
        self.say(say("What you played is a song now"));
        Some(id)
    }

    /// Escape: first what is chosen is let go, then the song
    pub fn step_out(&mut self) {
        let Some(work) = self.work_mut() else { return };
        if work.is_held() {
            work.put_back();
        } else if work.picked != Picked::Nothing {
            work.picked = Picked::Nothing;
        } else if self.studio.recording.is_some() {
            self.stop_song();
        } else {
            self.close_song();
        }
    }

    /// back to the list of songs
    pub fn close_song(&mut self) {
        if self.is_lent() {
            self.stop_trying();
            self.stop_song();
            self.keep_song();
            self.release_keys();
            self.have_back();
            self.studio.work = None;
        }
    }

    pub fn copy_song(&mut self, id: &str) -> Result<(), String> {
        let mut song = self.studio.read(id)?;
        song.title = self.studio.free_title(&song.title);
        let now = miniquad::date::now();
        let id = self.studio.new_id(now);
        self.studio.keep(&id, &song, now);
        Ok(())
    }

    pub fn rename_song(&mut self, id: &str, title: &str) {
        let title = title.trim();
        if title.is_empty() {
            return;
        }
        if let Some(work) = self.studio.work.as_mut().filter(|w| w.id == id) {
            work.change("Rename", |song| song.title = title.into());
            self.keep_song();
        } else if let Ok(mut song) = self.studio.read(id) {
            song.title = title.into();
            self.studio.keep(id, &song, miniquad::date::now());
        }
    }

    pub fn remove_song(&mut self, id: &str) {
        if self.work().is_some_and(|w| w.id == id) {
            self.close_song();
        }
        let title = self.studio.songs().iter().find(|e| e.id == id).map(|e| e.title.clone()).unwrap_or_default();
        self.studio.forget_removed();
        self.studio.remove(id);
        self.removed_song = Some(id.into());
        self.tell(crate::say!("“{title}” is removed", title = title), Reply::UndoSong);
    }

    pub(super) fn bring_song_back(&mut self) {
        if let Some(id) = self.removed_song.take() {
            self.studio.put_back(&id);
        }
    }

    /// write the song on the workbench down
    pub fn keep_song(&mut self) {
        let Studio { work: Some(work), .. } = &mut self.studio else { return };
        if std::mem::take(&mut work.unsaved) {
            let (id, song) = (work.id.clone(), work.song().clone());
            self.studio.keep(&id, &song, miniquad::date::now());
            self.portraits.forget(&format!("studio/{id}"));
        }
    }

    // ---- once a frame ----

    /// What was changed is heard, what is played is recorded, and all of it is
    /// written down after a moment.
    pub fn follow_song(&mut self) {
        let Some(work) = self.work() else { return };
        let (version, unsaved, held) = (work.version, work.unsaved, work.is_held());
        let now = miniquad::date::now();
        if version != self.studio.sounding {
            self.studio.sounding = version;
            self.studio.changed = now;
            if self.studio.recording.is_none() {
                self.sound_song();
            }
        }
        if unsaved && !held && now - self.studio.changed > QUIET && self.studio.recording.is_none() {
            self.keep_song();
        }
        self.follow_recording();
    }

    /// the piano plays it as it is now, without a break
    fn sound_song(&mut self) {
        let Some(work) = self.work() else { return };
        self.audio.change_song(&work.seen().score, &Manner::WRITTEN);
        self.set_song_loop();
        let end = self.song_end();
        if self.position() > end {
            self.go_to_second(end);
        }
    }

    // ---- playing ----

    /// how long the song is, in seconds
    pub fn song_end(&self) -> f32 {
        self.work().map_or(0.0, |w| w.seen().score.duration)
    }

    /// where in it we are, gliding along
    pub fn song_tick(&self) -> Tick {
        self.work().map_or(0, |w| w.seen().times.tick(self.view))
    }

    pub(super) fn play_song(&mut self) {
        self.stop_trying();
        if self.position() >= self.song_end() - 0.02 {
            let from = self.work().and_then(|w| Some(w.seen().times.seconds(w.looped?.0)));
            self.go_to_second(from.unwrap_or(0.0));
        }
        self.audio.play(None);
    }

    /// silence, before something of it is tried out
    pub fn stop_song_quietly(&mut self) {
        self.stop_song();
        self.stop_trying();
    }

    pub(super) fn stop_song(&mut self) {
        if self.studio.recording.is_some() {
            self.end_recording();
        }
        self.audio.pause();
    }

    pub(super) fn go_to_second(&mut self, to: f32) {
        if self.studio.recording.is_some() {
            self.end_recording();
            self.audio.pause();
        }
        let to = to.clamp(0.0, self.song_end());
        self.audio.seek(to);
        self.view = to;
    }

    pub fn go_to_tick(&mut self, to: Tick) {
        if let Some(to) = self.work().map(|w| w.seen().times.seconds(to)) {
            self.go_to_second(to);
        }
    }

    /// round and round there, or no longer
    pub fn loop_song(&mut self, stretch: Option<(Tick, Tick)>) {
        let Some(work) = self.work_mut() else { return };
        work.looped = stretch.filter(|(from, to)| to > from);
        self.set_song_loop();
    }

    fn set_song_loop(&mut self) {
        let Some(work) = self.work() else { return };
        let times = &work.seen().times;
        self.audio.set_loop(work.looped.map(|(from, to)| (times.seconds(from), times.seconds(to))), None);
    }

    /// let a few notes be heard, while nothing else plays
    pub fn try_notes(&self, notes: &[(u8, u8)]) {
        if !self.is_playing() {
            let notes: Vec<_> = notes.iter().map(|(pitch, velocity)| (*pitch, 0.0, 0.45, *velocity as f32 / 127.0)).collect();
            self.audio.extra_off();
            self.audio.play_extra(&notes);
        }
    }

    // ---- what the menus do to it ----

    /// a step back, or forth again
    pub fn studio_step(&mut self, redo: bool) {
        if self.studio.recording.is_none() {
            if let Some(work) = self.work_mut() {
                if redo { work.redo() } else { work.undo() };
            }
        }
    }

    pub fn edit_song(&mut self, command: &Command) {
        if self.studio.recording.is_some() || !self.is_lent() {
            return;
        }
        let at = self.song_tick();
        let Studio { work: Some(work), clip, .. } = &mut self.studio else { return };
        match command {
            Command::Copy => *clip = work.copied().or(clip.take()),
            Command::Cut => {
                *clip = work.copied().or(clip.take());
                work.remove_picked("Cut");
            }
            Command::Delete => work.remove_picked("Delete"),
            Command::Paste => {
                if let Some(clip) = clip {
                    work.paste(at, clip);
                }
            }
            Command::Duplicate => work.duplicate(),
            Command::SelectAll => {
                let ids: BTreeSet<u32> = work.song().notes.iter().map(|n| n.id).collect();
                work.picked = if ids.is_empty() { Picked::Nothing } else { Picked::Notes(ids) };
            }
            _ => {}
        }
    }

    pub fn remove_chosen(&mut self) {
        self.edit_song(&Command::Delete);
    }

    /// what stands for a song in the list; see `portrait`
    pub fn song_portrait(&mut self, id: &str) -> Option<Rc<Portrait>> {
        let key = format!("studio/{id}");
        if let Some(made) = self.portraits.get(&key) {
            return made;
        }
        if std::mem::replace(&mut self.portraits.busy, true) {
            return None;
        }
        let colours = 1 + id.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % 8;
        let made = self.studio.read(id).ok().map(|song| Portrait::new(&song.score(), colours));
        self.portraits.keep(&key, made);
        self.portraits.get(&key).flatten()
    }

    // ---- recording ----

    pub fn record_song(&mut self) {
        if self.studio.recording.is_some() {
            self.stop_song();
            return;
        }
        if !self.is_lent() {
            return;
        }
        self.audio.pause();
        let from = self.song_tick();
        let Some(work) = self.studio.work.as_mut() else { return };
        work.put_back();
        // it may go on for as long as you like
        let mut longer = work.song().clone();
        longer.end = longer.bar_at(longer.end).at + ROOM * longer.bar_at(longer.end).length;
        let score = longer.score();
        let bar = longer.bar_at(from);
        let (beats, times) = (bar.beats(), longer.times());
        let beat = (times.seconds(bar.at + bar.length / beats) - times.seconds(bar.at)) as f64 * self.audio.clock.rate as f64;
        let into = (from - bar.at) as f64 / (bar.length / beats) as f64;
        let at = (into + 0.05).floor();
        let lead = Lead { beats: beats as u32, beat: beat.max(1.0), at: at as u32, into: (into - at).max(0.0) * beat };
        self.audio.change_song(&score, &Manner::WRITTEN);
        self.audio.set_loop(None, None);
        // without anything to play to, the clicks are all there is
        let clicks = self.settings.metronome;
        self.audio.set_metronome(clicks || work.song().notes.is_empty());
        self.audio.seek(times.seconds(from));
        self.studio.recording = Some(Recording { heard: self.memory.count(), taken: Taken::default(), from, clicks });
        self.audio.play(Some(lead));
    }

    /// what you played since the last frame lands where it was heard
    fn follow_recording(&mut self) {
        let Some(recording) = self.studio.recording.as_mut() else { return };
        let Some(work) = self.studio.work.as_ref() else { return };
        let (clock, times) = (&self.audio.clock, &work.seen().times);
        let counting = clock.lead_seconds();
        let late = lag(clock, self.settings.key_delay);
        for (at, input) in self.memory.after(recording.heard) {
            let second = clock.seconds_at(at) - late - counting;
            let tick = times.tick(second.max(0.0)).max(recording.from);
            // what is played while a bar is counted isn't part of it yet
            let early = times.seconds(recording.from) - second;
            if early < EARLY || !matches!(input, Input::Key(note) if note.on) {
                recording.taken.hear(input, tick);
            }
        }
        recording.heard = self.memory.count();
    }

    /// what was played becomes part of the song, as one step
    fn end_recording(&mut self) {
        self.follow_recording();
        let Some(Recording { mut taken, clicks, .. }) = self.studio.recording.take() else { return };
        let end = self.position() - lag(&self.audio.clock, self.settings.key_delay);
        self.audio.set_metronome(clicks);
        if let Some(work) = self.studio.work.as_mut() {
            taken.end(work.seen().times.tick(end));
            if taken.notes.is_empty() {
                taken.pedal.clear();
            }
            let empty = work.song().notes.is_empty();
            let mut ids = Vec::new();
            work.change("Recording", |song| {
                ids = lay(song, taken);
                if empty {
                    song.key = Key::of(&song.sounding(), 0);
                }
            });
            ids.retain(|id| work.song().note(*id).is_some());
            if !ids.is_empty() {
                work.picked = Picked::Notes(ids.into_iter().collect());
            }
            self.studio.sounding = work.version;
            self.studio.changed = miniquad::date::now();
        }
        self.sound_song();
    }

    // ---- what comes out of it ----

    pub fn song_to_midi(&mut self, to: &Path) -> Result<(), String> {
        let work = self.work().ok_or(say("No song is open in the Studio"))?;
        std::fs::write(to, work.song().midi()).map_err(|why| crate::say!("“{name}” couldn't be written: {why}", name = file_name(to), why = why))?;
        self.say(crate::say!("“{name}” is saved", name = file_name(to)));
        Ok(())
    }

    /// The song as you hear it. That takes a moment, so it is done on the side.
    pub fn song_to_sound(&mut self, to: &Path) -> Result<(), String> {
        let work = self.work().ok_or(say("No song is open in the Studio"))?;
        if self.rendering.is_some() {
            return Err(say("Another sound file is still being made").into());
        }
        let score: Score = work.seen().score.clone();
        let (font, voicing) = (self.sounds.now.clone(), self.settings.voicing((self.settings.room, self.settings.reverb)));
        let (tx, done) = channel();
        let path = to.to_path_buf();
        std::thread::spawn(move || {
            const RATE: u32 = 44_100;
            let take = Take { from: 0.0, to: score.duration, before: 0.0, after: 3.0, hands: (true, true), manner: Manner::WRITTEN, voicing };
            let made = record(&score, &font, RATE, &take).and_then(|sound| std::fs::write(&path, wav(&sound, RATE)).map_err(|e| e.to_string()));
            let _ = tx.send(made);
        });
        self.rendering = Some(Rendering { to: to.into(), done, asked: None });
        self.say(say("Making the sound file…"));
        Ok(())
    }

    /// the sound file that was just begun is for this extension
    pub(super) fn answer_when_made(&mut self, by: &str, id: &Option<Value>) {
        if let Some(rendering) = &mut self.rendering {
            rendering.asked = Some((by.into(), id.clone()));
        }
    }

    pub(super) fn follow_rendering(&mut self) {
        let Some(Rendering { to, done, asked }) = &self.rendering else { return };
        let name = file_name(to);
        let end = match done.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(say("it stopped halfway").into()),
            Ok(end) => end,
        };
        if let Some((by, id)) = asked {
            self.host.answer(by, id, end.as_ref().map_or_else(|why| json!({ "event": "error", "about": why }), |_| json!({ "event": "done" })));
        }
        self.rendering = None;
        self.say(match end {
            Ok(()) => crate::say!("“{name}” is saved", name = name),
            Err(why) => crate::say!("“{name}” couldn't be made: {why}", name = name, why = why),
        });
    }

    /// among your pieces, to practise it
    pub fn song_to_piece(&mut self) -> Result<String, String> {
        let work = self.work().ok_or(say("No song is open in the Studio"))?;
        let (data, title) = (work.song().midi(), work.song().title.clone());
        let id = self.import_bytes(&data, &title, title.clone())?;
        self.say(crate::say!("“{title}” is among your pieces", title = title));
        Ok(id)
    }
}

/// what the bar and beat is there, both from 1
pub fn bar_and_beat(work: &Work, at: Tick) -> (usize, Tick) {
    let bars = &work.seen().bars;
    let i = bars.partition_point(|b| b.at <= at).max(1) - 1;
    let bar = bars[i];
    (i + 1, (at - bar.at) * bar.beats() / bar.length.max(1) + 1)
}

/// the finest places notes snap to, and what they are called
pub const GRIDS: [(&str, Tick); 8] =
    [("1/1", QUARTER * 4), ("1/2", QUARTER * 2), ("1/4", QUARTER), ("1/8", QUARTER / 2), ("1/8T", QUARTER / 3), ("1/16", QUARTER / 4), ("1/16T", QUARTER / 6), ("1/32", QUARTER / 8)];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::InputNote;
    use std::time::Duration;

    #[test]
    fn playing_freely_becomes_a_song_that_sounds_the_same() {
        let start = Instant::now();
        let key = |pitch, on| Input::Key(InputNote { pitch, vel: 70, on });
        let mut played = vec![(start, Input::Pedal(100))];
        for i in 0..16u64 {
            let at = start + Duration::from_millis(500 + i * 600);
            let pitch = 60 + (i % 5) as u8;
            played.extend([(at, key(pitch, true)), (at, key(43, true)), (at + Duration::from_millis(400), key(pitch, false)), (at + Duration::from_millis(400), key(43, false))]);
        }
        let song = song_of(&played, say("Mine")).unwrap();
        assert_eq!((song.notes.len(), song.bpm_at(0)), (32, 100.0));
        let score = song.score();
        assert!((score.notes[2].t - 0.6).abs() < 0.002 && (score.notes[2].d - 0.4).abs() < 0.003);
        assert_eq!((song.notes[0].hand, song.notes[1].hand), (Hand::L, Hand::R));
        assert_eq!(song.pedal.len(), 1, "a pedal that never came up ends with the music");
        assert!(song_of(&[(start, Input::Pedal(100))], "x").is_none());
    }

    #[test]
    fn a_sound_file_says_what_it_is() {
        let file = wav(&[1, -1, 2, -2], 44_100);
        assert_eq!((&file[..4], &file[8..16], file.len()), (b"RIFF".as_slice(), b"WAVEfmt ".as_slice(), 52));
        assert_eq!(u32::from_le_bytes(file[40..44].try_into().unwrap()), 8);
        assert_eq!(file[44..48], [1, 0, 255, 255]);
    }
}
