//! Extensions on Home: a page of their own, arranged like a shop window. One
//! to look at today, then all of them, and behind each a page that shows it at
//! work, with everything there is to set.

use macroquad::prelude::*;

use super::extensions::{actions, add, brings, flip, made_by, making, may, place, said, settings, tinted, View};
use super::Page;
use crate::i18n::say;
use crate::app::App;
use crate::chrome::ROW as TOP_ROW;
use crate::extension::{Extension, Source};
use crate::library::days_since_epoch;
use crate::panels::draw_badge;
use crate::render::gfx::{alpha, cover, disc, fill, mix, shadow, Shape};
use crate::render::palette::{is_pale, JET, SOFT};
use crate::render::theme::theme;
use crate::render::words::Weight;
use crate::ui::{draw_icon, Face, Icon, Scroll, Ui, BUTTON};

/// more than this and the cards stand too far apart to be one page
pub const MOST_W: f32 = 1200.0;
const GAP: f32 = 16.0;
const CARD_H: f32 = 158.0;
/// how much wider than tall the pictures of an extension are shown
const WIDE: f32 = 1.6;

#[derive(Default)]
pub struct Gallery {
    scroll: Scroll,
    search: String,
    /// what it showed last, as another page begins at its top
    shown: Option<View>,
}

impl Gallery {
    /// gives where its contents begin, scrolled as they are
    pub fn update_and_draw(&mut self, app: &mut App, ui: &mut Ui, below: Rect, (x, w): (f32, f32)) -> f32 {
        let one = match &app.gallery {
            Some(View::One(id)) => app.extensions.iter().find(|e| e.id == *id).cloned(),
            _ => None,
        };
        // the one that showed may just have been removed
        if one.is_none() && app.gallery != Some(View::Making) {
            app.gallery = Some(View::All);
        }
        if self.shown != app.gallery {
            self.shown = app.gallery.clone();
            self.scroll = Scroll::default();
        }
        let top = self.scroll.begin(ui, below).round();
        let mut page = Page::new(ui, x, top + 14.0, w);
        let next = match one {
            Some(extension) => {
                about(app, &mut page, &extension);
                None
            }
            None if app.gallery == Some(View::Making) => {
                page.w = w.min(720.0);
                making(app, &mut page)
            }
            None => self.all(app, &mut page, below),
        };
        let foot = page.y;
        self.scroll.end(ui, below, foot + 24.0);
        if next.is_some() {
            app.gallery = next;
        }
        top
    }

    /// The row at the top: what this is, a search and a way to add one, or the
    /// way back from the page of one
    pub fn head(&mut self, app: &mut App, ui: &mut Ui, x: f32, end: f32) {
        if app.gallery != Some(View::All) {
            let label = say("Extensions");
            let rect = Rect::new(x - 8.0, TOP_ROW - 18.0, ui.fonts.width(label, 15.0, Weight::Medium) + 40.0, 36.0);
            let hover = ui.hover(rect);
            fill(rect.x, rect.y, rect.w, rect.h, 9.0, ui.ink(0.05 * hover));
            let strength = SOFT + (1.0 - SOFT) * hover;
            draw_icon(Icon::Back, x + 6.0, TOP_ROW, 17.0, ui.ink(strength));
            ui.text(label, x + 21.0, TOP_ROW + 5.5, 15.0, Weight::Medium, strength);
            if ui.clicked(rect) {
                app.gallery = Some(View::All);
            }
            return;
        }
        let w = end - x;
        let words = w > 640.0;
        let label = if words { say("Add an extension") } else { "" };
        let add_w = ui.button_width(Some(Icon::Plus), label);
        let field_w = (w * 0.32).clamp(130.0, 240.0);
        let field_x = end - add_w - 10.0 - field_w;
        ui.text(&ui.fonts.fit(say("Extensions"), 24.0, Weight::Semi, field_x - x - 20.0), x, TOP_ROW + 8.5, 24.0, Weight::Semi, 1.0);
        ui.text_field("find-extension", Rect::new(field_x.round(), TOP_ROW - 19.0, field_w.round(), BUTTON), &mut self.search, say("Find an extension"), Some(Icon::Search));
        if ui.button(Rect::new(end - add_w, TOP_ROW - 19.0, add_w, BUTTON), Some(Icon::Plus), label, Face::Plain) {
            add(app);
        }
    }

