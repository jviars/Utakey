//! Everything around the music while a piece plays: one row at the top with
//! what it is, where you are in it and the way to Settings, and the card that
//! sums up a judged pass.

use macroquad::prelude::*;

use crate::i18n::say;
use crate::app::App;
use crate::keys;
use crate::library::fmt_duration;
use crate::menu::Menu;
use crate::motion::towards;
use crate::pane::Pane;
use crate::portrait::draw_orb;
use crate::progress::{bars_in_words, in_words, passages};
use crate::render::falling::FallField;
use crate::render::gfx::{alpha, disc, fade, fill, mix, rgb, stroke, Shape};
use crate::render::palette::SOFT;
use crate::render::piano::PianoLayout;
use crate::render::sheet::SheetLayout;
use crate::render::words::Weight;
use crate::render::theme::theme;
use crate::ui::{draw_icon, Face, Icon, Lights, Ui, BUTTON};
use crate::window::{self, Button, Buttons};

/// where the sheet music, or the open air, begins
pub const HEADER: f32 = 64.0;
/// the middle of the row
pub const ROW: f32 = HEADER / 2.0;

const CARD_LAYER: u8 = 6;

/// The mouse went down on the sheet music. What was there is kept, since the
/// page may turn before it comes up.
#[derive(Clone, Copy)]
struct Press {
    x: f32,
    bar: usize,
    time: Option<f32>,
    /// it has moved far enough to mean the bars it passes over
    dragging: bool,
}

#[derive(Default)]
pub struct Chrome {
    on_sheet: Option<Press>,
    /// where the song is being dragged to
    scrub: Option<f32>,
    last_seek: f32,
    /// the way back was clicked; see `leaves`
    leaving: bool,
    /// where the notes begin, under all of this
    pub ceiling: f32,
    /// how much of the row at the top has slid away, 0..1
    away: f32,
    /// seconds since the mouse last did something up there
    idle: f32,
    mouse: Vec2,
    /// how far up it has gone, in points
    lift: f32,
    /// what the mouse is on beneath the line, and where
    said: Option<(f32, String)>,
    /// the falling notes are held: where the mouse took them, and when in the
    /// song that was
    pulled: Option<(f32, f32)>,
    /// seconds the wheel still counts as turning
    rolling: f32,
}

/// seconds before the row at the top gives way to the music
const PATIENCE: f32 = 2.2;
/// passages that went wrong the last time, and what closes the window
const TROUBLE: Color = rgb(0xE5674B);

/// What a title bar would have, at the right end of the row at the top, as much
/// of it as is `shown`. Over everything else, since it is about all of it.
pub fn window_buttons(ui: &mut Ui, sw: f32, shown: f32) {
    let Some(Buttons { over, held, large }) = window::buttons().filter(|_| shown > 0.0) else { return };
    for button in Button::ALL {
        // on whole pixels, so that thin lines are sharp
        let (x, y) = (button.middle(sw).round() + 0.5, ROW + 0.5);
        let on = over == Some(button);
        let red = on && button == Button::Close;
        if on {
            let ground = if red { TROUBLE } else { ui.ink(if held { 0.12 } else { 0.07 }) };
            Shape::new(Rect::new(x - 17.5, y - 17.5, 34.0, 34.0), 9.0).fill(fade(ground, shown * if red && held { 0.8 } else { 1.0 }));
        }
        let color = fade(if red { WHITE } else { ui.ink(if on { 1.0 } else { SOFT }) }, shown);
        let line = |from: (f32, f32), to: (f32, f32)| stroke(&[vec2(x + from.0, y + from.1), vec2(x + to.0, y + to.1)], false, 1.2, color);
        match button {
            Button::Minimise => line((-5.0, 0.0), (5.0, 0.0)),
            Button::Maximise if large => {
                Shape::new(Rect::new(x - 5.0, y - 2.6, 7.6, 7.6), 1.6).outline(1.2, color);
                stroke(&[vec2(x - 2.4, y - 5.0), vec2(x + 3.6, y - 5.0), vec2(x + 5.0, y - 3.6), vec2(x + 5.0, y + 2.4)], false, 1.2, color);
            }
            Button::Maximise => Shape::new(Rect::new(x - 5.0, y - 5.0, 10.0, 10.0), 1.8).outline(1.2, color),
            Button::Close => {
                line((-4.8, -4.8), (4.8, 4.8));
                line((-4.8, 4.8), (4.8, -4.8));
            }
        }
    }
}

