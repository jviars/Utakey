//! What the Studio looks like: your songs in a list, or the one you work on
//! with its lanes, what plays it beneath them, and at the side what can be done
//! with whatever is chosen.

use macroquad::prelude::*;

use crate::i18n::say;
use crate::app::studio::{bar_and_beat, GRIDS};
use crate::app::App;
use crate::cards::Card;
use crate::chrome::ROW;
use crate::keys;
use crate::library::fmt_duration;
use crate::menu::{Deed, Item, Menu};
use crate::menubar::Command;
use crate::motion::towards;
use crate::render::gfx::{clip_to, disc, fade, fill, mix, ring, round_off, Shape};
use crate::render::palette::SOFT;
use crate::render::theme::theme;
use crate::render::words::Weight;
use crate::studio::lanes::Lanes;
use crate::studio::side::Side;
use crate::studio::song::Tick;
use crate::studio::{Entry, Picked};
use crate::ui::{draw_icon, Face, Icon, Scroll, Ui};

/// what plays the song, beneath the lanes
pub const FOOT: f32 = 72.0;
const SIDE: f32 = 292.0;
const ROUND: f32 = 18.0;
const LINE: f32 = 54.0;
/// trouble, and what is being recorded
const CORAL: Color = Color::new(0.94, 0.35, 0.29, 1.0);

#[derive(Default)]
pub struct StudioPage {
    lanes: Lanes,
    side: Side,
    list: Scroll,
    /// how much of the panel at the side is there
    open: Option<f32>,
}

impl StudioPage {
    /// nobody is here any more
    pub fn leave(&mut self, app: &mut App) {
        self.lanes.leave();
        self.side.leave(app);
    }

    // ---- the row at the top ----

    pub fn head(&mut self, app: &mut App, ui: &mut Ui, x: f32, end: f32) {
        let Some(work) = app.work() else {
            return self.head_of_list(app, ui, x, end);
        };
        let (id, title) = (work.id.clone(), work.song().title.clone());
        let (undoes, redoes) = (work.undoes().map(str::to_string), work.redoes().map(str::to_string));
        if ui.icon(x + 9.0, ROW, Icon::Back) {
            return app.close_song();
        }
        let mut right = end;
        let panel = app.settings.studio_panel;
        if ui.icon(right - 17.0, ROW, Icon::Panel) {
            app.settings.studio_panel = !panel;
            app.unsaved = true;
        }
        right -= 46.0;
        let words = end - x > 620.0;
        let export_w = if words { ui.button_width(Some(Icon::Outward), say("Export")) } else { 38.0 };
        let export = Rect::new(right - export_w, ROW - 19.0, export_w, 38.0);
        if ui.button(export, Some(Icon::Outward), if words { say("Export") } else { "" }, Face::Plain) {
            app.menu = Some(Menu::under(whole(export), ways_out()));
        }
        right -= export_w + 16.0;
        for (icon, there, redo) in [(Icon::Redo, redoes, true), (Icon::Undo, undoes, false)] {
            let at = right - 17.0;
            if there.is_some() {
                if ui.icon(at, ROW, icon) {
                    app.studio_step(redo);
                }
                let spot = Rect::new(at - 17.0, ROW - 17.0, 34.0, 34.0);
                if ui.hovering(spot) {
                    let change = crate::studio::undo_step(there.as_deref().unwrap_or_default());
                    let change = if matches!(crate::i18n::current(), crate::i18n::Language::English | crate::i18n::Language::Pseudo) { change.to_lowercase() } else { change.to_string() };
                    self.side.tip = Some((if redo { crate::say!("Do “{change}” again", change = change) } else { crate::say!("Undo “{change}”", change = change) }, at, ROW + 24.0));
                }
            } else {
                draw_icon(icon, at, ROW, 18.0, ui.ink(0.24));
            }
            right -= 36.0;
        }
        // its name; a click gives it another
        let room = right - x - 44.0;
        let shown = ui.fonts.fit(&title, 24.0, Weight::Semi, room - 30.0);
        let w = ui.fonts.width(&shown, 24.0, Weight::Semi);
        let spot = Rect::new(x + 30.0, ROW - 18.0, w + 36.0, 36.0);
        let hover = ui.hover(spot);
        ui.text(&shown, x + 38.0, ROW + 8.5, 24.0, Weight::Semi, 1.0);
        if hover > 0.01 {
            draw_icon(Icon::Pencil, x + 38.0 + w + 17.0, ROW + 1.0, 15.0, ui.ink(SOFT * hover));
        }
        if ui.clicked(spot) {
            app.card = Some(Card::NameSong { song: id, title });
            ui.type_in("rename-title");
        }
    }

