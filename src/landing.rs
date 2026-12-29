//! Home: the piece you are in, with the bar where you stopped, and beneath it
//! all your pieces. What this app is and this week's practice are at the side.

use macroquad::prelude::*;

use crate::app::App;
use crate::extension::is_extension;
use crate::library::{days_since_epoch, fmt_duration, fmt_hours_minutes, weekday, PieceEntry};
use crate::chrome::{HEADER, ROW as TOP_ROW};
use crate::menu::{choose_music, Deed, Item, Menu, Order};
use crate::motion::towards;
use crate::pane::{Pane, Tab};
use crate::panels::{self, Page};
use crate::portrait::{draw_orb, Portrait};
use crate::registry::PieceOffer;
use crate::render::gfx::{alpha, clip_to, disc, fade, field, fill, mix, rgb, ring, shadow, smooth, wash, Shape};
use crate::render::palette::{JET, LIME, SOFT};
use crate::render::sheet::SheetLayout;
use crate::render::words::Weight;
use crate::render::theme::theme;
use crate::ui::{draw_icon, Face, Icon, Scroll, Ui};
use crate::window;

/// the bar at the side, and what is left of it in a narrow window
const SIDE_W: f32 = 232.0;
const SIDE_NARROW: f32 = 64.0;
/// lines of music and gaps stop reading as one page beyond this
const MOST_W: f32 = 1680.0;
const CARD_H: f32 = 316.0;
const STRIP_H: f32 = 80.0;
const ROW: f32 = 46.0;
/// with fewer pieces than this, Home offers some more
const FEW: usize = 5;
/// the mark alone, cut out of the logo
const MARK: &[u8] = include_bytes!("../assets/branding/mark.png");

#[derive(Default)]
pub struct Landing {
    /// the mark, and how many pixels tall and in what ink it was made
    mark: Option<((u32, [u8; 3]), Texture2D)>,
    search: String,
    page: Scroll,
    /// how wide the bar at the side is, 0 only its icons and 1 all of it
    open: Option<f32>,
}

impl Landing {
    pub fn update_and_draw(&mut self, app: &mut App, pane: &mut Pane, ui: &mut Ui, sw: f32, sh: f32) {
        clear_background(theme().page);
        // a narrow window has only room for the icons
        let roomy = sw >= 960.0;
        let wide = (roomy && app.settings.sidebar) as u8 as f32;
        let open = towards(self.open.unwrap_or(wide), wide, ui.step(), 16.0);
        self.open = Some(open);
        let side = (SIDE_NARROW + (SIDE_W - SIDE_NARROW) * open).round();
        let lights = window::lights();
        let below = Rect::new(side, HEADER, sw - side, sh - HEADER);
        let pad = if below.w < 760.0 { 24.0 } else { 40.0 };
        let w = (below.w - pad * 2.0).min(MOST_W).round();
        let x = (side + (below.w - w) / 2.0).round();

        let top = self.page.begin(ui, below).round();
        let current = app.library.piece(&app.library.current_id).or(app.library.pieces.first()).cloned();
        let portrait = current.as_ref().and_then(|entry| app.portrait(&entry.id));
        // an extension may have a page here instead of the pieces
        let pages = app.panels.pages();
        app.page = app.page.take().filter(|(by, id)| pages.iter().any(|p| (&p.by, &p.id) == (by, id)));
        let foot = if let Some((by, id)) = &app.page.clone() {
            panels::page(app, ui, (by, id), x, top + 14.0, w.min(720.0))
        } else {
            let mut y = top + 10.0;
            if let Some(entry) = current.as_ref().filter(|_| app.shows("card")) {
                card(app, ui, entry, portrait.as_deref(), Rect::new(x, y, w, CARD_H));
                y += CARD_H + 18.0;
            }
            self.pieces(app, ui, x, y, w, below)
        };
        self.page.end(ui, below, foot + 16.0);
        // the pieces go away beneath the row at the top
        let under = smooth(0.0, 12.0, below.y - top);
        if under > 0.0 {
            draw_rectangle(side, HEADER - 1.0, sw - side, 1.0, fade(theme().line, under));
        }

        self.side(app, pane, ui, side, open, roomy, lights, sh, &pages);
        let left = (lights + 14.0).max(x);
        match pages.iter().find(|p| app.page.as_ref().is_some_and(|(by, id)| (by, id) == (&p.by, &p.id))) {
            Some(Page { title, .. }) => _ = ui.text(&ui.fonts.fit(title, 24.0, Weight::Semi, x + w - left), left, TOP_ROW + 8.5, 24.0, Weight::Semi, 1.0),
            None => self.head(app, ui, current.as_ref(), portrait.as_deref(), left, x + w),
        }
    }

