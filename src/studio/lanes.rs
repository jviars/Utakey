//! The song as it lies in time, from left to right: its bars, its parts, its
//! chords, the notes, how loud they are and where the pedal is down. All of it
//! can be taken hold of.

use std::collections::{BTreeMap, BTreeSet};

use macroquad::miniquad::CursorIcon;
use macroquad::prelude::*;

use crate::i18n::say;
use crate::app::studio::GRIDS;
use crate::app::App;
use crate::chords::Key;
use crate::input::InputNote;
use crate::keys::{self, shift};
use crate::midi::{fence, Hand};
use crate::motion::towards;
use crate::render::gfx::{clip_to, fade, fill, mix, rgb, smooth, Shape};
use crate::render::palette::{JET, SOFT};
use crate::render::piano::{is_black, HIGHEST, LOWEST};
use crate::render::theme::{theme, written_on};
use crate::render::words::Weight;
use crate::studio::song::{Bar, Song, Tick, QUARTER};
use crate::studio::{Picked, Work};
use crate::ui::Ui;

/// the names of the lanes, and the keys
const GUTTER: f32 = 58.0;
const RULER: f32 = 28.0;
const PARTS: f32 = 34.0;
const CHORDS: f32 = 42.0;
const LOUD: f32 = 62.0;
const PEDAL: f32 = 26.0;
const ALL: f32 = (HIGHEST - LOWEST + 1) as f32;
/// a little room before the first bar
const BEFORE: f32 = 12.0;
/// this near its end, a note is stretched and not moved
const END: f32 = 7.0;
/// a hand trembles; only beyond this is something being dragged
const STILL: f32 = 3.0;
const HELD: &str = "studio-lanes";

/// what the mouse has hold of
enum Hold {
    /// from here on the ruler
    Ruler(Tick),
    /// a frame around notes, from here, and what was chosen before
    Frame { at: (f32, f32), before: BTreeSet<u32> },
    /// these notes, by one that began here
    Move { ids: BTreeSet<u32>, began: Tick, from: (f32, f32), tried: i32 },
    Stretch { ids: BTreeSet<u32>, end: Tick, from: f32 },
    /// a new note from here
    Draw { at: Tick, pitch: u8 },
    /// how loud the notes it came by are now
    Loud { set: BTreeMap<u32, u8>, last: f32 },
    /// a new stretch of pedal from here
    Press(Tick),
    /// one end of a stretch that is there, and where the other is
    Foot { old: (Tick, Tick), other: Tick },
    /// a part is going somewhere else
    Part(usize),
    /// one end of a chord, and where the other is
    Chord { old: (Tick, Tick), other: Tick },
}

/// where everything is: a tick and a pitch as a place in the window
#[derive(Clone, Copy)]
struct Map {
    x: f32,
    left: f32,
    /// points to a tick
    scale: f32,
    y: f32,
    row: f32,
}

impl Map {
    fn x(&self, at: Tick) -> f32 {
        self.x + (at as f32 - self.left) * self.scale
    }
    fn tick(&self, x: f32) -> f32 {
        self.left + (x - self.x) / self.scale
    }
    fn y(&self, pitch: f32) -> f32 {
        self.y + (HIGHEST as f32 - pitch) * self.row
    }
    /// how high that is, counted in keys
    fn height(&self, y: f32) -> f32 {
        HIGHEST as f32 + 1.0 - (y - self.y) / self.row
    }
    fn pitch(&self, y: f32) -> u8 {
        (self.height(y).floor()).clamp(LOWEST as f32, HIGHEST as f32) as u8
    }
}

/// where the lanes are, without what is at their left
#[derive(Clone, Copy)]
struct Place {
    ruler: Rect,
    parts: Rect,
    chords: Rect,
    notes: Rect,
    loud: Rect,
    pedal: Rect,
}

impl Place {
    fn of(rect: Rect) -> Place {
        let (x, w) = (rect.x + GUTTER, rect.w - GUTTER);
        let notes_y = rect.y + RULER + PARTS + CHORDS;
        let foot = rect.y + rect.h;
        let lane = |y: f32, h: f32| Rect::new(x, y, w, h);
        Place {
            ruler: lane(rect.y, RULER),
            parts: lane(rect.y + RULER, PARTS),
            chords: lane(rect.y + RULER + PARTS, CHORDS),
            notes: lane(notes_y, foot - LOUD - PEDAL - notes_y),
            loud: lane(foot - LOUD - PEDAL, LOUD),
            pedal: lane(foot - PEDAL, PEDAL),
        }
    }
}

pub struct Lanes {
    /// the tick at the left edge, and the one it is going to
    left: f32,
    wants: f32,
    /// points to a quarter note
    pub zoom: f32,
    /// how far down the keys are scrolled, and how tall one is
    top: f32,
    row: f32,
    /// the song all this was set for
    song: String,
    hold: Option<Hold>,
    /// the mouse has moved since it went down
    moved: bool,
    began: Vec2,
    light: Vec<f32>,
    /// which of `GRIDS` things snap to
    pub grid: usize,
    /// only notes of the key
    pub in_key: bool,
    /// draws notes without a second click
    pub pencil: bool,
    /// how long the last new note was
    long: Tick,
    /// how many quarters are in view
    pub shows: f32,
}

impl Default for Lanes {
    fn default() -> Self {
        Lanes {
            left: 0.0,
            wants: 0.0,
            zoom: 40.0,
            top: 0.0,
            row: 14.0,
            song: String::new(),
            hold: None,
            moved: false,
            began: Vec2::ZERO,
            light: vec![0.0; 128],
            grid: 5,
            in_key: false,
            pencil: false,
            long: QUARTER,
            shows: 32.0,
        }
    }
}

fn option() -> bool {
    keys::down(KeyCode::LeftAlt) || keys::down(KeyCode::RightAlt)
}

/// the nearest note of the key, upwards if two are as near
fn into_key(song: &Song, pitch: u8) -> u8 {
    let scale = song.key.scale();
    let fits = |p: i32| (LOWEST as i32..=HIGHEST as i32).contains(&p) && scale >> (p % 12) & 1 == 1;
    (0..3).flat_map(|by| [pitch as i32 + by, pitch as i32 - by]).find(|p| fits(*p)).unwrap_or(pitch as i32) as u8
}