impl Chrome {
    /// Move the row at the top out of the way of the music, or back. In full
    /// screen, or if you want it so, it goes while the music plays and comes
    /// back with the mouse. Gives how much of its height is left.
    pub fn step(&mut self, app: &App, pane: &Pane, ui: &Ui, dt: f32, keys_top: f32) -> f32 {
        let moved = ui.mouse != self.mouse || ui.down;
        self.mouse = ui.mouse;
        // playing on the keys with the mouse is not asking for the controls
        self.idle = if moved && ui.mouse.y < keys_top { 0.0 } else { self.idle + dt };
        let busy = !app.is_playing() || pane.is_open() || app.menu.is_some() || app.card.is_some() || app.results.is_some() || self.scrub.is_some();
        let hides = (app.full_screen || app.settings.focus) && !busy && self.idle > PATIENCE && !(0.0..HEADER).contains(&ui.mouse.y);
        self.away = towards(self.away, hides as u8 as f32, ui.step(), 9.0);
        let left = (HEADER * (1.0 - self.away)).round();
        self.lift = HEADER - left;
        left
    }

    /// how much of the row at the top is there to see
    pub fn shown(&self) -> f32 {
        1.0 - self.away
    }

    /// nothing moves and nothing needs the mouse: it can go too
    pub fn hides_mouse(&self) -> bool {
        self.away > 0.5
    }
    /// A click on the music goes there. Dragging over it loops those bars.
    fn on_sheet(&mut self, app: &mut App, ui: &mut Ui, sheet: &SheetLayout) {
        let looped = app.loop_region();
        let shown = looped.filter(|_| !self.on_sheet.is_some_and(|press| press.dragging)).and_then(|region| app.sheet.stretch(sheet, region));
        if let Some((rect, ends)) = shown {
            shade(ui, rect, 0.06);
            let cross = Rect::new(rect.x + rect.w - 34.0, rect.y - 2.0, 32.0, 32.0);
            if ends && rect.w > 60.0 {
                let hover = ui.hovering(cross);
                let (cx, cy) = (cross.x + 16.0, cross.y + 16.0);
                disc(cx, cy, 11.0, if hover { theme().ink_lit } else { theme().ink });
                draw_icon(Icon::Close, cx, cy, 12.0, theme().page);
                // taken here, so the press doesn't also land on the music
                if ui.pressed(cross) {
                    app.set_loop_region(None);
                }
            }
        }
        if ui.pressed(sheet.lane) {
            let x = ui.mouse.x;
            self.on_sheet = Some(Press { x, bar: app.sheet.bar_at(sheet, x), time: app.sheet.time_at(sheet, x), dragging: false });
        }
        let Some(mut press) = self.on_sheet else { return };
        press.dragging |= (ui.mouse.x - press.x).abs() > 10.0;
        let bars = (press.bar, app.sheet.bar_at(sheet, ui.mouse.x));
        if ui.down {
            self.on_sheet = Some(press);
            let (a, b) = (bars.0.min(bars.1), bars.0.max(bars.1));
            let region = (app.sheet.eng.time_in_measure(a, 0.0), app.sheet.eng.time_in_measure(b, 1.0));
            if let Some((rect, _)) = app.sheet.stretch(sheet, region).filter(|_| press.dragging) {
                shade(ui, rect, 0.12);
            }
            return;
        }
        self.on_sheet = None;
        if press.dragging {
            app.loop_bars(Some(bars));
        } else if let Some(t) = press.time {
            app.seek(t);
        }
    }