    /// The row at the top, which on a Mac is the title bar too: what the piece
    /// is called, and at the other end a search and a way to add to the pieces
    fn head(&mut self, app: &mut App, ui: &mut Ui, entry: Option<&PieceEntry>, portrait: Option<&Portrait>, x: f32, end: f32) {
        let w = end - x;
        let words = w > 640.0;
        let add_w = if words { ui.button_width(Some(Icon::Plus), "Add a piece") } else { 38.0 };
        let field_w = (w * 0.32).clamp(130.0, 240.0);
        let search = app.shows("search");
        let field_x = if search { end - add_w - 10.0 - field_w } else { end - add_w };
        if let Some(entry) = entry {
            let room = field_x - x - 58.0 - 20.0;
            draw_orb(portrait, x, TOP_ROW - 22.0, 44.0);
            let has_composer = !entry.subtitle.is_empty();
            ui.text(&ui.fonts.fit(&entry.title, 24.0, Weight::Semi, room), x + 58.0, TOP_ROW + if has_composer { 2.0 } else { 8.5 }, 24.0, Weight::Semi, 1.0);
            ui.text(&ui.fonts.fit(&entry.subtitle, 13.0, Weight::Regular, room), x + 58.0, TOP_ROW + 20.0, 13.0, Weight::Regular, SOFT);
        }

        if search {
            ui.text_field("search", Rect::new(field_x.round(), TOP_ROW - 19.0, field_w.round(), 38.0), &mut self.search, "Find a piece", Some(Icon::Search));
        } else {
            self.search.clear();
        }
        let add = Rect::new(end - add_w, TOP_ROW - 19.0, add_w, 38.0);
        if ui.button(add, Some(Icon::Plus), if words { "Add a piece" } else { "" }, Face::Plain) {
            if let Some(path) = choose_music() {
                add_file(app, &path);
            }
        }
    }

    // ---- the pieces ----

    fn pieces(&mut self, app: &mut App, ui: &mut Ui, x: f32, y: f32, w: f32, window: Rect) -> f32 {
        ui.text("Your pieces", x, y + 18.0, 17.0, Weight::Semi, 1.0);
        if app.library.pieces.len() > 1 {
            let name = app.order.name();
            let name_w = ui.fonts.width(name, 13.0, Weight::Regular);
            let sort = Rect::new(x + w - name_w - 32.0, y - 3.0, name_w + 32.0, 32.0);
            let hover = ui.hover(sort);
            fill(sort.x, sort.y, sort.w, sort.h, 9.0, fade(theme().panel, hover));
            let strength = SOFT + (1.0 - SOFT) * hover;
            ui.text(name, sort.x + 9.0, y + 17.5, 13.0, Weight::Regular, strength);
            draw_icon(Icon::Sort, sort.x + sort.w - 13.0, y + 13.0, 14.0, ui.ink(strength));
            if ui.clicked(sort) {
                let item = |order: Order| Item { icon: (order == app.order).then_some(Icon::Tick), name: order.name().into(), deed: Deed::Sort(order) };
                app.menu = Some(Menu::under(sort, Order::ALL.map(item).into()));
            }
        }

        let wanted = self.search.trim().to_lowercase();
        let mut y = y + 34.0;
        let pieces = listed(app, &wanted);
        if pieces.is_empty() {
            ui.text(&format!("Nothing called “{}” in your library", self.search.trim()), x, y + 28.0, 14.0, Weight::Regular, SOFT);
            return y + ROW;
        }
        for piece in &pieces {
            let row = Rect::new(x - 14.0, y, w + 28.0, ROW);
            y += ROW;
            if row.overlaps(&window) {
                self.row(app, ui, piece, row, x, w);
            }
        }
        if !wanted.is_empty() {
            return y;
        }
        let few = app.library.pieces.len() < FEW;
        if few {
            ui.text("Drop MIDI or MusicXML files anywhere in this window to add them.", x, y + 28.0, 13.0, Weight::Regular, SOFT);
            y += 40.0;
        }
        // what the app brings is there for whoever has little to play; what
        // an extension brings was asked for
        let offers: Vec<PieceOffer> = app.offers().filter(|o| few || o.origin != "builtin").cloned().collect();
        if offers.is_empty() {
            return y;
        }
        y += 22.0;
        ui.text("To start with", x, y + 18.0, 17.0, Weight::Semi, 1.0);
        y += 34.0;
        for offer in &offers {
            let row = Rect::new(x - 14.0, y, w + 28.0, ROW);
            y += ROW;
            if row.overlaps(&window) {
                offered(app, ui, offer, row, x, w);
            }
        }
        y
    }

