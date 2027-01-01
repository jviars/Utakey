//! The panel beside a song: what can be done with whatever is chosen, or with
//! the song itself while nothing is.

use std::collections::BTreeSet;

use macroquad::prelude::*;

use crate::i18n::say;
use crate::app::studio::{bar_and_beat, GRIDS};
use crate::app::App;
use crate::chords::{Chord, KINDS};
use crate::menubar::Command;
use crate::midi::Hand;
use crate::panels;
use crate::render::gfx::{disc, fade, fill, mix, rgb, Shape};
use crate::render::palette::{JET, SOFT};
use crate::render::theme::theme;
use crate::render::words::Weight;
use crate::studio::lanes::Lanes;
use crate::studio::shelf::Shelf;
use crate::studio::song::{Metre, Song, Tick, QUARTER};
use crate::studio::{Picked, Sung, Work};
use crate::ui::{draw_icon, Face, Icon, Scroll, Ui};

const METRES: [(&str, Metre); 5] = [("2/4", (2, 2)), ("3/4", (3, 2)), ("4/4", (4, 2)), ("5/4", (5, 2)), ("6/8", (6, 3))];
pub fn part_names() -> [&'static str; 8] {
    [say("Intro"), say("Verse"), say("Pre-chorus"), say("Chorus"), say("Bridge"), say("Solo"), say("Break"), say("Outro")]
}
const LINE: f32 = 36.0;
/// chords that go well one after the other, by their step in the key
const IN_MAJOR: &[&[usize]] = &[&[0, 4, 5, 3], &[5, 3, 0, 4], &[0, 5, 3, 4], &[3, 4, 2, 5], &[1, 4, 0, 0], &[0, 4, 5, 2, 3, 0, 3, 4]];
const IN_MINOR: &[&[usize]] = &[&[0, 5, 2, 6], &[0, 3, 4, 0], &[0, 6, 5, 4], &[5, 6, 0, 0], &[0, 5, 3, 4]];

/// from the top of the panel down
pub struct Page {
    pub x: f32,
    pub y: f32,
    pub w: f32,
}

impl Page {
    pub fn title(&mut self, ui: &Ui, words: &str, beneath: &str) {
        ui.text(&ui.fonts.fit(words, 20.0, Weight::Semi, self.w), self.x, self.y + 20.0, 20.0, Weight::Semi, 1.0);
        self.y += 30.0;
        if !beneath.is_empty() {
            self.y = ui.paragraph(beneath, self.x, self.y - 4.0, self.w, 13.0, SOFT) + 4.0;
        }
        self.y += 6.0;
    }

    /// a group begins
    pub fn head(&mut self, ui: &Ui, words: &str) {
        self.y += 14.0;
        ui.text(words, self.x, self.y + 12.0, 13.0, Weight::Semi, 1.0);
        self.y += 24.0;
    }

    /// words at the left, and what it is now at the right
    pub fn said(&mut self, ui: &Ui, words: &str, value: &str) {
        ui.text(words, self.x, self.y + 14.0, 13.5, Weight::Regular, 1.0);
        ui.text_right(value, self.x + self.w, self.y + 14.0, 13.5, Weight::Medium, SOFT);
        self.y += 24.0;
    }

    pub fn slider(&mut self, ui: &mut Ui, id: &str, words: &str, value: &str, at: f32) -> Option<f32> {
        self.said(ui, words, value);
        let moved = ui.slider(id, self.x, self.y + 8.0, self.w, at);
        self.y += 30.0;
        moved
    }

    pub fn line(&mut self, ui: &mut Ui, icon: Icon, words: &str, keys: &str) -> bool {
        let row = Rect::new(self.x - 8.0, self.y, self.w + 16.0, LINE);
        self.y += LINE;
        let hover = ui.hover(row);
        fill(row.x, row.y, row.w, row.h, 9.0, ui.ink(0.06 * hover));
        let cy = row.y + LINE / 2.0;
        draw_icon(icon, row.x + 17.0, cy, 17.0, ui.ink(SOFT + (1.0 - SOFT) * hover));
        ui.text(words, row.x + 36.0, cy + 5.0, 14.0, Weight::Regular, 1.0);
        ui.text_right(keys, row.x + row.w - 10.0, cy + 4.5, 12.5, Weight::Regular, SOFT);
        ui.clicked(row)
    }

    /// two buttons that share the row
    pub fn pair(&mut self, ui: &mut Ui, names: [&str; 2]) -> Option<usize> {
        let w = (self.w - 8.0) / 2.0;
        let mut pressed = None;
        for (i, name) in names.into_iter().enumerate() {
            if ui.button(Rect::new(self.x + i as f32 * (w + 8.0), self.y, w, 34.0), None, name, Face::Plain) {
                pressed = Some(i);
            }
        }
        self.y += 42.0;
        pressed
    }