    /// Take hold of the falling notes and pull them down to go on, or push them
    /// up to go back. The wheel does the same, and the notes go with it.
    ///
    /// Not in the middle of a graded pass: every jump begins a new one, and a
    /// sleeve on the trackpad shouldn't.
    fn on_notes(&mut self, app: &mut App, ui: &mut Ui, air: Rect, speed: f32) {
        self.rolling = (self.rolling - ui.step()).max(0.0);
        if app.mode().scored() && app.is_playing() {
            self.pulled = None;
            return;
        }
        if ui.pressed(air) {
            self.pulled = Some((ui.mouse.y, self.scrub.unwrap_or_else(|| app.position())));
        }
        self.pulled = self.pulled.filter(|_| ui.down);
        if let Some((y, from)) = self.pulled {
            let by = ui.mouse.y - y;
            if by.abs() > 5.0 || self.scrub.is_some() {
                self.scrub_to(app, ui, from + by / speed);
            }
        } else if ui.wheel() != 0.0 && ui.hovering(air) {
            self.wind(app, ui, ui.wheel() / speed, 1.0);
            self.rolling = 0.15;
        }
    }

    /// nothing holds the song any more: it goes on from where it was put
    fn let_go(&mut self, app: &mut App, ui: &Ui) {
        let held = ui.down || self.rolling > 0.0 || keys::down(KeyCode::Left) || keys::down(KeyCode::Right);
        if self.scrub.is_some() && !held {
            self.stop_winding(app);
        }
    }

    /// before anything answers the mouse: say what floats on top
    pub fn announce(&self, app: &App, ui: &mut Ui, sw: f32, sh: f32) {
        if app.results.is_some() {
            ui.cover(CARD_LAYER, Rect::new(0.0, 0.0, sw, sh));
        }
    }

    /// hold an arrow key to wind the song, `speed` in seconds per second
    pub fn wind(&mut self, app: &mut App, ui: &Ui, speed: f32, dt: f32) {
        let from = self.scrub.unwrap_or_else(|| app.position());
        self.scrub_to(app, ui, from + speed * dt);
    }

    fn scrub_to(&mut self, app: &mut App, ui: &Ui, to: f32) {
        let to = to.clamp(0.0, app.song.score.duration);
        self.scrub = Some(to);
        // the sound follows a few times a second
        if ui.time - self.last_seek > 0.09 {
            app.seek(to);
            self.last_seek = ui.time;
        }
    }

    /// land exactly there
    fn stop_winding(&mut self, app: &mut App) {
        if let Some(to) = self.scrub.take() {
            app.seek(to);
        }
    }

    /// Has the way back been clicked? Asked once the frame is finished, so
    /// that the last picture of the player is a whole one.
    pub fn leaves(&mut self) -> bool {
        std::mem::take(&mut self.leaving)
    }

