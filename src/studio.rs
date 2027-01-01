//! The Studio: songs of your own, and the one on the workbench. Whatever is
//! done to it is one step that can be undone, whoever does it: you with the
//! mouse, a recording, or an extension.

pub mod lanes;
pub mod page;
pub mod patterns;
pub mod shelf;
pub mod side;
pub mod song;
mod written;

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use self::song::{Bar, Clip, Song, Taken, Tick, Times};
use crate::chords::{chords_of, Chord, Key, Sounding};
use crate::i18n::say;
use crate::extension::config_dir;
use crate::midi::Score;
use crate::store;

/// so many steps can be undone
const STEPS: usize = 200;

/// what is chosen on the page: one sort of thing at a time
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Picked {
    #[default]
    Nothing,
    Notes(BTreeSet<u32>),
    /// from here to there, whatever is in it
    Stretch(Tick, Tick),
    /// the chord that begins here
    Chord(Tick),
    /// a part by its number
    Part(usize),
}

/// a chord as it is written over the notes
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sung {
    pub at: Tick,
    pub until: Tick,
    /// none where nothing sounds
    pub chord: Option<Chord>,
    /// you said so. The others are heard in the notes
    pub yours: bool,
    /// the key it stands in: music goes to another one for a while, whatever
    /// the key of the whole song is
    pub key: Key,
}

/// everything that is worked out from a song, once after each change
pub struct Seen {
    pub times: Times,
    pub bars: Vec<Bar>,
    pub score: Score,
    pub chords: Vec<Sung>,
}

impl Seen {
    fn of(song: &Song) -> Seen {
        let (times, bars, score) = (song.times(), song.bars(), song.score());
        let chords = chords_in(song, &times, &bars, &score);
        Seen { times, bars, score, chords }
    }
}

fn chords_in(song: &Song, times: &Times, bars: &[Bar], score: &Score) -> Vec<Sung> {
    let notes: Vec<Sounding> = score.notes.iter().map(|n| Sounding { at: n.t, length: n.d, pitch: n.p, velocity: n.v }).collect();
    let beats: Vec<Tick> = bars.iter().flat_map(|bar| (0..bar.beats()).map(move |i| bar.at + bar.length * i / bar.beats())).collect();
    let starts: BTreeSet<Tick> = bars.iter().map(|b| b.at).collect();
    let moments: Vec<(f32, bool)> = beats.iter().map(|at| (times.seconds(*at), starts.contains(at))).collect();
    let heard = chords_of(&notes, &moments, score.duration, &song.key);
    let ends = |i: usize| heard.get(i + 1).map_or(song.end, |(beat, _)| beats[*beat]);
    let mut out: Vec<Sung> = heard.iter().enumerate().map(|(i, (beat, chord))| Sung { at: beats[*beat], until: ends(i), chord: *chord, yours: false, key: song.key }).collect();
    // what you said goes over what is heard
    for span in &song.chords {
        let (at, until) = (span.at, span.until.min(song.end));
        out = out.into_iter().flat_map(|s| [Sung { until: s.until.min(at), ..s }, Sung { at: s.at.max(until), ..s }]).filter(|s| s.until > s.at).collect();
        out.push(Sung { at, until, chord: Some(span.chord), yours: true, key: song.key });
    }
    out.sort_by_key(|s| s.at);
    let keys = keys_in(song, times, bars, &notes);
    out.iter_mut().for_each(|s| s.key = keys[keys.partition_point(|(at, _)| *at <= s.at).max(1) - 1].1);
    out
}