    fn head_of_list(&mut self, app: &mut App, ui: &mut Ui, x: f32, end: f32) {
        ui.text(say("Studio"), x, ROW + 8.5, 24.0, Weight::Semi, 1.0);
        // with no song yet, the card below has these buttons
        if app.studio.songs().is_empty() {
            return;
        }
        let new_w = ui.button_width(Some(Icon::Plus), say("New song"));
        let new = Rect::new(end - new_w, ROW - 19.0, new_w, 38.0);
        if ui.button(new, Some(Icon::Plus), say("New song"), Face::Primary) {
            app.new_song();
        }
        let keep_w = ui.button_width(None, keep_label());
        if app.memory.has_music() && end - x > 420.0 && ui.button(Rect::new(new.x - 10.0 - keep_w, ROW - 19.0, keep_w, 38.0), None, keep_label(), Face::Plain) {
            app.keep_playing();
        }
    }

    // ---- the page ----

    /// `narrow` is where a list goes; a song takes all there is
    pub fn update_and_draw(&mut self, app: &mut App, ui: &mut Ui, below: Rect, narrow: (f32, f32)) {
        if app.is_lent() {
            self.song(app, ui, below);
        } else {
            self.lanes.leave();
            self.songs(app, ui, below, narrow);
        }
    }

    /// the edges of the page of a song
    pub fn edges(below: Rect) -> (f32, f32) {
        let pad = if below.w < 760.0 { 16.0 } else { 24.0 };
        (below.x + pad, below.w - pad * 2.0)
    }

    fn songs(&mut self, app: &mut App, ui: &mut Ui, below: Rect, (x, w): (f32, f32)) {
        let songs: Vec<Entry> = app.studio.songs().to_vec();
        let top = self.list.begin(ui, below).round();
        let mut y = top + 12.0;
        if songs.is_empty() {
            y = self.welcome(app, ui, x, y, w);
        } else {
            for song in &songs {
                let row = Rect::new(x - 14.0, y, w + 28.0, LINE);
                y += LINE;
                if row.overlaps(&below) {
                    song_line(app, ui, song, row, x, w);
                }
            }
        }
        y += 26.0;
        // any piece can be the beginning of a song
        let pieces: Vec<_> = app.library.recent().into_iter().take(6).cloned().collect();
        if !pieces.is_empty() {
            ui.text(say("Start from one of your pieces"), x, y + 18.0, 17.0, Weight::Semi, 1.0);
            ui.text(say("The Studio works on a copy. The piece itself stays as it is."), x, y + 41.0, 13.0, Weight::Regular, SOFT);
            y += 58.0;
            for piece in &pieces {
                let row = Rect::new(x - 14.0, y, w + 28.0, 46.0);
                y += 46.0;
                if !row.overlaps(&below) {
                    continue;
                }
                let hover = ui.hover(row);
                Shape::new(row, 12.0).fill(fade(theme().panel, hover));
                let cy = row.y + 23.0;
                let portrait = app.portrait(&piece.id);
                crate::portrait::draw_orb(portrait.as_deref(), x, cy - 14.0, 28.0);
                let room = w - 160.0;
                let name = ui.fonts.fit(&piece.display_title(), 14.5, Weight::Medium, room);
                let used = ui.text(&name, x + 44.0, cy + 5.0, 14.5, Weight::Medium, 1.0);
                ui.text(&ui.fonts.fit(piece.display_subtitle(), 13.0, Weight::Regular, (room - used).max(0.0)), x + 44.0 + used + 12.0, cy + 5.0, 13.0, Weight::Regular, SOFT);
                ui.text_right(say("Make a copy"), x + w, cy + 5.0, 13.0, Weight::Medium, hover);
                if ui.clicked(row) {
                    let id = piece.id.clone();
                    app.or_say(|app| app.piece_to_song(&id).map(|_| ()));
                }
            }
        }
        self.list.end(ui, below, y + 24.0);
    }