    /// Less and more of something that is counted.
    pub fn stepper(&mut self, ui: &mut Ui, words: &str, value: &str) -> i32 {
        let cy = self.y + 17.0;
        ui.text(words, self.x, cy + 5.0, 13.5, Weight::Regular, 1.0);
        let right = self.x + self.w;
        let mut by = 0;
        for (cx, icon, step) in [(right - 17.0, Icon::Plus, 1), (right - 17.0 - if value.is_empty() { 38.0 } else { 98.0 }, Icon::Minus, -1)] {
            let rect = Rect::new(cx - 15.0, cy - 15.0, 30.0, 30.0);
            let hover = ui.hover(rect);
            Shape::new(rect, 9.0).fill(ui.tone(mix(theme().panel, theme().chosen, hover)));
            draw_icon(icon, cx, cy, 14.0, ui.ink(1.0));
            if ui.clicked(rect) {
                by = step;
            }
        }
        ui.centred(value, right - 66.0, cy, 13.5, Weight::Medium, 1.0);
        self.y += 40.0;
        by
    }

    /// words to choose from, as many to a row as fit
    pub fn chips<'a>(&mut self, ui: &mut Ui, names: impl IntoIterator<Item = &'a str>, current: Option<usize>) -> Option<usize> {
        let (mut x, mut pressed) = (self.x, None);
        for (i, name) in names.into_iter().enumerate() {
            let w = (ui.fonts.width(name, 13.0, Weight::Medium) + 22.0).max(34.0).round();
            if x + w > self.x + self.w + 0.5 {
                (x, self.y) = (self.x, self.y + 36.0);
            }
            let rect = Rect::new(x, self.y, w, 30.0);
            x += w + 6.0;
            let here = current == Some(i);
            let hover = ui.hover(rect);
            let ground = if here { theme().ink } else { mix(theme().panel, theme().chosen, hover) };
            Shape::new(rect, 9.0).fill(ui.tone(ground));
            let ink = if here { ui.tone(theme().page) } else { ui.ink(0.9) };
            ui.fonts.centred(name, rect.x + w / 2.0, rect.y + 15.0, 13.0, Weight::Medium, ink);
            if ui.clicked(rect) {
                pressed = Some(i);
            }
        }
        self.y += 40.0;
        pressed
    }

    /// Twelve keys to choose a note on. The one that is chosen is down.
    pub fn octave(&mut self, ui: &mut Ui, names: &[&str; 12], current: Option<u8>) -> Option<u8> {
        const WHITE: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
        let (w, h) = (self.w / 7.0, 74.0);
        let white = |i: usize| Rect::new((self.x + w * i as f32).round(), self.y, w.round() - 1.5, h);
        let black = |i: usize| Rect::new((self.x + w * (i + 1) as f32 - w * 0.31).round() - 1.0, self.y, (w * 0.62).round(), h * 0.6);
        let blacks = [(0, 1u8), (1, 3), (3, 6), (4, 8), (5, 10)];
        let over = blacks.iter().find(|(i, _)| ui.hovering(black(*i))).map(|b| b.1);
        let over = over.or_else(|| (0..7).find(|i| ui.hovering(white(*i))).map(|i| WHITE[i]));
        let ivory = if theme().is_dark() { rgb(0xF7F5F0) } else { macroquad::color::WHITE };
        let down = |note: u8| current == Some(note);
        for (i, note) in WHITE.into_iter().enumerate() {
            let r = white(i);
            let key = Shape::radii(r, 3.0, 7.0);
            key.fill(ui.tone(if down(note) { theme().accent } else if over == Some(note) { mix(ivory, JET, 0.08) } else { ivory }));
            key.outline(1.0, ui.tone(if down(note) { theme().accent_edge } else { mix(ivory, JET, 0.16) }));
            ui.fonts.centred(names[note as usize], r.x + r.w / 2.0, r.y + h - 13.0, 12.0, Weight::Medium, ui.tone(fade(JET, if down(note) { 1.0 } else { 0.62 })));
        }
        for (i, note) in blacks {
            let r = black(i);
            let key = Shape::radii(r, 0.0, 5.0);
            key.fill(ui.tone(if down(note) { theme().accent } else if over == Some(note) { mix(JET, macroquad::color::WHITE, 0.2) } else { JET }));
            if down(note) {
                key.outline(1.0, ui.tone(theme().accent_edge));
                ui.fonts.centred(names[note as usize], r.x + r.w / 2.0, r.y + r.h - 10.0, 10.5, Weight::Medium, ui.tone(JET));
            }
        }
        let pressed = ui.clicked(Rect::new(self.x, self.y, self.w, h));
        self.y += h + 12.0;
        over.filter(|_| pressed)
    }
}

