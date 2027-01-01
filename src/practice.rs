//! The practice engine: which notes are yours, whether the music waits
//! for you, and how well you played them.
//!
//! Four ways to be with a piece — watch it go by, let it wait for your
//! fingers, play along at a kinder tempo, or perform it at full speed.
//! The engine only thinks in song time; the audio thread owns how fast
//! song time flows.

use std::collections::HashMap;

use crate::i18n::say;
use crate::input::InputNote;
use crate::midi::{Hand, Score};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum PracticeMode {
    /// the music plays itself; you watch, or play along unjudged
    Watch,
    /// the music waits at each of your notes until you play them
    Melody,
    /// the music flows at your chosen tempo; timing is scored
    Rhythm,
    /// the full piece at full speed, scored on notes, timing and lengths
    Recital,
}

impl PracticeMode {
    pub fn name(self) -> &'static str {
        match self {
            PracticeMode::Watch => say("Watch"),
            PracticeMode::Melody => say("Melody practice"),
            PracticeMode::Rhythm => say("Rhythm practice"),
            PracticeMode::Recital => say("Recital"),
        }
    }
    /// does this mode judge you at all
    pub fn scored(self) -> bool {
        !matches!(self, PracticeMode::Watch)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum HandChoice {
    Both,
    Left,
    Right,
}

impl HandChoice {
    pub fn name(self) -> &'static str {
        match self {
            HandChoice::Both => say("Both hands"),
            HandChoice::Left => say("Left hand"),
            HandChoice::Right => say("Right hand"),
        }
    }
    pub fn practices(self, hand: Hand) -> bool {
        match self {
            HandChoice::Both => true,
            HandChoice::Left => hand == Hand::L,
            HandChoice::Right => hand == Hand::R,
        }
    }
    /// which hands the sequencer strikes itself — the ones you are not practising
    pub fn auto_hands(self) -> (bool, bool) {
        (!self.practices(Hand::L), !self.practices(Hand::R))
    }
}

/// a pitch inside a chord moment, with the note's own end time
#[derive(Clone)]
pub struct OnsetPitch {
    pub pitch: u8,
    /// when the key may come up again, song seconds
    pub off_t: f32,
    /// when you struck it, if you have
    pub hit_at: Option<f32>,
}

/// one moment of music you must play: all the notes beginning within a
/// small window, treated as a single chord
#[derive(Clone)]
pub struct Onset {
    pub t: f32,
    pub pitches: Vec<OnsetPitch>,
    /// every pitch freshly struck — the music may move on
    pub completed: bool,
    /// judged as too-late-to-count in the flowing modes
    pub expired: bool,
}

/// an input note stamped with where the music was when it arrived
#[derive(Clone, Copy)]
pub struct StampedNote {
    pub note: InputNote,
    pub at: f32,
}

/// how one pass through the piece went
#[derive(Clone, Default)]
pub struct PassScore {
    pub hits: u32,
    pub misses: u32,
    /// keys you struck that no note asked for
    pub extras: u32,
    /// signed seconds: negative is early, positive late
    pub timing_errs: Vec<f32>,
    /// The same for every key that has a note of its own anywhere near, also
    /// where it came too late to count: what is always as late as this isn't
    /// the pianist but the way the keys take
    pub leanings: Vec<f32>,
    /// signed seconds of key-release error on the notes you hit
    pub duration_errs: Vec<f32>,
    pub total_notes: u32,
    /// how many you have right in a row, up to now and at best
    pub run: u32,
    pub longest_run: u32,
}

impl PassScore {
    fn count(&mut self, verdict: Verdict) {
        match verdict {
            Verdict::Hit => (self.hits, self.run) = (self.hits + 1, self.run + 1),
            Verdict::Miss => (self.misses, self.run) = (self.misses + 1, 0),
            Verdict::Extra => (self.extras, self.run) = (self.extras + 1, 0),
        }
        self.longest_run = self.longest_run.max(self.run);
    }

    /// was it the piece, rather than a part of it?
    pub fn whole(&self) -> bool {
        self.total_notes > 0 && self.judged() * 10 >= self.total_notes * 9
    }

    /// your notes that came and went, struck or not
    pub fn judged(&self) -> u32 {
        self.hits + self.misses
    }

    /// the share of what you did that was right: notes you missed and keys
    /// nobody asked for both count against it, notes you never reached don't
    pub fn accuracy(&self) -> f32 {
        let all = self.judged() + self.extras;
        if all == 0 {
            return 0.0;
        }
        self.hits as f32 / all as f32
    }