    /// nothing is here yet
    fn welcome(&mut self, app: &mut App, ui: &mut Ui, x: f32, y: f32, w: f32) -> f32 {
        let card = Rect::new(x, y, w, 250.0);
        let shape = Shape::new(card, ROUND);
        shape.fill(theme().side);
        shape.outline(1.0, theme().edge);
        // a few notes, as they will lie here
        let notes = [(0.0, 5.0, 2.0), (2.0, 3.0, 1.0), (3.0, 4.0, 1.0), (4.0, 6.0, 3.0), (7.0, 4.0, 1.0), (8.0, 7.0, 2.0), (10.0, 5.0, 2.0), (12.0, 3.0, 4.0), (0.0, 0.0, 4.0), (4.0, 1.0, 4.0), (8.0, 0.0, 4.0), (12.0, 1.0, 4.0)];
        let (cell, left) = ((w / 22.0).min(34.0), x + w - (w / 22.0).min(34.0) * 16.0 - 40.0);
        if w > 820.0 {
            clip_to(card, || {
                for (at, up, long) in notes {
                    let r = Rect::new(left + at * cell, y + 190.0 - up * 18.0, long * cell - 4.0, 14.0);
                    Shape::new(r, 4.0).fill(mix(theme().side, theme().ink, if up < 2.0 { 0.18 } else { 0.34 }));
                }
            });
        }
        ui.text(say("Make something of your own"), x + 32.0, y + 66.0, 26.0, Weight::Semi, 1.0);
        let room = if w > 820.0 { left - x - 72.0 } else { w - 64.0 };
        ui.paragraph(say("Write notes with the mouse, record them, or start with what you just played. Change anything later, as often as you like."), x + 32.0, y + 82.0, room.min(430.0), 14.5, SOFT);
        let first = ui.button_width(Some(Icon::Plus), say("New song"));
        if ui.button(Rect::new(x + 32.0, y + 178.0, first, 38.0), Some(Icon::Plus), say("New song"), Face::Primary) {
            app.new_song();
        }
        let second = ui.button_width(None, keep_label());
        if app.memory.has_music() && ui.button(Rect::new(x + 42.0 + first, y + 178.0, second, 38.0), None, keep_label(), Face::Plain) {
            app.keep_playing();
        }
        card.y + card.h
    }

    // ---- a song ----

    fn song(&mut self, app: &mut App, ui: &mut Ui, below: Rect) {
        let (x, w) = StudioPage::edges(below);
        let wanted = (app.settings.studio_panel && below.w > 780.0) as u8 as f32;
        let open = towards(self.open.unwrap_or(wanted), wanted, ui.step(), 16.0);
        self.open = Some(open);
        let foot = below.y + below.h - FOOT;
        let side = ((SIDE + 16.0) * open).round();
        let rect = Rect::new(x, below.y + 8.0, w - side, foot - below.y - 8.0);
        self.keys(app, ui);
        self.lanes.update_and_draw(app, ui, rect);
        round_off(rect, ROUND, theme().page);
        Shape::new(rect, ROUND).outline(1.0, theme().edge);
        if open > 0.02 {
            let panel = Rect::new(x + w - side + 16.0, rect.y, SIDE, rect.h);
            let seen = Rect::new(panel.x, panel.y, (x + w - panel.x).max(0.0), panel.h);
            ui.alpha = open;
            self.side.update_and_draw(app, ui, panel, seen, &mut self.lanes);
            ui.alpha = 1.0;
        }
        self.transport(app, ui, Rect::new(x, foot, w, FOOT));
        // whatever was let go somewhere it wasn't noticed is a step all the same
        if !ui.down && !self.lanes.is_held() {
            if let Some(work) = app.work_mut().filter(|w| w.is_held()) {
                work.let_go("Change");
            }
        }
        if let Some((words, cx, y)) = self.side.tip.take() {
            ui.tip(&words, cx, y, below.x + below.w);
        }
    }