pub struct Side {
    page: Scroll,
    shelf: Shelf,
    /// what is chosen, the patterns, or after those what extensions put there
    tab: usize,
    /// a few words by what the mouse is on: in the middle where, and beneath what
    pub tip: Option<(String, f32, f32)>,
    /// how much of the way onto the beat, and how much later every second place
    strength: f32,
    swing: f32,
    /// the notes go along when a chord is changed
    along: bool,
    /// the part whose name is being written, and how it reads so far
    name: Option<(usize, String)>,
    /// what was chosen when it was drawn last
    about: u8,
}

impl Default for Side {
    fn default() -> Side {
        Side { page: Scroll::default(), shelf: Shelf::default(), tab: 0, tip: None, strength: 1.0, swing: 0.0, along: true, name: None, about: 0 }
    }
}

fn average(song: &Song, ids: &BTreeSet<u32>) -> f32 {
    let of = song.notes.iter().filter(|n| ids.is_empty() || ids.contains(&n.id)).map(|n| n.velocity as f32);
    let (sum, count) = of.fold((0.0, 0), |(sum, count), v| (sum + v, count + 1));
    if count == 0 { 80.0 } else { sum / count as f32 }
}

/// A slider that changes the song: it moves along with it, and all of that is
/// one step.
fn live(ui: &Ui, work: &mut Work, id: &str, name: &str, moved: Option<f32>, what: impl FnOnce(&mut Song, f32)) {
    match moved {
        Some(at) => work.drag(|song| what(song, at)),
        None if ui.holds(id) => _ = work.let_go(name),
        None => {}
    }
}

impl Side {
    pub fn leave(&mut self, app: &mut App) {
        self.name = None;
        self.shelf.leave(app);
    }

    /// what is about the song itself
    pub fn show_song(&mut self) {
        self.page = Scroll::default();
        self.tab = 0;
    }

    /// `seen` is as much of the panel as there is room for while it slides in
    pub fn update_and_draw(&mut self, app: &mut App, ui: &mut Ui, panel: Rect, seen: Rect, lanes: &mut Lanes) {
        if let Some(pattern) = app.studio.fresh.take().and_then(|id| app.registry.pattern(&id).cloned()) {
            (self.tab, self.page) = (1, Scroll::default());
            self.shelf.show_new(ui, &pattern);
        }
        let Some(work) = app.work() else { return };
        let picked = work.picked.clone();
        let theirs = app.panels.in_studio();
        let tab = if self.tab < theirs.len() + 2 { self.tab } else { 0 };
        let about = match &picked {
            _ if tab > 0 => 4 + tab as u8,
            Picked::Nothing => 0,
            Picked::Notes(_) => 1,
            Picked::Stretch(..) => 2,
            Picked::Chord(_) => 3,
            Picked::Part(_) => 4,
        };
        if about != self.about {
            (self.about, self.page) = (about, Scroll::default());
        }
        // a name that was being written is kept when you go on to something else
        if let Some((i, name)) = self.name.clone().filter(|(i, _)| !ui.typing() || picked != Picked::Part(*i)) {
            self.name = None;
            name_part(app, i, name.trim());
        }
        // which of the two, above what scrolls
        let (x, w) = (panel.x + 6.0, panel.w - 20.0);
        let names: Vec<&str> = [say("Edit"), say("Patterns")].into_iter().chain(theirs.iter().map(|p| p.title.as_str())).collect();
        if let Some(i) = ui.segments(Rect::new(x, panel.y, w, 36.0), &names, tab) {
            self.tab = i;
            self.shelf.leave(app);
            self.page = Scroll::default();
        }
        const TOP: f32 = 50.0;
        let seen = Rect::new(seen.x, seen.y + TOP, seen.w, seen.h - TOP);
        let mut page = Page { x, y: self.page.begin(ui, seen).round(), w };
        match picked {
            _ if tab == 1 => self.shelf.update_and_draw(app, ui, &mut page),
            _ if tab > 1 => page.y = panels::page(app, ui, (&theirs[tab - 2].by, &theirs[tab - 2].id), page.x, page.y, page.w),
            Picked::Nothing => self.song(app, ui, &mut page, lanes),
            Picked::Notes(ids) => self.notes(app, ui, &mut page, lanes, &ids),
            Picked::Stretch(from, to) => self.stretch(app, ui, &mut page, lanes, (from, to)),
            Picked::Chord(at) => self.chord(app, ui, &mut page, at),
            Picked::Part(i) => self.part(app, ui, &mut page, i),
        }
        self.page.end(ui, seen, page.y + 20.0);
    }