    /// was there hardly a mistake in it?
    pub fn clean(&self) -> bool {
        self.hits > 0 && self.accuracy() >= CLEAN
    }

    pub fn mean_abs_timing_ms(&self) -> f32 {
        if self.timing_errs.is_empty() {
            return 0.0;
        }
        self.timing_errs.iter().map(|e| e.abs()).sum::<f32>() / self.timing_errs.len() as f32 * 1000.0
    }

    /// How late your keys come on the whole, in seconds of the song, once there
    /// are enough of them and they agree with each other. Early is below 0.
    pub fn leaning(&self) -> Option<f32> {
        const ENOUGH: usize = 12;
        const AGREE: f32 = 0.09;
        let mut all = self.leanings.clone();
        if all.len() < ENOUGH {
            return None;
        }
        all.sort_by(f32::total_cmp);
        let at = |share: f32| all[((all.len() - 1) as f32 * share).round() as usize];
        // half of them are within this of each other
        (at(0.75) - at(0.25) <= AGREE).then(|| at(0.5))
    }

    /// the letter a teacher would write at the top
    pub fn grade(&self) -> &'static str {
        let a = self.accuracy();
        if self.judged() == 0 {
            return "—";
        }
        if a >= 0.97 {
            "S"
        } else if a >= 0.90 {
            "A"
        } else if a >= 0.80 {
            "B"
        } else if a >= 0.68 {
            "C"
        } else if a >= 0.50 {
            "D"
        } else {
            "F"
        }
    }
}

/// how far either side of the beat a strike still counts, per mode
pub fn timing_window(mode: PracticeMode) -> f32 {
    match mode {
        PracticeMode::Rhythm => 0.18,
        PracticeMode::Recital => 0.12,
        _ => 0.15,
    }
}

/// how far from its note a key may be and still say how late your keys come
const LEANING: f32 = 0.45;

/// chord tones closer together than this are one moment, not two —
/// midi files often strum a chord across a few milliseconds
pub const CHORD_MERGE: f32 = 0.03;

/// what became of one note, or of one key nobody asked for
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Hit,
    Miss,
    Extra,
}

/// a lap this right counts as clean: with fewer than twenty notes, all of them
const CLEAN: f32 = 0.95;

pub struct Practice {
    pub mode: PracticeMode,
    pub hands: HandChoice,
    /// the moments you must play, in order
    pub onsets: Vec<Onset>,
    /// keys currently held down, and when they went down
    held: HashMap<u8, f32>,
    /// scoring for the pass in progress
    pub pass: PassScore,
    /// the pass just finished — read once, then cleared
    pub finished: Option<PassScore>,
    /// wrong strikes in this pass through a loop, for auto-restart
    pub loop_errors: u32,
    /// how many loop errors before the music turns itself around; 0 = never
    pub max_loop_errors: u32,
    /// set when the loop should restart because of errors
    pub wants_loop_restart: bool,
    /// keys pressed just before a loop turns, for its next lap
    early: Vec<StampedNote>,
    /// onset index the melody mode is waiting on, if any
    pub waiting_on: Option<usize>,
    /// what was judged since somebody last asked, and at which moment of the
    /// piece. A new pass doesn't take it back
    judged: Vec<(f32, Verdict)>,
}

impl Default for Practice {
    fn default() -> Self {
        Self::new()
    }
}

impl Practice {
    pub fn new() -> Self {
        Practice {
            mode: PracticeMode::Watch,
            hands: HandChoice::Both,
            onsets: Vec::new(),
            held: HashMap::new(),
            pass: PassScore::default(),
            finished: None,
            loop_errors: 0,
            max_loop_errors: 0,
            wants_loop_restart: false,
            early: Vec::new(),
            waiting_on: None,
            judged: Vec::new(),
        }
    }

    /// how many notes are yours between these two moments
    pub fn wanted_between(&self, from: f32, to: f32) -> usize {
        self.onsets.iter().filter(|o| o.t >= from - 0.01 && o.t < to - 0.01).map(|o| o.pitches.len()).sum()
    }

    /// everything judged since the last time this was called
    pub fn take_judged(&mut self) -> Vec<(f32, Verdict)> {
        std::mem::take(&mut self.judged)
    }

