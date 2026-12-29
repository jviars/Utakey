//! Everything around the music while a piece plays: one row at the top with
//! what it is, where you are in it and the way to Settings, and the card that
//! sums up a judged pass.

use macroquad::prelude::*;

use crate::app::App;
use crate::keys;
use crate::library::fmt_duration;
use crate::menu::Menu;
use crate::pane::Pane;
use crate::portrait::draw_orb;
use crate::render::gfx::{alpha, disc, fill};
use crate::render::palette::{IDLE, INK, INK_LIT, LIME, LINE, SOFT};
use crate::render::piano::PianoLayout;
use crate::render::sheet::SheetLayout;
use crate::render::words::Weight;
use crate::ui::{draw_icon, Face, Icon, Lights, Ui, BUTTON};

/// where the sheet music, or the open air, begins
pub const HEADER: f32 = 72.0;
/// the middle of the row
const ROW: f32 = HEADER / 2.0;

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
}

impl Chrome {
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
                disc(cx, cy, 11.0, if hover { INK_LIT } else { INK });
                draw_icon(Icon::Close, cx, cy, 12.0, WHITE);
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

    /// let go: land exactly there
    pub fn stop_winding(&mut self, app: &mut App) {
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

    /// `music` is how much of the window's width the music has to itself
    #[allow(clippy::too_many_arguments)]
    pub fn update_and_draw(&mut self, app: &mut App, pane: &mut Pane, ui: &mut Ui, piano: &PianoLayout, sheet: Option<&SheetLayout>, sw: f32, music: f32) {
        if let Some(sheet) = sheet {
            self.on_sheet(app, ui, sheet);
        }
        count_in(app, ui, sheet, piano, music);
        self.header(app, pane, ui, sw);
    }

    // ---- the header ----

    fn header(&mut self, app: &mut App, pane: &mut Pane, ui: &mut Ui, sw: f32) {
        draw_rectangle(0.0, 0.0, sw, HEADER, WHITE);
        draw_rectangle(0.0, HEADER - 1.0, sw, 1.0, LINE);
        self.leaving = ui.icon(33.0, ROW, Icon::Back);

        // from the right edge inwards
        let id = app.song.piece_id.clone();
        let dots = Rect::new(sw - 18.0 - BUTTON, ROW - BUTTON / 2.0, BUTTON, BUTTON);
        if ui.button(dots, Some(Icon::More), "", Face::Plain) {
            app.menu = app.library.piece(&id).cloned().map(|piece| Menu::about_piece(app, &piece, dots, true));
        }
        let word = if sw > 900.0 { "Settings" } else { "" };
        let w = ui.button_width(Some(Icon::Tune), word);
        let settings = Rect::new(dots.x - 8.0 - w, dots.y, w, BUTTON);
        if ui.button(settings, Some(Icon::Tune), word, if pane.is_open() { Face::Chosen } else { Face::Plain }) {
            pane.toggle();
        }

        // the names give way before the line you find your place on does
        let portrait = app.portrait(&id);
        draw_orb(portrait.as_deref(), 60.0, ROW - 19.0, 38.0);
        let left = 110.0;
        let more = if app.plays_plainly() { app.song.subtitle.clone() } else { app.practice_words() };
        let wants = ui.fonts.width(&app.song.title, 16.0, Weight::Semi).max(ui.fonts.width(&more, 13.0, Weight::Regular));
        let room = (settings.x - left) * 0.34;
        let names = wants.min(room).max(120f32.min(room));
        let has_more = !more.is_empty();
        ui.text(&ui.fonts.fit(&app.song.title, 16.0, Weight::Semi, names), left, ROW + if has_more { -2.0 } else { 5.5 }, 16.0, Weight::Semi, 1.0);
        ui.text(&ui.fonts.fit(&more, 13.0, Weight::Regular, names), left, ROW + 16.5, 13.0, Weight::Regular, SOFT);

        let play = left + names + 28.0 + 21.0;
        if ui.play_button(play, ROW, 21.0, app.is_playing()) {
            app.toggle_play();
        }
        let time_w = ui.fonts.width("00:00", 13.0, Weight::Regular);
        let from = play + 21.0 + 18.0;
        let track = Rect::new(from + time_w + 14.0, ROW - 17.0, settings.x - 22.0 - time_w - 14.0 - from - time_w - 14.0, 34.0);
        if track.w > 60.0 {
            self.seek_line(app, ui, track, portrait.as_deref());
        }
    }

    /// The piece from end to end, to see where you are and to go anywhere in
    /// it, with the time at either side
    fn seek_line(&mut self, app: &mut App, ui: &mut Ui, track: Rect, portrait: Option<&crate::portrait::Portrait>) {
        let duration = app.song.score.duration.max(0.1);
        match ui.drag("seek", track, 6.0) {
            Some(along) => self.scrub_to(app, ui, along * duration),
            None if !ui.down && self.scrub.is_some() && !keys::down(KeyCode::Left) && !keys::down(KeyCode::Right) => self.stop_winding(app),
            None => {}
        }
        let position = self.scrub.unwrap_or_else(|| app.position());
        let at = |t: f32| track.x + track.w * (t / duration).clamp(0.0, 1.0);

        if let Some((from, to)) = app.loop_region() {
            let (a, b) = (at(from), at(to));
            fill(a, track.y - 5.0, (b - a).max(3.0), track.h + 10.0, 6.0, alpha(LIME, 0.55));
        }
        match portrait {
            Some(portrait) => portrait.wave.draw(track, 5.0, position / duration, 1.0),
            None => fill(track.x, ROW - 1.0, track.w, 2.0, 1.0, IDLE),
        }
        for mark in app.library.piece(&app.song.piece_id).iter().flat_map(|p| &p.bookmarks) {
            disc(at(*mark), track.y + track.h + 7.0, 2.5, INK);
        }
        let x = at(position);
        fill(x - 1.0, track.y - 4.0, 2.0, track.h + 8.0, 1.0, INK);
        // something to take hold of, while you do or could
        let held = self.scrub.is_some();
        let knob = 4.0 * ui.hover(track) + 6.0 * ui.glow(track, Lights::Held, held);
        if knob > 0.5 {
            disc(x, ROW, knob.min(6.0), INK);
        }

        ui.text_right(&fmt_duration(position), track.x - 14.0, ROW + 4.7, 13.0, Weight::Medium, 1.0);
        ui.text(&fmt_duration(duration), track.x + track.w + 14.0, ROW + 4.7, 13.0, Weight::Regular, SOFT);
    }

    // ---- the results ----

    /// what a finished pass earned, and a way back into the piece
    pub fn results(&mut self, app: &mut App, ui: &mut Ui, sw: f32, sh: f32) {
        let Some((pass, mode)) = app.results.clone() else { return };
        ui.on_layer(CARD_LAYER);
        ui.dim(sw, sh);
        let has_chart = pass.timing_errs.len() >= 4;
        let (w, h) = (460f32.min(sw - 32.0), if has_chart { 420.0 } else { 280.0 });
        let card = Rect::new(((sw - w) / 2.0).round(), ((sh - h) / 2.0).round() + ui.rise, w, h);
        ui.sheet(card, 20.0);
        let (x, inner) = (card.x + 30.0, w - 60.0);

        ui.text(&mode, x, card.y + 46.0, 20.0, Weight::Semi, 1.0);
        // the grade on lime, the one loud thing here
        let badge = Rect::new(x, card.y + 72.0, 92.0, 92.0);
        fill(badge.x, badge.y, badge.w, badge.h, 20.0, LIME);
        ui.centred(pass.grade(), badge.x + badge.w / 2.0, badge.y + badge.h / 2.0, 52.0, Weight::Semi, 1.0);
        let words = x + 114.0;
        ui.text(&format!("{:.0}% of the notes played", pass.accuracy() * 100.0), words, card.y + 101.0, 16.0, Weight::Semi, 1.0);
        ui.text(&format!("{} right, {} missed, {} extra", pass.hits, pass.misses, pass.extras), words, card.y + 125.0, 14.0, Weight::Regular, SOFT);
        if !pass.timing_errs.is_empty() {
            ui.text(&format!("{:.0} ms off the beat on average", pass.mean_abs_timing_ms()), words, card.y + 147.0, 14.0, Weight::Regular, SOFT);
        }

        if has_chart {
            timing_chart(&pass.timing_errs, ui, Rect::new(x, card.y + 192.0, inner, 84.0));
        }

        let button = (inner - 10.0) / 2.0;
        let y = card.y + h - 70.0;
        if ui.button(Rect::new(x, y, button, 40.0), None, "Done", Face::Plain) {
            app.results = None;
        }
        if ui.button(Rect::new(x + button + 10.0, y, button, 40.0), None, "Play it again", Face::Primary) {
            app.results = None;
            app.seek(0.0);
            app.play();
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
        let color = if close && count > 0 { ui.ink(1.0) } else if count > 0 { IDLE } else { LINE };
        fill(rect.x + i as f32 * step + 1.0, rect.y + rect.h - h, step - 2.0, h, 3.0, color);
    }
    let y = rect.y + rect.h + 20.0;
    ui.text("Early", rect.x, y, 13.0, Weight::Regular, SOFT);
    ui.centred("On time", rect.x + rect.w / 2.0, y - 5.0, 13.0, Weight::Regular, SOFT);
    ui.text_right("Late", rect.x + rect.w, y, 13.0, Weight::Regular, SOFT);
}

/// bars that go round and round
fn shade(ui: &Ui, rect: Rect, strength: f32) {
    draw_rectangle(rect.x, rect.y, rect.w, rect.h, ui.ink(strength));
    for x in [rect.x, rect.x + rect.w - 2.0] {
        draw_rectangle(x, rect.y, 2.0, rect.h, ui.ink(1.0));
    }
}

/// the beat being counted, large, over where the notes fall
fn count_in(app: &App, ui: &Ui, sheet: Option<&SheetLayout>, piano: &PianoLayout, music: f32) {
    const SIZE: f32 = 150.0;
    let Some((beat, through)) = app.counting() else { return };
    let top = sheet.map_or(HEADER, |s| s.area.y + s.area.h);
    let color = alpha(app.palette().line(), 1.0 - through * 0.6);
    ui.fonts.centred(&beat.to_string(), music / 2.0, (top + piano.top) / 2.0, SIZE, Weight::Medium, color);
}