    // ---- the song ----

    fn song(&mut self, app: &mut App, ui: &mut Ui, page: &mut Page, lanes: &Lanes) {
        let now = app.song_tick();
        let Some(work) = app.work() else { return };
        let song = work.song();
        let (bpm, metre, key, end, empty) = (song.bpm_at(now), song.metre_at(now), song.key, song.end, song.notes.is_empty());
        let (bars, bar) = (work.seen().bars.len(), song.bar_at(end - 1).length);
        let about = match song.from.as_deref().and_then(|id| app.library.piece(id)) {
            Some(piece) => crate::say!("A copy of “{title}”. The piece itself stays as it is.", title = piece.display_title()),
            None if empty => say("Double-click in the notes to write one, or press the red button and play.").into(),
            None => String::new(),
        };
        page.title(ui, say("Song"), &about);
        if empty && song_has_no_chords(app) {
            self.begin(app, ui, page, (0, end));
            page.y += 10.0;
        }

        let to_bpm = |at: f32| (40.0 * 6f32.powf(at)).round();
        let moved = page.slider(ui, "studio-tempo", say("Tempo"), &crate::say!("{bpm} beats a minute", bpm = crate::i18n::fixed(bpm, 0)), (bpm / 40.0).ln() / 6f32.ln());
        let Some(work) = app.work_mut() else { return };
        live(ui, work, "studio-tempo", "Tempo", moved, |song, at| song.set_bpm(now, to_bpm(at)));
        if !empty {
            page.said(ui, say("Bars don’t fit the playing?"), "");
            page.y -= 2.0;
            if let Some(i) = page.pair(ui, [say("Half as many"), say("Twice as many")]) {
                let bpm = if i == 0 { bpm / 2.0 } else { bpm * 2.0 };
                work.change("Other bars", |song| song.count_anew(bpm, 0.0));
            }
        }

        page.head(ui, say("Beats in a bar"));
        let current = METRES.iter().position(|m| m.1 == metre).unwrap_or(usize::MAX);
        if let Some(i) = ui.segments(Rect::new(page.x, page.y, page.w, 36.0), &METRES.map(|m| m.0), current) {
            work.change("Beats in a bar", |song| {
                song.metres = vec![(0, METRES[i].1)];
                // as many bars as there are notes for
                if song.notes.is_empty() {
                    song.end = song.bar_at(0).length * bars as Tick;
                }
            });
        }
        page.y += 44.0;
        let more = page.stepper(ui, crate::say_ctx!("song length", "Length"), &crate::say!("{n} bars", n = bars));
        if more != 0 {
            work.change(if more > 0 { "Add a bar" } else { "Take a bar off" }, |song| {
                song.end = (song.end + more as Tick * bar).max(bar);
            });
        }

        page.head(ui, say("Key"));
        if let Some(tonic) = page.octave(ui, key.names(), Some(key.tonic)) {
            work.change("Key", |song| song.key.tonic = tonic);
        }
        if let Some(i) = ui.segments(Rect::new(page.x, page.y, page.w, 36.0), &[say("Major"), say("Minor")], key.minor as usize) {
            work.change("Key", |song| song.key.minor = i == 1);
        }
        page.y += 46.0;
        if !empty {
            let up = page.stepper(ui, say("Up or down a half step"), "");
            if up != 0 {
                work.change(if up > 0 { "Everything up" } else { "Everything down" }, |song| song.transpose(up));
            }
            self.feel(app, ui, page, lanes, &BTreeSet::new());
        }
        if !app.work().is_some_and(|w| w.song().parts.is_empty()) {
            return;
        }
        page.head(ui, say("Parts"));
        let words = say("Drag along the numbers above the notes to choose some bars. They can be an intro, a verse or a chorus, and go wherever you want them.");
        page.y = ui.paragraph(words, page.x, page.y - 6.0, page.w, 13.0, SOFT);
    }

    // ---- how it is played ----

