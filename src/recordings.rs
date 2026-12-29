//! What you recorded: the card that lists it, and the panel beside the notes
//! while you hear one of them again.

use macroquad::prelude::*;

use crate::app::recording::{keep, takes_of, Heard, Take};
use crate::app::App;
use crate::library::{describe_last_played, fmt_clock, fmt_duration};
use crate::render::gfx::Shape;
use crate::render::palette::SOFT;
use crate::render::words::Weight;
use crate::render::theme::theme;
use crate::ui::{Face, Icon, Scroll, Ui};

/// with the panels of extensions, never where those are
const LAYER: u8 = 3;
const PANEL: Vec2 = vec2(320.0, 126.0);
const ROW: f32 = 62.0;

/// where the panel is, in the space the notes fall through
fn place(app: &App, air: Rect) -> Option<Rect> {
    app.comparing.as_ref().map(|_| Rect::new(air.x, air.y, PANEL.x.min(air.w), PANEL.y))
}

pub fn announce(app: &App, ui: &mut Ui, air: Rect) {
    if let Some(rect) = place(app, air) {
        ui.cover(LAYER, rect);
    }
}

/// how it went, and what of it to hear
pub fn beside_the_notes(app: &mut App, ui: &mut Ui, air: Rect) {
    let Some(rect) = place(app, air) else { return };
    let Some(comparing) = &app.comparing else { return };
    let (words, heard) = (in_words(&comparing.take), comparing.heard);
    ui.on_layer(LAYER);
    ui.sheet_shadow(rect, 16.0);
    let shape = Shape::new(rect, 16.0);
    shape.fill(theme().page);
    shape.outline(1.0, theme().edge);
    let (x, inner) = (rect.x + 18.0, rect.w - 36.0);
    ui.text("Your recording", x, rect.y + 28.0, 14.0, Weight::Semi, 1.0);
    ui.text(&ui.fonts.fit(&words, 13.0, Weight::Regular, inner), x, rect.y + 50.0, 13.0, Weight::Regular, SOFT);
    let picked = ui.segments(Rect::new(x, rect.y + 68.0, inner, 38.0), &["You", "Both", "The piece"], Heard::ALL.iter().position(|h| *h == heard).unwrap_or(0));
    let done = ui.icon(rect.x + rect.w - 24.0, rect.y + 23.0, Icon::Close);
    ui.on_layer(0);
    if let Some(i) = picked {
        app.hear(Heard::ALL[i]);
    }
    if done {
        app.stop_comparing();
    }
}

/// "82% right, 3 extra, 30 ms late"
fn in_words(take: &Take) -> String {
    if take.wanted == 0 {
        return "Nothing is written here".into();
    }
    let share = 100.0 * take.right as f32 / take.wanted as f32;
    let share = if take.right < take.wanted { share.min(99.0) } else { share };
    let off = (take.off * 1000.0).round();
    let when = match off {
        _ if take.right == 0 => String::new(),
        o if o.abs() < 10.0 => ", on time".into(),
        o if o < 0.0 => format!(", {:.0} ms early", -o),
        o => format!(", {o:.0} ms late"),
    };
    // keys that aren't in the piece there
    let extra = match take.notes.len() - take.right.min(take.notes.len()) {
        0 => String::new(),
        n => format!(", {n} extra"),
    };
    format!("{share:.0}% right{extra}{when}")
}

/// the card with all of them
pub struct Takes {
    piece: String,
    title: String,
    takes: Vec<Take>,
    /// the one about to be deleted, by its date
    asking: Option<f64>,
    scroll: Scroll,
}

impl Takes {
    pub fn of(app: &App, piece: &str) -> Self {
        let title = app.library.piece(piece).map(|p| p.title.clone()).unwrap_or_default();
        Takes { piece: piece.into(), title, takes: takes_of(piece), asking: None, scroll: Scroll::default() }
    }

    /// how tall the card is in a window `sh` high
    pub fn height(&self, sh: f32) -> f32 {
        let list = if self.takes.is_empty() { 74.0 } else { self.takes.len() as f32 * ROW };
        (100.0 + list + 92.0).min(sh - 16.0).min(560.0)
    }