/// The key of every few bars, from what sounds around them. It takes notes from
/// outside to leave that of the song, or the one before.
fn keys_in(song: &Song, times: &Times, bars: &[Bar], notes: &[Sounding]) -> Vec<(Tick, Key)> {
    const FEW: usize = 4;
    let mut keys: Vec<(Tick, Key)> = vec![(0, song.key)];
    for first in (0..bars.len()).step_by(FEW) {
        let moment = |i: usize| bars.get(i).map_or(f32::MAX, |b| times.seconds(b.at));
        let (from, to) = (moment(first.saturating_sub(FEW)), moment(first + FEW * 2));
        let near = &notes[notes.partition_point(|n| n.at < from)..notes.partition_point(|n| n.at < to)];
        let last = keys[keys.len() - 1].1;
        let key = if near.is_empty() || last.holds(near) && !song.key.holds(near) {
            last
        } else if song.key.holds(near) {
            song.key
        } else {
            Key::likely(near, &|key| if *key == song.key { 0.1 } else { 0.0 } + if *key == last { 0.08 } else { 0.0 })
        };
        if key != last {
            keys.push((bars[first].at, key));
        }
    }
    keys
}

/// the song on the workbench
pub struct Work {
    pub id: String,
    song: Song,
    seen: Seen,
    pub picked: Picked,
    /// goes round and round there
    pub looped: Option<(Tick, Tick)>,
    /// how it was before each step, and what the step was
    past: Vec<(String, Song)>,
    future: Vec<(String, Song)>,
    /// as it was when you took hold of something in it
    held: Option<Song>,
    /// goes up with every step
    pub version: u32,
    /// something isn't on disk yet
    pub unsaved: bool,
}

/// what a step in the Studio is called where Undo and Redo speak of it.
/// The history keeps its stable English name; this translates only for reading.
pub(crate) fn undo_step(name: &str) -> &str {
    match name {
        "Add a bar" => crate::say_ctx!("studio undo", "Add a bar"),
        "Add a note" => crate::say_ctx!("studio undo", "Add a note"),
        "Bars once more" => crate::say_ctx!("studio undo", "Bars once more"),
        "Beats in a bar" => crate::say_ctx!("studio undo", "Beats in a bar"),
        "Change" => crate::say_ctx!("studio undo", "Change"),
        "Change a chord" => crate::say_ctx!("studio undo", "Change a chord"),
        "Chords" => crate::say_ctx!("studio undo", "Chords"),
        "Copy notes" => crate::say_ctx!("studio undo", "Copy notes"),
        "Cut" => crate::say_ctx!("studio undo", "Cut"),
        "Delete" => crate::say_ctx!("studio undo", "Delete"),
        "Everything down" => crate::say_ctx!("studio undo", "Everything down"),
        "Everything up" => crate::say_ctx!("studio undo", "Everything up"),
        "Forget a chord" => crate::say_ctx!("studio undo", "Forget a chord"),
        "Key" => crate::say_ctx!("studio undo", "Key"),
        "Length" => crate::say_ctx!("studio undo", "Length"),
        "Lift the pedal" => crate::say_ctx!("studio undo", "Lift the pedal"),
        "Loosen" => crate::say_ctx!("studio undo", "Loosen"),
        "Loudness" => crate::say_ctx!("studio undo", "Loudness"),
        "Make a part" => crate::say_ctx!("studio undo", "Make a part"),
        "Make room" => crate::say_ctx!("studio undo", "Make room"),
        "Move a chord" => crate::say_ctx!("studio undo", "Move a chord"),
        "Move a part" => crate::say_ctx!("studio undo", "Move a part"),
        "Move notes" => crate::say_ctx!("studio undo", "Move notes"),
        "Name a part" => crate::say_ctx!("studio undo", "Name a part"),
        "Other bars" => crate::say_ctx!("studio undo", "Other bars"),
        "Notes once more" => crate::say_ctx!("studio undo", "Notes once more"),
        "Other hand" => crate::say_ctx!("studio undo", "Other hand"),
        "Part once more" => crate::say_ctx!("studio undo", "Part once more"),
        "Paste" => crate::say_ctx!("studio undo", "Paste"),
        "Pattern" => crate::say_ctx!("studio undo", "Pattern"),
        "Pedal" => crate::say_ctx!("studio undo", "Pedal"),
        "Recording" => crate::say_ctx!("studio undo", "Recording"),
        "Remove a note" => crate::say_ctx!("studio undo", "Remove a note"),
        "Rename" => crate::say_ctx!("studio undo", "Rename"),
        "Straighten" => crate::say_ctx!("studio undo", "Straighten"),
        "Stretch notes" => crate::say_ctx!("studio undo", "Stretch notes"),
        "Take a bar off" => crate::say_ctx!("studio undo", "Take a bar off"),
        "Take a name off" => crate::say_ctx!("studio undo", "Take a name off"),
        "Take bars out" => crate::say_ctx!("studio undo", "Take bars out"),
        "Tempo" => crate::say_ctx!("studio undo", "Tempo"),
        other => other,
    }
}