    fn feel(&mut self, app: &mut App, ui: &mut Ui, page: &mut Page, lanes: &Lanes, ids: &BTreeSet<u32>) {
        let (_, grid) = GRIDS[lanes.grid.min(GRIDS.len() - 1)];
        let name = GRIDS[lanes.grid.min(GRIDS.len() - 1)].0;
        let Some(work) = app.work_mut() else { return };
        page.head(ui, say("Feel"));
        let loud = average(work.song(), ids);
        let moved = page.slider(ui, "studio-loud", say("Loudness"), &crate::i18n::fixed(loud, 0), loud / 127.0);
        live(ui, work, "studio-loud", "Loudness", moved, |song, at| {
            let by = at * 127.0 - average(song, ids);
            song.louder(ids, by.round() as i32);
        });
        if let Some(to) = page.slider(ui, "studio-strength", say("Onto the beat"), &crate::i18n::percent(self.strength * 100.0), self.strength) {
            self.strength = (to * 20.0).round() / 20.0;
        }
        if let Some(to) = page.slider(ui, "studio-swing", say("Swing"), &crate::i18n::percent(self.swing * 100.0), self.swing) {
            self.swing = (to * 20.0).round() / 20.0;
        }
        match page.pair(ui, [say("Straighten"), say("Loosen")]) {
            Some(0) => _ = work.change("Straighten", |song| song.straighten(ids, grid, self.strength, self.swing)),
            Some(_) => _ = work.change("Loosen", |song| song.loosen(ids, QUARTER / 24)),
            None => {}
        }
        let words = crate::say!("Straighten, also called quantize, goes by Snap: {name} now. Loosen puts back what no person gets exactly right.", name = name);
        page.y = ui.paragraph(&words, page.x, page.y, page.w, 12.5, SOFT);
    }

    // ---- notes ----

    fn notes(&mut self, app: &mut App, ui: &mut Ui, page: &mut Page, lanes: &Lanes, ids: &BTreeSet<u32>) {
        let Some(work) = app.work() else { return };
        let song = work.song();
        let chosen: Vec<_> = song.notes.iter().filter(|n| ids.contains(&n.id)).copied().collect();
        let Some(first) = chosen.first().copied() else { return };
        let (bar, beat) = bar_and_beat(work, first.at);
        let name = |pitch: u8| format!("{}{}", song.key.names()[pitch as usize % 12], pitch as i32 / 12 - 1);
        let title = if chosen.len() == 1 { name(first.pitch) } else { crate::say!("{n} notes", n = chosen.len()) };
        page.title(ui, &title, &crate::say!("From bar {bar}, beat {beat}", bar = bar, beat = beat));

        let hands: BTreeSet<bool> = chosen.iter().map(|n| n.hand == Hand::R).collect();
        let hand = if hands.len() == 1 { hands.contains(&true) as usize } else { usize::MAX };
        let same = chosen.iter().all(|n| n.length == first.length);
        let Some(work) = app.work_mut() else { return };
        page.head(ui, say("Hand"));
        if let Some(i) = ui.segments(Rect::new(page.x, page.y, page.w, 36.0), &[say("Left"), say("Right")], hand) {
            work.change("Other hand", |song| song.give_to(ids, if i == 1 { Hand::R } else { Hand::L }));
        }
        page.y += 42.0;
        page.head(ui, crate::say_ctx!("note length", "Length"));
        const LENGTHS: [(&str, Tick); 5] = [("1/16", QUARTER / 4), ("1/8", QUARTER / 2), ("1/4", QUARTER), ("1/2", QUARTER * 2), ("1/1", QUARTER * 4)];
        let at = LENGTHS.iter().position(|l| same && l.1 == first.length).unwrap_or(usize::MAX);
        if let Some(i) = ui.segments(Rect::new(page.x, page.y, page.w, 36.0), &LENGTHS.map(|l| l.0), at) {
            work.change("Length", |song| song.notes.iter_mut().filter(|n| ids.contains(&n.id)).for_each(|n| n.length = LENGTHS[i].1));
        }
        page.y += 46.0;
        let up = page.stepper(ui, say("Move by an octave"), "");
        if up != 0 {
            work.change("Move notes", |song| song.shift(ids, 0, up * 12));
        }
        self.feel(app, ui, page, lanes, ids);
        page.y += 12.0;
        self.lines(app, ui, page, &[Command::Copy, Command::Duplicate, Command::Delete]);
    }

    /// what the menu bar can do as well
    fn lines(&self, app: &mut App, ui: &mut Ui, page: &mut Page, commands: &[Command]) {
        for command in commands {
            let (icon, words, keys) = match command {
                Command::Copy => (Icon::Copy, say("Copy"), "⌘C"),
                Command::Paste => (Icon::Fetch, say("Paste where the line is"), "⌘V"),
                Command::Duplicate => (Icon::Plus, say("Duplicate"), "⌘D"),
                _ => (Icon::Bin, say("Delete"), "⌫"),
            };
            let keys = if cfg!(target_os = "macos") { keys.to_string() } else { keys.replace('⌘', "Ctrl ").replace('⌫', say("Del")) };
            if page.line(ui, icon, words, &keys) {
                app.edit_song(command);
            }
        }
    }