    fn row(&mut self, app: &mut App, ui: &mut Ui, piece: &PieceEntry, row: Rect, x: f32, w: f32) {
        let portrait = app.portrait(&piece.id);
        let hover = ui.hover(row);
        let ground = if piece.id == app.library.current_id { 1.0 } else { hover };
        if ground > 0.0 {
            Shape::new(row, 12.0).fill(fade(theme().panel, ground));
        }
        let cy = row.y + ROW / 2.0;
        draw_orb(portrait.as_deref(), x, cy - 15.0, 30.0);
        if hover > 0.0 {
            // the ball turns into the way to play it
            disc(x + 15.0, cy, 15.0, fade(theme().ink, hover));
            draw_icon(Icon::Play, x + 15.0, cy, 12.0 * (0.6 + 0.4 * hover), fade(theme().page, hover));
        }

        // columns give way from the least useful as the window narrows
        let right = x + w;
        let wave_w = if w > 620.0 { (w * 0.284).round() } else { 0.0 };
        let state_x = right - if w > 440.0 { 210.0 } else { 92.0 };
        let name_end = if wave_w > 0.0 { state_x - 30.0 - wave_w - 36.0 } else { state_x - 20.0 };
        let (name_x, whole) = (x + 48.0, name_end - x - 48.0);
        let shows_composer = whole > 330.0 && !piece.subtitle.is_empty();
        let name_w = if shows_composer { whole * 0.483 - 18.0 } else { whole };
        ui.text(&ui.fonts.fit(&piece.title, 15.0, Weight::Semi, name_w), name_x, cy + 5.4, 15.0, Weight::Semi, 1.0);
        if shows_composer {
            let composer_x = name_x + whole * 0.483;
            ui.text(&ui.fonts.fit(&piece.subtitle, 14.0, Weight::Regular, name_end - composer_x), composer_x, cy + 5.0, 14.0, Weight::Regular, SOFT);
        }

        let (words, along) = reached(piece);
        if wave_w > 0.0 {
            if let Some(portrait) = &portrait {
                portrait.wave.draw(Rect::new(state_x - 30.0 - wave_w, cy - 10.0, wave_w, 20.0), 4.0, along, 1.0);
            }
        }
        let settled = piece.finished() || piece.id == app.library.current_id;
        ui.text(&words, state_x, cy + 4.7, 13.0, Weight::Regular, if settled { 1.0 } else { SOFT });
        if w > 440.0 {
            ui.text_right(&fmt_duration(piece.duration), right - 50.0, cy + 4.7, 13.0, Weight::Regular, SOFT);
        }
        let dots = Rect::new(right - 33.0, cy - 17.0, 34.0, 34.0);
        if ui.icon(right - 16.0, cy, Icon::More) {
            app.menu = Some(Menu::about_piece(app, piece, dots, false));
        } else if ui.clicked(row) {
            app.open_or_say(&piece.id);
        }
    }

    // ---- the side ----