impl Work {
    pub fn new(id: String, song: Song) -> Work {
        let seen = Seen::of(&song);
        Work { id, song, seen, picked: Picked::Nothing, looped: None, past: Vec::new(), future: Vec::new(), held: None, version: 0, unsaved: false }
    }

    /// as it is right now, also while something in it is being dragged
    pub fn song(&self) -> &Song {
        &self.song
    }

    /// what follows from it as it was after the last step
    pub fn seen(&self) -> &Seen {
        &self.seen
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    /// Do one thing to it. False if that changed nothing.
    pub fn change(&mut self, name: &str, what: impl FnOnce(&mut Song)) -> bool {
        self.drag(what);
        self.let_go(name)
    }

    /// While something is dragged: do this to the song as it was when you took
    /// hold of it. It isn't heard until you let go.
    pub fn drag(&mut self, what: impl FnOnce(&mut Song)) {
        self.song = self.held.get_or_insert_with(|| self.song.clone()).clone();
        what(&mut self.song);
    }

    /// what was dragged stays where it is now, and that was one step
    pub fn let_go(&mut self, name: &str) -> bool {
        let Some(before) = self.held.take() else { return false };
        self.song.tidy();
        if self.song == before {
            return false;
        }
        self.past.push((name.into(), before));
        if self.past.len() > STEPS {
            self.past.remove(0);
        }
        self.future.clear();
        self.settle();
        true
    }

    /// it goes back to where it was
    pub fn put_back(&mut self) {
        if let Some(before) = self.held.take() {
            self.song = before;
        }
    }

    /// what the next undo takes back
    pub fn undoes(&self) -> Option<&str> {
        self.past.last().map(|(name, _)| name.as_str())
    }

    pub fn redoes(&self) -> Option<&str> {
        self.future.last().map(|(name, _)| name.as_str())
    }

    pub fn undo(&mut self) -> bool {
        self.put_back();
        let Some((name, before)) = self.past.pop() else { return false };
        self.future.push((name, std::mem::replace(&mut self.song, before)));
        self.settle();
        true
    }

    pub fn redo(&mut self) -> bool {
        self.put_back();
        let Some((name, after)) = self.future.pop() else { return false };
        self.past.push((name, std::mem::replace(&mut self.song, after)));
        self.settle();
        true
    }

    /// everything that follows from the song is worked out again
    fn settle(&mut self) {
        self.seen = Seen::of(&self.song);
        self.version += 1;
        self.unsaved = true;
        let end = self.song.end;
        self.picked = match std::mem::take(&mut self.picked) {
            Picked::Notes(mut ids) => {
                ids.retain(|id| self.song.note(*id).is_some());
                if ids.is_empty() { Picked::Nothing } else { Picked::Notes(ids) }
            }
            Picked::Stretch(from, to) if from < end => Picked::Stretch(from, to.min(end)),
            Picked::Chord(at) => self.sung_at(at).map_or(Picked::Nothing, |s| Picked::Chord(s.at)),
            Picked::Part(i) if i < self.song.parts.len() => Picked::Part(i),
            _ => Picked::Nothing,
        };
        self.looped = self.looped.filter(|(from, _)| *from < end).map(|(from, to)| (from, to.min(end)));
    }

    // ---- what is chosen ----

    /// the notes that are chosen, or that lie in what is
    pub fn chosen(&self) -> BTreeSet<u32> {
        if let Picked::Notes(ids) = &self.picked {
            return ids.clone();
        }
        let Some((from, to)) = self.stretch() else { return BTreeSet::new() };
        self.song.notes.iter().filter(|n| (from..to).contains(&n.at)).map(|n| n.id).collect()
    }

    /// from where to where that reaches
    pub fn stretch(&self) -> Option<(Tick, Tick)> {
        match &self.picked {
            Picked::Nothing => None,
            Picked::Notes(ids) => {
                let notes = || self.song.notes.iter().filter(|n| ids.contains(&n.id));
                Some((notes().map(|n| n.at).min()?, notes().map(|n| n.end()).max()?))
            }
            Picked::Stretch(from, to) => Some((*from, *to)),
            Picked::Chord(at) => self.sung_at(*at).map(|s| (s.at, s.until)),
            Picked::Part(i) => self.song.part(*i),
        }
    }

    pub fn sung_at(&self, at: Tick) -> Option<&Sung> {
        self.seen.chords.iter().find(|s| (s.at..s.until).contains(&at))
    }

    /// what is chosen, to put it somewhere else
    pub fn copied(&self) -> Option<Clip> {
        let Picked::Notes(ids) = &self.picked else {
            let (from, to) = self.stretch()?;
            return Some(self.song.copy(from, to));
        };
        // notes alone keep their place in the bar, so that they are put into
        // another one at the same place
        let (first, last) = self.stretch()?;
        let from = self.song.bar_at(first).at;
        let mut clip = self.song.copy(from, last);
        clip.only(&|id| ids.contains(&id));
        Some(clip)
    }
}

impl Work {
    /// Notes go. Of a stretch only what sounds in it does, and the time stays;
    /// a part goes with its time.
    pub fn remove_picked(&mut self, name: &str) {
        match self.picked.clone() {
            Picked::Nothing => {}
            Picked::Notes(ids) => _ = self.change(name, |song| song.remove(&ids)),
            Picked::Part(i) if self.song.parts.len() > 1 => _ = self.change(name, |song| song.remove_part(i)),
            _ => {
                let Some((from, to)) = self.stretch() else { return };
                self.change(name, |song| {
                    song.clear(from, to);
                    song.forget_chords(from, to);
                });
            }
        }
    }