    /// what the keys of the computer do here
    fn keys(&mut self, app: &mut App, ui: &Ui) {
        let busy = ui.typing() || app.menu.is_some() || crate::cards::showing(app) || self.lanes.is_held();
        if busy {
            return;
        }
        let pressed = keys::pressed;
        if pressed(KeyCode::Space) {
            app.toggle_play();
        }
        if pressed(KeyCode::Backspace) || pressed(KeyCode::Delete) {
            app.remove_chosen();
        }
        if keys::command() {
            return;
        }
        if pressed(KeyCode::Home) {
            app.go_to_tick(0);
        }
        let step = |minus, plus| pressed(plus) as i32 - pressed(minus) as i32;
        let (across, up) = (step(KeyCode::Left, KeyCode::Right), step(KeyCode::Down, KeyCode::Up));
        if across == 0 && up == 0 {
            return;
        }
        let grid = self.lanes.grid_ticks();
        let far = keys::down(KeyCode::LeftShift) || keys::down(KeyCode::RightShift);
        let now = app.song_tick();
        let Some(work) = app.work_mut() else { return };
        let ids = work.chosen();
        if matches!(work.picked, Picked::Notes(_)) {
            let up = up * if far { 12 } else { 1 };
            work.change("Move notes", |song| song.shift(&ids, across as Tick * grid, up));
            let first = ids.iter().next().and_then(|id| work.song().note(*id)).map(|n| (n.pitch, n.velocity));
            if let Some(note) = first.filter(|_| up != 0 && ids.len() == 1) {
                app.try_notes(&[note]);
            }
        } else if across != 0 {
            let song = work.song();
            let bar = song.bar_at(now);
            let step = if far { bar.length } else { bar.length / bar.beats() };
            let to = if across > 0 { song.before(now, step) + step } else { (song.before((now - 20).max(0), step)).max(0) };
            app.go_to_tick(to);
            self.lanes.show(to);
        }
    }

    // ---- what plays it ----