    // ---- something to begin with ----

    /// Chords that go well one after the other, a bar each, for as long as
    /// there is room.
    fn begin(&mut self, app: &mut App, ui: &mut Ui, page: &mut Page, (from, to): (Tick, Tick)) {
        let Some(work) = app.work() else { return };
        let key = work.sung_at(from).map_or(work.song().key, |s| s.key);
        let chords = key.chords();
        page.head(ui, say("Begin with chords"));
        for steps in if key.minor { IN_MINOR } else { IN_MAJOR } {
            let words = steps.iter().map(|i| chords[*i].short(key.names())).collect::<Vec<_>>().join("   ");
            let row = Rect::new(page.x - 8.0, page.y, page.w + 16.0, 34.0);
            page.y += 34.0;
            let hover = ui.hover(row);
            fill(row.x, row.y, row.w, row.h, 9.0, ui.ink(0.06 * hover));
            ui.text(&ui.fonts.fit(&words, 14.0, Weight::Medium, page.w), page.x, row.y + 22.0, 14.0, Weight::Medium, 1.0);
            if ui.clicked(row) {
                let Some(work) = app.work_mut() else { return };
                work.change("Chords", |song| {
                    let mut at = from;
                    for i in steps.iter().cycle() {
                        if at >= to {
                            break;
                        }
                        let end = song.bar_at(at).end().min(to);
                        song.name_chord(at, end, chords[*i]);
                        at = end;
                    }
                });
                work.picked = Picked::Stretch(from, to);
                // and now somebody has to play them
                self.tab = 1;
            }
        }
        page.y += 6.0;
    }

    // ---- some bars ----

    fn stretch(&mut self, app: &mut App, ui: &mut Ui, page: &mut Page, lanes: &Lanes, (from, to): (Tick, Tick)) {
        let Some(work) = app.work() else { return };
        let ((bar, beat), (last, end)) = (bar_and_beat(work, from), bar_and_beat(work, (to - 1).max(from)));
        let whole = beat == 1 && work.song().bar_at(to - 1).end() == to;
        let title = match (whole, bar == last) {
            (true, true) => crate::say!("Bar {bar}", bar = bar),
            (true, false) => crate::say!("Bars {bar} to {last}", bar = bar, last = last),
            _ => crate::say!("{bar}.{beat} to {last}.{end}", bar = bar, beat = beat, last = last, end = end),
        };
        let ids = work.chosen();
        let looped = work.looped == Some((from, to));
        let pastes = app.studio.clip.is_some();
        page.title(ui, &title, &match ids.len() {
            0 => say("Nothing sounds here yet").into(),
            1 => say("1 note").into(),
            n => crate::say!("{n} notes", n = n),
        });
        if ids.is_empty() {
            self.begin(app, ui, page, (from, to));
            page.y += 4.0;
        }
        page.head(ui, say("Make it a part"));
        if let Some(i) = page.chips(ui, part_names(), None) {
            if let Some(work) = app.work_mut() {
                work.change("Make a part", |song| song.make_part(from, to, part_names()[i]));
                let made = work.song().parts.iter().position(|p| p.at == from);
                work.picked = made.map_or(Picked::Nothing, Picked::Part);
            }
            return;
        }
        if page.line(ui, Icon::Loop, if looped { say("Stop looping") } else { say("Loop") }, "") {
            app.loop_song((!looped).then_some((from, to)));
        }
        let mut lines = vec![Command::Copy, Command::Duplicate];
        if pastes {
            lines.push(Command::Paste);
        }
        if !ids.is_empty() {
            lines.push(Command::Delete);
        }
        self.lines(app, ui, page, &lines);
        if !ids.is_empty() && page.line(ui, Icon::Pattern, say("Save as a pattern"), "") {
            app.save_bars();
        }
        let Some(work) = app.work_mut() else { return };
        if page.line(ui, Icon::Forth, say("Insert empty bars before"), "") {
            let empty = Song::new("", 120.0, work.song().metre_at(from), 1);
            let mut clip = empty.copy(0, to - from);
            clip.goes_like(work.song(), from);
            work.change("Make room", |song| song.insert(from, &clip));
            work.picked = Picked::Stretch(from, to);
        }
        if page.line(ui, Icon::Close, say("Remove these bars"), "") {
            work.change("Take bars out", |song| song.cut(from, to));
            work.picked = Picked::Nothing;
        }
        if !ids.is_empty() {
            self.feel(app, ui, page, lanes, &ids);
        }
    }