    /// Put what was copied there, over what there is: notes at the place in
    /// the bar they were at, and bars from the bar on that is there.
    pub fn paste(&mut self, at: Tick, clip: &Clip) {
        let at = self.song.bar_at(at).at;
        let mut ids = BTreeSet::new();
        self.change("Paste", |song| {
            ids = song.lay(at, clip);
            clip.name_chords(song, at);
        });
        ids.retain(|id| self.song.note(*id).is_some());
        if !ids.is_empty() {
            self.picked = Picked::Notes(ids);
        }
    }

    /// The same once more, right after itself. Bars and parts make room for it;
    /// notes are laid over what comes next.
    pub fn duplicate(&mut self) {
        let Some((from, to)) = self.stretch() else { return };
        match self.picked.clone() {
            Picked::Nothing => {}
            Picked::Part(i) => {
                self.change("Part once more", |song| song.repeat_part(i));
                self.picked = Picked::Part(i + 1);
            }
            Picked::Notes(_) => {
                let Some(clip) = self.copied() else { return };
                // on the same beat, as soon as they are over
                let bar = self.song.bar_at(from);
                let beat = bar.length / bar.beats();
                let long = (to - from + beat - 1) / beat * beat;
                let by = if long > bar.length / 2 { (long + bar.length - 1) / bar.length * bar.length } else { long };
                let mut ids = BTreeSet::new();
                self.change("Notes once more", |song| ids = song.lay(bar.at + by, &clip));
                ids.retain(|id| self.song.note(*id).is_some());
                self.picked = Picked::Notes(ids);
            }
            _ => {
                let mut clip = self.song.copy(from, to);
                clip.nameless();
                self.change("Bars once more", |song| song.insert(to, &clip));
                self.picked = Picked::Stretch(to, to + to - from);
            }
        }
    }
}

// ---- where songs are kept ----

/// a song in the list
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub seconds: f32,
    pub bars: usize,
    pub changed: f64,
}

#[derive(Serialize, Deserialize)]
struct Kept {
    /// when it was worked on last
    changed: f64,
    song: Song,
}

fn folder() -> PathBuf {
    config_dir().join("studio")
}