    fn transport(&mut self, app: &mut App, ui: &mut Ui, foot: Rect) {
        let Rect { x, w, .. } = foot;
        let cy = (foot.y + FOOT / 2.0).round();
        let Some(work) = app.work() else { return };
        let song = work.song();
        let now = app.song_tick();
        let (bar, beat) = bar_and_beat(work, now);
        let (metre, bpm, key) = (song.metre_at(now), song.bpm_at(now), song.key.display_name());
        let looped = work.looped.is_some();
        let stretch = work.stretch().filter(|_| !matches!(work.picked, Picked::Nothing));
        let all = (0, song.end);
        let recording = app.studio.recording.is_some();
        let playing = app.is_playing();

        // ---- play and record, in the middle of the page ----
        let mid = (x + w / 2.0).round();
        if ui.icon(mid - 88.0, cy, Icon::Start) {
            app.go_to_tick(0);
            self.lanes.show(0);
        }
        if ui.play_button(mid - 40.0, cy, 22.0, playing) {
            app.toggle_play();
        }
        let record = Rect::new(mid - 2.0, cy - 22.0, 44.0, 44.0);
        let (rx, hover) = (record.x + 22.0, ui.hover(record));
        disc(rx, cy, 22.0, mix(theme().page, theme().panel, hover));
        ring(rx, cy, 21.5, 1.0, theme().edge);
        if recording {
            // a square stops it
            fill(rx - 6.5, cy - 6.5, 13.0, 13.0, 3.0, CORAL);
        } else {
            disc(rx, cy, 7.5, CORAL);
        }
        if ui.clicked(record) {
            app.record_song();
        }
        for (cx, icon, on) in [(mid + 76.0, Icon::Loop, looped), (mid + 112.0, Icon::Practice, app.settings.metronome)] {
            if on {
                Shape::new(Rect::new(cx - 17.0, cy - 17.0, 34.0, 34.0), 9.0).fill(theme().chosen);
            }
            if ui.icon(cx, cy, icon) {
                if icon == Icon::Loop {
                    app.loop_song(if looped { None } else { Some(stretch.unwrap_or(all)) });
                } else {
                    app.settings.metronome ^= true;
                    app.audio.set_metronome(app.settings.metronome);
                    app.unsaved = true;
                }
            }
            if on {
                draw_icon(icon, cx, cy, 18.0, ui.ink(1.0));
            }
        }

        // ---- where we are, and how the song goes ----
        let lead = app.audio.clock.lead_seconds();
        let place = if lead > 0.0 { say("Count in").to_string() } else { crate::say!("{bar}.{beat}", bar = bar, beat = beat) };
        ui.text(&place, x, cy + 2.0, 20.0, Weight::Semi, 1.0);
        let seconds = app.position();
        ui.text(&crate::say!("{position} of {duration}", position = fmt_duration(seconds), duration = fmt_duration(app.song_end())), x, cy + 20.0, 12.0, Weight::Regular, SOFT);
        if w > 760.0 {
            let mut left = x + 112.0;
            let (over, under) = metre;
            let said = [(say("Tempo"), format!("{bpm:.0}")), (say("Beats"), format!("{over}/{}", 1u32 << under)), (say("Key"), key)];
            for (name, value) in said {
                let value_w = ui.fonts.width(&value, 14.0, Weight::Medium).max(ui.fonts.width(name, 12.0, Weight::Regular));
                let spot = Rect::new(left - 10.0, cy - 20.0, value_w + 20.0, 42.0);
                if spot.x + spot.w > mid - 116.0 {
                    break;
                }
                let hover = ui.hover(spot);
                Shape::new(spot, 9.0).fill(ui.ink(0.05 * hover));
                ui.text(&value, left, cy, 14.0, Weight::Medium, 1.0);
                ui.text(name, left, cy + 17.0, 12.0, Weight::Regular, SOFT);
                if ui.clicked(spot) {
                    // all three are set at the side
                    app.settings.studio_panel = true;
                    self.side.show_song();
                    if let Some(work) = app.work_mut() {
                        work.picked = Picked::Nothing;
                    }
                }
                left += value_w + 26.0;
            }
        }

        // ---- how it is worked on ----
        let mut right = x + w;
        let zoom_w = if w > 900.0 { 110.0 } else { 0.0 };
        if zoom_w > 0.0 {
            let (least, most) = (3f32.ln(), 420f32.ln());
            let at = (self.lanes.zoom.ln() - least) / (most - least);
            if let Some(to) = ui.slider("studio-zoom", right - zoom_w, cy, zoom_w, at) {
                let zoom = (least + to * (most - least)).exp();
                self.lanes.zoom_by(zoom / self.lanes.zoom, now);
            }
            right -= zoom_w + 14.0;
            draw_icon(Icon::Search, right - 8.0, cy, 15.0, ui.ink(SOFT));
            right -= 34.0;
        }
        if right - mid > 250.0 {
            let (name, _) = GRIDS[self.lanes.grid];
            let label = crate::say!("Snap {name}", name = name);
            let snap_w = ui.fonts.width(&label, 13.5, Weight::Medium) + 40.0;
            let snap = Rect::new(right - snap_w, cy - 17.0, snap_w, 34.0);
            let hover = ui.hover(snap);
            Shape::new(snap, 9.0).fill(ui.ink(0.05 * hover));
            ui.text(&label, snap.x + 11.0, cy + 4.8, 13.5, Weight::Medium, 1.0);
            draw_icon(Icon::Sort, snap.x + snap_w - 15.0, cy, 14.0, ui.ink(SOFT));
            if ui.clicked(snap) {
                let items = GRIDS.iter().enumerate().map(|(i, (name, _))| Item::new((i == self.lanes.grid).then_some(Icon::Tick), grid_name(name), Deed::Snap(i)));
                app.menu = Some(Menu::under(snap, items.collect()));
            }
            right -= snap_w + 4.0;
        }
        if let Some(i) = app.studio.snap.take() {
            self.lanes.grid = i;
        }
        for (icon, on, tip) in [(Icon::Pencil, self.lanes.pencil, say("Draw notes with one click")), (Icon::Note, self.lanes.in_key, say("Only notes of the key"))] {
            if right - 40.0 < mid + 136.0 {
                break;
            }
            let cx = right - 17.0;
            if on {
                Shape::new(Rect::new(cx - 17.0, cy - 17.0, 34.0, 34.0), 9.0).fill(theme().ink);
            }
            let clicked = ui.icon(cx, cy, icon);
            if on {
                draw_icon(icon, cx, cy, 18.0, theme().page);
            }
            if ui.hovering(Rect::new(cx - 17.0, cy - 17.0, 34.0, 34.0)) {
                self.side.tip = Some((tip.into(), cx, cy - 52.0));
            }
            if clicked {
                match icon {
                    Icon::Pencil => self.lanes.pencil ^= true,
                    _ => self.lanes.in_key ^= true,
                }
            }
            right -= 38.0;
        }
    }
}