    /// true once you are done with it
    pub fn draw(&mut self, app: &mut App, ui: &mut Ui, card: Rect) -> bool {
        let (x, inner) = (card.x + 32.0, card.w - 64.0);
        ui.text("Your recordings", x, card.y + 50.0, 20.0, Weight::Semi, 1.0);
        ui.text(&ui.fonts.fit(&self.title, 14.0, Weight::Regular, inner), x, card.y + 72.0, 14.0, Weight::Regular, SOFT);
        let foot = Rect::new(x, card.y + card.h - 72.0, inner, 40.0);
        if self.takes.is_empty() {
            ui.paragraph("Nothing yet. Choose Record yourself while the piece is open and play along: what you play is kept here, to hear again beside the piece.", x, card.y + 92.0, inner, 14.0, SOFT);
            return ui.button(foot, None, "Done", Face::Primary);
        }
        // wide enough for the light behind a button at either end
        let view = Rect::new(x - 12.0, card.y + 92.0, inner + 24.0, foot.y - 16.0 - card.y - 92.0);
        let mut y = self.scroll.begin(ui, view);
        let (mut play, mut make, mut delete, mut tip) = (None, None, None, None);
        for (i, take) in self.takes.iter().enumerate() {
            let cy = y + ROW / 2.0;
            if i > 0 {
                draw_rectangle(x, y, inner, 1.0, theme().line);
            }
            if self.asking == Some(take.date) {
                ui.text("Delete this recording?", x, cy + 5.0, 14.0, Weight::Regular, 1.0);
                let (no, yes) = (ui.button_width(None, "Keep it"), ui.button_width(None, "Delete"));
                if ui.button(Rect::new(x + inner - yes - no - 8.0, cy - 18.0, no, 36.0), None, "Keep it", Face::Plain) {
                    self.asking = None;
                } else if ui.button(Rect::new(x + inner - yes, cy - 18.0, yes, 36.0), None, "Delete", Face::Primary) {
                    delete = Some(i);
                }
                y += ROW;
                continue;
            }
            if ui.play_button(x + 18.0, cy, 18.0, false) {
                play = Some(i);
            }
            let when = format!("{}, {}", describe_last_played(Some(take.date), miniquad::date::now()), fmt_clock(take.date));
            let words = format!("{} to {}, {}", fmt_duration(take.from), fmt_duration(take.to), in_words(take));
            let room = inner - 52.0 - 84.0;
            ui.text(&ui.fonts.fit(&when, 14.0, Weight::Medium, room), x + 52.0, cy - 3.0, 14.0, Weight::Medium, 1.0);
            ui.text(&ui.fonts.fit(&words, 13.0, Weight::Regular, room), x + 52.0, cy + 15.0, 13.0, Weight::Regular, SOFT);
            for (at, icon, words) in [(56.0, Icon::Plus, "Add it to your pieces"), (17.0, Icon::Bin, "Delete it")] {
                let at = x + inner - at;
                if ui.icon(at, cy, icon) {
                    match icon {
                        Icon::Plus => make = Some(i),
                        _ => self.asking = Some(take.date),
                    }
                }
                if ui.hovering(Rect::new(at - 17.0, cy - 17.0, 34.0, 34.0)) {
                    tip = Some((words, at, cy + 21.0));
                }
            }
            y += ROW;
        }
        self.scroll.end(ui, view, y);
        if let Some((words, at, y)) = tip {
            ui.tip(words, at, y, card.x + card.w);
        }
        if let Some(i) = delete {
            let take = self.takes.remove(i);
            self.asking = None;
            keep(&self.piece, &self.takes);
            app.take_deleted(&self.piece, take.date);
        }
        if let Some(i) = make {
            let take = self.takes[i].clone();
            app.take_to_piece(&self.piece, &take);
            return true;
        }
        if let Some(i) = play {
            let take = self.takes[i].clone();
            if app.go_to(&self.piece) {
                app.listen_to(take);
            }
            return true;
        }
        ui.button(foot, None, "Done", Face::Primary)
    }
}