impl Lanes {
    pub fn grid_ticks(&self) -> Tick {
        GRIDS[self.grid.min(GRIDS.len() - 1)].1
    }

    /// what is chosen goes into this many ticks, or as many as you like while
    /// Command is held
    fn snapped(&self, song: &Song, at: f32) -> Tick {
        if keys::command() { at.round().max(0.0) as Tick } else { song.snapped(at.round() as Tick, self.grid_ticks()) }
    }

    /// is something being dragged?
    pub fn is_held(&self) -> bool {
        self.hold.is_some()
    }

    pub fn leave(&mut self) {
        self.hold = None;
    }

    /// the whole song, or from here on
    fn look_at(&mut self, app: &App, notes: Rect) {
        let Some(work) = app.work() else { return };
        if self.song == work.id {
            return;
        }
        self.song = work.id.clone();
        let song = work.song();
        // eight bars to begin with
        let bars = (song.bar_at(0).length * 8).min(song.end.max(QUARTER * 8)) as f32 / QUARTER as f32;
        self.zoom = (notes.w / bars).clamp(12.0, 90.0);
        self.left = -BEFORE / self.zoom * QUARTER as f32;
        self.wants = self.left;
        self.hold = None;
        let first: Vec<f32> = song.notes.iter().take(200).map(|n| n.pitch as f32).collect();
        let middle = if first.is_empty() { 62.0 } else { (first.iter().copied().fold(f32::MAX, f32::min) + first.iter().copied().fold(0.0, f32::max)) / 2.0 };
        self.top = (HIGHEST as f32 + 0.5 - middle) * self.row - notes.h / 2.0;
    }

    pub fn update_and_draw(&mut self, app: &mut App, ui: &mut Ui, rect: Rect) {
        let place = Place::of(rect);
        self.look_at(app, place.notes);
        self.scroll(app, ui, &place);
        let map = Map { x: place.notes.x, left: self.left, scale: self.zoom / QUARTER as f32, y: place.notes.y - self.top, row: self.row };
        self.keys(app, ui, &map, Rect::new(rect.x, place.notes.y, GUTTER, place.notes.h));
        self.answer(app, ui, &map, &place);
        let Some(work) = app.work() else { return };
        self.draw(app, work, ui, &map, &place, rect);
    }

    // ---- getting about ----

    fn scroll(&mut self, app: &App, ui: &Ui, place: &Place) {
        let Some(work) = app.work() else { return };
        let (song, w) = (work.song(), place.notes.w);
        self.shows = w / self.zoom;
        let all = Rect::new(place.ruler.x, place.ruler.y, w, place.pedal.y + place.pedal.h - place.ruler.y);
        let (wheel, aside) = (ui.wheel(), ui.aside());
        if ui.hovering(all) || ui.holds(HELD) {
            if keys::command() && wheel != 0.0 {
                // what is under the mouse stays there
                let at = self.left + (ui.mouse.x - place.notes.x) / self.zoom * QUARTER as f32;
                self.zoom_to(self.zoom * (wheel * 0.004).exp());
                self.left = at - (ui.mouse.x - place.notes.x) / self.zoom * QUARTER as f32;
                self.wants = self.left;
            } else if option() && wheel != 0.0 {
                let at = (ui.mouse.y - place.notes.y + self.top) / self.row;
                self.row = (self.row * (wheel * 0.004).exp()).clamp(8.0, 26.0);
                self.top = at * self.row - (ui.mouse.y - place.notes.y);
            } else {
                let across = if shift() { wheel + aside } else { aside };
                self.wants -= across / self.zoom * QUARTER as f32;
                self.left -= across / self.zoom * QUARTER as f32;
                if !shift() {
                    self.top -= wheel;
                }
            }
        }
        // what is dragged to the edge pulls the rest along
        if matches!(self.hold, Some(Hold::Frame { .. } | Hold::Move { .. } | Hold::Stretch { .. } | Hold::Draw { .. } | Hold::Ruler(_) | Hold::Part(_) | Hold::Press(_) | Hold::Foot { .. })) && self.moved {
            let over = |from: f32, to: f32, at: f32| (at - to).max(0.0) - (from - at).max(0.0);
            let by = over(all.x + 10.0, all.x + w - 10.0, ui.mouse.x).clamp(-60.0, 60.0) * ui.step() * 9.0;
            self.wants += by / self.zoom * QUARTER as f32;
            self.left += by / self.zoom * QUARTER as f32;
            if !matches!(self.hold, Some(Hold::Ruler(_) | Hold::Part(_) | Hold::Press(_) | Hold::Foot { .. })) {
                self.top += over(place.notes.y + 4.0, place.notes.y + place.notes.h - 4.0, ui.mouse.y).clamp(-60.0, 60.0) * ui.step() * 6.0;
            }
        }
        // the page turns when the music comes to its end
        let ticks = w / self.zoom * QUARTER as f32;
        let now = app.song_tick() as f32;
        if app.is_playing() && self.hold.is_none() && !(self.wants..self.wants + ticks * 0.94).contains(&now) {
            self.wants = now - ticks * 0.06;
        }
        // some room after the end, to go on writing
        let recording = app.studio.recording.is_some();
        let most = (song.end as f32 + ticks * 0.5 - ticks).max(0.0);
        let least = -BEFORE / self.zoom * QUARTER as f32;
        self.wants = self.wants.clamp(least, if recording { f32::MAX } else { most });
        self.left = towards(self.left, self.wants, ui.step(), 16.0).max(least);
        self.row = self.row.max(place.notes.h / ALL);
        self.top = self.top.clamp(0.0, (ALL * self.row - place.notes.h).max(0.0));
    }

    pub fn zoom_to(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(3.0, 420.0);
    }