pub fn keep_label() -> &'static str {
    say("Keep what I just played")
}

/// what a grid is called in words
fn grid_name(written: &str) -> String {
    let name = match written {
        "1/1" => say("Whole notes"),
        "1/2" => say("Half notes"),
        "1/4" => say("Quarter notes"),
        "1/8" => say("Eighth notes"),
        "1/8T" => say("Eighth triplets"),
        "1/16" => say("Sixteenth notes"),
        "1/16T" => say("Sixteenth triplets"),
        _ => say("Thirty-second notes"),
    };
    name.into()
}

fn ways_out() -> Vec<Item> {
    vec![
        Item::new(Some(Icon::Note), say("MIDI file"), Deed::Do(Command::ExportMidi)),
        Item::new(Some(Icon::Sound), say("Sound file (WAV)"), Deed::Do(Command::ExportSound)),
        Item::new(Some(Icon::Plus), say("Add to your pieces"), Deed::Do(Command::ToPieces)),
    ]
}

/// on whole points, as buttons are drawn
fn whole(rect: Rect) -> Rect {
    Rect::new(rect.x.round(), rect.y.round(), rect.w.round(), rect.h.round())
}

fn song_line(app: &mut App, ui: &mut Ui, song: &Entry, row: Rect, x: f32, w: f32) {
    let portrait = app.song_portrait(&song.id);
    let hover = ui.hover(row);
    Shape::new(row, 12.0).fill(fade(theme().panel, hover));
    let cy = row.y + LINE / 2.0;
    crate::portrait::draw_orb(portrait.as_deref(), x, cy - 17.0, 34.0);
    let dots = Rect::new(x + w - 34.0, cy - 17.0, 34.0, 34.0);
    let more = ui.icon(dots.x + 17.0, cy, Icon::More);
    let time = fmt_duration(song.seconds);
    let time_x = dots.x - 16.0;
    ui.text_right(&time, time_x, cy + 5.0, 13.5, Weight::Regular, SOFT);
    let wave_w = if w > 700.0 { (w * 0.3).round() } else { 0.0 };
    let wave = Rect::new(time_x - 60.0 - wave_w, cy - 12.0, wave_w, 24.0);
    if let Some(portrait) = portrait.as_deref().filter(|_| wave_w > 0.0) {
        portrait.wave.draw(wave, 4.0, 0.0, 1.0);
    }
    let room = wave.x - x - 70.0;
    let bars = crate::say!("{n} bars", n = song.bars);
    ui.text(&ui.fonts.fit(&song.title, 15.0, Weight::Semi, room), x + 50.0, cy - 2.0, 15.0, Weight::Semi, 1.0);
    let when = crate::library::describe_last_played(Some(song.changed), macroquad::miniquad::date::now());
    ui.text(&ui.fonts.fit(&crate::say!("{bars}, {when}", bars = bars, when = when), 13.0, Weight::Regular, room), x + 50.0, cy + 17.0, 13.0, Weight::Regular, SOFT);
    if more {
        let item = |icon, name: &str, deed| Item::new(Some(icon), name, deed);
        app.menu = Some(Menu::under(
            dots,
            vec![
                item(Icon::Pencil, say("Rename"), Deed::Show(Card::NameSong { song: song.id.clone(), title: song.title.clone() })),
                item(Icon::Plus, say("Make a copy"), Deed::CopySong(song.id.clone())),
                item(Icon::Bin, say("Remove"), Deed::RemoveSong(song.id.clone())),
            ],
        ));
    } else if ui.clicked(row) {
        let id = song.id.clone();
        app.or_say(|app| app.open_song(&id));
    }
}
