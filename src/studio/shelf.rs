//! The patterns, in the panel beside a song: hear one, put it in, or tap a
//! rhythm to find it. They play the chords that are written over the notes.

use std::rc::Rc;

use macroquad::prelude::*;

use crate::i18n::say;
use crate::app::studio::bar_and_beat;
use crate::app::App;
use crate::midi::Hand;
use crate::render::gfx::{disc, fill, mix, Shape};
use crate::render::palette::SOFT;
use crate::render::theme::theme;
use crate::render::words::Weight;
use crate::studio::patterns::{keep, remove, whole_bars, Hands, Pattern, TAPS, YOURS};
use crate::studio::side::Page;
use crate::studio::song::{Metre, Tick};
use crate::studio::Picked;
use crate::ui::{draw_icon, Icon, Ui};

/// bars a pattern is put into when nothing is chosen
const BARS: usize = 4;
/// so many of those that go like what was tapped are shown
const FOUND: usize = 8;
/// a tap after so many seconds begins a new rhythm
const PAUSE: f64 = 2.5;
const LINE: f32 = 46.0;
const HANDS: [Hands; 3] = [Hands::Both, Hands::Left, Hands::Right];

#[derive(Default)]
pub struct Shelf {
    group: String,
    hands: Hands,
    /// what was tapped, in seconds, while one is looked for
    taps: Option<Vec<f64>>,
    /// how much had been played when that began
    heard: usize,
    /// one of yours whose name is being written
    naming: Option<(String, String)>,
}

impl App {
    /// Which bars a pattern would go into: those that are chosen, or a few from
    /// the line on.
    pub fn pattern_goes_to(&self) -> Option<(Tick, Tick)> {
        let work = self.work()?;
        if let Some(stretch) = work.stretch().filter(|_| !matches!(work.picked, Picked::Notes(_))) {
            return Some(stretch);
        }
        let song = work.song();
        let now = work.stretch().map_or(self.song_tick(), |s| s.0);
        let from = song.bar_at(now.min(song.end)).at;
        let mut to = from;
        for _ in 0..BARS {
            // it may be the first thing after the end
            to = if to < song.end || from == song.end { song.bar_at(to).end() } else { to };
        }
        Some((from, to))
    }

    /// Put a pattern into the song, over the chords there.
    pub fn put_pattern(&mut self, pattern: &Pattern, hands: Hands) {
        if let Some(place) = self.pattern_goes_to() {
            self.lay_pattern(pattern, hands, place);
        }
    }

    pub fn lay_pattern(&mut self, pattern: &Pattern, hands: Hands, (from, to): (Tick, Tick)) {
        self.stop_trying();
        let Some(work) = self.work_mut() else { return };
        let laid = pattern.laid(work.song(), &work.seen().chords, from, to, hands);
        work.change("Pattern", |song| song.play(&laid, from, to, hands));
        // the next one goes to the same place, to hear which is better
        if !matches!(work.picked, Picked::Chord(_) | Picked::Part(_)) {
            work.picked = Picked::Stretch(from, to);
        }
    }

    /// Hear it there without changing anything. What the other hand does in the
    /// song is heard with it.
    pub fn try_pattern(&mut self, pattern: &Pattern, hands: Hands) {
        if let Some(place) = self.pattern_goes_to() {
            self.hear_pattern(pattern, hands, place);
        }
    }

    pub fn hear_pattern(&mut self, pattern: &Pattern, hands: Hands, (from, to): (Tick, Tick)) {
        self.stop_song_quietly();
        let Some(work) = self.work() else { return };
        let song = work.song();
        // four bars tell enough
        let to = (0..BARS).fold(from, |at, _| song.bar_at(at).end()).min(to);
        let laid = pattern.laid(song, &work.seen().chords, from, to, hands);
        let others = song.notes.iter().filter(|n| !hands.has(n.hand) && (from..to).contains(&n.at));
        let times = &work.seen().times;
        let second = |at: Tick| times.seconds(at) - times.seconds(from);
        let ring = |at: Tick, end: Tick| laid.pedal.iter().find(|(down, up)| *down <= end && *up > end && *up > at).map_or(end, |p| p.1);
        let notes: Vec<_> = laid.notes.iter().chain(others).map(|n| {
            let end = ring(n.at, n.end()).min(to);
            (n.pitch, second(n.at), second(end) - second(n.at), n.velocity as f32 / 127.0)
        }).collect();
        let long = second(to) as f64;
        self.audio.extra_off();
        self.audio.play_extra(&notes);
        self.studio.trying = Some((pattern.id.clone(), get_time() + long));
    }