    // ---- a chord ----

    fn chord(&mut self, app: &mut App, ui: &mut Ui, page: &mut Page, at: Tick) {
        let Some(work) = app.work() else { return };
        let Some(sung) = work.sung_at(at).copied() else { return };
        let (key, names) = (sung.key, sung.key.names());
        let (bar, beat) = bar_and_beat(work, sung.at);
        let from = crate::say!("From bar {bar}, beat {beat}", bar = bar, beat = beat);
        let mut to = None;
        match sung.chord {
            Some(chord) => {
                page.title(ui, &chord.short(names), "");
                page.y -= 8.0;
                ui.text(&ui.fonts.fit(&chord.display_whole(names), 13.0, Weight::Regular, page.w), page.x, page.y + 8.0, 13.0, Weight::Regular, SOFT);
                ui.text(&crate::say!("{from}. {source}", from = from, source = if sung.yours { say("Written by you") } else { say("Heard in the notes") }), page.x, page.y + 26.0, 13.0, Weight::Regular, SOFT);
                // hear it by itself
                let play = Rect::new(page.x + page.w - 34.0, page.y - 24.0, 34.0, 34.0);
                let hover = ui.hover(play);
                disc(play.x + 17.0, play.y + 17.0, 17.0, ui.tone(mix(theme().panel, theme().chosen, hover)));
                draw_icon(Icon::Play, play.x + 18.0, play.y + 17.0, 13.0, ui.ink(1.0));
                if ui.clicked(play) {
                    app.try_chord(&chord);
                }
                page.y += 34.0;
            }
            None => page.title(ui, say("No chord"), &crate::say!("{from}. Choose one and it stands here, for a pattern to play.", from = from)),
        }

        page.head(ui, &crate::say!("Chords in {key}", key = key.display_name()));
        let chords = key.chords();
        if let Some(i) = chord_chips(ui, page, &chords.map(|c| (c.short(names), key.numeral(&c))), sung.chord.and_then(|now| chords.iter().position(|c| *c == Chord { bass: None, ..now }))) {
            to = Some(chords[i]);
        }

        page.head(ui, say("Any chord"));
        let now = sung.chord.unwrap_or(Chord::new(key.tonic, key.minor as u8));
        if let Some(root) = page.octave(ui, names, sung.chord.map(|c| c.root)) {
            to = Some(Chord { root, bass: None, ..now });
        }
        let kinds = KINDS.iter().map(|k| if k.written.is_empty() { "major" } else { k.written });
        if let Some(i) = page.chips(ui, kinds, sung.chord.map(|c| c.kind as usize)) {
            to = Some(Chord { kind: i as u8, bass: None, ..now });
        }
        if let Some(chord) = sung.chord {
            page.y -= 4.0;
            page.said(ui, say("At the bottom"), "");
            let notes: Vec<u8> = chord.kind().steps.iter().map(|s| (chord.root + s) % 12).collect();
            let bass = chord.bass.unwrap_or(chord.root);
            let current = notes.iter().position(|n| *n == bass);
            if let Some(i) = page.chips(ui, notes.iter().map(|n| names[*n as usize]), current) {
                to = Some(Chord { bass: Some(notes[i]).filter(|b| *b != chord.root), ..chord });
            }
        }
        if ui.switch(Rect::new(page.x, page.y, page.w, 34.0), say("The notes go along"), self.along) {
            self.along ^= true;
        }
        page.y += 42.0;
        if sung.yours && page.line(ui, Icon::Undo, say("What is heard in the notes"), "") {
            if let Some(work) = app.work_mut() {
                work.change("Forget a chord", |song| song.forget_chords(sung.at, sung.until));
            }
        }
        if let Some(to) = to.filter(|to| sung.chord != Some(*to)) {
            app.set_chord(&sung, to, self.along);
        }
    }

    // ---- a part ----

