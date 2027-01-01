//! Recording what you play, hearing it again, and seeing it beside the piece.
//!
//! A take is kept in song time, so it lies on the music wherever that is, at
//! whatever speed it is played.

use std::collections::HashMap;
use std::path::PathBuf;

use macroquad::miniquad;
use serde::{Deserialize, Serialize};

use super::{App, Reply, Screen};
use crate::i18n::say;
use crate::events::AppEvent;
use crate::extension::config_dir;
use crate::input::Input;
use crate::midi::{write_midi, Hand, Note, Score};
use crate::practice::PracticeMode;
use crate::store;

/// this far from where it is written, a note is still that note
const NEAR: f32 = 0.35;
/// how many takes of one piece are kept
const MOST: usize = 30;

/// one key you struck
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Struck {
    pub t: f32,
    /// how long the key was held, and how long it sounded
    pub d: f32,
    pub s: f32,
    pub p: u8,
    pub v: f32,
}

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub struct Take {
    pub date: f64,
    pub from: f32,
    pub to: f32,
    /// how many half steps higher than written the piece was played
    #[serde(default)]
    pub by: i8,
    /// how it went when it was made; see `Likeness`
    #[serde(default)]
    pub right: usize,
    #[serde(default)]
    pub wanted: usize,
    #[serde(default)]
    pub off: f32,
    pub notes: Vec<Struck>,
}

/// how a take went against the piece
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Likeness {
    /// of the notes written there, how many you played
    pub right: usize,
    pub wanted: usize,
    /// for each note of the take the hand that has it in the piece, or `None`
    /// if it isn't there
    pub fits: Vec<Option<Hand>>,
    /// on average, in seconds: early below 0, late above
    pub off: f32,
}

impl Take {
    /// the notes as they lie on the piece when that is `by` half steps up
    fn moved(&self, by: i8) -> Vec<Struck> {
        let shift = by - self.by;
        self.notes.iter().map(|n| Struck { p: n.p.saturating_add_signed(shift).min(108), ..*n }).collect()
    }

    /// The nearest free note of the same pitch counts, in the order you played.
    pub fn against(&self, score: &Score, by: i8) -> Likeness {
        let written: Vec<&Note> = score.notes.iter().filter(|n| n.t >= self.from - 0.05 && n.t < self.to - 0.02).collect();
        let mut taken = vec![false; written.len()];
        let mut likeness = Likeness { wanted: written.len(), ..Default::default() };
        for struck in self.moved(by) {
            let first = written.partition_point(|n| n.t < struck.t - NEAR);
            let near = written[first..].iter().take_while(|n| n.t <= struck.t + NEAR).enumerate();
            let best = near.filter(|(i, n)| !taken[first + i] && n.p == struck.p).min_by(|a, b| (a.1.t - struck.t).abs().total_cmp(&(b.1.t - struck.t).abs()));
            likeness.fits.push(best.map(|(_, n)| n.hand));
            if let Some((i, n)) = best {
                taken[first + i] = true;
                likeness.right += 1;
                likeness.off += struck.t - n.t;
            }
        }
        likeness.off /= likeness.right.max(1) as f32;
        likeness
    }

    /// The notes as something to look at and to hear. A key the piece hasn't
    /// got there belongs to neither hand: middle C parts those.
    fn as_score(&self, struck: &[Struck], fits: &[Option<Hand>], like: &Score, duration: f32) -> Score {
        let mut notes: Vec<Note> = struck
            .iter()
            .zip(fits)
            .map(|(n, fit)| {
                let hand = fit.unwrap_or(if n.p < 60 { Hand::L } else { Hand::R });
                Note { t: n.t, d: n.d, s: n.s, p: n.p, v: n.v, hand, track: (hand == Hand::L) as usize, tick_on: like.tick_at(n.t), tick_off: like.tick_at(n.t + n.d), finger: None, alter: None, soft: false, half: None }
            })
            .collect();
        // it keeps the order of those struck together
        notes.sort_by(|a, b| a.t.total_cmp(&b.t));
        Score { notes, track_names: Vec::new(), duration, pedal: Vec::new(), ..like.clone() }
    }
}

/// what is being recorded right now
#[derive(Default)]
pub struct Recorder {
    from: f32,
    by: i8,
    notes: Vec<Struck>,
    /// the keys that are down, by where their note is
    down: HashMap<u8, usize>,
    pedal: bool,
    /// let go while the pedal is down, and sounding on
    ringing: Vec<usize>,
    /// were down when the pedal in the middle went down, which holds them
    kept: Option<Vec<usize>>,
}