    /// zoom in or out around the middle of the page, or what is playing
    pub fn zoom_by(&mut self, factor: f32, now: Tick) {
        let ticks = self.shows * QUARTER as f32;
        let seen = (self.left..self.left + ticks).contains(&(now as f32));
        let at = if seen { now as f32 } else { self.left + ticks / 2.0 };
        let part = (at - self.left) / ticks;
        let before = self.zoom;
        self.zoom_to(self.zoom * factor);
        let ticks = ticks * before / self.zoom;
        self.left = at - part * ticks;
        self.wants = self.left;
    }

    /// bring this into view
    pub fn show(&mut self, from: Tick) {
        let ticks = self.shows * QUARTER as f32;
        if !(self.wants..self.wants + ticks * 0.9).contains(&(from as f32)) {
            self.wants = from as f32 - ticks * 0.1;
        }
    }

    // ---- the keys at the side ----

    fn keys(&mut self, app: &mut App, ui: &mut Ui, map: &Map, rect: Rect) {
        ui.grab("studio-keys", rect);
        let held = ui.holds("studio-keys") && ui.down;
        if ui.hovering(rect) {
            ui.point(CursorIcon::Pointer);
        }
        let wanted = held.then(|| map.pitch(ui.mouse.y));
        if wanted != app.mouse_key && (held || app.mouse_key.is_some()) {
            if let Some(pitch) = app.mouse_key {
                app.input.push_local(InputNote { pitch, vel: 0, on: false });
            }
            if let Some(pitch) = wanted {
                let along = ((ui.mouse.x - rect.x) / rect.w).clamp(0.0, 1.0);
                app.input.push_local(InputNote { pitch, vel: (45.0 + 70.0 * along) as u8, on: true });
            }
            app.mouse_key = wanted;
        }
    }

    // ---- the mouse ----

    fn answer(&mut self, app: &mut App, ui: &mut Ui, map: &Map, place: &Place) {
        if self.hold.is_some() {
            if ui.holds(HELD) {
                self.moved |= ui.mouse.distance(self.began) > STILL;
                if ui.down { self.drag(app, ui, map, place) } else { self.drop(app, ui, map) }
            } else {
                // something else took the mouse away
                self.hold = None;
                app.work_mut().into_iter().for_each(Work::put_back);
            }
            return;
        }
        let recording = app.studio.recording.is_some();
        let Some(work) = app.work_mut().filter(|_| !recording) else { return };
        let song = work.song();
        let at = map.tick(ui.mouse.x);
        let take = |hold: Hold| Some(hold);
        let mut tried = None;
        self.hold = if ui.hovering(place.ruler) {
            ui.point(CursorIcon::Pointer);
            ui.grab(HELD, place.ruler).then_some(Hold::Ruler(at as Tick))
        } else if ui.hovering(place.notes) {
            let over = note_under(song, map, ui.mouse);
            ui.point(match over {
                Some((_, true)) => CursorIcon::EWResize,
                Some(_) => CursorIcon::Pointer,
                None if self.pencil => CursorIcon::Crosshair,
                None => CursorIcon::Default,
            });
            if !ui.grab(HELD, place.notes) {
                None
            } else if let Some((note, end)) = over.map(|(i, end)| (song.notes[i], end)) {
                if ui.twice() || self.pencil && !end && !shift() {
                    work.change("Remove a note", |s| s.remove(&BTreeSet::from([note.id])));
                    None
                } else {
                    let mut ids = work.chosen();
                    let others = !ids.contains(&note.id);
                    if shift() && !others {
                        ids.remove(&note.id);
                    } else {
                        if others && !shift() {
                            ids.clear();
                        }
                        ids.insert(note.id);
                    }
                    work.picked = if ids.is_empty() { Picked::Nothing } else { Picked::Notes(ids.clone()) };
                    tried = Some((note.pitch, note.velocity));
                    if !ids.contains(&note.id) {
                        None
                    } else if end {
                        take(Hold::Stretch { ids, end: note.end(), from: at })
                    } else {
                        take(Hold::Move { ids, began: note.at, from: (at, map.height(ui.mouse.y)), tried: 0 })
                    }
                }
            } else if ui.twice() || self.pencil {
                let pitch = map.pitch(ui.mouse.y);
                let pitch = if self.in_key { into_key(song, pitch) } else { pitch };
                let at = if keys::command() { at.max(0.0) as Tick } else { song.before(at as Tick, self.grid_ticks()) };
                tried = Some((pitch, 80));
                take(Hold::Draw { at, pitch })
            } else {
                let before = if shift() { work.chosen() } else { BTreeSet::new() };
                take(Hold::Frame { at: (at, map.height(ui.mouse.y)), before })
            }
        } else if ui.hovering(place.loud) {
            ui.point(CursorIcon::NSResize);
            ui.grab(HELD, place.loud).then(|| Hold::Loud { set: BTreeMap::new(), last: ui.mouse.x })
        } else if ui.hovering(place.pedal) {
            let x = ui.mouse.x;
            let near = |tick: Tick| (map.x(tick) - x).abs() < 6.0;
            let edge = song.pedal.iter().find(|(down, up)| near(*down) || near(*up)).copied();
            let inside = song.pedal.iter().find(|(down, up)| (*down as f32..*up as f32).contains(&at)).copied();
            ui.point(if edge.is_some() { CursorIcon::EWResize } else { CursorIcon::Pointer });
            if !ui.grab(HELD, place.pedal) {
                None
            } else if let Some(old) = inside.filter(|_| ui.twice()) {
                work.change("Lift the pedal", |s| s.pedal.retain(|p| *p != old));
                None
            } else if let Some(old) = edge {
                take(Hold::Foot { old, other: if near(old.0) { old.1 } else { old.0 } })
            } else if inside.is_none() {
                take(Hold::Press(self.snapped(work.song(), at)))
            } else {
                None
            }
        } else if ui.hovering(place.parts) {
            let part = song.parts.iter().rposition(|p| p.at as f32 <= at);
            ui.point(CursorIcon::Pointer);
            if ui.grab(HELD, place.parts) {
                match part.filter(|_| at < song.end as f32) {
                    Some(i) => {
                        work.picked = Picked::Part(i);
                        take(Hold::Part(i))
                    }
                    None => take(Hold::Ruler(at as Tick)),
                }
            } else {
                None
            }
        } else if ui.hovering(place.chords) {
            let sung = work.sung_at(at as Tick).copied();
            // the ends of one that you wrote can be moved
            let x = ui.mouse.x;
            let near = |tick: Tick| (map.x(tick) - x).abs() < 6.0;
            let edge = work.seen().chords.iter().find(|s| s.yours && (near(s.until) || near(s.at) && s.at > 0)).copied();
            ui.point(if edge.is_some() { CursorIcon::EWResize } else { CursorIcon::Pointer });
            if !ui.grab(HELD, place.chords) {
                None
            } else if let Some(s) = edge {
                work.picked = Picked::Chord(s.at);
                take(Hold::Chord { old: (s.at, s.until), other: if near(s.until) { s.at } else { s.until } })
            } else {
                work.picked = sung.map_or(Picked::Nothing, |s| Picked::Chord(s.at));
                None
            }
        } else {
            None
        };
        if self.hold.is_some() {
            (self.moved, self.began) = (false, ui.mouse);
        }
        if let Some(note) = tried {
            app.try_notes(&[note]);
        }
    }