    #[allow(clippy::too_many_arguments)]
    fn side(&mut self, app: &mut App, pane: &mut Pane, ui: &mut Ui, w: f32, open: f32, roomy: bool, lights: f32, sh: f32, pages: &[Page]) {
        // the coloured buttons of a Mac don't fit over the narrow one, which
        // then begins beneath them
        let (ceiling, name) = if lights > 0.0 { ((HEADER * (1.0 - open)).round(), HEADER + 14.0 + (16.0 * (1.0 - open)).round()) } else { (0.0, TOP_ROW) };
        draw_rectangle(0.0, ceiling, w, sh, theme().side);
        draw_rectangle(w - 1.0, ceiling, 1.0, sh, theme().line);
        let words = smooth(0.55, 1.0, open);
        // in line with the icons beneath it
        self.mark(30.5 + (1.0 - open) * 1.5, name - 13.0);
        ui.text("Subarashi Player", 51.0, name + 5.5, 15.0, Weight::Semi, words);
        let mut y = name + 32.0;
        // pushing the bar aside: at the end of the row with the name, and
        // beneath the mark once there is no room beside it
        if roomy {
            let shut = 1.0 - open;
            if ui.chevrons((w - 29.0 + (29.0 - SIDE_NARROW / 2.0) * shut).round(), (name + 38.0 * shut).round(), open * 2.0 - 1.0) {
                app.settings.sidebar ^= true;
                app.unsaved = true;
            }
            y += (36.0 * shut).round();
        }
        let places = [(Icon::Home, "Home", None), (Icon::Tiles, "Extensions", Some(Tab::Extensions)), (Icon::Tune, "Settings", Some(Tab::Look))];
        for (icon, name, tab) in places {
            let line = Rect::new(12.0, y, w - 24.0, 36.0);
            y += 38.0;
            let here = tab.is_none() && app.page.is_none();
            if place_line(ui, icon, name, line, here, open, words) {
                match tab {
                    Some(tab) => pane.open(tab),
                    None => app.page = None,
                }
            }
        }
        for page in pages {
            // the small ones and this week's practice come after them
            if y + 38.0 > sh - 170.0 {
                break;
            }
            let line = Rect::new(12.0, y, w - 24.0, 36.0);
            y += 38.0;
            let here = app.page.as_ref().is_some_and(|(by, id)| (by, id) == (&page.by, &page.id));
            if place_line(ui, page.icon, &page.title, line, here, open, words) {
                app.page = Some((page.by.clone(), page.id.clone()));
            }
        }
        if open == 1.0 && sh > y + 170.0 {
            let week_rect = Rect::new(12.0, sh - 154.0, w - 25.0, 140.0);
            let shown = app.shows("week");
            if shown {
                week(app, ui, week_rect);
            }
            panels::at_the_side(app, ui, week_rect.x, week_rect.w, if shown { week_rect.y - 10.0 } else { sh - 14.0 }, y + 12.0);
        }
    }

    /// The mark of the app, `x` its middle. It is shrunk once, with care, to
    /// the exact size it is shown at, which keeps the thin gaps in it sharp.
    fn mark(&mut self, x: f32, y: f32) {
        const TALL: f32 = 26.0;
        let tall = (TALL * screen_dpi_scale()).round().max(1.0) as u32;
        let ink = theme().ink;
        let ink = [ink.r, ink.g, ink.b].map(|v| (v * 255.0).round() as u8);
        if self.mark.as_ref().is_none_or(|(made, _)| *made != (tall, ink)) {
            let mark = ::image::load_from_memory(MARK).expect("the app's own mark").into_rgba8();
            let wide = (mark.width() * tall + mark.height() / 2) / mark.height();
            let mut small = ::image::imageops::resize(&mark, wide, tall, ::image::imageops::FilterType::Lanczos3);
            // what is black in it is in the ink of the page; the lime stays
            for pixel in small.pixels_mut().filter(|_| theme().ink != JET) {
                let [r, g, b, _] = pixel.0;
                let colourful = (r.max(g).max(b) - r.min(g).min(b)) as f32 / 255.0;
                for (part, ink) in pixel.0.iter_mut().zip(ink) {
                    *part = (*part as f32 + ink as f32 * (1.0 - colourful) * (1.0 - *part as f32 / 255.0)).min(255.0) as u8;
                }
            }
            self.mark = Some(((tall, ink), Texture2D::from_rgba8(wide as u16, tall as u16, small.as_raw())));
        }
        let Some((_, mark)) = &self.mark else { return };
        let w = TALL * mark.width() / mark.height();
        let size = Some(vec2(w, TALL));
        draw_texture_ex(mark, (x - w / 2.0).round(), y, WHITE, DrawTextureParams { dest_size: size, ..Default::default() });
    }
}