impl Recorder {
    pub fn new(from: f32, by: i8) -> Self {
        Recorder { from, by, ..Default::default() }
    }

    pub fn hear(&mut self, event: Input, at: f32) {
        match event {
            Input::Pedal(value) => {
                let down = value >= 64;
                self.pedal = down;
                if !down {
                    let kept = self.kept.clone().unwrap_or_default();
                    std::mem::take(&mut self.ringing).into_iter().filter(|i| !kept.contains(i)).for_each(|i| self.damp(i, at));
                }
            }
            Input::Sostenuto(true) => _ = self.kept.get_or_insert_with(|| self.down.values().copied().collect()),
            Input::Sostenuto(false) => {
                for i in self.kept.take().unwrap_or_default() {
                    if !self.ringing.contains(&i) && !self.down.values().any(|down| *down == i) {
                        self.damp(i, at);
                    }
                }
            }
            Input::Key(note) if note.on => {
                self.release(note.pitch, at);
                self.down.insert(note.pitch, self.notes.len());
                self.notes.push(Struck { t: at, d: 0.05, s: 0.05, p: note.pitch, v: note.vel as f32 / 127.0 });
            }
            Input::Key(note) => self.release(note.pitch, at),
            _ => {}
        }
    }

    /// this note stops sounding
    fn damp(&mut self, i: usize, at: f32) {
        self.notes[i].s = (at - self.notes[i].t).max(self.notes[i].d);
    }

    fn release(&mut self, pitch: u8, at: f32) {
        let Some(i) = self.down.remove(&pitch) else { return };
        let note = &mut self.notes[i];
        note.d = (at - note.t).max(0.05);
        note.s = note.d;
        if self.pedal {
            self.ringing.push(i);
        }
    }

    /// None if nothing was played
    pub fn finish(mut self, at: f32, date: f64) -> Option<Take> {
        for pitch in self.down.keys().copied().collect::<Vec<_>>() {
            self.release(pitch, at);
        }
        self.hear(Input::Pedal(0), at);
        self.hear(Input::Sostenuto(false), at);
        // what was struck in the last instant belongs to nothing
        self.notes.retain(|n| n.t < at);
        let from = self.notes.iter().map(|n| n.t).fold(self.from, f32::min).max(0.0);
        self.notes.iter_mut().for_each(|n| n.t = n.t.max(0.0));
        (!self.notes.is_empty()).then_some(Take { date, from, to: at, by: self.by, notes: self.notes, ..Default::default() })
    }
}

/// what sounds while a take is played back
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Heard {
    You,
    Both,
    Piece,
}

impl Heard {
    pub const ALL: [Heard; 3] = [Heard::You, Heard::Both, Heard::Piece];
}

/// a take lying over the piece
pub struct Comparing {
    pub take: Take,
    /// what you played, as a score
    pub yours: Score,
    pub likeness: Likeness,
    pub heard: Heard,
    /// how you were practising, to notice when you choose another way
    pub(super) mode: PracticeMode,
}

fn file_of(piece: &str) -> PathBuf {
    let name: String = piece.chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { '-' }).collect();
    config_dir().join("takes").join(format!("{name}.json"))
}

/// the latest first
pub fn takes_of(piece: &str) -> Vec<Take> {
    let file = file_of(piece);
    if file.is_file() { store::load(&file) } else { Vec::new() }
}

pub fn keep(piece: &str, takes: &[Take]) {
    let file = file_of(piece);
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    if takes.is_empty() {
        let _ = std::fs::remove_file(file);
    } else {
        store::save(&file, &takes);
    }
}

/// with a piece that is gone for good
pub(super) fn forget(piece: &str) {
    keep(piece, &[]);
}

impl App {
    /// how you practise, unless you are only listening to yourself
    pub fn mode(&self) -> PracticeMode {
        if self.comparing.is_some() { PracticeMode::Watch } else { self.settings.practice_mode }
    }

    pub fn is_recording(&self) -> bool {
        self.recorder.is_some()
    }