    fn drag(&mut self, app: &mut App, ui: &mut Ui, map: &Map, place: &Place) {
        let grid = self.grid_ticks();
        let (free, in_key) = (keys::command(), self.in_key);
        let now = map.tick(ui.mouse.x);
        let snap = |song: &Song, at: f32| if free { at.round().max(0.0) as Tick } else { song.snapped(at.round() as Tick, grid) };
        let height = map.height(ui.mouse.y);
        let mut tried = None;
        let Some(work) = app.work_mut() else { return };
        match self.hold.as_mut() {
            Some(Hold::Ruler(from)) if self.moved => {
                let song = work.song();
                // all the bars it touches, or beats with Command
                let (a, b) = ((*from).min(now as Tick).max(0), (*from).max(now as Tick).max(0));
                let (first, last) = (song.bar_at(a), song.bar_at(b));
                let (a, b) = if free {
                    let beat = |bar: Bar, at: Tick| song.snapped(at, bar.length / bar.beats());
                    (beat(first, a), beat(last, b))
                } else {
                    (first.at, last.end())
                };
                let b = b.min(song.end);
                work.picked = if a >= b { Picked::Nothing } else { Picked::Stretch(a, b) };
            }
            Some(Hold::Frame { at, before }) if self.moved => {
                let (from, to) = (at.0.min(now), at.0.max(now));
                let (low, high) = (at.1.min(height), at.1.max(height));
                let mut ids = before.clone();
                let inside = work.song().notes.iter().filter(|n| (n.at as f32) < to && n.end() as f32 > from && (n.pitch as f32) < high && n.pitch as f32 + 1.0 > low);
                ids.extend(inside.map(|n| n.id));
                work.picked = if ids.is_empty() { Picked::Nothing } else { Picked::Notes(ids) };
            }
            Some(Hold::Move { ids, began, from, tried: last }) if self.moved => {
                let by = snap(work.song(), *began as f32 + now - from.0) - *began;
                let up = height.floor() as i32 - from.1.floor() as i32;
                let copies = option();
                work.drag(|song| {
                    let moved = if copies { twins(song, ids) } else { ids.clone() };
                    song.shift(&moved, by, up);
                    if in_key && up != 0 {
                        for i in 0..song.notes.len() {
                            if moved.contains(&song.notes[i].id) {
                                song.notes[i].pitch = into_key(song, song.notes[i].pitch);
                            }
                        }
                    }
                });
                if up != *last {
                    *last = up;
                    tried = ids.iter().next().and_then(|id| work.song().note(*id)).filter(|_| ids.len() == 1).map(|n| (n.pitch, n.velocity));
                }
            }
            Some(Hold::Stretch { ids, end, from }) if self.moved => {
                let by = snap(work.song(), *end as f32 + now - *from) - *end;
                work.drag(|song| song.stretch(ids, by));
            }
            Some(Hold::Draw { at, pitch }) => {
                let (at, pitch) = (*at, *pitch);
                let long = if self.moved { (snap(work.song(), now) - at).max(if free { 20 } else { grid }) } else { self.long.max(20) };
                self.long = long;
                let split = if work.song().notes.is_empty() { 60 } else { fence(work.song().notes.iter().map(|n| n.pitch)) };
                work.drag(|song| _ = song.add(at, long, pitch, 80, if pitch < split { Hand::L } else { Hand::R }));
            }
            Some(Hold::Loud { set, last }) => {
                let (from, to) = (last.min(ui.mouse.x) - 5.0, last.max(ui.mouse.x) + 5.0);
                *last = ui.mouse.x;
                let level = 1.0 - (ui.mouse.y - place.loud.y - 6.0) / (place.loud.h - 10.0);
                let velocity = (level * 127.0).round().clamp(1.0, 127.0) as u8;
                let only = work.chosen();
                let there = work.song().notes.iter().filter(|n| (from..to).contains(&map.x(n.at)) && (only.is_empty() || only.contains(&n.id)));
                there.map(|n| n.id).for_each(|id| _ = set.insert(id, velocity));
                work.drag(|song| song.notes.iter_mut().for_each(|n| n.velocity = set.get(&n.id).copied().unwrap_or(n.velocity)));
            }
            Some(Hold::Press(from)) if self.moved => {
                let (a, b) = (*from, snap(work.song(), now));
                work.drag(|song| song.pedal.extend((a != b).then_some((a.min(b), a.max(b)))));
            }
            Some(Hold::Foot { old, other }) if self.moved => {
                let (old, b) = (*old, *other);
                let a = snap(work.song(), now);
                work.drag(|song| {
                    song.pedal.retain(|p| *p != old);
                    song.pedal.extend((a != b).then_some((a.min(b), a.max(b))));
                });
            }
            Some(Hold::Chord { old, other }) if self.moved => {
                let (old, b) = (*old, *other);
                let song = work.song();
                let bar = song.bar_at(now as Tick);
                let a = song.snapped(now.round() as Tick, bar.length / bar.beats());
                work.drag(|song| {
                    let Some(chord) = song.chords.iter().find(|c| c.at <= old.0 && c.until >= old.1).map(|c| c.chord) else { return };
                    song.forget_chords(old.0, old.1);
                    if a != b {
                        song.name_chord(a.min(b), a.max(b), chord);
                    }
                });
            }
            _ => {}
        }
        if let Some(note) = tried {
            app.try_notes(&[note]);
        }
    }