    pub fn stop_trying(&mut self) {
        if self.studio.trying.take().is_some() {
            self.audio.extra_off();
        }
    }

    /// which pattern is being heard
    pub fn trying(&mut self) -> Option<String> {
        self.studio.trying.take_if(|(_, until)| *until < get_time());
        if self.is_playing() {
            self.stop_trying();
        }
        self.studio.trying.as_ref().map(|t| t.0.clone())
    }

    /// The bars that are chosen, as a pattern of your own.
    pub fn save_pattern(&mut self, name: &str) -> Option<Rc<Pattern>> {
        let work = self.work()?;
        let (from, to) = work.stretch()?;
        let (first, last) = whole_bars(work.song(), from, to);
        let pattern = Pattern::of(work.song(), &work.seen().chords, first.at, last.end(), name);
        if pattern.song.notes.is_empty() {
            return None;
        }
        let kept = keep(pattern);
        self.registry.add_pattern(kept.clone());
        Some(kept)
    }

    /// The same with a name to begin with. The panel asks for a better one.
    pub fn save_bars(&mut self) {
        let named = match self.work().map(|w| (&w.picked, w.song())) {
            Some((Picked::Part(i), song)) => song.parts.get(*i).map(|p| p.name.clone()),
            _ => None,
        };
        let count = self.registry.patterns.iter().filter(|p| p.origin == "user").count();
        match self.save_pattern(&named.unwrap_or(crate::say!("Pattern {n}", n = count + 1))) {
            Some(kept) => self.studio.fresh = Some(kept.id.clone()),
            None => self.say(say("There are no notes in those bars")),
        }
    }

    pub fn rename_pattern(&mut self, id: &str, name: &str) {
        let Some(old) = self.registry.pattern(id).filter(|p| p.origin == "user" && !name.trim().is_empty()) else { return };
        let new = Pattern { id: id.into(), name: name.trim().into(), group: old.group.clone(), origin: old.origin.clone(), song: old.song.clone() };
        self.registry.add_pattern(keep(new));
    }

    pub fn remove_pattern(&mut self, id: &str) {
        remove(id);
        self.registry.patterns.retain(|p| p.id != id || p.origin != "user");
    }
}

fn metre_name((beats, unit): Metre) -> String {
    format!("{beats}/{}", 1 << unit)
}

/// the notes of a pattern, very small
fn picture(ui: &Ui, pattern: &Pattern, r: Rect) {
    let song = &pattern.song;
    // two bars at most
    let end = song.bar_at(song.bar_at(0).end().min(song.end - 1)).end().min(song.end) as f32;
    let (low, high) = song.notes.iter().fold((127, 0), |(low, high), n| (n.pitch.min(low), n.pitch.max(high)));
    let row = r.h / (high - low + 1).max(24) as f32;
    let top = r.y + (r.h - row * (high - low + 1) as f32) / 2.0;
    for n in song.notes.iter().filter(|n| (n.at as f32) < end) {
        let x = r.x + r.w * n.at as f32 / end;
        let w = (r.w * n.length as f32 / end - 1.0).max(1.5);
        fill(x, top + (high - n.pitch) as f32 * row, w.min(r.x + r.w - x), row.max(1.6), 0.8, ui.ink(if n.hand == Hand::L { 0.36 } else { 0.66 }));
    }
}

impl Shelf {
    /// one of yours was just saved: show it, and ask what it is called
    pub fn show_new(&mut self, ui: &mut Ui, pattern: &Pattern) {
        self.group = YOURS.into();
        self.taps = None;
        self.naming = Some((pattern.id.clone(), pattern.name.clone()));
        ui.type_in("pattern-name");
    }

    pub fn leave(&mut self, app: &mut App) {
        app.stop_trying();
        self.taps = None;
        self.name_it(app);
    }

    fn name_it(&mut self, app: &mut App) {
        if let Some((id, name)) = self.naming.take() {
            app.rename_pattern(&id, &name);
        }
    }