    /// what to show while the song is dragged about
    pub fn scrubbed(&self) -> Option<f32> {
        self.scrub
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_and_draw(&mut self, app: &mut App, pane: &mut Pane, ui: &mut Ui, piano: &PianoLayout, field: &FallField, sheet: Option<&SheetLayout>, sw: f32) {
        if let Some(sheet) = sheet {
            self.on_sheet(app, ui, sheet);
        }
        self.on_notes(app, ui, Rect::new(0.0, field.ceiling, sw, piano.top - field.ceiling), field.speed);
        standing(app, ui, 16.0, field.ceiling + 14.0);
        count_in(app, ui, sheet, piano, sw, HEADER - self.lift);
        self.said = None;
        self.header(app, pane, ui, sw);
        self.let_go(app, ui);
        if let Some((x, words)) = &self.said {
            ui.tip(words, *x, HEADER + 6.0, sw);
        }
    }

    // ---- the header ----

    fn header(&mut self, app: &mut App, pane: &mut Pane, ui: &mut Ui, sw: f32) {
        if self.lift >= HEADER {
            return;
        }
        let row = ROW - self.lift;
        draw_rectangle(0.0, -self.lift, sw, HEADER, theme().page);
        draw_rectangle(0.0, HEADER - 1.0 - self.lift, sw, 1.0, theme().line);
        // the coloured buttons of a Mac stand at the left end
        let lights = window::lights();
        let back = if lights > 0.0 { lights + 26.0 } else { 33.0 };
        self.leaving = ui.icon(back, row, Icon::Back);

        // from the right edge inwards
        let id = app.song.piece_id.clone();
        let taken = window::taken();
        let dots = Rect::new(sw - if taken > 0.0 { taken + 8.0 } else { 18.0 } - BUTTON, row - BUTTON / 2.0, BUTTON, BUTTON);
        if ui.button(dots, Some(Icon::More), "", Face::Plain) {
            app.menu = app.library.piece(&id).cloned().map(|piece| Menu::about_piece(app, &piece, dots, true));
        }
        let word = if sw > 900.0 { say("Settings") } else { "" };
        let w = ui.button_width(Some(Icon::Tune), word);
        let settings = Rect::new(dots.x - 8.0 - w, dots.y, w, BUTTON);
        if ui.button(settings, Some(Icon::Tune), word, if pane.is_open() { Face::Chosen } else { Face::Plain }) {
            pane.toggle();
        }

        // the names give way before the line you find your place on does
        let portrait = app.portrait(&id);
        let left = back + 77.0;
        let more = if app.plays_plainly() { app.shown_subtitle() } else { app.practice_words() };
        let wants = ui.fonts.width(&app.shown_title(), 16.0, Weight::Semi).max(ui.fonts.width(&more, 13.0, Weight::Regular));
        let room = (settings.x - left) * 0.34;
        let named = app.shows("names");
        let names = if named { wants.min(room).max(120f32.min(room)) } else { 0.0 };
        let has_more = !more.is_empty();
        if named {
            draw_orb(portrait.as_deref(), back + 27.0, row - 19.0, 38.0);
            ui.text(&ui.fonts.fit(&app.shown_title(), 16.0, Weight::Semi, names), left, row + if has_more { -2.0 } else { 5.5 }, 16.0, Weight::Semi, 1.0);
            ui.text(&ui.fonts.fit(&more, 13.0, Weight::Regular, names), left, row + 16.5, 13.0, Weight::Regular, SOFT);
        }

        let play = if named { left + names + 28.0 } else { back + 30.0 } + 21.0;
        if ui.play_button(play, row, 21.0, app.is_playing()) {
            app.toggle_play();
        }
        let time_w = ui.fonts.width("00:00", 13.0, Weight::Regular);
        let mut from = play + 21.0 + 18.0;
        // beside it, to write down what you play; in the menu where it is tight
        if sw > 900.0 && (app.shows("record") || app.is_recording()) {
            let (at, recording) = (play + 21.0 + 24.0, app.is_recording());
            if recording {
                disc(at, row, 12.0 + 1.5 * (ui.time * 3.0).sin(), alpha(TROUBLE, 0.22));
                disc(at, row, 6.5, TROUBLE);
            }
            let around = Rect::new(at - 17.0, row - 17.0, 34.0, 34.0);
            if if recording { ui.clicked(around) } else { ui.icon(at, row, Icon::Record) } {
                app.toggle_recording();
            }
            if ui.hovering(around) {
                self.said = Some((at, if recording { say("Stop recording") } else { say("Record yourself") }.into()));
            }
            from += 40.0;
        }
        // what extensions have put here
        for (extension, action) in app.in_the_bar().into_iter().filter(|_| sw > 900.0) {
            let at = from + 6.0;
            if ui.icon(at, row, Icon::called(&action.icon).unwrap_or(Icon::Tiles)) {
                let piece = app.song.piece_id.clone();
                app.act(&extension, &action, &piece);
            }
            if ui.hovering(Rect::new(at - 17.0, row - 17.0, 34.0, 34.0)) {
                self.said = Some((at, action.label.clone()));
            }
            from += 38.0;
        }
        let track = Rect::new(from + time_w + 14.0, row - 17.0, settings.x - 22.0 - time_w - 14.0 - from - time_w - 14.0, 34.0);
        if track.w > 60.0 && app.shows("timeline") {
            self.seek_line(app, ui, track, portrait.as_deref());
        }
    }

    /// The piece from end to end, to see where you are and to go anywhere in
    /// it, with the time at either side
    fn seek_line(&mut self, app: &mut App, ui: &mut Ui, track: Rect, portrait: Option<&crate::portrait::Portrait>) {
        let duration = app.song.score.duration.max(0.1);
        let row = track.y + track.h / 2.0;
        // beneath it, where the line itself doesn't reach: what went wrong
        // the last time. A click goes over it
        let eng = &app.sheet.eng;
        let along = |t: f32| track.x + track.w * (t / duration).clamp(0.0, 1.0);
        let trouble: Vec<(Rect, usize, usize)> = app
            .library
            .piece(&app.song.piece_id)
            .map(|p| passages(&p.trouble))
            .unwrap_or_default()
            .into_iter()
            .filter(|(first, _, _)| *first < eng.bars)
            .map(|(first, last, _)| {
                let (a, b) = (along(eng.time_in_measure(first, 0.0)), along(eng.time_in_measure(last, 1.0)));
                let w = (b - a - 1.0).max(6.0);
                (Rect::new((a + b - w) / 2.0, track.y + track.h + 5.0, w, 4.0), first, last)
            })
            .collect();
        let near = |r: &Rect| Rect::new(r.x - 4.0, r.y - 5.0, r.w + 8.0, 15.0);
        let over = trouble.iter().find(|(r, ..)| ui.hovering(near(r))).copied();
        if let Some((_, first, last)) = over.filter(|(r, ..)| ui.clicked(near(r))) {
            app.work_on(first, last);
        }
        let seeking = if over.is_some() && self.scrub.is_none() { None } else { ui.drag("seek", track, 6.0) };
        if let Some(along) = seeking {
            self.scrub_to(app, ui, along * duration);
        }
        let position = self.scrub.unwrap_or_else(|| app.position());
        let at = |t: f32| track.x + track.w * (t / duration).clamp(0.0, 1.0);

        if let Some((from, to)) = app.loop_region() {
            let (a, b) = (at(from), at(to));
            fill(a, track.y - 5.0, (b - a).max(3.0), track.h + 10.0, 6.0, alpha(theme().marker(), 0.55));
        }
        match portrait {
            Some(portrait) => portrait.wave.draw(track, 5.0, position / duration, 1.0),
            None => fill(track.x, row - 1.0, track.w, 2.0, 1.0, theme().idle),
        }
        for (r, first, _) in &trouble {
            let lit = over.is_some_and(|(_, at, _)| at == *first);
            let grown = if lit { 1.0 } else { 0.0 };
            fill(r.x, r.y - grown / 2.0, r.w, r.h + grown, 2.0, if lit { TROUBLE } else { alpha(TROUBLE, 0.72) });
        }
        let mut said = over.map(|(r, first, last)| (r.x + r.w / 2.0, crate::say!("Go over {bars}", bars = bars_in_words(first, last))));
        for mark in app.panels.on_timeline() {
            let x = at(mark.at);
            draw_rectangle(x.round() - 1.0, track.y + track.h + 4.0, 2.0, 6.0, alpha(theme().ink, SOFT));
            if said.is_none() && ui.hovering(Rect::new(x - 6.0, track.y + track.h + 1.0, 12.0, 14.0)) {
                said = Some((x, mark.text.clone()));
            }
        }
        for mark in app.library.piece(&app.song.piece_id).iter().flat_map(|p| &p.bookmarks) {
            disc(at(*mark), track.y + track.h + 7.0, 2.5, theme().ink);
        }
        let x = at(position);
        fill(x - 1.0, track.y - 4.0, 2.0, track.h + 8.0, 1.0, theme().ink);
        // something to take hold of, while you do or could
        let held = self.scrub.is_some();
        let knob = 4.0 * ui.hover(track) + 6.0 * ui.glow(track, Lights::Held, held);
        if knob > 0.5 {
            disc(x, row, knob.min(6.0), theme().ink);
        }

        ui.text_right(&fmt_duration(position), track.x - 14.0, row + 4.7, 13.0, Weight::Medium, 1.0);
        ui.text(&fmt_duration(duration), track.x + track.w + 14.0, row + 4.7, 13.0, Weight::Regular, SOFT);
        self.said = said.or(self.said.take());
    }

    // ---- the results ----

    /// what a finished pass earned, and a way back into the piece
    pub fn results(&mut self, app: &mut App, ui: &mut Ui, sw: f32, sh: f32) {
        let Some((pass, mode)) = app.results.clone() else { return };
        ui.on_layer(CARD_LAYER);
        ui.dim(sw, sh);
        let has_chart = pass.timing_errs.len() >= 4;
        // the bars that went wrong, and the worst of them to go over next
        let trouble = app.library.piece(&app.song.piece_id).map(|p| passages(&p.trouble)).unwrap_or_default();
        let worst = trouble.iter().max_by_key(|(_, _, wrong)| *wrong).copied();
        let told = if worst.is_some() { 30.0 } else { 0.0 };
        let (w, h) = (460f32.min(sw - 32.0), if has_chart { 420.0 } else { 280.0 } + told);
        let card = Rect::new(((sw - w) / 2.0).round(), ((sh - h) / 2.0).round() + ui.rise, w, h);
        ui.sheet(card, 20.0);
        let (x, inner) = (card.x + 30.0, w - 60.0);

        ui.text(mode.name(), x, card.y + 46.0, 20.0, Weight::Semi, 1.0);
        // the grade on lime, the one loud thing here
        let badge = Rect::new(x, card.y + 72.0, 92.0, 92.0);
        fill(badge.x, badge.y, badge.w, badge.h, 20.0, theme().panel);
        ui.centred(pass.grade(), badge.x + badge.w / 2.0, badge.y + badge.h / 2.0, 52.0, Weight::Semi, 1.0);
        let words = x + 114.0;
        ui.text(&crate::say!("{share}% of the notes played", share = crate::i18n::fixed(pass.accuracy() * 100.0, 0)), words, card.y + 101.0, 16.0, Weight::Semi, 1.0);
        ui.text(&crate::say!("{right} right, {missed} missed, {extra} extra", right = pass.hits, missed = pass.misses, extra = pass.extras), words, card.y + 125.0, 14.0, Weight::Regular, SOFT);
        let mut more = Vec::new();
        if !pass.timing_errs.is_empty() {
            more.push(crate::say!("{ms} ms off the beat", ms = crate::i18n::fixed(pass.mean_abs_timing_ms(), 0)));
        }
        if pass.longest_run > 1 {
            more.push(crate::say!("{n} in a row", n = pass.longest_run));
        }
        ui.text(&crate::i18n::series(&more), words, card.y + 147.0, 14.0, Weight::Regular, SOFT);

        if has_chart {
            timing_chart(&pass.timing_errs, ui, Rect::new(x, card.y + 192.0, inner, 84.0));
        }

        let y = card.y + h - 70.0;
        let mut buttons = vec![say("Done"), say("Play it again")];
        if let Some((first, last, _)) = worst {
            let most = trouble.iter().copied().take(6).collect::<Vec<_>>();
            let one = trouble.len() == 1 && first == last;
            let words = if one { crate::say!("Bar {bars} went wrong", bars = in_words(&most, 5)) } else { crate::say!("Bars {bars} went wrong", bars = in_words(&most, 5)) };
            ui.text(&ui.fonts.fit(&words, 14.0, Weight::Regular, inner), x, y - 24.0, 14.0, Weight::Regular, 1.0);
            buttons.push(if trouble.len() > 1 { say("Go over the worst") } else { say("Go over it") });
        }
        let last = buttons.len() - 1;
        // as wide as their words, sharing what is left
        let widths: Vec<f32> = buttons.iter().map(|b| ui.fonts.width(b, 14.0, Weight::Medium)).collect();
        let spare = (inner - 10.0 * last as f32 - widths.iter().sum::<f32>()) / buttons.len() as f32;
        let mut left = x;
        for (i, (label, w)) in buttons.into_iter().zip(widths).enumerate() {
            let place = Rect::new(left, y, w + spare, 40.0);
            left += w + spare + 10.0;
            if !ui.button(place, None, label, if i == last { Face::Primary } else { Face::Plain }) {
                continue;
            }
            app.results = None;
            match (i, worst) {
                (1, _) => {
                    app.seek(0.0);
                    app.play();
                }
                (2, Some((first, end, _))) => {
                    app.work_on(first, end);
                    app.play();
                }
                _ => {}
            }
        }
        ui.on_layer(0);
    }
}

/// how early or late the notes were struck, a fifth of a second either way
fn timing_chart(errors: &[f32], ui: &Ui, rect: Rect) {
    const BINS: usize = 21;
    let mut counts = [0u32; BINS];
    for e in errors {
        let along = (e / 0.4 + 0.5).clamp(0.0, 0.999);
        counts[(along * BINS as f32) as usize] += 1;
    }
    let most = counts.iter().copied().max().unwrap_or(1).max(1) as f32;
    let step = rect.w / BINS as f32;
    for (i, count) in counts.into_iter().enumerate() {
        let h = (count as f32 / most * rect.h).max(2.0);
        let close = i.abs_diff(BINS / 2) <= 2;
        let color = if close && count > 0 { ui.ink(1.0) } else if count > 0 { theme().idle } else { theme().line };
        fill(rect.x + i as f32 * step + 1.0, rect.y + rect.h - h, step - 2.0, h, 3.0, color);
    }
    let y = rect.y + rect.h + 20.0;
    ui.text(say("Early"), rect.x, y, 13.0, Weight::Regular, SOFT);
    ui.centred(say("On time"), rect.x + rect.w / 2.0, y - 5.0, 13.0, Weight::Regular, SOFT);
    ui.text_right(say("Late"), rect.x + rect.w, y, 13.0, Weight::Regular, SOFT);
}

/// bars that go round and round
fn shade(ui: &Ui, rect: Rect, strength: f32) {
    draw_rectangle(rect.x, rect.y, rect.w, rect.h, ui.ink(strength));
    for x in [rect.x, rect.x + rect.w - 2.0] {
        draw_rectangle(x, rect.y, 2.0, rect.h, ui.ink(1.0));
    }
}

/// How it is going, where you are graded: how much of it was right so far, and
/// how many in a row.
fn standing(app: &App, ui: &Ui, x: f32, y: f32) {
    let pass = &app.practice.pass;
    if !app.mode().scored() || !app.shows("score") || pass.hits + pass.misses + pass.extras == 0 {
        return;
    }
    let palette = app.palette();
    let right = crate::i18n::percent(pass.accuracy() * 100.0);
    let row = if pass.run > 1 { crate::say!("{n} in a row", n = pass.run) } else { String::new() };
    let (a, b) = (ui.fonts.width(&right, 15.0, Weight::Semi), ui.fonts.width(&row, 13.0, Weight::Regular));
    let ground = alpha(mix(palette.ground, if palette.is_light() { WHITE } else { BLACK }, 0.15), 0.82);
    fill(x, y, a + if row.is_empty() { 24.0 } else { b + 34.0 }, 30.0, 10.0, ground);
    ui.fonts.draw(&right, x + 12.0, y + 20.3, 15.0, Weight::Semi, palette.line());
    ui.fonts.draw(&row, x + 22.0 + a, y + 19.8, 13.0, Weight::Regular, alpha(palette.line(), 0.72));
}

/// the beat being counted, large, over where the notes fall
fn count_in(app: &App, ui: &Ui, sheet: Option<&SheetLayout>, piano: &PianoLayout, music: f32, header: f32) {
    const SIZE: f32 = 150.0;
    let Some((beat, through)) = app.counting() else { return };
    let top = sheet.map_or(header, |s| s.area.y + s.area.h);
    let color = alpha(app.palette().line(), 1.0 - through * 0.6);
    ui.fonts.centred(&beat.to_string(), music / 2.0, (top + piano.top) / 2.0, SIZE, Weight::Medium, color);
}