fn file_of(id: &str) -> PathBuf {
    folder().join(format!("{id}.json"))
}

fn read(id: &str) -> Result<Kept, String> {
    let text = std::fs::read_to_string(file_of(id)).map_err(|_| say("That song isn't there any more").to_string())?;
    let kept: Kept = serde_json::from_str(&text).map_err(|_| say("That song couldn't be read. Its file is still where it was").to_string())?;
    Ok(Kept { song: kept.song.read(), ..kept })
}

/// what is being recorded
pub struct Recording {
    /// how much of what you played has been taken up
    pub heard: usize,
    pub taken: Taken,
    /// where it began
    pub from: Tick,
    /// the clicks were off before
    pub clicks: bool,
}

#[derive(Default)]
pub struct Studio {
    pub work: Option<Work>,
    /// all of them, the one you worked on last at the top
    songs: Vec<Entry>,
    looked: bool,
    pub recording: Option<Recording>,
    /// what was cut or copied
    pub clip: Option<Clip>,
    /// the step the sound has heard of
    pub sounding: u32,
    /// when the last step was
    pub changed: f64,
    /// what was chosen in the menu for things to snap to
    pub snap: Option<usize>,
    /// the pattern that is being heard, and until when
    pub trying: Option<(String, f64)>,
    /// one that was just saved and has no name of its own yet
    pub fresh: Option<String>,
}

impl Studio {
    fn entry(id: &str, song: &Song, changed: f64) -> Entry {
        Entry { id: id.into(), title: song.title.clone(), seconds: song.times().seconds(song.end), bars: song.bars().len(), changed }
    }

    /// the songs there are; read from disk once
    pub fn songs(&mut self) -> &[Entry] {
        if !std::mem::replace(&mut self.looked, true) {
            let files = std::fs::read_dir(folder()).into_iter().flatten().flatten().map(|e| e.path());
            let ids = files.filter(|p| p.extension().is_some_and(|e| e == "json")).filter_map(|p| Some(p.file_stem()?.to_str()?.to_string()));
            self.songs = ids.filter_map(|id| read(&id).ok().map(|kept| Studio::entry(&id, &kept.song, kept.changed))).collect();
            self.sort();
        }
        &self.songs
    }

    fn sort(&mut self) {
        self.songs.sort_by(|a, b| b.changed.total_cmp(&a.changed).then_with(|| a.id.cmp(&b.id)));
    }

    pub fn read(&self, id: &str) -> Result<Song, String> {
        // the one on the workbench may be ahead of its file
        if let Some(work) = self.work.as_ref().filter(|w| w.id == id) {
            return Ok(work.song().clone());
        }
        read(id).map(|kept| kept.song)
    }

    /// Write a song down. Returns why not, if it can't be.
    pub fn keep(&mut self, id: &str, song: &Song, now: f64) {
        self.songs();
        let _ = std::fs::create_dir_all(folder());
        store::save_small(&file_of(id), &Kept { changed: now, song: song.clone() });
        self.songs.retain(|e| e.id != id);
        self.songs.push(Studio::entry(id, song, now));
        self.sort();
    }

    /// what the next song is called on disk
    pub fn new_id(&mut self, now: f64) -> String {
        self.songs();
        let first = (now * 1000.0) as u64;
        (first..).map(|n| n.to_string()).find(|id| !file_of(id).exists()).unwrap_or_default()
    }

    /// a name that no other song has
    pub fn free_title(&mut self, title: &str) -> String {
        let taken: BTreeSet<String> = self.songs().iter().map(|e| e.title.clone()).collect();
        let more = (2..).map(|n| format!("{title} {n}"));
        std::iter::once(title.to_string()).chain(more).find(|t| !taken.contains(t)).unwrap_or_default()
    }

    pub fn remove(&mut self, id: &str) {
        self.songs();
        self.work = self.work.take().filter(|w| w.id != id);
        // for whoever wants it back after all
        let _ = std::fs::rename(file_of(id), folder().join(format!("{id}.removed")));
        self.songs.retain(|e| e.id != id);
    }