    fn all(&mut self, app: &mut App, page: &mut Page, window: Rect) -> Option<View> {
        let mut next = None;
        let mut all = app.extensions.clone();
        let wanted = crate::i18n::search_fold(self.search.trim());
        if wanted.is_empty() {
            if let Some(extension) = of_today(&all, days_since_epoch(miniquad::date::now()) as usize) {
                if spotlight(app, page, extension) {
                    next = Some(View::One(extension.id.clone()));
                }
            }
        } else {
            all.retain(|e| [&e.name, &e.description, &e.author, &e.brings].iter().any(|text| crate::i18n::search_fold(text).contains(&wanted)));
            if all.is_empty() {
                page.ui.text(&crate::say!("No extension here has “{query}” in its name or description", query = self.search.trim()), page.x, page.y + 20.0, 14.0, Weight::Regular, SOFT);
                page.y += 40.0;
            }
        }

        let (shipped, yours): (Vec<Extension>, Vec<Extension>) = all.into_iter().partition(|e| e.source == Source::Shipped);
        for (heading, group) in [(say("Yours"), yours), (say("Comes with the player"), shipped)] {
            if group.is_empty() {
                continue;
            }
            page.ui.text(heading, page.x, page.y + 18.0, 17.0, Weight::Semi, 1.0);
            page.y += 36.0;
            let columns = ((page.w + GAP) / (290.0 + GAP)).floor().max(1.0);
            let card_w = (page.w - GAP * (columns - 1.0)) / columns;
            for (i, extension) in group.iter().enumerate() {
                let (column, row) = (i as f32 % columns, (i as f32 / columns).floor());
                let rect = Rect::new((page.x + column * (card_w + GAP)).round(), page.y + row * (CARD_H + GAP), card_w.round(), CARD_H);
                if rect.overlaps(&window) && card(app, page.ui, extension, rect) {
                    next = Some(View::One(extension.id.clone()));
                }
            }
            page.y += (group.len() as f32 / columns).ceil() * (CARD_H + GAP) + 18.0;
        }
        if wanted.is_empty() && your_own(page) {
            next = Some(View::Making);
        }
        next
    }
}

/// One that has a picture to show, another each day. It is the same one all
/// day, whether or not you turn it on.
fn of_today(all: &[Extension], day: usize) -> Option<&Extension> {
    let showing: Vec<&Extension> = all.iter().filter(|e| !e.pictures.is_empty() && e.problems.is_empty()).collect();
    showing.get(day % showing.len().max(1)).copied()
}

/// a tick and a word, for what is settled; gives where it ends
fn settled(ui: &Ui, word: &str, extension: &Extension, x: f32, cy: f32) -> f32 {
    disc(x + 7.0, cy, 9.0, ui.tone(extension.tint()));
    draw_icon(Icon::Tick, x + 7.0, cy, 11.0, ui.tone(if is_pale(extension.tint()) { JET } else { WHITE }));
    x + 21.0 + ui.text(word, x + 21.0, cy + 4.7, 13.0, Weight::Medium, 1.0)
}

/// what there is to say of one that can't be turned on any more
fn state(app: &App, extension: &Extension) -> Option<&'static str> {
    match &extension.program {
        Some(_) if app.host.is_running(&extension.id) => Some(say("On")),
        None if extension.problems.is_empty() => Some(say("Added")),
        _ => None,
    }
}

/// what it is for, in as many lines as there is room for
fn described(ui: &Ui, extension: &Extension, (x, y): (f32, f32), room: f32, size: f32, lines: usize) {
    let words = match extension.problems.first() {
        Some(problem) => crate::say!("Problem: {problem}", problem = problem),
        None if !extension.description.is_empty() => extension.description.clone(),
        None if !extension.brings.is_empty() => extension.brings.clone(),
        None => say("A program that works with the player").into(),
    };
    let mut wrapped = ui.fonts.wrap(&words, size, Weight::Regular, room);
    if wrapped.len() > lines {
        let rest = match crate::i18n::current() {
            crate::i18n::Language::Japanese => wrapped.split_off(lines - 1).join(""),
            _ => wrapped.split_off(lines - 1).join(" "),
        };
        wrapped.push(ui.fonts.fit(&rest, size, Weight::Regular, room));
    }
    for (i, line) in wrapped.iter().enumerate() {
        ui.text(line, x, y + i as f32 * crate::i18n::line_step(size), size, Weight::Regular, SOFT);
    }
}

/// a picture of one at work, if it can be read
fn picture(app: &mut App, ui: &Ui, extension: &Extension, which: usize, rect: Rect) {
    let shape = Shape::new(rect, 14.0);
    match app.badges.picture(extension, which) {
        Some(picture) => shape.picture(&picture, cover(picture.width(), picture.height(), rect.w, rect.h), ui.tone(WHITE)),
        None => shape.fill(theme().chosen),
    }
    shape.outline(1.0, ui.ink(0.1));
}