    pub fn update_and_draw(&mut self, app: &mut App, ui: &mut Ui, page: &mut Page) {
        let Some((from, to)) = app.pattern_goes_to() else { return };
        let Some(work) = app.work() else { return };
        let song = work.song();
        let ((bar, beat), (last, _)) = (bar_and_beat(work, from), bar_and_beat(work, (to - 1).max(from)));
        let metre = song.metre_at(from);
        let place = match () {
            _ if matches!(work.picked, Picked::Chord(_)) => crate::say!("the chord at bar {bar}, beat {beat}", bar = bar, beat = beat),
            _ if bar == last => crate::say!("bar {bar}", bar = bar),
            _ => crate::say!("bars {bar} to {last}", bar = bar, last = last),
        };
        if self.naming.is_some() && !ui.typing() {
            self.name_it(app);
        }

        page.y = ui.paragraph(&crate::say!("Click a pattern to put it into {place}. It plays the chords that are written there.", place = place), page.x, page.y - 4.0, page.w, 13.0, SOFT) + 14.0;
        let hand = HANDS.iter().position(|h| *h == self.hands).unwrap_or(0);
        if let Some(i) = ui.segments(Rect::new(page.x, page.y, page.w, 36.0), &[say("Both hands"), say("Left"), say("Right")], hand) {
            self.hands = HANDS[i];
            app.stop_trying();
        }
        page.y += 48.0;

        // those that count like the song does here; if there are none, those
        // that are cut to fit
        let all = app.registry.patterns.clone();
        let fits = |p: &Rc<Pattern>| p.metre() == metre;
        let fitting: Vec<_> = if all.iter().any(fits) { all.into_iter().filter(|p| fits(p) || p.origin == "user").collect() } else { all };
        let mut shown: Vec<Rc<Pattern>> = if self.taps.is_some() {
            self.tapped(app, ui, page, &fitting)
        } else {
            let mut groups: Vec<(&str, &str)> = Vec::new();
            fitting.iter().for_each(|p| if !groups.iter().any(|(key, _)| *key == p.group) { groups.push((&p.group, p.display_group())) });
            let first = groups.iter().find(|(key, _)| *key != YOURS).map(|(key, _)| *key).unwrap_or(YOURS);
            let now = groups.iter().position(|(key, _)| *key == self.group).or(groups.iter().position(|(key, _)| *key == first));
            if let Some(i) = page.chips(ui, groups.iter().map(|(_, name)| *name), now) {
                self.group = groups[i].0.into();
            }
            let group = now.map_or("", |i| groups[i].0).to_string();
            fitting.iter().filter(|p| p.group == group).cloned().collect()
        };
        page.y += 2.0;
        let heard = app.trying();
        for pattern in shown.drain(..) {
            self.line(app, ui, page, &pattern, heard.as_deref() == Some(&pattern.id));
        }
        page.y += 10.0;
        if self.taps.is_none() && page.line(ui, Icon::Note, say("Find one by tapping its rhythm"), "") {
            self.taps = Some(Vec::new());
            self.heard = app.memory.count();
            app.stop_trying();
        }
        page.y += 10.0;
        page.y = ui.paragraph(&crate::say!("These are in {metre}, like the song here. Songs in another metre have others.", metre = metre_name(metre)), page.x, page.y, page.w, 12.5, SOFT);
    }