/// one of the places in the bar at the side
fn place_line(ui: &mut Ui, icon: Icon, name: &str, line: Rect, here: bool, open: f32, words: f32) -> bool {
    let hover = ui.hover(line);
    if here || hover > 0.0 {
        Shape::new(line, 9.0).fill(if here { theme().chosen } else { ui.ink(0.035 * hover) });
    }
    let strength = if here { 1.0 } else { 0.8 };
    draw_icon(icon, line.x + 18.5 + (1.0 - open) * 1.5, line.y + 18.0, 18.0, ui.ink(strength));
    if words > 0.0 {
        let weight = if here { Weight::Semi } else { Weight::Medium };
        ui.text(&ui.fonts.fit(name, 14.0, weight, line.w - 45.0), line.x + 37.0, line.y + 23.0, 14.0, weight, strength * words);
    }
    ui.clicked(line)
}

/// a piece you could have
fn offered(app: &mut App, ui: &mut Ui, offer: &PieceOffer, row: Rect, x: f32, w: f32) {
    let cy = row.y + ROW / 2.0;
    let hover = ui.hover(row);
    if hover > 0.0 {
        Shape::new(row, 12.0).fill(fade(theme().panel, hover));
    }
    ring(x + 15.0, cy, 14.5, 1.0, ui.ink(0.2));
    draw_icon(Icon::Plus, x + 15.0, cy, 14.0, ui.ink(SOFT + (1.0 - SOFT) * hover));
    let button = ui.button_width(None, "Add");
    let whole = w - 48.0 - button - 20.0;
    let name_w = if whole > 330.0 { whole * 0.483 - 18.0 } else { whole };
    ui.text(&ui.fonts.fit(&offer.title, 15.0, Weight::Semi, name_w), x + 48.0, cy + 5.4, 15.0, Weight::Semi, 1.0);
    if whole > 330.0 {
        ui.text(&ui.fonts.fit(&offer.composer, 14.0, Weight::Regular, whole * 0.5), x + 48.0 + whole * 0.483, cy + 5.0, 14.0, Weight::Regular, SOFT);
    }
    let add = ui.button(Rect::new(x + w - button, cy - 17.0, button, 34.0), None, "Add", Face::Plain);
    if add || ui.clicked(row) {
        app.add_offer(offer);
    }
}