    fn drop(&mut self, app: &mut App, ui: &Ui, map: &Map) {
        let Some(hold) = self.hold.take() else { return };
        let playing = app.is_playing();
        let at = map.tick(ui.mouse.x);
        let Some(work) = app.work_mut() else { return };
        let mut go = None;
        match hold {
            Hold::Ruler(_) if !self.moved => go = Some(self.snapped(work.song(), at)),
            Hold::Ruler(_) => {
                // what goes round and round goes along with what is chosen
                if let (Some(_), Picked::Stretch(from, to)) = (work.looped, work.picked.clone()) {
                    app.loop_song(Some((from, to)));
                }
            }
            Hold::Frame { .. } if !self.moved => {
                work.picked = Picked::Nothing;
                go = (!playing).then(|| self.snapped(work.song(), at));
            }
            Hold::Frame { .. } => {}
            Hold::Move { ids, .. } => {
                let copies = option() && self.moved;
                let before = work.song().notes.len();
                let made: BTreeSet<u32> = if copies { work.song().notes.iter().rev().take(ids.len().min(before)).map(|n| n.id).collect() } else { BTreeSet::new() };
                if work.let_go(if copies { "Copy notes" } else { "Move notes" }) && copies {
                    work.picked = Picked::Notes(made);
                } else if !self.moved && ids.len() > 1 && !shift() {
                    // a click on one of many leaves only that one
                    let song = work.song();
                    if let Some((i, _)) = note_under(song, map, ui.mouse) {
                        work.picked = Picked::Notes(BTreeSet::from([song.notes[i].id]));
                    }
                }
            }
            Hold::Stretch { .. } => _ = work.let_go("Stretch notes"),
            Hold::Draw { .. } => {
                let id = work.song().notes.last().map(|n| n.id);
                work.let_go("Add a note");
                work.picked = id.filter(|id| work.song().note(*id).is_some() && !self.pencil).map_or(Picked::Nothing, |id| Picked::Notes(BTreeSet::from([id])));
            }
            Hold::Loud { .. } => _ = work.let_go("Loudness"),
            Hold::Press(_) | Hold::Foot { .. } => _ = work.let_go("Pedal"),
            Hold::Chord { old, other } => {
                if work.let_go("Move a chord") {
                    let mid = work.song().chords.iter().find(|c| c.at == other || c.until == other).map(|c| c.at);
                    work.picked = Picked::Chord(mid.unwrap_or(old.0));
                }
            }
            Hold::Part(i) => {
                if self.moved {
                    if let Some(to) = part_goes(work.song(), i, at) {
                        work.change("Move a part", |song| song.move_part(i, to));
                        work.picked = Picked::Part(to);
                    }
                } else {
                    go = (!playing).then(|| work.song().parts[i].at);
                }
            }
        }
        if let Some(at) = go {
            app.go_to_tick(at);
        }
    }

    // ---- how it looks ----

    fn draw(&mut self, app: &App, work: &Work, ui: &mut Ui, map: &Map, place: &Place, rect: Rect) {
        let song = work.song();
        let (x, w) = (place.notes.x, place.notes.w);
        let edges = (map.tick(x) as Tick - 1, map.tick(x + w) as Tick + 1);
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, theme().side);

        // ---- the ground ----
        let scale = song.key.scale();
        clip_to(place.notes, || {
            for pitch in LOWEST..=HIGHEST {
                let y = map.y(pitch as f32);
                if y > place.notes.y + place.notes.h || y + map.row < place.notes.y {
                    continue;
                }
                let dark = if self.in_key { scale >> (pitch % 12) & 1 == 0 } else { is_black(pitch) };
                if dark {
                    draw_rectangle(x, y, w, map.row, theme().panel);
                }
                if pitch % 12 == 0 || pitch % 12 == 5 {
                    draw_rectangle(x, (y + map.row).round() - 1.0, w, 1.0, fade(theme().line, if pitch % 12 == 0 { 1.0 } else { 0.55 }));
                }
            }
        });
        let grid = self.grid_ticks();
        let fine = grid as f32 * map.scale;
        let tall = place.pedal.y + place.pedal.h - place.parts.y;
        // when bars are only a few points wide, not every one has its line
        let step = [1usize, 2, 4, 8, 16, 32, 64].into_iter().find(|s| *s as f32 * QUARTER as f32 * 4.0 * map.scale > 34.0).unwrap_or(64);
        let mut bar = song.bar_at(edges.0.max(0));
        let mut number = work.seen().bars.partition_point(|b| b.at <= bar.at);
        clip_to(Rect::new(x, rect.y, w, rect.h), || {
            while bar.at < edges.1 {
                let at = map.x(bar.at).round();
                let there = bar.at < song.end;
                let strength = if there { 1.0 } else { 0.4 };
                if (number - 1) % step == 0 {
                    draw_rectangle(at, place.parts.y, 1.0, tall, fade(theme().edge, strength));
                    draw_rectangle(at, place.ruler.y + RULER - 7.0, 1.0, 7.0, fade(theme().edge, strength));
                    ui.text(&number.to_string(), at + 6.0, place.ruler.y + 18.0, 11.5, Weight::Medium, if there { SOFT } else { 0.3 });
                }
                let beat = bar.length / bar.beats();
                if beat as f32 * map.scale > 14.0 {
                    let small = if fine > 8.0 { grid } else { beat };
                    let mut t = bar.at + small;
                    while t < bar.end() {
                        let on_beat = (t - bar.at) % beat == 0;
                        let x = map.x(t).round();
                        draw_rectangle(x, place.notes.y, 1.0, place.notes.h, fade(theme().line, if on_beat { 0.9 } else { 0.42 } * strength));
                        t += small;
                    }
                }
                bar = song.bar_at(bar.end());
                number += 1;
            }
            // before the beginning and beyond the end nothing is written
            draw_rectangle(x, place.parts.y, (map.x(0) - x).max(0.0), tall, fade(theme().page, 0.55));
            let end = map.x(song.end).max(x);
            if app.studio.recording.is_none() {
                draw_rectangle(end, place.parts.y, (x + w - end).max(0.0), tall, fade(theme().page, 0.55));
            }
        });