    fn part(&mut self, app: &mut App, ui: &mut Ui, page: &mut Page, i: usize) {
        let Some(work) = app.work() else { return };
        let song = work.song();
        let (Some((from, to)), count) = (song.part(i), song.parts.len()) else { return };
        let ((bar, _), (last, _)) = (bar_and_beat(work, from), bar_and_beat(work, to - 1));
        let looped = work.looped == Some((from, to));
        let name = song.parts[i].name.clone();
        page.title(ui, &name, &if bar == last { crate::say!("Bar {bar}", bar = bar) } else { crate::say!("Bars {bar} to {last}", bar = bar, last = last) });
        let field = "studio-part";
        let mut value = self.name.take().filter(|n| n.0 == i).map_or(name.clone(), |n| n.1);
        ui.text_field(field, Rect::new(page.x, page.y, page.w, 38.0), &mut value, say("Its name"), None);
        page.y += 48.0;
        if let Some(n) = page.chips(ui, part_names(), part_names().iter().position(|n| *n == name)) {
            value = part_names()[n].into();
            ui.stop_typing();
        }
        if value != name {
            self.name = Some((i, value));
        }
        let mut goes = None;
        if page.line(ui, Icon::Play, say("Play it"), "") {
            app.go_to_tick(from);
            app.play();
        }
        if page.line(ui, Icon::Loop, if looped { say("Stop looping") } else { say("Loop") }, "") {
            app.loop_song((!looped).then_some((from, to)));
        }
        self.lines(app, ui, page, &[Command::Copy, Command::Duplicate]);
        if page.line(ui, Icon::Pattern, say("Save as a pattern"), "") {
            app.save_bars();
        }
        if i > 0 && page.line(ui, Icon::Back, say("Move it earlier"), "") {
            goes = Some(i - 1);
        }
        if i + 1 < count && page.line(ui, Icon::Forth, say("Move it later"), "") {
            goes = Some(i + 1);
        }
        let Some(work) = app.work_mut() else { return };
        if let Some(to) = goes {
            work.change("Move a part", |song| song.move_part(i, to));
            work.picked = Picked::Part(to);
        }
        if page.line(ui, Icon::Close, say("Only take the name off"), "") {
            work.change("Take a name off", |song| _ = song.parts.remove(i));
            work.picked = Picked::Nothing;
        } else if count > 1 && page.line(ui, Icon::Bin, say("Remove it from the song"), if cfg!(target_os = "macos") { "⌫" } else { say("Del") }) {
            app.edit_song(&Command::Delete);
        }
    }
}

/// chords with where they stand in the key beneath them, four to a row
fn chord_chips(ui: &mut Ui, page: &mut Page, chords: &[(String, String)], current: Option<usize>) -> Option<usize> {
    let w = (page.w - 18.0) / 4.0;
    let mut pressed = None;
    for (i, (name, numeral)) in chords.iter().enumerate() {
        let rect = Rect::new((page.x + (i % 4) as f32 * (w + 6.0)).round(), page.y + (i / 4) as f32 * 52.0, w.round(), 46.0);
        let (here, hover) = (current == Some(i), ui.hover(rect));
        Shape::new(rect, 10.0).fill(ui.tone(if here { theme().ink } else { mix(theme().panel, theme().chosen, hover) }));
        let ink = |strength: f32| if here { ui.tone(fade(theme().page, strength)) } else { ui.ink(strength) };
        let cx = rect.x + rect.w / 2.0;
        ui.fonts.centred(&ui.fonts.fit(name, 14.0, Weight::Semi, w - 6.0), cx, rect.y + 16.0, 14.0, Weight::Semi, ink(1.0));
        ui.fonts.centred(numeral, cx, rect.y + 33.0, 11.5, Weight::Regular, ink(SOFT));
        if ui.clicked(rect) {
            pressed = Some(i);
        }
    }
    page.y += chords.len().div_ceil(4) as f32 * 52.0 + 2.0;
    pressed
}

fn song_has_no_chords(app: &App) -> bool {
    app.work().is_some_and(|w| w.song().chords.is_empty())
}

fn name_part(app: &mut App, i: usize, name: &str) {
    if let Some(work) = app.work_mut().filter(|w| !name.is_empty() && i < w.song().parts.len()) {
        work.change("Name a part", |song| song.parts[i].name = name.into());
    }
}

impl App {
    /// Another chord there, with the notes that were played to the old one
    /// played to the new one, if they are to go along.
    pub fn set_chord(&mut self, sung: &Sung, to: Chord, along: bool) {
        let Some(work) = self.work_mut() else { return };
        work.change("Change a chord", |song| match sung.chord.filter(|_| along) {
            Some(from) => song.change_chord(sung.at, sung.until, &from, to, &sung.key, None),
            None => song.name_chord(sung.at, sung.until, to),
        });
        work.picked = Picked::Chord(sung.at);
        self.try_chord(&to);
    }

    pub fn try_chord(&self, chord: &Chord) {
        let notes: Vec<(u8, u8)> = chord.held().into_iter().map(|p| (p, 70)).collect();
        self.try_notes(&notes);
    }
}