    /// The loop is about to turn at `to`. Whatever it still wanted from you is
    /// missed now, though there was a moment left to play it in. Gives how the
    /// lap went, or nothing if there was nothing to judge.
    pub fn end_lap(&mut self, to: f32) -> Option<PassScore> {
        if matches!(self.mode, PracticeMode::Rhythm | PracticeMode::Recital) {
            for o in self.onsets.iter_mut().filter(|o| !o.completed && !o.expired && o.t < to - 0.01) {
                o.expired = true;
                for _ in o.pitches.iter().filter(|p| p.hit_at.is_none()) {
                    self.pass.count(Verdict::Miss);
                    self.judged.push((o.t, Verdict::Miss));
                }
            }
        }
        (self.mode.scored() && self.pass.judged() > 0).then(|| self.pass.clone())
    }

    /// rebuild the list of your moments from the score — on opening a piece,
    /// changing hands, or changing the split
    pub fn assign(&mut self, score: &Score) {
        let mut onsets: Vec<Onset> = Vec::new();
        let mut notes: Vec<_> = score
            .notes
            .iter()
            .filter(|n| self.hands.practices(n.hand))
            .collect();
        notes.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap());
        for n in notes {
            let merge = onsets
                .last()
                .map(|o| (n.t - o.t).abs() <= CHORD_MERGE)
                .unwrap_or(false);
            if merge {
                let o = onsets.last_mut().unwrap();
                if !o.pitches.iter().any(|p| p.pitch == n.p) {
                    o.pitches.push(OnsetPitch { pitch: n.p, off_t: n.t + n.d, hit_at: None });
                } else {
                    // the same pitch restruck inside the window — stretch the end
                    if let Some(p) = o.pitches.iter_mut().find(|p| p.pitch == n.p) {
                        p.off_t = p.off_t.max(n.t + n.d);
                    }
                }
            } else {
                onsets.push(Onset {
                    t: n.t,
                    pitches: vec![OnsetPitch { pitch: n.p, off_t: n.t + n.d, hit_at: None }],
                    completed: false,
                    expired: false,
                });
            }
        }
        self.pass.total_notes = onsets.iter().map(|o| o.pitches.len() as u32).sum();
        self.onsets = onsets;
        self.reset_pass();
    }

    /// a fresh attempt: scoring cleared, every note unstruck
    pub fn reset_pass(&mut self) {
        let total = self.pass.total_notes;
        self.pass = PassScore { total_notes: total, ..Default::default() };
        for o in &mut self.onsets {
            o.completed = false;
            o.expired = false;
            for p in &mut o.pitches {
                p.hit_at = None;
            }
        }
        self.loop_errors = 0;
        self.wants_loop_restart = false;
        self.waiting_on = None;
        self.early.clear();
    }

    /// everything before `to` is already played — used when you seek forward
    pub fn mark_played_until(&mut self, to: f32) {
        for o in &mut self.onsets {
            // a hair of slack, so a note on the very bar line you land on is yours
            if o.t < to - 0.01 && !o.completed {
                o.completed = true;
                o.expired = true; // silent: no judgement for skipped music
            }
        }
        self.waiting_on = None;
    }

    /// the keys your fingers are holding down right now
    pub fn held_pitches(&self) -> Vec<u8> {
        self.held.keys().copied().collect()
    }

    /// keys you should be pressing right now in melody practice — the
    /// keyboard glows them and the lighted hardware lights them. they only
    /// count once the music has actually arrived: while it flows towards a
    /// note, nothing is asked of you yet
    pub fn expected_pitches(&self, position: f32) -> Vec<u8> {
        if self.mode != PracticeMode::Melody {
            return Vec::new();
        }
        match self.waiting_on {
            Some(i) => self
                .onsets
                .get(i)
                .filter(|o| position >= o.t - 0.02 && !o.completed)
                .map(|o| o.pitches.iter().filter(|p| p.hit_at.is_none()).map(|p| p.pitch).collect())
                .unwrap_or_default(),
            None => Vec::new(),
        }
    }

    /// your notes beginning soon — lit keys in the flowing practice modes
    pub fn upcoming_pitches(&self, position: f32, within: f32) -> Vec<u8> {
        if self.mode == PracticeMode::Watch {
            return Vec::new();
        }
        let mut out = Vec::new();
        for o in &self.onsets {
            if o.t >= position - 0.05 && o.t <= position + within && !o.completed {
                for p in &o.pitches {
                    out.push(p.pitch);
                }
            }
        }
        out
    }

    /// feed the input events of one frame, all stamped in song seconds
    pub fn handle_input(&mut self, events: &[StampedNote]) {
        for ev in events {
            let n = ev.note;
            if n.on {
                self.held.insert(n.pitch, ev.at);
                self.on_press(n.pitch, ev.at);
            } else if self.held.remove(&n.pitch).is_some() {
                self.on_release(n.pitch, ev.at);
            }
        }
    }

    /// A key moved while a loop is about to turn. If no note left in this lap
    /// wants it, it was meant for the first beat of the next one, and waits.
    pub fn handle_near_turn(&mut self, event: StampedNote, (from, to): (f32, f32)) {
        let note = event.note;
        let late = event.at >= to - timing_window(self.mode) && !self.wants(note.pitch, event.at, to);
        let waits = if note.on { late } else { self.early.iter().any(|e| e.note.pitch == note.pitch) };
        if !waits {
            return self.handle_input(&[event]);
        }
        if note.on {
            self.held.insert(note.pitch, event.at);
        } else {
            self.held.remove(&note.pitch);
        }
        self.early.push(StampedNote { note, at: event.at - to + from });
    }

    /// would a key pressed at `at` be taken for a note before `end`?
    fn wants(&self, pitch: u8, at: f32, end: f32) -> bool {
        let window = timing_window(self.mode);
        let fits = |o: &Onset| o.t < end - 0.01 && at >= o.t - window && o.pitches.iter().any(|p| p.pitch == pitch && p.hit_at.is_none());
        match self.mode {
            PracticeMode::Watch => true,
            PracticeMode::Melody => self.waiting_on.and_then(|i| self.onsets.get(i)).is_some_and(fits),
            PracticeMode::Rhythm | PracticeMode::Recital => self.onsets.iter().any(|o| !o.completed && !o.expired && at <= o.t + window && fits(o)),
        }
    }

    /// the loop has turned: a fresh pass from where it begins, with the keys
    /// that were pressed a moment early for it
    pub fn go_round(&mut self, from: f32) {
        let early = std::mem::take(&mut self.early);
        self.reset_pass();
        self.mark_played_until(from);
        // so that melody practice is waiting for the first note already
        self.melody_hold_seconds(from, true);
        self.handle_input(&early);
    }

    /// a key went down when the music was at `at`
    fn on_press(&mut self, pitch: u8, at: f32) {
        match self.mode {
            PracticeMode::Watch => {}
            PracticeMode::Melody => {
                let Some(i) = self.waiting_on else {
                    // nothing is waiting yet — the music has not asked for
                    // anything, so a stray key is just a sound, not a mistake
                    return;
                };
                // playing along in time lands a little either side of the beat,
                // so a press just before the music arrives counts
                let window = timing_window(self.mode);
                let Some(onset) = self.onsets.get_mut(i) else { return };
                if at >= onset.t - window {
                    if let Some(p) = onset.pitches.iter_mut().find(|p| p.pitch == pitch && p.hit_at.is_none()) {
                        p.hit_at = Some(at);
                        self.pass.count(Verdict::Hit);
                        self.judged.push((onset.t, Verdict::Hit));
                        return;
                    }
                }
                // a key nobody asked for right now
                self.judged.push((onset.t, Verdict::Extra));
                self.pass.count(Verdict::Extra);
                self.loop_errors += 1;
            }
            PracticeMode::Rhythm | PracticeMode::Recital => {
                let window = timing_window(self.mode);
                let own = self.onsets.iter().filter(|o| o.pitches.iter().any(|p| p.pitch == pitch)).map(|o| at - o.t);
                if let Some(lean) = own.min_by(|a, b| a.abs().total_cmp(&b.abs())).filter(|lean| lean.abs() <= LEANING) {
                    self.pass.leanings.push(lean);
                }
                // the nearest unclaimed onset this pitch belongs to
                let mut best: Option<(usize, f32)> = None;
                for (i, o) in self.onsets.iter().enumerate() {
                    if o.completed || o.expired {
                        continue;
                    }
                    let dt = at - o.t;
                    if dt.abs() > window {
                        continue;
                    }
                    if !o.pitches.iter().any(|p| p.pitch == pitch && p.hit_at.is_none()) {
                        continue;
                    }
                    let better = best.map(|(_, bd)| dt.abs() < bd.abs()).unwrap_or(true);
                    if better {
                        best = Some((i, dt));
                    }
                }
                match best {
                    Some((i, dt)) => {
                        let o = &mut self.onsets[i];
                        if let Some(p) = o.pitches.iter_mut().find(|p| p.pitch == pitch && p.hit_at.is_none()) {
                            p.hit_at = Some(at);
                        }
                        self.judged.push((o.t, Verdict::Hit));
                        self.pass.count(Verdict::Hit);
                        self.pass.timing_errs.push(dt);
                    }
                    None => {
                        self.judged.push((at, Verdict::Extra));
                        self.pass.count(Verdict::Extra);
                        self.loop_errors += 1;
                    }
                }
            }
        }
    }

    /// a key came up — lengths are judged in the flowing modes
    fn on_release(&mut self, pitch: u8, released_at: f32) {
        if !matches!(self.mode, PracticeMode::Rhythm | PracticeMode::Recital) {
            return;
        }
        // find the struck note this release belongs to: nearest hit onset
        let mut best: Option<f32> = None;
        for o in &self.onsets {
            for p in &o.pitches {
                if p.pitch == pitch && p.hit_at.is_some() {
                    let err = released_at - p.off_t;
                    if err.abs() < 0.5 && best.map(|b| err.abs() < b.abs()).unwrap_or(true) {
                        best = Some(err);
                    }
                }
            }
        }
        if let Some(err) = best {
            self.pass.duration_errs.push(err);
        }
    }

    /// the per-frame heart of melody practice: decide where the music may
    /// flow to. returns the frame the clock should hold at, or u64::MAX
    pub fn melody_hold_seconds(&mut self, position: f32, playing: bool) -> Option<f32> {
        if self.mode != PracticeMode::Melody || !playing {
            self.waiting_on = None;
            return None;
        }
        // complete any onset whose pitches are all freshly struck
        if let Some(i) = self.waiting_on {
            let done = self
                .onsets
                .get(i)
                .map(|o| o.pitches.iter().all(|p| p.hit_at.is_some()))
                .unwrap_or(true);
            if done {
                if let Some(o) = self.onsets.get_mut(i) {
                    o.completed = true;
                }
                self.waiting_on = None;
            }
        }
        // the next moment still unplayed — with a generous grace behind the
        // playhead, because the music can overshoot a note by a blink before
        // the freeze catches it, and a note at the very start is already here
        if self.waiting_on.is_none() {
            self.waiting_on = self
                .onsets
                .iter()
                .position(|o| !o.completed && !o.expired && o.t >= position - 0.25);
        }
        // freeze at the onset, or right here when the onset is already
        // a hair behind us — either way the music waits for your fingers
        self.waiting_on.map(|i| self.onsets[i].t.max(position))
    }

    /// notes whose moment has passed unplayed become misses — only in the
    /// flowing modes, where the music does not wait
    pub fn expire_passed(&mut self, position: f32) {
        // too many wrong strikes in a loop pass and the music turns around
        if self.max_loop_errors > 0 && self.loop_errors >= self.max_loop_errors {
            self.wants_loop_restart = true;
        }
        if !matches!(self.mode, PracticeMode::Rhythm | PracticeMode::Recital) {
            return;
        }
        let window = timing_window(self.mode);
        for o in &mut self.onsets {
            if o.completed || o.expired {
                continue;
            }
            if o.t + window < position {
                o.expired = true;
                for p in &o.pitches {
                    if p.hit_at.is_none() {
                        self.judged.push((o.t, Verdict::Miss));
                        self.pass.count(Verdict::Miss);
                        self.loop_errors += 1;
                    }
                }
                // a chord partly struck is complete enough to move on from
                if o.pitches.iter().all(|p| p.hit_at.is_none()) {
                    o.completed = true;
                }
            } else if o.pitches.iter().all(|p| p.hit_at.is_some()) {
                o.completed = true;
            }
        }
    }

    /// the piece has ended — bank the pass and start a clean one
    pub fn finish_pass(&mut self) {
        if self.pass.hits + self.pass.misses + self.pass.extras == 0 {
            return;
        }
        self.finished = Some(self.pass.clone());
        self.reset_pass();
        // nothing more is asked of you until you go back for it. Otherwise
        // the playhead, still at the end, would mark the whole piece missed
        self.mark_played_until(f32::INFINITY);
    }

    /// your hands are off the keys, whatever the hardware last said
    pub fn release_held(&mut self) {
        self.held.clear();
    }

    /// is every note accounted for — the piece is done
    pub fn complete(&self) -> bool {
        !self.onsets.is_empty() && self.onsets.iter().all(|o| o.completed || o.expired)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::{Note, Score};

    fn score_with(notes: Vec<(f32, f32, u8, Hand)>) -> Score {
        Score {
            notes: notes
                .into_iter()
                .map(|(t, d, p, hand)| Note {
                    t,
                    d,
                    s: d,
                    p,
                    v: 0.8,
                    hand,
                    track: 0,
                    tick_on: 0,
                    tick_off: 0,
                    finger: None,
                    alter: None,
                    soft: false,
                    half: None,
                })
                .collect(),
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
        }
    }

    fn press(pitch: u8, at: f32) -> StampedNote {
        StampedNote { note: InputNote { pitch, vel: 100, on: true }, at }
    }

    #[test]
    fn chord_notes_close_in_time_merge() {
        let mut practice = Practice::new();
        practice.hands = HandChoice::Both;
        // a strummed c major chord across 20ms, then a melody note
        practice.assign(&score_with(vec![
            (1.0, 0.5, 60, Hand::R),
            (1.01, 0.5, 64, Hand::R),
            (1.02, 0.5, 67, Hand::R),
            (2.0, 0.5, 72, Hand::R),
        ]));
        assert_eq!(practice.onsets.len(), 2);
        assert_eq!(practice.onsets[0].pitches.len(), 3);
        assert_eq!(practice.pass.total_notes, 4);
    }

    /// a loop from 1 to 3: C on its first beat, E just before it turns, and a D
    /// right after it that is not part of it
    fn looping(mode: PracticeMode) -> Practice {
        let mut practice = Practice::new();
        practice.mode = mode;
        practice.assign(&score_with(vec![(1.0, 0.5, 60, Hand::R), (2.9, 0.1, 64, Hand::R), (3.0, 0.5, 62, Hand::R)]));
        practice.mark_played_until(1.0);
        practice.melody_hold_seconds(2.5, true);
        practice
    }
    const LOOP: (f32, f32) = (1.0, 3.0);

    #[test]
    fn the_last_note_of_a_loop_counts_once() {
        let mut practice = looping(PracticeMode::Rhythm);
        practice.handle_near_turn(press(64, 2.92), LOOP);
        assert_eq!((practice.pass.hits, practice.pass.extras), (1, 0));
        practice.go_round(1.0);
        assert_eq!((practice.pass.hits, practice.pass.extras), (0, 0));
    }

    #[test]
    fn a_wrong_key_ends_the_run_but_not_the_longest() {
        let mut pass = PassScore { total_notes: 6, ..Default::default() };
        [Verdict::Hit, Verdict::Hit, Verdict::Hit, Verdict::Extra, Verdict::Hit].map(|v| pass.count(v));
        assert_eq!((pass.run, pass.longest_run, pass.hits, pass.extras), (1, 3, 4, 1));
        assert!(!pass.whole());
        [Verdict::Miss, Verdict::Hit].map(|v| pass.count(v));
        assert!(pass.whole() && pass.run == 1);
    }

    #[test]
    fn a_lap_is_judged_to_its_very_end() {
        // the E a tenth before the turn is still within reach of a late key,
        // but the lap is over: it was missed
        let mut practice = looping(PracticeMode::Rhythm);
        practice.handle_input(&[press(60, 1.02)]);
        practice.expire_passed(2.99);
        assert_eq!(practice.pass.misses, 0);
        let lap = practice.end_lap(3.0).unwrap();
        assert_eq!((lap.hits, lap.misses, lap.clean()), (1, 1, false));
        practice.go_round(1.0);
        // and what was judged is still there to be read, once
        assert_eq!(practice.take_judged(), [(1.0, Verdict::Hit), (2.9, Verdict::Miss)]);
        assert!(practice.take_judged().is_empty());

        practice.handle_input(&[press(60, 1.0), press(64, 2.9)]);
        assert!(practice.end_lap(3.0).unwrap().clean());
        // nobody judges where you only watch
        assert!(looping(PracticeMode::Watch).end_lap(3.0).is_none());
    }

    #[test]
    fn a_key_pressed_early_for_the_next_lap_counts_there() {
        for mode in [PracticeMode::Rhythm, PracticeMode::Recital, PracticeMode::Melody] {
            let mut practice = looping(mode);
            practice.handle_near_turn(press(64, 2.9), LOOP);
            practice.melody_hold_seconds(2.92, true);
            practice.handle_near_turn(press(60, 2.95), LOOP);
            // not a mistake in this lap
            assert_eq!((practice.pass.hits, practice.pass.extras, practice.held_pitches().len()), (1, 0, 2));
            practice.go_round(1.0);
            assert_eq!((practice.pass.hits, practice.pass.extras), (1, 0), "{mode:?}");
        }
    }

    #[test]
    fn a_key_let_go_before_the_loop_turns_is_not_left_down() {
        let mut practice = looping(PracticeMode::Rhythm);
        practice.handle_near_turn(press(60, 2.9), LOOP);
        practice.handle_near_turn(StampedNote { note: InputNote { pitch: 60, vel: 0, on: false }, at: 2.97 }, LOOP);
        practice.go_round(1.0);
        assert!(practice.held_pitches().is_empty());
        assert_eq!(practice.pass.hits, 1);
    }

    #[test]
    fn the_note_after_a_loop_is_not_part_of_it() {
        let mut practice = looping(PracticeMode::Rhythm);
        practice.handle_near_turn(press(62, 2.98), LOOP);
        assert_eq!((practice.pass.hits, practice.pass.extras), (0, 0));
        practice.go_round(1.0);
        assert_eq!((practice.pass.hits, practice.pass.extras), (0, 1));
    }

    #[test]
    fn hands_filter_the_assignment() {
        let mut practice = Practice::new();
        practice.hands = HandChoice::Right;
        practice.assign(&score_with(vec![
            (1.0, 0.5, 60, Hand::R),
            (1.0, 0.5, 40, Hand::L),
        ]));
        assert_eq!(practice.pass.total_notes, 1);
        // the sequencer plays the left hand for you
        assert_eq!(HandChoice::Right.auto_hands(), (true, false));
        assert_eq!(HandChoice::Both.auto_hands(), (false, false));
    }

    #[test]
    fn melody_waits_then_completes() {
        let mut practice = Practice::new();
        practice.mode = PracticeMode::Melody;
        practice.assign(&score_with(vec![(1.0, 0.5, 60, Hand::R), (1.0, 0.5, 64, Hand::R)]));
        // the music arrives at the chord
        let hold = practice.melody_hold_seconds(0.99, true);
        assert_eq!(hold, Some(1.0));
        // one key down — not yet complete; the freeze sits where the music is
        practice.handle_input(&[press(60, 1.02)]);
        let hold = practice.melody_hold_seconds(1.02, true);
        assert_eq!(hold, Some(1.02));
        // both keys down — the moment completes and the hold lifts
        practice.handle_input(&[press(64, 1.05)]);
        let hold = practice.melody_hold_seconds(1.05, true);
        assert_eq!(hold, None);
        assert_eq!(practice.pass.hits, 2);
    }

    #[test]
    fn melody_catches_a_note_the_music_overshot() {
        let mut practice = Practice::new();
        practice.mode = PracticeMode::Melody;
        practice.assign(&score_with(vec![(0.0, 0.5, 60, Hand::R)]));
        // the playhead is already a blink past the note — the freeze still
        // catches it, and a press now counts
        let hold = practice.melody_hold_seconds(0.18, true);
        assert_eq!(hold, Some(0.18));
        assert_eq!(practice.waiting_on, Some(0));
        practice.handle_input(&[press(60, 0.19)]);
        assert_eq!(practice.pass.hits, 1);
        assert_eq!(practice.pass.extras, 0);
    }

    #[test]
    fn melody_rejects_notes_played_early() {
        let mut practice = Practice::new();
        practice.mode = PracticeMode::Melody;
        practice.assign(&score_with(vec![(1.0, 0.5, 60, Hand::R)]));
        practice.melody_hold_seconds(1.0, true);
        // a press stamped before the onset cannot count
        practice.handle_input(&[press(60, 0.8)]);
        assert_eq!(practice.pass.hits, 0);
        assert_eq!(practice.pass.extras, 1);
    }

    #[test]
    fn rhythm_scores_timing() {
        let mut practice = Practice::new();
        practice.mode = PracticeMode::Rhythm;
        practice.assign(&score_with(vec![(1.0, 0.5, 60, Hand::R)]));
        // strike 60ms late — inside the rhythm window
        practice.handle_input(&[press(60, 1.06)]);
        assert_eq!(practice.pass.hits, 1);
        assert!((practice.pass.timing_errs[0] - 0.06).abs() < 0.001);
        // a strike with no note near it is an extra
        practice.handle_input(&[press(72, 3.0)]);
        assert_eq!(practice.pass.extras, 1);
    }

    #[test]
    fn keys_that_are_all_late_say_by_how_much() {
        let notes = |n: usize| (0..n).map(|i| (1.0 + i as f32, 0.5, 60 + (i % 5) as u8, Hand::R)).collect::<Vec<_>>();
        let leaning = |n: usize, late: fn(usize) -> f32| {
            let mut practice = Practice::new();
            practice.mode = PracticeMode::Rhythm;
            practice.assign(&score_with(notes(n)));
            for i in 0..n {
                let at = 1.0 + i as f32 + late(i);
                practice.expire_passed(at);
                practice.handle_input(&[press(60 + (i % 5) as u8, at)]);
            }
            (practice.pass.hits, practice.pass.leaning())
        };
        // too late for any of them to count, and told all the same
        let (hits, late) = leaning(16, |i| 0.24 + (i % 3) as f32 * 0.01);
        assert_eq!(hits, 0);
        assert!((late.unwrap() - 0.25).abs() < 0.011, "{late:?}");
        let (_, early) = leaning(16, |_| -0.04);
        assert!((early.unwrap() + 0.04).abs() < 0.001);
        // a few keys prove nothing, nor do some early and some late
        assert_eq!(leaning(8, |_| 0.1).1, None);
        assert_eq!(leaning(16, |i| if i % 2 == 0 { -0.12 } else { 0.12 }).1, None);
    }

    #[test]
    fn rhythm_marks_expired_notes_missed() {
        let mut practice = Practice::new();
        practice.mode = PracticeMode::Rhythm;
        practice.assign(&score_with(vec![(1.0, 0.5, 60, Hand::R)]));
        // time flows well past the window with no press
        practice.expire_passed(1.5);
        assert_eq!(practice.pass.misses, 1);
        assert!((practice.pass.accuracy() - 0.0).abs() < 0.001);
    }

    #[test]
    fn melody_ignores_strays_before_the_wait() {
        let mut practice = Practice::new();
        practice.mode = PracticeMode::Melody;
        practice.assign(&score_with(vec![(1.0, 0.5, 60, Hand::R)]));
        // a press while nothing is waiting is neither hit nor error
        practice.handle_input(&[press(60, 0.2)]);
        assert_eq!(practice.pass.hits, 0);
        assert_eq!(practice.pass.extras, 0);
    }

    #[test]
    fn melody_forgives_a_hair_early() {
        // playing along in time means landing a few hundredths either side
        let mut practice = Practice::new();
        practice.mode = PracticeMode::Melody;
        practice.assign(&score_with(vec![(1.0, 0.5, 60, Hand::R), (2.0, 0.5, 62, Hand::R)]));
        practice.melody_hold_seconds(0.94, true);
        practice.handle_input(&[press(60, 0.94)]);
        assert_eq!((practice.pass.hits, practice.pass.extras), (1, 0));
        assert_eq!(practice.melody_hold_seconds(0.95, true), Some(2.0), "and the music flows on");
    }

    #[test]
    fn wrong_keys_turn_a_loop_around_in_melody_too() {
        let mut practice = Practice::new();
        practice.mode = PracticeMode::Melody;
        practice.max_loop_errors = 2;
        practice.assign(&score_with(vec![(1.0, 0.5, 60, Hand::R)]));
        practice.melody_hold_seconds(1.0, true);
        practice.handle_input(&[press(61, 1.0), press(62, 1.0)]);
        practice.expire_passed(1.0);
        assert!(practice.wants_loop_restart);
    }

    #[test]
    fn a_loop_asks_only_for_notes_inside_it() {
        let mut practice = Practice::new();
        practice.mode = PracticeMode::Melody;
        practice.assign(&score_with(vec![(1.9, 0.1, 60, Hand::R), (2.0, 0.5, 62, Hand::R)]));
        practice.mark_played_until(2.0);
        practice.melody_hold_seconds(2.0, true);
        assert_eq!(practice.expected_pitches(2.0), vec![62]);
    }

    #[test]
    fn you_are_graded_on_what_you_played() {
        // one clean page of a long piece is not a failure…
        let page = PassScore { total_notes: 400, hits: 40, ..Default::default() };
        assert_eq!(page.grade(), "S");
        // …and hitting everything by pressing every key is not a triumph
        let mash = PassScore { total_notes: 100, hits: 100, extras: 300, ..Default::default() };
        assert_eq!(mash.grade(), "F");
        assert_eq!(PassScore { total_notes: 9, ..Default::default() }.grade(), "—");
    }

    #[test]
    fn a_finished_piece_is_not_failed_afterwards() {
        let mut practice = Practice::new();
        practice.mode = PracticeMode::Rhythm;
        practice.assign(&score_with(vec![(1.0, 0.5, 60, Hand::R)]));
        practice.handle_input(&[press(60, 1.0)]);
        practice.finish_pass();
        assert_eq!(practice.finished.take().unwrap().hits, 1);
        practice.expire_passed(10.0); // the playhead is still at the end
        assert_eq!(practice.pass.misses, 0);
    }

    #[test]
    fn grades_follow_accuracy() {
        let grade = |hits| PassScore { total_notes: 100, hits, misses: 100 - hits, ..Default::default() }.grade();
        assert_eq!((grade(95), grade(98), grade(55)), ("A", "S", "D"));
    }
}