        // ---- what is chosen ----
        let within = |from: Tick, to: Tick, lane: Rect| Rect::new(map.x(from), lane.y, (to - from) as f32 * map.scale, lane.h);
        let across = Rect::new(x, rect.y, w, rect.h);
        clip_to(across, || {
            if let Some((from, to)) = work.stretch().filter(|_| !matches!(work.picked, Picked::Notes(_))) {
                let r = within(from, to, Rect::new(x, place.ruler.y, w, rect.h));
                draw_rectangle(r.x, r.y, r.w, r.h, ui.ink(0.025));
                draw_rectangle(r.x, place.ruler.y, r.w, RULER, ui.ink(0.09));
            }
            if let Some((from, to)) = work.looped {
                let r = within(from, to, place.ruler);
                fill(r.x, r.y + r.h - 5.0, r.w, 4.0, 2.0, ui.ink(0.85));
            }
        });

        self.parts(work, ui, map, place, across);
        self.chords(work, ui, map, place, across);

        // ---- the notes ----
        let now = map.x(app.song_tick());
        let sounds = app.is_playing() && app.audio.clock.lead_seconds() <= 0.0;
        let tick = app.song_tick();
        let chosen = if matches!(work.picked, Picked::Notes(_)) { work.chosen() } else { BTreeSet::new() };
        let some = !chosen.is_empty();
        let mut lit = vec![false; 128];
        app.hands.keys.keys().for_each(|p| lit[*p as usize] = true);
        clip_to(place.notes, || {
            for n in song.notes.iter().filter(|n| n.at < edges.1 && n.end() > edges.0) {
                let r = Rect::new(map.x(n.at) + 0.5, map.y(n.pitch as f32) + 0.5, (n.length as f32 * map.scale - 1.0).max(2.5), map.row - 1.0);
                let here = sounds && (n.at..n.end()).contains(&tick);
                lit[n.pitch as usize] |= here;
                if r.y > place.notes.y + place.notes.h || r.y + r.h < place.notes.y {
                    continue;
                }
                let is_chosen = chosen.contains(&n.id);
                let strong = match n.hand {
                    Hand::R => 0.62,
                    Hand::L => 0.36,
                };
                let color = if here { theme().accent } else if is_chosen { theme().ink } else { mix(theme().page, theme().ink, strong) };
                let shape = Shape::new(r, (r.h * 0.28).min(r.w / 2.0).min(5.0));
                shape.fill(color);
                if here {
                    shape.outline(1.0, theme().accent_edge);
                }
                // its name, where there is room for it
                if map.row >= 12.5 && r.w > 30.0 {
                    let name = song.key.names()[n.pitch as usize % 12];
                    ui.fonts.draw(name, r.x + 6.0, r.y + r.h / 2.0 + 3.8, 10.5, Weight::Medium, fade(written_on(color), 0.8));
                }
            }
            if let Some(recording) = &app.studio.recording {
                let fresh = |at: Tick, end: Tick, pitch: u8| {
                    let r = Rect::new(map.x(at) + 0.5, map.y(pitch as f32) + 0.5, ((end - at) as f32 * map.scale - 1.0).max(2.5), map.row - 1.0);
                    Shape::new(r, (r.h * 0.28).min(r.w / 2.0).min(5.0)).fill(theme().accent);
                };
                recording.taken.notes.iter().for_each(|(at, length, pitch, _)| fresh(*at, at + length, *pitch));
                recording.taken.held().for_each(|(pitch, at)| fresh(at, tick.max(at), pitch));
            }
            if let (Some(Hold::Frame { at, .. }), true) = (&self.hold, self.moved) {
                let from = vec2(map.x + (at.0 - map.left) * map.scale, map.y + (HIGHEST as f32 + 1.0 - at.1) * map.row);
                let r = Rect::new(from.x.min(ui.mouse.x), from.y.min(ui.mouse.y), (from.x - ui.mouse.x).abs(), (from.y - ui.mouse.y).abs());
                draw_rectangle(r.x, r.y, r.w, r.h, ui.ink(0.06));
                Shape::new(r, 2.0).outline(1.0, ui.ink(0.4));
            }
        });

        // ---- how loud ----
        draw_rectangle(x, place.loud.y, w, 1.0, theme().line);
        clip_to(place.loud, || {
            let foot = place.loud.y + place.loud.h - 4.0;
            for front in [false, true] {
                for n in song.notes.iter().filter(|n| (edges.0..edges.1).contains(&n.at) && (some && chosen.contains(&n.id)) == front) {
                    let h = n.velocity as f32 / 127.0 * (place.loud.h - 12.0);
                    let color = if front { theme().ink } else { mix(theme().page, theme().ink, if some { 0.22 } else { 0.5 }) };
                    let at = map.x(n.at).round();
                    draw_rectangle(at, foot - h, 2.0, h, color);
                    fill(at - 2.0, foot - h - 2.5, 6.0, 5.0, 2.5, color);
                }
            }
        });

        // ---- the pedal ----
        draw_rectangle(x, place.pedal.y, w, 1.0, theme().line);
        clip_to(place.pedal, || {
            for (down, up) in song.pedal.iter().filter(|(down, up)| *down < edges.1 && *up > edges.0) {
                let r = Rect::new(map.x(*down) + 1.0, place.pedal.y + 8.0, ((up - down) as f32 * map.scale - 2.0).max(2.0), place.pedal.h - 15.0);
                let here = sounds && (*down..*up).contains(&tick);
                Shape::new(r, 3.5).fill(if here { theme().accent } else { mix(theme().page, theme().ink, 0.3) });
            }
        });