/// the large one at the top; true if its page should open
fn spotlight(app: &mut App, page: &mut Page, extension: &Extension) -> bool {
    const TALL: f32 = 296.0;
    let rect = Rect::new(page.x, page.y, page.w, TALL);
    page.y += TALL + 30.0;
    let ui = &mut *page.ui;
    let shape = Shape::new(rect, 22.0);
    shape.gradient(tinted(theme().panel, extension, 0.2), tinted(theme().panel, extension, 0.05));
    let mut room = rect.w - 64.0;
    if rect.w > 720.0 {
        let h = TALL - 32.0;
        let w = (h * WIDE).min(rect.w * 0.48).round();
        picture(app, ui, extension, 0, Rect::new(rect.x + rect.w - 16.0 - w, rect.y + 16.0, w, h));
        room -= w + 8.0;
    }
    let x = rect.x + 32.0;
    draw_badge(ui, app.badges.of(extension).as_ref(), extension, Rect::new(x, rect.y + 32.0, 56.0, 56.0), 1.0);
    ui.text(&ui.fonts.fit(&extension.name, 26.0, Weight::Semi, room), x, rect.y + 126.0, 26.0, Weight::Semi, 1.0);
    described(ui, extension, (x, rect.y + 153.0), room.min(460.0), 15.0, 3);

    let y = rect.y + TALL - 32.0 - 40.0;
    let (mut at, mut turn) = (x, false);
    match state(app, extension) {
        Some(word) => at = settled(ui, word, extension, x, y + 20.0) + 20.0,
        None => {
            let w = ui.button_width(None, say("Turn on"));
            turn = ui.button(Rect::new(x, y, w, 40.0), None, say("Turn on"), Face::Primary);
            at += w + 10.0;
        }
    }
    let more = ui.button(Rect::new(at, y, ui.button_width(None, say("See more")), 40.0), None, say("See more"), Face::Plain);
    if turn {
        flip(app, extension, false);
    }
    !turn && (more || ui.clicked(rect))
}

/// one of them all; true if its page should open
fn card(app: &mut App, ui: &mut Ui, extension: &Extension, rect: Rect) -> bool {
    let hover = ui.hover(rect);
    // the nearer the mouse, the more of its colour, and it comes up a little
    let lying = rect;
    let rect = Rect::new(rect.x, rect.y - 2.0 * hover, rect.w, rect.h);
    let shape = Shape::new(rect, 16.0);
    if hover > 0.0 {
        shadow(Rect::new(rect.x + 6.0, rect.y + 8.0, rect.w - 12.0, rect.h - 6.0), 16.0, 14.0, alpha(extension.tint(), 0.2 * hover));
    }
    let foot = rect.y + 104.0;
    let top = tinted(theme().page, extension, 0.12 + 0.08 * hover);
    let below = tinted(theme().page, extension, 0.02 * hover);
    shape.fill_with(&[foot], |y| mix(top, below, ((y - rect.y) / (foot - rect.y)).min(1.0)));
    shape.outline(1.0, tinted(theme().line, extension, 0.12 + 0.3 * hover));
    let (x, right) = (rect.x + 18.0, rect.x + rect.w - 18.0);
    draw_badge(ui, app.badges.of(extension).as_ref(), extension, Rect::new(x, rect.y + 18.0, 48.0, 48.0), 0.6 + 0.4 * hover);
    let cy = rect.y + 42.0;
    let mut turn = false;
    match state(app, extension) {
        Some(word) => _ = settled(ui, word, extension, right - 21.0 - ui.fonts.width(word, 13.0, Weight::Medium), cy),
        None if extension.program.is_some() => {
            let w = ui.button_width(None, say("Turn on"));
            turn = ui.button(Rect::new(right - w, cy - 17.0, w, 34.0), None, say("Turn on"), Face::Plain);
        }
        None => {}
    }
    let room = right - x;
    ui.text(&ui.fonts.fit(&extension.name, 15.0, Weight::Semi, room), x, rect.y + 93.0, 15.0, Weight::Semi, 1.0);
    described(ui, extension, (x, rect.y + 115.0), room, 13.0, 2);
    if turn {
        flip(app, extension, false);
    }
    !turn && ui.clicked(lying)
}

/// what isn't there yet; true to read how one is made
fn your_own(page: &mut Page) -> bool {
    let rect = Rect::new(page.x, page.y, page.w, 88.0);
    page.y += rect.h;
    let ui = &mut *page.ui;
    Shape::new(rect, 18.0).fill(theme().panel);
    let cy = rect.y + rect.h / 2.0;
    let tile = Rect::new(rect.x + 20.0, cy - 24.0, 48.0, 48.0);
    Shape::new(tile, 48.0 * 0.24).fill(theme().page);
    draw_icon(Icon::Pencil, tile.x + 24.0, cy, 20.0, ui.ink(1.0));
    let w = ui.button_width(None, say("Make one"));
    let button = Rect::new(rect.x + rect.w - 20.0 - w, cy - 19.0, w, BUTTON);
    let x = tile.x + 64.0;
    let room = button.x - x - 20.0;
    ui.text(&ui.fonts.fit(say("Make your own"), 15.0, Weight::Semi, room), x, cy - 3.0, 15.0, Weight::Semi, 1.0);
    ui.text(&ui.fonts.fit(say("Start from a small one that works, and it runs again whenever you save."), 13.0, Weight::Regular, room), x, cy + 17.0, 13.0, Weight::Regular, SOFT);
    ui.button(button, None, say("Make one"), Face::Plain) || ui.clicked(rect)
}