    pub fn put_back(&mut self, id: &str) {
        let _ = std::fs::rename(folder().join(format!("{id}.removed")), file_of(id));
        self.looked = false;
    }

    /// what was removed the time before is gone for good
    pub fn forget_removed(&self) {
        let files = std::fs::read_dir(folder()).into_iter().flatten().flatten().map(|e| e.path());
        files.filter(|p| p.extension().is_some_and(|e| e == "removed")).for_each(|p| _ = std::fs::remove_file(p));
    }
}

/// How fast somebody played who had no metronome, in quarters a minute, from
/// when the notes began.
pub fn tempo_of(starts: &[f32]) -> f32 {
    // notes struck together count once
    let mut moments: Vec<f32> = Vec::new();
    for at in starts {
        if moments.last().is_none_or(|last| at - last > 0.05) {
            moments.push(*at);
        }
    }
    let mut best = (f32::MIN, 100.0);
    for bpm in (50..=180).map(|b| b as f32) {
        let beat = 60.0 / bpm;
        let mut fits = 0.0;
        for (i, a) in moments.iter().enumerate() {
            // over a few beats only: nobody keeps the same time for long
            for b in moments[i + 1..].iter().take_while(|b| **b - a < beat * 4.2) {
                let beats = (b - a) / beat;
                let at = |per: f32| (std::f32::consts::TAU * beats * per).cos();
                fits += 0.5 * at(1.0) + at(2.0);
            }
        }
        // most music is neither very slow nor very fast
        let usual = (-((bpm / 95.0).log2() / 0.5).powi(2) / 2.0).exp();
        let score = if fits > 0.0 { fits * usual } else { fits };
        if score > best.0 {
            best = (score, bpm);
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::Hand;
    use crate::studio::song::QUARTER;

    fn work() -> Work {
        let mut song = Song::new("Test", 120.0, (4, 2), 2);
        for (i, chord) in [[48, 64, 67], [53, 65, 69]].iter().enumerate() {
            chord.iter().for_each(|p| _ = song.add(i as Tick * QUARTER * 4, QUARTER * 4, *p, 80, if *p < 60 { Hand::L } else { Hand::R }));
        }
        song.tidy();
        Work::new("1".into(), song)
    }

    #[test]
    fn every_change_can_be_undone() {
        let mut work = work();
        let before = work.song().clone();
        assert!(!work.change("Nothing", |_| {}));
        assert!(work.change("Louder", |s| s.louder(&BTreeSet::new(), 10)));
        // while it is dragged each move begins from where it was
        for by in [1, 2, 3] {
            work.drag(|s| s.shift(&BTreeSet::from([1]), 0, by));
        }
        assert_eq!((work.song().note(1).unwrap().pitch, work.seen().score.notes[0].p), (51, 48));
        assert!(work.let_go("Move"));
        assert_eq!((work.undoes(), work.version, work.seen().score.notes[0].p), (Some("Move"), 2, 51));
        assert!(work.undo() && work.undo() && !work.undo());
        assert_eq!(*work.song(), before);
        assert!(work.redo() && work.redo() && !work.redo());
        assert_eq!(work.song().note(1).unwrap().pitch, 51);
        work.drag(|s| s.shift(&BTreeSet::from([1]), 0, 9));
        work.put_back();
        assert_eq!((work.song().note(1).unwrap().pitch, work.redoes()), (51, None));
    }

    #[test]
    fn chords_are_heard_and_yours_go_first() {
        let mut work = work();
        let read = |w: &Work| w.seen().chords.iter().map(|s| (s.at / QUARTER, s.chord.map(|c| c.short(&crate::chords::MIXED)).unwrap_or_default(), s.yours)).collect::<Vec<_>>();
        assert_eq!(read(&work), [(0, "C".into(), false), (4, "F".into(), false)]);
        let g = Chord::read("G").unwrap();
        work.change("Chord", |s| s.name_chord(QUARTER * 2, QUARTER * 4, g));
        assert_eq!(read(&work), [(0, "C".into(), false), (2, "G".into(), true), (4, "F".into(), false)]);
        work.picked = Picked::Chord(QUARTER * 2);
        assert_eq!(work.stretch(), Some((QUARTER * 2, QUARTER * 4)));
        work.undo();
        assert_eq!(work.picked, Picked::Chord(0), "the chord that is there now");
    }

    #[test]
    fn songs_are_kept_and_come_back() {
        let mut studio = Studio::default();
        let _ = std::fs::remove_dir_all(folder());
        let work = work();
        let id = studio.new_id(12.0);
        studio.keep(&id, work.song(), 12.0);
        assert_ne!(studio.new_id(12.0), id);
        assert_eq!(studio.free_title("Test"), "Test 2");
        let mut later = Studio::default();
        assert_eq!(later.songs(), studio.songs());
        assert_eq!(later.read(&id).unwrap().notes, work.song().notes);
        later.remove(&id);
        assert!(later.songs().is_empty() && later.read(&id).is_err());
        later.put_back(&id);
        assert_eq!(later.songs().len(), 1);
    }

    #[test]
    fn the_beat_is_found_in_the_playing() {
        // eighths and quarters, never quite in time
        for bpm in [66.0f32, 84.0, 100.0, 128.0] {
            let mut at = 0.0;
            let steps = [1.0, 1.0, 0.5, 0.5, 1.0, 2.0, 0.5, 0.5, 1.0, 1.0, 0.5, 0.5];
            let starts: Vec<f32> = steps.iter().cycle().take(48).enumerate().map(|(i, step)| {
                let now = at + ((i * 7 % 5) as f32 - 2.0) * 0.006;
                at += step * 60.0 / bpm;
                now
            }).collect();
            let found = tempo_of(&starts);
            assert!((found - bpm).abs() < 2.5, "{bpm} was taken for {found}");
        }
        assert_eq!(tempo_of(&[1.0]), tempo_of(&[]));
    }

    #[test]
    fn a_song_that_goes_to_another_key() {
        let mut song = Song::new("", 120.0, (4, 2), 32);
        song.key = Key::C;
        for bar in 0..32 {
            // the first half in C, the second in E
            let up = if bar < 16 { 0 } else { 4 };
            let triad = [[60, 64, 67], [65, 69, 72], [67, 71, 74], [60, 64, 67]][bar as usize % 4];
            triad.iter().for_each(|p| _ = song.add(bar * QUARTER * 4, QUARTER * 4, p + up, 80, Hand::R));
        }
        song.tidy();
        let work = Work::new("1".into(), song);
        let key_at = |bar: Tick| work.sung_at(bar * QUARTER * 4).unwrap().key;
        assert_eq!((key_at(2), key_at(28)), (Key::C, Key { tonic: 4, minor: false }));
    }

    #[test]
    fn once_more_and_somewhere_else() {
        let mut work = work();
        let bar = QUARTER * 4;
        work.picked = Picked::Stretch(0, bar);
        let clip = work.copied().unwrap();
        work.duplicate();
        assert_eq!((work.song().end, work.song().notes.len(), work.picked.clone()), (bar * 3, 9, Picked::Stretch(bar, bar * 2)));
        assert_eq!(work.song().notes[3].at, bar);
        // over what is there, and further than the song went
        work.paste(bar * 5 + 100, &clip);
        assert_eq!((work.song().end, work.chosen().len()), (bar * 6, 3));
        work.picked = Picked::Stretch(bar, bar * 2);
        work.remove_picked("Delete");
        assert_eq!((work.song().end, work.song().notes.len()), (bar * 6, 9));
        assert!(work.undo() && work.undo() && work.undo());
        assert_eq!((work.song().end, work.song().notes.len()), (bar * 2, 6));
        // some notes come again on the next beat that is free, on their own
        let first = work.song().notes[0].id;
        work.change("shorter", |song| song.notes[0].length = QUARTER);
        work.picked = Picked::Notes(BTreeSet::from([first]));
        work.duplicate();
        let made: Vec<_> = work.chosen().iter().map(|id| *work.song().note(*id).unwrap()).collect();
        assert_eq!((made.len(), made[0].at, made[0].pitch), (1, QUARTER, 48));
    }
}