    /// Tap here, on the space bar, or on the piano.
    fn tapped(&mut self, app: &mut App, ui: &mut Ui, page: &mut Page, all: &[Rc<Pattern>]) -> Vec<Rc<Pattern>> {
        let pad = Rect::new(page.x, page.y, page.w, 84.0);
        page.y += 94.0;
        let struck = app.memory.struck_after(self.heard);
        self.heard = app.memory.count();
        let now = get_time();
        let taps = self.taps.get_or_insert_default();
        let mut times: Vec<f64> = struck.iter().map(|at| now - at.elapsed().as_secs_f64()).collect();
        if ui.grab("pattern-tap", pad) {
            times.push(now);
        }
        for at in times {
            // notes that are struck together are one tap
            match taps.last() {
                Some(last) if at - last < 0.05 => continue,
                Some(last) if at - last > PAUSE => taps.clear(),
                _ => {}
            }
            taps.push(at);
        }
        let hover = ui.hover(pad);
        let shape = Shape::new(pad, 12.0);
        shape.fill(ui.tone(mix(theme().panel, theme().chosen, hover)));
        let (count, cx) = (taps.len(), pad.x + pad.w / 2.0);
        if count == 0 {
            for (i, line) in ui.fonts.wrap(say("Tap a rhythm here, or on your piano"), 13.5, Weight::Medium, pad.w - 20.0).iter().enumerate() {
                ui.centred(line, cx, pad.y + 33.0 + i as f32 * 20.0, 13.5, Weight::Medium, 1.0);
            }
        } else {
            let (first, long) = (taps[0], (taps[count - 1] - taps[0]).max(1.0));
            for at in taps.iter() {
                let fresh = 1.0 - ((now - at) as f32 / 0.3).clamp(0.0, 1.0);
                disc(pad.x + 24.0 + (pad.w - 48.0) * ((at - first) / long) as f32, pad.y + 32.0, 4.0 + 3.0 * fresh, ui.ink(0.85));
            }
            let words = if count < TAPS { crate::say_ctx!("rhythm search", "{n} more", n = TAPS - count) } else { say("Those that go like it").into() };
            ui.centred(&words, cx, pad.y + 62.0, 12.5, Weight::Regular, SOFT);
        }
        let taps: Vec<f32> = taps.iter().map(|at| (at - taps[0]) as f32).collect();
        if page.line(ui, Icon::Close, say("Back to all of them"), "") {
            self.taps = None;
        }
        if taps.len() < TAPS {
            return Vec::new();
        }
        let bpm = app.work().map_or(100.0, |w| w.song().bpm_at(app.song_tick()));
        let mut found: Vec<(f32, Rc<Pattern>)> = all.iter().map(|p| (p.unlike(&taps, bpm), p.clone())).collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().take(FOUND).map(|f| f.1).collect()
    }

    fn line(&mut self, app: &mut App, ui: &mut Ui, page: &mut Page, pattern: &Rc<Pattern>, heard: bool) {
        let row = Rect::new(page.x - 8.0, page.y, page.w + 16.0, LINE);
        page.y += LINE;
        let hover = ui.hover(row);
        fill(row.x, row.y, row.w, row.h, 10.0, ui.ink(0.06 * hover));
        let cy = row.y + LINE / 2.0;
        let play = Rect::new(row.x + 7.0, cy - 16.0, 32.0, 32.0);
        let over = ui.hover(play);
        disc(play.x + 16.0, cy, 15.0, ui.tone(mix(theme().panel, theme().chosen, over.max(hover * 0.5))));
        draw_icon(if heard { Icon::Pause } else { Icon::Play }, play.x + if heard { 16.0 } else { 17.0 }, cy, 12.0, ui.ink(1.0));
        let left = play.x + 42.0;
        let naming = self.naming.as_ref().is_some_and(|n| n.0 == pattern.id);
        if naming {
            let mut name = self.naming.take().map(|n| n.1).unwrap_or_default();
            ui.text_field("pattern-name", Rect::new(left - 4.0, cy - 17.0, row.x + row.w - left - 4.0, 34.0), &mut name, say("Its name"), None);
            self.naming = Some((pattern.id.clone(), name));
        } else {
            let small = Rect::new(row.x + row.w - 84.0, cy - 13.0, 76.0, 26.0);
            ui.text(&ui.fonts.fit(pattern.display_name(), 14.0, Weight::Medium, small.x - left - 8.0), left, cy + 5.0, 14.0, Weight::Medium, 1.0);
            let yours = pattern.origin == "user" && hover > 0.4;
            if yours {
                if ui.icon(small.x + 30.0, cy, Icon::Pencil) {
                    self.name_it(app);
                    self.naming = Some((pattern.id.clone(), pattern.name.clone()));
                    ui.type_in("pattern-name");
                    return;
                }
                if ui.icon(small.x + 62.0, cy, Icon::Bin) {
                    app.stop_trying();
                    app.remove_pattern(&pattern.id);
                    return;
                }
            } else {
                picture(ui, pattern, small);
            }
        }
        if ui.clicked(play) {
            if heard { app.stop_trying() } else { app.try_pattern(pattern, self.hands) }
        } else if !naming && ui.clicked(row) {
            app.put_pattern(pattern, self.hands);
        }
    }
}
