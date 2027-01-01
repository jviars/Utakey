//! What extensions may do in the Studio: read the song on the workbench, change
//! it, a whole request being one step that can be undone, and hear of it when
//! something in it changes. To them a song is counted in beats, a quarter note
//! each, from its beginning.

use std::collections::BTreeSet;
use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};

use super::App;
use crate::chords::{Chord, Key};
use crate::events::AppEvent;
use crate::host::{Request, Topic};
use crate::midi::{fence, Hand};
use crate::studio::patterns::Hands;
use crate::studio::song::{Metre, Note, Part, Song, Tick, LAST, QUARTER};
use crate::studio::{Picked, Work};

/// more notes than this in one request are a mistake
const MOST: usize = 20_000;
const NO_SONG: &str = "no song is open in the Studio";

/// everything one request does to the song
#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct SongEdit {
    /// what the step is called where it can be undone
    pub label: String,
    /// notes by their ids
    pub remove: Vec<u32>,
    /// everything that begins between these
    pub clear: Option<(f64, f64)>,
    pub set: Vec<NoteChange>,
    pub add: Vec<NewNote>,
    pub chords: Vec<ChordChange>,
    pub title: Option<String>,
    pub tempo: Option<f32>,
    /// "D major"
    pub key: Option<String>,
    /// how many it has
    pub bars: Option<usize>,
    /// in place of the ones there are
    pub parts: Option<Vec<PartName>>,
    pub pedal: Option<Vec<(f64, f64)>>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct NoteChange {
    pub id: u32,
    #[serde(default)]
    pub at: Option<f64>,
    #[serde(default)]
    pub length: Option<f64>,
    #[serde(default)]
    pub pitch: Option<u8>,
    /// 0..1
    #[serde(default)]
    pub velocity: Option<f32>,
    #[serde(default)]
    pub hand: Option<Hand>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct NewNote {
    pub at: f64,
    #[serde(default = "one_beat")]
    pub length: f64,
    pub pitch: u8,
    #[serde(default = "moderate")]
    pub velocity: f32,
    /// a guess, if it isn't said
    #[serde(default)]
    pub hand: Option<Hand>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct ChordChange {
    pub at: f64,
    pub until: f64,
    /// "Am7". Without one it is heard in the notes again
    #[serde(default)]
    pub chord: Option<String>,
    /// the notes there are go along to the new one
    #[serde(default = "yes")]
    pub along: bool,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct PartName {
    pub at: f64,
    pub name: String,
}

fn one_beat() -> f64 {
    1.0
}

fn moderate() -> f32 {
    0.63
}

fn yes() -> bool {
    true
}

fn beats(at: Tick) -> f64 {
    (at as f64 / QUARTER as f64 * 1e5).round() / 1e5
}

/// a place in a song, if it can be one
fn place(at: f64) -> Result<Tick, String> {
    let tick = (at * QUARTER as f64).round();
    if (0.0..LAST as f64).contains(&tick) { Ok(tick as Tick) } else { Err(format!("{at} is no place in a song")) }
}

fn stretch(from: f64, to: f64) -> Result<(Tick, Tick), String> {
    let (from, to) = (place(from)?, place(to)?);
    if to > from { Ok((from, to)) } else { Err("it has to end after it begins".into()) }
}

fn loudness(velocity: f32) -> u8 {
    (velocity * 127.0).round().clamp(1.0, 127.0) as u8
}

fn long(length: f64) -> Result<Tick, String> {
    if length > 0.0 { Ok(place(length)?.max(1)) } else { Err("a note needs a length".into()) }
}

fn key_called(text: &str) -> Result<Key, String> {
    Key::read(text).ok_or(format!("“{text}” isn't a key like “D major”"))
}

fn on_the_piano(pitch: u8) -> Result<u8, String> {
    if (21..=108).contains(&pitch) { Ok(pitch) } else { Err(format!("a piano has the pitches 21 to 108, not {pitch}")) }
}

/// The song after all of that, and which notes are new. Nothing is changed
/// unless all of it can be.
fn edited(work: &Work, edit: &SongEdit) -> Result<(Song, Vec<u32>), String> {
    if edit.add.len() + edit.set.len() > MOST || edit.chords.len() > MOST {
        return Err(format!("no more than {MOST} notes at a time"));
    }
    let mut song = work.song().clone();
    let known = |id: &u32| work.song().note(*id).is_some();
    if let Some(id) = edit.remove.iter().chain(edit.set.iter().map(|n| &n.id)).find(|id| !known(id)) {
        return Err(format!("there is no note {id}"));
    }
    song.remove(&edit.remove.iter().copied().collect());
    if let Some((from, to)) = edit.clear {
        let (from, to) = stretch(from, to)?;
        song.clear(from, to);
    }
    let changes: std::collections::HashMap<u32, &NoteChange> = edit.set.iter().map(|n| (n.id, n)).collect();
    for note in &mut song.notes {
        let Some(change) = changes.get(&note.id) else { continue };
        note.at = change.at.map_or(Ok(note.at), place)?;
        note.length = change.length.map_or(Ok(note.length), long)?;
        note.pitch = change.pitch.map_or(Ok(note.pitch), on_the_piano)?;
        note.velocity = change.velocity.map_or(note.velocity, loudness);
        note.hand = change.hand.unwrap_or(note.hand);
    }
    let right = fence(edit.add.iter().map(|n| n.pitch));
    let mut new = Vec::with_capacity(edit.add.len());
    for n in &edit.add {
        let hand = n.hand.unwrap_or(if n.pitch < right { Hand::L } else { Hand::R });
        new.push(song.add(place(n.at)?, long(n.length)?, on_the_piano(n.pitch)?, loudness(n.velocity), hand));
    }
    if let Some(title) = edit.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        song.title = title.chars().filter(|c| !c.is_control()).take(120).collect();
    }
    if let Some(key) = &edit.key {
        song.key = key_called(key)?;
    }
    for change in &edit.chords {
        let (at, until) = stretch(change.at, change.until)?;
        let Some(name) = &change.chord else {
            song.forget_chords(at, until);
            continue;
        };
        let chord = Chord::read(name).ok_or(format!("“{name}” isn't a chord this version knows"))?;
        // it may be the first thing after the end
        song.end = song.end.max(until);
        for sung in work.seen().chords.iter().filter(|s| change.along && s.at < until && s.until > at) {
            if let Some(from) = sung.chord {
                song.change_chord(sung.at.max(at), sung.until.min(until), &from, chord, &sung.key, None);
            }
        }
        song.name_chord(at, until, chord);
    }
    if let Some(parts) = &edit.parts {
        song.parts = parts.iter().map(|p| Ok(Part { at: song.bar_at(place(p.at)?).at, name: p.name.chars().filter(|c| !c.is_control()).take(40).collect() })).collect::<Result<_, String>>()?;
    }
    if let Some(pedal) = &edit.pedal {
        song.pedal = pedal.iter().map(|(down, up)| stretch(*down, *up)).collect::<Result<_, String>>()?;
    }
    if let Some(bars) = edit.bars {
        if !(1..=10_000).contains(&bars) {
            return Err("a song has 1 to 10000 bars".into());
        }
        // notes keep it as long as they last
        song.end = (0..bars).fold(0, |at, _| song.bar_at(at).end());
    }
    if let Some(tempo) = edit.tempo {
        if !(20.0..=400.0).contains(&tempo) {
            return Err("a tempo is 20 to 400 beats a minute".into());
        }
        song.set_bpm(0, tempo);
    }
    Ok((song, new))
}

/// The ids of the notes that were put in, one for each. Two on one key at one
/// moment are one: then it is the id of the one that was there.
fn came_to_be(song: &Song, new: &[Note]) -> Vec<Option<u32>> {
    let same = |n: &Note| song.notes.iter().find(|there| (there.at, there.pitch) == (n.at, n.pitch)).map(|there| there.id);
    new.iter().map(|n| song.note(n.id).map(|there| there.id).or_else(|| same(n))).collect()
}

/// the song as an extension sees it
fn describe(work: &Work, with_notes: bool) -> Value {
    let (song, seen) = (work.song(), work.seen());
    let mut out = json!({
        "event": "studio",
        "song": work.id,
        "title": song.title,
        "piece": song.from,
        "key": song.key.name(),
        "tempo": (song.bpm_at(0) * 100.0).round() / 100.0,
        "tempos": song.tempo.iter().map(|(at, _)| json!({ "at": beats(*at), "tempo": (song.bpm_at(*at) * 100.0).round() / 100.0 })).collect::<Vec<_>>(),
        "metres": song.metres.iter().map(|(at, (top, bottom))| json!({ "at": beats(*at), "beats": top, "unit": 1u32 << (*bottom).min(6) })).collect::<Vec<_>>(),
        "bars": seen.bars.iter().map(|b| beats(b.at)).collect::<Vec<_>>(),
        "bar_seconds": seen.bars.iter().map(|b| seen.times.seconds(b.at)).collect::<Vec<_>>(),
        "length": beats(song.end),
        "seconds": seen.score.duration,
        "note_count": song.notes.len(),
        "chords": seen.chords.iter().map(|s| json!({
            "at": beats(s.at),
            "until": beats(s.until),
            "chord": s.chord.map(|c| c.short(s.key.names_for(&c))),
            "numeral": s.chord.map(|c| s.key.numeral(&c)),
            "key": s.key.name(),
            "named": s.yours,
        })).collect::<Vec<_>>(),
        "parts": song.parts.iter().map(|p| json!({ "at": beats(p.at), "name": p.name })).collect::<Vec<_>>(),
        "pedal": song.pedal.iter().map(|(down, up)| [beats(*down), beats(*up)]).collect::<Vec<_>>(),
        "picked": picked(work),
        "loop": work.looped.map(|(from, to)| [beats(from), beats(to)]),
        "step": work.version,
        "undo": work.undoes(),
    });
    if with_notes {
        out["notes"] = song.notes.iter().map(|n| json!({ "id": n.id, "at": beats(n.at), "length": beats(n.length), "pitch": n.pitch, "velocity": n.velocity as f32 / 127.0, "hand": n.hand })).collect();
    }
    out
}

/// what is chosen: which sort of thing, from where to where, and the notes
/// that means
fn picked(work: &Work) -> Value {
    let what = match work.picked {
        Picked::Nothing => return json!({ "what": "nothing" }),
        Picked::Notes(_) => "notes",
        Picked::Stretch(..) => "bars",
        Picked::Chord(_) => "chord",
        Picked::Part(_) => "part",
    };
    let (from, to) = work.stretch().unwrap_or_default();
    json!({ "what": what, "from": beats(from), "to": beats(to), "notes": work.chosen() })
}

/// how the song on the workbench was when the extensions last heard of it
#[derive(Default)]
pub(super) struct Told {
    song: String,
    step: u32,
    picked: Picked,
}

impl App {
    /// Once a frame: tell those who follow the Studio what is different now.
    pub(super) fn tell_of_song(&mut self) {
        if !self.host.follows_studio() {
            self.told = Told::default();
            return;
        }
        let Some(work) = self.work() else {
            if !std::mem::take(&mut self.told).song.is_empty() {
                self.bus.emit(&AppEvent::StudioClosed);
            }
            return;
        };
        if work.is_held() {
            return;
        }
        let (another, step) = (work.id != self.told.song, work.version != self.told.step);
        let mut news = Vec::new();
        if another {
            news.push(AppEvent::StudioOpened { song: work.id.clone(), title: work.song().title.clone() });
        } else if step {
            news.push(AppEvent::StudioChanged { song: work.id.clone(), step: work.version, label: work.undoes().unwrap_or_default().into() });
        }
        if work.picked != self.told.picked {
            news.push(AppEvent::StudioPicked { picked: picked(work) });
        }
        if !news.is_empty() {
            self.told = Told { song: work.id.clone(), step: work.version, picked: work.picked.clone() };
            news.iter().for_each(|event| self.bus.emit(event));
        }
    }

    /// The song, for somebody who wants to change it now.
    fn bench(&mut self) -> Result<&mut Work, String> {
        if self.studio.recording.is_some() {
            return Err("something is being recorded into the song".into());
        }
        let work = self.work_mut().ok_or(NO_SONG)?;
        if work.is_held() {
            return Err("something in the song is being dragged just now".into());
        }
        Ok(work)
    }

    /// do one thing an extension asks for in the Studio
    pub(super) fn obey_in_studio(&mut self, by: &str, id: &Option<Value>, request: Request) -> Result<Option<Value>, String> {
        match request {
            Request::Get { what: Topic::Songs, .. } => {
                let songs = self.studio.songs().iter().map(|e| json!({ "song": e.id, "title": e.title, "seconds": e.seconds, "bars": e.bars, "changed": e.changed })).collect::<Vec<_>>();
                return Ok(Some(json!({ "event": "songs", "songs": songs })));
            }
            Request::Get { what: Topic::Patterns, .. } => {
                let patterns = self.registry.patterns.iter().map(|p| {
                    let (top, bottom) = p.metre();
                    json!({ "pattern": p.id, "name": p.name, "group": p.group, "beats": top, "unit": 1u32 << bottom.min(6), "bars": p.song.bars().len(), "from": p.origin })
                });
                return Ok(Some(json!({ "event": "patterns", "patterns": patterns.collect::<Vec<_>>() })));
            }
            Request::Get { notes, .. } => {
                let Some(work) = self.work() else { return Ok(Some(json!({ "event": "studio", "song": null }))) };
                let mut out = describe(work, notes);
                out["position"] = json!(beats(self.song_tick()));
                out["playing"] = json!(self.is_playing());
                out["recording"] = json!(self.studio.recording.is_some());
                return Ok(Some(out));
            }
            Request::OpenSong { song: Some(song), .. } => self.open_song(&song)?,
            Request::OpenSong { piece: Some(piece), .. } => {
                let song = self.piece_to_song(&piece)?;
                return Ok(Some(json!({ "event": "song_opened", "song": song })));
            }
            Request::OpenSong { .. } => return Err("it needs “song” or “piece”".into()),
            Request::NewSong { title, tempo, beats, unit, bars, key } => {
                let metre: Metre = (beats, unit.trailing_zeros() as u8);
                if !(1..=32).contains(&beats) || !unit.is_power_of_two() || unit > 32 {
                    return Err("a bar has 1 to 32 beats, and a beat is a 1, 2, 4, 8, 16 or 32".into());
                }
                if !(20.0..=400.0).contains(&tempo) || !(1..=10_000).contains(&bars) {
                    return Err("a tempo is 20 to 400 beats a minute, and a song has 1 to 10000 bars".into());
                }
                let title: String = title.chars().filter(|c| !c.is_control()).take(120).collect();
                let mut song = Song::new(if title.trim().is_empty() { crate::i18n::say("New song") } else { title.trim() }, tempo, metre, bars as Tick);
                if let Some(key) = key {
                    song.key = key_called(&key)?;
                }
                let song = self.add_song(song);
                return Ok(Some(json!({ "event": "song_opened", "song": song })));
            }
            Request::CloseSong => self.close_song(),
            Request::EditSong(edit) => {
                let label: String = edit.label.chars().filter(|c| !c.is_control()).take(60).collect();
                let label = if label.trim().is_empty() { self.host.name(by).to_string() } else { label };
                let work = self.bench()?;
                let (song, new) = edited(work, &edit)?;
                let new: Vec<Note> = new.iter().filter_map(|id| song.note(*id).cloned()).collect();
                let changed = work.change(&label, |there| *there = song);
                let new = came_to_be(work.song(), &new);
                return Ok(Some(json!({ "event": "song_edited", "changed": changed, "added": new, "step": work.version })));
            }
            Request::Pick { notes, from, to, chord } => {
                let work = self.bench()?;
                work.picked = match (notes, from.zip(to), chord) {
                    (Some(ids), ..) => {
                        let ids: BTreeSet<u32> = ids.into_iter().filter(|id| work.song().note(*id).is_some()).collect();
                        if ids.is_empty() { Picked::Nothing } else { Picked::Notes(ids) }
                    }
                    (_, Some((from, to)), _) => {
                        let (from, to) = stretch(from, to)?;
                        if from >= work.song().end {
                            return Err("the song ends before that".into());
                        }
                        Picked::Stretch(from, to.min(work.song().end))
                    }
                    (.., Some(at)) => {
                        let at = place(at)?;
                        Picked::Chord(work.sung_at(at).ok_or("there is no chord there")?.at)
                    }
                    _ => Picked::Nothing,
                };
            }
            Request::PlayPattern { pattern, from, to, hands, listen } => {
                let is = |p: &str, name: &str| p == pattern || name.eq_ignore_ascii_case(&pattern);
                let work = self.bench()?;
                let song = work.song();
                let place = match from.zip(to) {
                    Some((from, to)) => {
                        let (from, to) = stretch(from, to)?;
                        Some((song.bar_at(from).at, song.bar_at(to - 1).end()))
                    }
                    None => None,
                };
                let (from, to) = place.or(self.pattern_goes_to()).ok_or(NO_SONG)?;
                let metre = self.work().map(|w| w.song().metre_at(from)).ok_or(NO_SONG)?;
                let all: Vec<_> = self.registry.patterns.iter().filter(|p| is(&p.id, &p.name)).cloned().collect();
                let Some(found) = all.iter().find(|p| p.metre() == metre) else {
                    return Err(if all.is_empty() { "there is no such pattern".into() } else { "this pattern counts its bars otherwise than the song does there".to_string() });
                };
                let hands = match hands.to_lowercase().as_str() {
                    "" | "both" => Hands::Both,
                    "left" | "l" => Hands::Left,
                    "right" | "r" => Hands::Right,
                    _ => return Err("the hands are “both”, “left” or “right”".into()),
                };
                if listen {
                    self.hear_pattern(found, hands, (from, to));
                } else {
                    self.lay_pattern(found, hands, (from, to));
                }
            }
            Request::ExportSong { path, replace } => {
                self.work().ok_or(NO_SONG)?;
                let ending = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                if !path.is_absolute() || !path.parent().is_some_and(Path::is_dir) {
                    return Err("it needs the whole path, into a folder that is there".into());
                }
                if path.exists() && !replace {
                    return Err("there is a file of that name already".into());
                }
                match ending.as_str() {
                    "mid" | "midi" => self.song_to_midi(&path)?,
                    "wav" => {
                        self.song_to_sound(&path)?;
                        self.answer_when_made(by, id);
                    }
                    _ => return Err("a song becomes a .mid or a .wav".into()),
                }
            }
            _ => return Err("this isn't something that can be asked".into()),
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work() -> Work {
        let mut song = Song::new("Mine", 100.0, (4, 2), 2);
        for (at, pitch) in [(0, 48), (0, 64), (0, 67), (QUARTER * 4, 43), (QUARTER * 4, 62), (QUARTER * 4, 71)] {
            song.add(at, QUARTER * 4, pitch, 80, if pitch < 60 { Hand::L } else { Hand::R });
        }
        Work::new("x".into(), song)
    }

    fn edit(text: &str) -> SongEdit {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn one_request_is_one_step() {
        let mut work = work();
        let seen = describe(&work, true);
        assert_eq!((seen["bars"].to_string(), seen["length"].to_string()), ("[0.0,4.0]".into(), "8.0".into()));
        assert_eq!((&seen["chords"][0]["chord"], &seen["chords"][1]["chord"], &seen["chords"][1]["numeral"], &seen["note_count"]), (&json!("C"), &json!("G"), &json!("V"), &json!(6)));
        let first = seen["notes"][0]["id"].as_u64().unwrap();
        let wish = format!(r#"{{"remove":[{first}],"set":[{{"id":{},"pitch":65,"velocity":1}}],"add":[{{"at":9.5,"pitch":60}}],"title":"Ours","tempo":120,"key":"A minor"}}"#, first + 1);
        let (song, new) = edited(&work, &edit(&wish)).unwrap();
        assert!(work.change("Theirs", |there| *there = song));
        let song = work.song();
        assert_eq!((song.notes.len(), new.len(), song.title.as_str()), (6, 1, "Ours"));
        assert_eq!((song.note(first as u32 + 1).unwrap().pitch, song.note(first as u32 + 1).unwrap().velocity), (65, 127));
        assert_eq!((song.note(new[0]).unwrap().at, song.end), (QUARTER * 19 / 2, QUARTER * 12), "there is a bar more for it");
        assert_eq!((song.bpm_at(0).round(), song.key.name()), (120.0, "A minor".into()));
        assert!(work.undo() && work.song().title == "Mine" && work.undoes().is_none());
    }

    #[test]
    fn chords_take_the_notes_along_or_not() {
        let mut work = work();
        let (song, _) = edited(&work, &edit(r#"{"chords":[{"at":4,"until":8,"chord":"F"},{"at":8,"until":12,"chord":"G7"}]}"#)).unwrap();
        work.change("x", |there| *there = song);
        let second: Vec<u8> = work.song().notes.iter().filter(|n| n.at == QUARTER * 4).map(|n| n.pitch).collect();
        let f = Chord::read("F").unwrap();
        assert!(second.iter().all(|p| f.has(*p)), "{second:?}");
        assert_eq!((work.song().chords.len(), work.song().end), (2, QUARTER * 12));
        let (song, _) = edited(&work, &edit(r#"{"chords":[{"at":4,"until":8,"chord":"Am","along":false}]}"#)).unwrap();
        assert_eq!(song.notes, work.song().notes);
    }

    #[test]
    fn what_cannot_be_is_refused_whole() {
        let work = work();
        let refused = |text: &str| edited(&work, &edit(text)).err().unwrap();
        assert!(refused(r#"{"remove":[999]}"#).contains("no note 999"));
        assert!(refused(r#"{"add":[{"at":0,"pitch":60},{"at":-1,"pitch":60}]}"#).contains("no place"));
        assert!(refused(r#"{"add":[{"at":1e300,"pitch":60}]}"#).contains("no place"));
        assert!(refused(r#"{"add":[{"at":0,"length":0,"pitch":60}]}"#).contains("length"));
        assert!(refused(r#"{"add":[{"at":0,"pitch":5}]}"#).contains("21 to 108"));
        assert!(refused(r#"{"chords":[{"at":0,"until":4,"chord":"H9"}]}"#).contains("H9"));
        assert!(refused(r#"{"chords":[{"at":4,"until":4,"chord":"C"}]}"#).contains("end after"));
        assert!(refused(r#"{"key":"nothing"}"#).contains("isn't a key"));
        assert!(refused(r#"{"tempo":4000}"#).contains("20 to 400"));
        assert!(refused(r#"{"clear":[3,2]}"#).contains("end after"));
    }
}