    pub fn toggle_recording(&mut self) {
        if self.recorder.is_some() {
            self.pause();
            return;
        }
        self.stop_comparing();
        if self.is_playing() {
            self.recorder = Some(Recorder::new(self.position(), self.transposed()));
        } else {
            // playing may first jump back to the start, which ends a recording
            self.play();
            self.recorder = Some(Recorder::new(self.position(), self.transposed()));
        }
        self.sound_out();
    }

    /// The music stops or jumps: that is the end of what was being recorded.
    pub(super) fn finish_recording(&mut self) {
        self.finish_recording_at(self.position());
    }

    pub(super) fn finish_recording_at(&mut self, end: f32) {
        let Some(recorder) = self.recorder.take() else { return };
        self.sound_out();
        let Some(mut take) = recorder.finish(end, miniquad::date::now()) else {
            self.say(say("You played nothing, so there is no recording"));
            return;
        };
        let went = take.against(&self.song.score, take.by);
        (take.right, take.wanted, take.off) = (went.right, went.wanted, went.off);
        let piece = self.song.piece_id.clone();
        let extras = take.notes.len() - went.right;
        self.bus.emit(&AppEvent::Recorded { piece: piece.clone(), from: take.from, to: take.to, right: went.right, wanted: went.wanted, extras, late_ms: went.off * 1000.0 });
        let mut takes = takes_of(&piece);
        takes.insert(0, take);
        takes.truncate(MOST);
        keep(&piece, &takes);
        self.tell(say("Your recording is kept"), Reply::Listen);
    }

    /// play a take of the open piece back
    pub fn listen_to(&mut self, take: Take) {
        self.pause();
        self.results = None;
        let by = self.transposed();
        let from = take.from;
        let likeness = take.against(&self.song.score, by);
        let yours = take.as_score(&take.moved(by), &likeness.fits, &self.song.score, self.song.score.duration);
        self.comparing = Some(Comparing { take, yours, likeness, heard: Heard::You, mode: self.settings.practice_mode });
        self.apply_practice_setup();
        self.seek(from);
        self.play();
    }

    /// open a piece, unless it is; false if it can't be
    pub fn go_to(&mut self, piece: &str) -> bool {
        if self.screen != Screen::Player || self.song.piece_id != piece {
            self.open_or_say(piece);
        }
        self.screen == Screen::Player && self.song.piece_id == piece
    }

    /// the one made last
    pub fn listen_to_last(&mut self) {
        let last = takes_of(&self.song.piece_id).into_iter().next();
        if let Some(take) = last {
            self.listen_to(take);
        }
    }

    pub fn hear(&mut self, heard: Heard) {
        if let Some(comparing) = &mut self.comparing {
            comparing.heard = heard;
            self.sound_out();
        }
    }

    pub fn stop_comparing(&mut self) {
        if self.comparing.take().is_some() {
            self.pause();
            self.apply_practice_setup();
        }
    }

    /// what the sequencer strikes
    pub(super) fn sound_out(&mut self) {
        // Whoever plays along, listens to a recording or has the metronome on
        // counts on every note where it is written
        let watching = self.settings.practice_mode == PracticeMode::Watch;
        let exact = !watching || self.comparing.is_some() || self.recorder.is_some() || self.settings.metronome;
        let manner = self.settings.manner(&self.song.score, exact);
        let Some(comparing) = &self.comparing else {
            let auto = if self.settings.practice_mode == PracticeMode::Watch { (true, true) } else { self.settings.hand_choice.auto_hands() };
            self.audio.set_auto_hands(&self.song.score, auto, &manner, None);
            return;
        };
        let piece = comparing.heard != Heard::You;
        let yours = (comparing.heard != Heard::Piece).then_some(&comparing.yours);
        self.audio.set_auto_hands(&self.song.score, (piece, piece), &manner, yours);
    }

    /// a take is no more, so there is nothing left to listen to
    pub fn take_deleted(&mut self, piece: &str, date: f64) {
        if self.comparing.as_ref().is_some_and(|c| c.take.date == date) && self.song.piece_id == piece {
            self.stop_comparing();
        }
    }