/// the page of one
fn about(app: &mut App, page: &mut Page, extension: &Extension) {
    const ICON: f32 = 100.0;
    let on = app.host.is_running(&extension.id);
    let (x, y, w) = (page.x, page.y + 6.0, page.w);
    let ui = &mut *page.ui;
    draw_badge(ui, app.badges.of(extension).as_ref(), extension, Rect::new(x, y, ICON, ICON), 1.0);
    let left = x + ICON + 26.0;
    let room = w - ICON - 26.0;
    ui.text(&ui.fonts.fit(&extension.name, 26.0, Weight::Semi, room), left, y + 22.0, 26.0, Weight::Semi, 1.0);
    ui.text(&ui.fonts.fit(&made_by(extension), 13.0, Weight::Regular, room), left, y + 45.0, 13.0, Weight::Regular, SOFT);
    let row = y + ICON - BUTTON;
    if extension.program.is_some() {
        let mut at = left;
        let label = if on { say("Turn off") } else { say("Turn on") };
        // some have a page of their own among the places of Home
        if let Some(own) = app.panels.pages().into_iter().find(|p| p.by == extension.id) {
            let w = ui.button_width(None, say("Open"));
            if ui.button(Rect::new(at, row, w, BUTTON), None, say("Open"), Face::Primary) {
                app.go_to_page(own.by, own.id);
            }
            at += w + 10.0;
        }
        let w = ui.button_width(None, label);
        if ui.button(Rect::new(at, row, w, BUTTON), None, label, if on { Face::Plain } else { Face::Primary }) {
            flip(app, extension, on);
        }
        if on {
            settled(ui, say("On"), extension, at + w + 16.0, row + BUTTON / 2.0);
        }
    } else if let Some(word) = state(app, extension) {
        settled(ui, word, extension, left, row + BUTTON / 2.0);
    }

    page.y = y + ICON + 18.0;
    let read = w.min(720.0);
    if !extension.description.is_empty() {
        page.y = page.ui.paragraph(&extension.description, x, page.y, read, 15.0, 1.0) + 8.0;
    }
    for problem in &extension.problems {
        page.y = page.ui.paragraph(&crate::say!("Problem: {problem}.", problem = problem), x, page.y, read, 14.0, 1.0) + 8.0;
    }
    // what you do with it at the left, what there is to know at the right
    let pictures = extension.pictures.len();
    let quiet = extension.actions.is_empty() && extension.settings.is_empty() && extension.brings.is_empty() && app.host.log(&extension.id).is_empty();
    let beside = if w >= 760.0 && !(quiet && pictures != 1) { 320.0 } else { 0.0 };
    let column = if beside > 0.0 { (w - beside - 56.0).min(720.0) } else { w };
    // several pictures go across all of it, a single one tops the left side
    let across = if pictures == 1 { column.min(720.0) } else { w };
    let mut begin = page.y;
    if pictures > 0 {
        page.y = (page.y + 10.0).round();
        begin = page.y;
        let each = ((across - GAP * (pictures - 1) as f32) / pictures as f32).min(720.0).round();
        for i in 0..pictures {
            picture(app, page.ui, extension, i, Rect::new(x + i as f32 * (each + GAP), page.y, each, (each / WIDE).round()));
        }
        page.y += (each / WIDE).round() + 18.0;
        if pictures > 1 {
            begin = page.y;
        }
    }
    page.w = column;
    if !extension.actions.is_empty() {
        page.rule();
        page.y += 4.0;
        actions(app, page, extension);
    }
    for part in [settings, brings, said] {
        part(app, page, extension);
    }
    let foot = page.y;
    if beside > 0.0 {
        (page.x, page.y, page.w) = (x + w - beside, begin, beside);
    }
    may(app, page, extension);
    place(app, page, extension);
    page.y = page.y.max(foot);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_a_day_and_only_with_a_picture() {
        let one = |id: &str, pictures: usize| Extension { id: id.into(), pictures: vec!["a.png".into(); pictures], ..Default::default() };
        let all = [one("a", 1), one("b", 0), one("c", 2)];
        let on = |day| of_today(&all, day).map(|e| e.id.as_str());
        assert_eq!([on(0), on(1), on(2)], [Some("a"), Some("c"), Some("a")]);
        assert!(of_today(&all[1..2], 5).is_none() && of_today(&[], 0).is_none());
    }
}