        // ---- where we are ----
        clip_to(across, || {
            let at = now.round();
            draw_rectangle(at - 1.0, place.ruler.y + 14.0, 3.0, rect.h - 14.0, theme().accent_edge);
            draw_rectangle(at, place.ruler.y + 14.0, 1.0, rect.h - 14.0, theme().accent);
            let head = Shape::radii(Rect::new(at - 5.5, place.ruler.y + 6.0, 12.0, 13.0), 3.0, 6.0);
            head.fill(theme().accent);
            head.outline(1.0, theme().accent_edge);
        });

        // ---- the side ----
        let gutter = Rect::new(rect.x, rect.y, GUTTER, rect.h);
        draw_rectangle(gutter.x, gutter.y, gutter.w, gutter.h, theme().page);
        for (name, lane) in [(say("Parts"), place.parts), (say("Chords"), place.chords), (say("Loud"), place.loud), (say("Pedal"), place.pedal)] {
            let size = 11.5 * (gutter.w * 0.88 / ui.fonts.width(name, 11.5, Weight::Medium)).min(1.0);
            ui.centred(name, gutter.x + gutter.w / 2.0, lane.y + lane.h / 2.0, size, Weight::Medium, SOFT);
            draw_rectangle(gutter.x, lane.y, gutter.w, 1.0, theme().line);
        }
        draw_rectangle(x, place.parts.y, w, 1.0, theme().line);
        draw_rectangle(x, place.chords.y, w, 1.0, theme().line);
        draw_rectangle(x, place.notes.y, w, 1.0, theme().line);
        self.piano(ui, map, Rect::new(gutter.x, place.notes.y, GUTTER, place.notes.h), &lit);
        draw_rectangle(x - 1.0, rect.y, 1.0, rect.h, theme().edge);
    }

    /// the keys, standing on end
    fn piano(&mut self, ui: &Ui, map: &Map, rect: Rect, lit: &[bool]) {
        for (light, lit) in self.light.iter_mut().zip(lit) {
            *light = towards(*light, *lit as u8 as f32, ui.step(), if *lit { 60.0 } else { 16.0 });
        }
        let ivory = if theme().is_dark() { rgb(0xF7F5F0) } else { WHITE };
        clip_to(rect, || {
            draw_rectangle(rect.x, rect.y, rect.w, rect.h, ivory);
            for pitch in LOWEST..=HIGHEST {
                let y = map.y(pitch as f32);
                if y > rect.y + rect.h || y + map.row < rect.y {
                    continue;
                }
                let light = self.light[pitch as usize];
                if is_black(pitch) {
                    // the line between the white keys goes on beside it
                    draw_rectangle(rect.x, y + map.row / 2.0, rect.w, 1.0, rgb(0xD6D6DA));
                    let key = Shape::new(Rect::new(rect.x - 4.0, y + 0.5, rect.w * 0.6 + 4.0, map.row - 1.0), 2.5);
                    key.fill(JET);
                    key.fill(fade(theme().accent, light));
                } else {
                    if light > 0.01 {
                        // as far as the middle of the black ones beside it
                        let (up, down) = (is_black(pitch + 1) && pitch < HIGHEST, is_black(pitch.wrapping_sub(1)) && pitch > LOWEST);
                        let half = map.row / 2.0;
                        let top = y - if up { half } else { 0.0 };
                        let tall = map.row + if up { half } else { 0.0 } + if down { half } else { 0.0 };
                        draw_rectangle(rect.x, top, rect.w, tall, fade(theme().accent, light));
                    }
                    if pitch % 12 == 0 || pitch % 12 == 5 {
                        draw_rectangle(rect.x, (y + map.row).round() - 1.0, rect.w, 1.0, rgb(0xD6D6DA));
                    }
                    if pitch % 12 == 0 {
                        ui.fonts.draw(&format!("C{}", pitch / 12 - 1), rect.x + rect.w - 20.0, y + map.row / 2.0 + 3.6, 10.0, Weight::Medium, fade(JET, 0.6));
                    }
                }
            }
        });
    }

    fn parts(&self, work: &Work, ui: &Ui, map: &Map, place: &Place, across: Rect) {
        let song = work.song();
        clip_to(across.intersect(place.parts).unwrap_or(place.parts), || {
            for (i, part) in song.parts.iter().enumerate() {
                let (at, end) = song.part(i).unwrap_or_default();
                let r = Rect::new(map.x(at) + 1.0, place.parts.y + 5.0, (end - at) as f32 * map.scale - 2.0, PARTS - 9.0);
                if r.x > place.parts.x + place.parts.w || r.x + r.w < place.parts.x {
                    continue;
                }
                let here = work.picked == Picked::Part(i);
                let shape = Shape::new(r, 7.0);
                shape.fill(if here { theme().ink } else { theme().chosen });
                // its name stays in view while any of it is
                let left = r.x.max(place.parts.x) + 10.0;
                let name = ui.fonts.fit(&part.name, 12.5, Weight::Medium, r.x + r.w - left - 6.0);
                ui.fonts.draw(&name, left, r.y + r.h / 2.0 + 4.5, 12.5, Weight::Medium, if here { theme().page } else { ui.ink(0.9) });
            }
            if let (Some(Hold::Part(i)), true) = (&self.hold, self.moved) {
                if let Some(to) = part_goes(song, *i, map.tick(ui.mouse.x)) {
                    let at = if to > *i { song.part(to).map_or(song.end, |p| p.1) } else { song.parts[to].at };
                    fill(map.x(at) - 1.5, place.parts.y + 2.0, 3.0, PARTS - 3.0, 1.5, ui.ink(1.0));
                }
            }
        });
    }

    fn chords(&self, work: &Work, ui: &Ui, map: &Map, place: &Place, across: Rect) {
        let song = work.song();
        // while one is dragged the song knows, and what is heard doesn't yet
        let dragged = matches!(self.hold, Some(Hold::Chord { .. })) && self.moved;
        clip_to(across.intersect(place.chords).unwrap_or(place.chords), || {
            for s in work.seen().chords.iter() {
                let Some(chord) = s.chord else { continue };
                let r = Rect::new(map.x(s.at) + 1.0, place.chords.y + 5.0, (s.until - s.at) as f32 * map.scale - 2.0, CHORDS - 10.0);
                if r.x > place.chords.x + place.chords.w || r.x + r.w < place.chords.x || dragged && s.yours {
                    continue;
                }
                self.chord(ui, &s.key, &chord, r, place, work.picked == Picked::Chord(s.at), s.yours);
            }
            for c in song.chords.iter().filter(|_| dragged) {
                let r = Rect::new(map.x(c.at) + 1.0, place.chords.y + 5.0, (c.until - c.at) as f32 * map.scale - 2.0, CHORDS - 10.0);
                self.chord(ui, &song.key, &c.chord, r, place, false, true);
            }
        });
    }

    /// one chord; those that are only heard in the notes have no ground
    #[allow(clippy::too_many_arguments)]
    fn chord(&self, ui: &Ui, key: &Key, chord: &crate::chords::Chord, r: Rect, place: &Place, chosen: bool, yours: bool) {
        let shape = Shape::new(r, 8.0);
        if chosen {
            shape.fill(theme().ink);
        } else {
            shape.fill(if yours { theme().panel } else { theme().page });
            shape.outline(1.0, theme().edge);
        }
        let ink = |strength: f32| if chosen { fade(theme().page, strength) } else { ui.ink(strength) };
        let left = r.x.max(place.chords.x) + 9.0;
        let room = r.x + r.w - left - 5.0;
        // where there is little room the bass goes first, then what kind it is
        let names = key.names_for(chord);
        let ways = [chord.short(names), crate::chords::Chord { bass: None, ..*chord }.short(names), names[chord.root as usize % 12].to_string()];
        let size = |name: &str| (14.5 * (room / ui.fonts.width(name, 14.5, Weight::Semi).max(1.0))).min(14.5);
        let Some(name) = ways.iter().find(|name| size(name) >= 11.0) else { return };
        let size = size(name);
        let cy = r.y + r.h / 2.0;
        let w = ui.fonts.draw(name, left, cy + size * 0.35, size, Weight::Semi, ink(0.95));
        let numeral = key.numeral(chord);
        let numeral_w = ui.fonts.width(&numeral, 11.5, Weight::Regular);
        let there = smooth(numeral_w + 12.0, numeral_w + 26.0, room - w);
        if there > 0.0 {
            ui.fonts.draw(&numeral, r.x + r.w - numeral_w - 8.0, cy + 4.0, 11.5, Weight::Regular, ink(SOFT * there));
        }
    }
}