/// the pieces with `wanted` in their names, in the order you chose
fn listed(app: &App, wanted: &str) -> Vec<PieceEntry> {
    let has = |text: &str| text.to_lowercase().contains(wanted);
    let mut pieces: Vec<PieceEntry> = app.library.pieces.iter().filter(|p| has(&p.title) || has(&p.subtitle)).cloned().collect();
    pieces.sort_by(|a, b| {
        let order = match app.order {
            Order::Title => std::cmp::Ordering::Equal,
            Order::Length => b.duration.total_cmp(&a.duration),
            Order::Reached => reached(b).1.total_cmp(&reached(a).1),
            Order::LastPlayed => b.last_played.unwrap_or(0.0).total_cmp(&a.last_played.unwrap_or(0.0)),
        };
        order.then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    pieces
}

/// the music from the bar where you stopped, with that bar glowing, and
/// everything it takes to go on from there
fn card(app: &mut App, ui: &mut Ui, entry: &PieceEntry, portrait: Option<&Portrait>, rect: Rect) {
    let (second, bar) = entry.resume();
    Shape::new(rect, 22.0).fill(theme().panel);
    let page = Rect::new(rect.x + 5.0, rect.y + 5.0, rect.w - 10.0, rect.h - STRIP_H - 10.0);
    match portrait {
        Some(portrait) => music(ui, portrait, bar, page),
        None if app.portraits.get(&entry.id).is_some() => {
            ui.centred("The file of this piece is missing. Add it again to repair it.", page.x + page.w / 2.0, page.y + page.h / 2.0, 14.0, Weight::Regular, SOFT);
        }
        None => {}
    }

    let strip = Rect::new(rect.x + 5.0, rect.y + rect.h - STRIP_H - 5.0, rect.w - 10.0, STRIP_H);
    shadow(Rect::new(strip.x, strip.y + 1.0, strip.w, strip.h), 17.0, 5.0, Color::new(0.0, 0.0, 0.0, 0.12));
    Shape::new(strip, 17.0).fill(theme().page);
    let cy = strip.y + STRIP_H / 2.0;
    let mut go = ui.play_button(strip.x + 40.0, cy, 24.0, false).then_some(None);

    let started = entry.started() && second > 0.0;
    let title = if started { format!("Play from bar {}", bar + 1) } else { "Play".to_string() };
    let how = app.practice_words();
    let words_x = strip.x + 82.0;
    let words_w = ui.text(&title, words_x, cy - 3.6, 15.0, Weight::Semi, 1.0).max(ui.text(&how, words_x, cy + 15.0, 13.0, Weight::Regular, SOFT)).max(150.0);

    let dots = Rect::new(strip.x + strip.w - 56.0, cy - 18.0, 36.0, 36.0);
    if ui.button(dots, Some(Icon::More), "", Face::Plain) {
        app.menu = Some(Menu::about_piece(app, entry, dots, false));
    }
    let time = if started { format!("{} of {}", fmt_duration(second), fmt_duration(entry.duration)) } else { fmt_duration(entry.duration) };
    let time_w = ui.fonts.width(&time, 13.0, Weight::Regular);
    let wave = Rect::new(words_x + words_w + 24.0, cy - 20.0, dots.x - 18.0 - time_w - 30.0 - words_x - words_w - 24.0, 40.0);
    if wave.w > 40.0 {
        ui.text_right(&time, dots.x - 18.0, cy + 4.7, 13.0, Weight::Regular, SOFT);
    }
    if let Some(portrait) = portrait.filter(|_| wave.w > 90.0) {
        portrait.wave.draw(wave, 5.0, second / entry.duration.max(0.1), 1.0);
        if ui.clicked(wave) {
            go = Some(Some((ui.mouse.x - wave.x) / wave.w * entry.duration));
        }
    }
    if ui.clicked(page) {
        go = Some(None);
    }
    if let Some(at) = go {
        app.open_or_say(&entry.id);
        if let Some(at) = at {
            app.seek(at);
        }
    }
}

/// a line of music that starts at `bar` and runs off the card
fn music(ui: &Ui, portrait: &Portrait, bar: usize, page: Rect) {
    let mut sheet = portrait.sheet.borrow_mut();
    let bar = bar.min(sheet.eng.bars.saturating_sub(1));
    sheet.open_at(bar);
    let spaces = SheetLayout::spaces(&sheet.eng);
    let dpi = screen_dpi_scale();
    // whole pixels between the lines, so that all of them look the same
    let sp = ((page.h - 14.0) / spaces).clamp(3.0, 7.0);
    let sp = (sp * dpi).floor().max(1.0) / dpi;
    let tall = spaces * sp;
    let area = Rect::new(page.x + 24.0, (page.y + (page.h - tall) / 2.0).round(), page.w + 60.0, tall);
    let layout = SheetLayout::fit(area, sp, 46.0, &sheet.eng);
    let here = sheet.bar_place(&layout, bar);
    glow(Rect::new(here.x - sp * 3.0, here.y + tall * 0.1, here.w.min(page.w * 0.4) + sp * 2.0, tall * 0.78));
    clip_to(page, || sheet.draw(&layout, None, (true, true), &ui.fonts));
    let fade_w = 170f32.min(page.w * 0.3);
    let gone = alpha(theme().panel, 0.0);
    wash(Rect::new(page.x + page.w - fade_w, page.y, fade_w, page.h), [gone, theme().panel, gone, theme().panel]);
}

/// light from under the paper: lime going over into mint, or what a theme has for it
fn glow(rect: Rect) {
    const SOFTNESS: f32 = 44.0;
    let accent = theme().accent;
    let (paler, palest) = if accent == LIME { (rgb(0xDCFF4F), rgb(0x8DF0B4)) } else { (mix(accent, WHITE, 0.25), mix(accent, WHITE, 0.45)) };
    // the notes on it are light where the page is dark
    let most = if theme().is_dark() { 0.42 } else { 0.95 };
    let around = Rect::new(rect.x - SOFTNESS, rect.y - SOFTNESS / 2.0, rect.w + SOFTNESS * 2.0, rect.h + SOFTNESS);
    field(around, 40, 24, |u, v| {
        let near = |along: f32, whole: f32, soft: f32| smooth(0.0, soft * 2.0, (along * whole).min(whole - along * whole));
        let strength = near(u, around.w, SOFTNESS) * near(v, around.h, SOFTNESS * 0.7);
        let across = (u * 0.9 + v * 0.42 - 0.1).clamp(0.0, 1.0);
        let color = if across < 0.45 { mix(accent, paler, across / 0.45) } else { mix(paler, palest, (across - 0.45) / 0.55) };
        alpha(color, strength * most)
    });
}

/// this week's practice: the total, and day by day
fn week(app: &App, ui: &mut Ui, rect: Rect) {
    let now = miniquad::date::now();
    let shape = Shape::new(rect, 14.0);
    shape.fill(theme().page);
    shape.outline(1.0, theme().line);
    let days = app.library.week_minutes(now);
    let today = weekday(days_since_epoch(now)) as usize;
    let most = days.iter().copied().fold(20.0, f32::max);
    let (x, foot) = (rect.x + 14.0, rect.y + rect.h - 33.0);
    let step = (rect.w - 28.0 + 5.0) / 7.0;

    // the day under the mouse has the word
    let over = |i: usize| Rect::new(x + i as f32 * step, rect.y + 62.0, step, 78.0);
    let pointed = (0..7).find(|i| ui.hovering(over(*i)));
    const NAMES: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    let (what, minutes) = pointed.map_or(("This week", app.library.week_total_minutes(now)), |i| (NAMES[i], days[i]));
    ui.text(what, x, rect.y + 28.0, 13.0, Weight::Regular, SOFT);
    ui.text(&fmt_hours_minutes(minutes), x, rect.y + 49.5, 17.0, Weight::Semi, 1.0);

    for (i, day) in days.into_iter().enumerate() {
        let some = day >= 0.5;
        let h = if some { (38.0 * day / most).max(5.0) } else { 3.0 };
        let faint = pointed.is_some_and(|p| p != i);
        fill(x + i as f32 * step, foot - h, step - 5.0, h, 4.0, if !some { theme().edge } else if faint { theme().idle } else { theme().ink });
        let weight = if i == today { Weight::Medium } else { Weight::Regular };
        ui.centred(&NAMES[i][..1], x + i as f32 * step + (step - 5.0) / 2.0, foot + 13.5, 12.0, weight, if i == today { 1.0 } else { SOFT });
    }
}

/// a dropped or chosen file
pub fn add_file(app: &mut App, path: &std::path::Path) {
    if is_extension(path) {
        return app.or_say(|app| app.add_extension(path));
    }
    app.or_say(|app| {
        let id = app.import_music(path)?;
        let title = app.library.piece(&id).map(|p| p.title.clone()).unwrap_or_default();
        app.say(format!("“{title}” is in your library"));
        Ok(())
    });
}

/// how far into a piece you have got, in words and 0..1
pub fn reached(piece: &PieceEntry) -> (String, f32) {
    if piece.finished() {
        ("Played through".into(), 1.0)
    } else if !piece.started() {
        ("Not started".into(), 0.0)
    } else {
        let bar = piece.furthest_bar + 1;
        let total = piece.total_bars.max(bar);
        (format!("Bar {bar} of {total}"), (piece.furthest_second / piece.duration.max(1.0)).clamp(0.0, 1.0))
    }
}