    /// a piece of its own, made of what you played
    pub fn take_to_piece(&mut self, piece: &str, take: &Take) {
        let Some(entry) = self.library.piece(piece).cloned() else { return };
        let made = self.read_piece(piece).and_then(|(_, score)| {
            let fits = take.against(&score, entry.transpose).fits;
            // from the start of a bar, so that the bars are where they were
            let eng = crate::render::sheet_model::engrave(&score);
            let start = eng.time_in_measure(eng.measure_at(take.from + 0.01), 0.0);
            let from = score.tick_at(start);
            let score = score.cut_before(from);
            let notes: Vec<Struck> = take.moved(entry.transpose).into_iter().map(|n| Struck { t: (n.t - start).max(0.0), ..n }).collect();
            let data = write_midi(&take.as_score(&notes, &fits, &score, take.to - start));
            let title = crate::say!("{title}, as I played it", title = entry.display_title());
            self.import_bytes(&data, &title, title.clone())
        });
        match made {
            Ok(id) => {
                self.library.rename(&id, None, Some(&entry.subtitle));
                self.library.save();
                self.say(say("It is among your pieces"));
            }
            Err(why) => self.say(why),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::InputNote;

    fn key(pitch: u8, on: bool) -> Input {
        Input::Key(InputNote { pitch, vel: 64, on })
    }

    #[test]
    fn keys_and_pedal_become_notes() {
        let mut recorder = Recorder::new(1.0, 0);
        recorder.hear(key(60, true), 1.0);
        recorder.hear(Input::Pedal(127), 1.2);
        recorder.hear(key(60, false), 1.5);
        recorder.hear(key(64, true), 2.0);
        recorder.hear(Input::Pedal(0), 2.5);
        // still down at the end
        let take = recorder.finish(3.0, 7.0).unwrap();
        assert_eq!((take.from, take.to, take.notes.len()), (1.0, 3.0, 2));
        assert_eq!((take.notes[0].d, take.notes[0].s), (0.5, 1.5));
        assert_eq!((take.notes[1].d, take.notes[1].s), (1.0, 1.0));
        assert!(Recorder::new(1.0, 0).finish(2.0, 7.0).is_none());
    }

    #[test]
    fn the_middle_pedal_keeps_only_what_was_down() {
        let mut recorder = Recorder::new(0.0, 0);
        recorder.hear(key(48, true), 0.0);
        recorder.hear(key(50, true), 0.0);
        recorder.hear(Input::Sostenuto(true), 0.5);
        recorder.hear(key(48, false), 1.0);
        recorder.hear(key(60, true), 1.0);
        recorder.hear(key(60, false), 1.5);
        // the other pedal comes and goes, and it still sounds
        recorder.hear(Input::Pedal(127), 1.6);
        recorder.hear(Input::Pedal(0), 2.0);
        recorder.hear(Input::Sostenuto(false), 3.0);
        recorder.hear(key(50, false), 4.0);
        let take = recorder.finish(5.0, 7.0).unwrap();
        let sounds: Vec<_> = take.notes.iter().map(|n| (n.p, n.d, n.s)).collect();
        assert_eq!(sounds, [(48, 1.0, 3.0), (50, 4.0, 4.0), (60, 0.5, 0.5)]);
    }

    #[test]
    fn a_take_is_measured_against_the_piece() {
        let note = |t: f32, p: u8| Note { t, d: 0.5, s: 0.5, p, v: 0.6, hand: Hand::R, track: 0, tick_on: 0, tick_off: 1, finger: None, alter: None, soft: false, half: None };
        let score = Score {
            notes: vec![note(0.0, 60), note(1.0, 62), note(2.0, 64), note(9.0, 65)],
            division: 480,
            tempo_map: vec![(0, 500_000)],
            key_sig: 0,
            time_sig: (4, 2),
            bars: vec![],
            bass: vec![],
            track_names: vec![],
            duration: 10.0,
            asks: Default::default(),
            pedal: Vec::new(),
        };
        let struck = |t: f32, p: u8| Struck { t, d: 0.4, s: 0.4, p, v: 0.5 };
        // the second one is late, the third wrong, and the piece goes on after
        let take = Take { to: 3.0, notes: vec![struck(0.0, 60), struck(1.1, 62), struck(2.0, 65)], ..Default::default() };
        let likeness = take.against(&score, 0);
        assert_eq!((likeness.right, likeness.wanted, likeness.fits), (2, 3, vec![Some(Hand::R), Some(Hand::R), None]));
        assert!((likeness.off - 0.05).abs() < 1e-3);
        // recorded a half step up, and compared with the piece as written
        let up = Take { by: 1, notes: take.notes.iter().map(|n| Struck { p: n.p + 1, ..*n }).collect(), ..take };
        assert_eq!(up.against(&score, 0).right, 2);
    }
}