/// the note there, by its place in the list, and whether it is its end. The one
/// on top is the one drawn last
fn note_under(song: &Song, map: &Map, mouse: Vec2) -> Option<(usize, bool)> {
    let (at, pitch) = (map.tick(mouse.x), map.pitch(mouse.y));
    let slack = 2.0 / map.scale;
    let i = song.notes.iter().rposition(|n| n.pitch == pitch && n.at as f32 - slack <= at && n.end() as f32 + slack >= at)?;
    let n = &song.notes[i];
    let (x, end) = (map.x(n.at), map.x(n.end()));
    // a short one can still be moved by its beginning
    Some((i, end - mouse.x < END.min((end - x) * 0.4)))
}

/// the same notes once more. Gives the new ones, which come last in the song
fn twins(song: &mut Song, ids: &BTreeSet<u32>) -> BTreeSet<u32> {
    let old: Vec<_> = song.notes.iter().filter(|n| ids.contains(&n.id)).copied().collect();
    old.into_iter().map(|n| song.add(n.at, n.length, n.pitch, n.velocity, n.hand)).collect()
}

/// what number a part has when it is let go here, if that is another
fn part_goes(song: &Song, i: usize, at: f32) -> Option<usize> {
    let middle = |i: usize| song.part(i).map_or(0.0, |(from, to)| (from + to) as f32 / 2.0);
    let to = (0..song.parts.len()).filter(|j| *j != i && middle(*j) < at).count();
    (to != i).then_some(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_in_the_window_is_a_moment_and_a_key() {
        let map = Map { x: 100.0, left: 480.0, scale: 0.1, y: 50.0, row: 10.0 };
        assert_eq!((map.x(480), map.x(960), map.tick(148.0)), (100.0, 148.0, 960.0));
        let y = map.y(60.0);
        assert_eq!((map.pitch(y + 0.5), map.pitch(y + 9.5), map.pitch(y + 10.5)), (60, 60, 59));
        assert!((map.height(y + 10.0) - 60.0).abs() < 0.001);
    }

    #[test]
    fn the_note_under_the_mouse() {
        let mut song = Song::new("", 120.0, (4, 2), 1);
        song.add(0, 480, 60, 80, Hand::R);
        song.add(480, 480, 60, 80, Hand::R);
        song.tidy();
        let map = Map { x: 0.0, left: 0.0, scale: 0.1, y: 0.0, row: 10.0 };
        let y = map.y(60.0) + 5.0;
        assert_eq!(note_under(&song, &map, vec2(20.0, y)), Some((0, false)));
        assert_eq!(note_under(&song, &map, vec2(45.0, y)), Some((0, true)));
        assert_eq!(note_under(&song, &map, vec2(60.0, y)), Some((1, false)));
        assert_eq!(note_under(&song, &map, vec2(60.0, y - 10.0)), None);
    }

    #[test]
    fn a_part_goes_where_it_is_let_go() {
        let mut song = Song::new("", 120.0, (4, 2), 6);
        for (i, name) in ["A", "B", "C"].iter().enumerate() {
            song.parts.push(crate::studio::song::Part { at: i as Tick * QUARTER * 8, name: name.to_string() });
        }
        let bar = QUARTER as f32 * 4.0;
        assert_eq!([part_goes(&song, 0, bar), part_goes(&song, 0, bar * 3.5), part_goes(&song, 0, bar * 6.0), part_goes(&song, 2, 0.0)], [None, Some(1), Some(2), Some(0)]);
    }

    #[test]
    fn notes_stay_in_the_key() {
        let mut song = Song::new("", 120.0, (4, 2), 1);
        song.key = Key { tonic: 7, minor: false };
        assert_eq!([into_key(&song, 65), into_key(&song, 66), into_key(&song, 70)], [66, 66, 71]);
    }
}
